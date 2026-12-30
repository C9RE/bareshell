//! topbar: widgets: the PC's readings at the far left of the bar (topbar-widget-left.txt), each a name, its value and a
//! thin level under them. The same readings as the pills by the tray, taken once a second; a click opens Task Manager.
use super::*;

#[derive(Default, PartialEq)]
struct Reads {
    cpu: Option<u8>,
    mem: Option<u8>,
    gpu: Option<u8>,
    net: Option<(String, String)>, // as they are shown: a rate that reads the same is no reason to repaint
}

static READS: Mutex<Reads> = Mutex::new(Reads { cpu: None, mem: None, gpu: None, net: None });

static END: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0); // where they end on the bar, as painted

const PAD: i32 = 9; // air on both sides of a reading
const HOT: u8 = 90; // from here on a level is drawn in the warning colour

/// Asked for, and the bar has a left end with room for text: not a side bar, not the macOS dock.
pub(crate) fn on() -> bool {
    crate::opt(Opt::StatsLeft) != 0 && !vert() && !mac_dock()
}

pub(crate) fn end() -> i32 { END.load(Relaxed) }

/// What the readings take at the bar's left end.
pub(crate) fn left_w() -> i32 { if on() { super::width() } else { 0 } }

/// What the widgets take between the tray and the system group.
pub(crate) fn right_w() -> i32 { if on() { 0 } else { super::width() } }

/// Takes the readings that are switched on; true when one of them shows something else now.
pub(super) fn read() -> bool {
    let is = |o| crate::opt(o) != 0;
    let new = Reads {
        cpu: is(Opt::CpuWidget).then(cpu_now),
        mem: is(Opt::MemWidget).then(|| mem_load().min(100) as u8),
        gpu: is(Opt::GpuWidget).then(|| gpu_load().min(100) as u8),
        net: is(Opt::NetWidget).then(|| { let (down, up) = net_now(); (rate(down), rate(up)) }),
    };
    let mut last = READS.lock().unwrap();
    let changed = *last != new;
    *last = new;
    changed
}

impl Reads {
    fn levels(&self) -> impl Iterator<Item = (&'static str, u8)> {
        [("CPU", self.cpu), ("RAM", self.mem), ("GPU", self.gpu)].into_iter().filter_map(|(n, v)| Some((n, v?)))
    }
}

/// Widths of a level and of the network reading: at their widest value, so a digit more moves nothing (#466).
unsafe fn cells(dc: HDC, f: HFONT) -> (i32, i32) {
    let w = |s| text_size(dc, f, s).0 + 2 * sc(PAD);
    (w("RAM  100%"), w("↓ 999M"))
}

pub(super) unsafe fn width(dc: HDC, f: HFONT) -> i32 {
    let (level, net) = cells(dc, f);
    let r = READS.lock().unwrap();
    r.levels().count() as i32 * level + if r.net.is_some() { net } else { 0 }
}

/// The filled part of a level `w` wide: none at 0, else never thinner than it is high, so its round ends stay round.
fn filled(pct: u8, w: i32, h: i32) -> i32 {
    if pct == 0 { 0 } else { (w * pct.min(100) as i32 / 100).clamp(h.min(w), w) }
}

pub(super) unsafe fn paint(dc: HDC, x0: i32, top: i32, bot: i32) {
    let (f, p) = (bar_fonts()[1], pal());
    let w = width(dc, f);
    END.store(if w == 0 { 0 } else { x0 + w }, Relaxed);
    if w == 0 { return; }
    glow(dc, CPU_METER, crate::HOT.get() == CPU_METER, RECT { left: x0, top, right: x0 + w, bottom: bot }, p.bg, p.hover, sc(8));
    let (level, net) = cells(dc, f);
    let (line, bar_h) = (text_size(dc, f, "0").1, sc(3).max(2));
    let mid = (top + bot) / 2;
    let r = READS.lock().unwrap();
    SelectObject(dc, f);
    let mut x = x0;
    for (name, pct) in r.levels() {
        let y = mid - (line + sc(3) + bar_h) / 2;
        let row = RECT { left: x + sc(PAD), top: y, right: x + level - sc(PAD), bottom: y + line };
        text(dc, name, row, p.dim, DT_LEFT);
        text(dc, &format!("{pct}%"), row, p.text, DT_RIGHT);
        let track = RECT { top: row.bottom + sc(3), bottom: row.bottom + sc(3) + bar_h, ..row };
        fill(dc, track, mix(p.bg, p.text, 0.16), bar_h);
        let full = filled(pct, track.right - track.left, bar_h);
        if full > 0 {
            fill(dc, RECT { right: track.left + full, ..track }, if pct >= HOT { WARN } else { p.accent }, bar_h);
        }
        x += level;
    }
    if let Some((down, up)) = &r.net {
        for (mark, v, y) in [("↓", down, mid - line), ("↑", up, mid)] {
            let row = RECT { left: x + sc(PAD), top: y, right: x + net - sc(PAD), bottom: y + line };
            text(dc, mark, row, p.accent, DT_LEFT);
            text(dc, v, row, p.text, DT_RIGHT);
        }
    }
}

/// The readings in one line, the memory also in GB.
pub(super) fn tip() -> String {
    let r = READS.lock().unwrap();
    let mut v: Vec<String> = r.levels().map(|(name, pct)| match (name, mem_gb()) {
        ("RAM", (used, all)) => format!("RAM {pct}% ({used:.1} / {all:.0} GB)"),
        _ => format!("{name} {pct}%"),
    }).collect();
    v.extend(r.net.as_ref().map(|(down, up)| format!("↓ {down}/s  ↑ {up}/s")));
    v.join("  ·  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_fills_from_nothing_to_its_whole_width() {
        assert_eq!(filled(0, 50, 3), 0);
        assert_eq!(filled(1, 50, 3), 3); // a round dot, not a sliver
        assert_eq!(filled(50, 50, 3), 25);
        assert_eq!(filled(100, 50, 3), 50);
        assert_eq!(filled(200, 50, 3), 50);
        assert_eq!(filled(50, 2, 3), 2); // no room at all: never past its track
    }

    #[test]
    fn only_the_readings_switched_on_are_shown_in_a_fixed_order() {
        let r = Reads { cpu: Some(9), gpu: Some(40), ..Reads::default() };
        assert_eq!(r.levels().collect::<Vec<_>>(), [("CPU", 9), ("GPU", 40)]);
        assert_eq!(Reads::default().levels().count(), 0);
    }
}
