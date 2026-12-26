//! The painter: shapes, text and the small controls.
use super::*;

// ---------- drawing ----------
//
// One back buffer per paint: GDI+ for the anti-aliased shapes, then GDI (ClearType) for text on top.

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// COLORREF (0x00BBGGRR) + alpha -> GDI+ ARGB.
pub(crate) const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

pub(crate) fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let m = |sh: u32| (((a >> sh & 255) as f32) * (1.0 - t) + ((b >> sh & 255) as f32) * t) as u32;
    m(0) | m(8) << 8 | m(16) << 16
}

pub(crate) struct Ui {
    pub(crate) dc: HDC,
    pub(crate) g: *mut GpGraphics,
    pub(crate) s: f32,
    /// Everything is drawn this much lower: a new page comes up into its place.
    pub(crate) low: Cell<f32>,
}
impl Ui {
    fn low(&self, b: Box4) -> Box4 {
        let d = self.low.get();
        [b[0], b[1] + d, b[2], b[3] + d]
    }
    pub(crate) fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    pub(crate) unsafe fn shape(&self, b: Box4, rad: f32, color: u32) {
        let (s, b, mut path) = (self.s, self.low(b), null_mut::<GpPath>());
        let (x, y, w, h) = (b[0] * s, b[1] * s, (b[2] - b[0]) * s, (b[3] - b[1]) * s);
        let d = (rad * 2.0 * s).min(h).min(w).max(0.01);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(self.g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(path);
    }
    pub(crate) unsafe fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, color: u32) {
        let p = [a, b].map(|(x, y)| PointF { X: x * self.s, Y: (y + self.low.get()) * self.s });
        let mut pen = null_mut::<GpPen>();
        GdipCreatePen1(color, width * self.s, UnitPixel, &mut pen);
        GdipDrawLines(self.g, pen, p.as_ptr(), 2);
        GdipDeletePen(pen);
    }
    /// Windows 11's Segoe UI Variable, on Windows 10 plain Segoe UI. Grey edges instead of ClearType's coloured ones:
    /// the text stands on a picture and fades in.
    unsafe fn font(&self, f: Font) -> HFONT {
        let (size, weight, _) = f.spec();
        let make = |face: &str| CreateFontW(-self.px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, wide(face).as_ptr());
        let want = if size > 20.0 { "Segoe UI Variable Display" } else { "Segoe UI Variable Text" };
        let h = make(want);
        let of = SelectObject(self.dc, h);
        let mut got = [0u16; 64];
        let n = GetTextFaceW(self.dc, 64, got.as_mut_ptr()).max(1) as usize - 1;
        SelectObject(self.dc, of);
        if String::from_utf16_lossy(&got[..n]).starts_with("Segoe UI Variable") {
            return h;
        }
        DeleteObject(h);
        make("Segoe UI")
    }
    unsafe fn with_font<T>(&self, f: Font, run: impl FnOnce() -> T) -> T {
        let h = self.font(f);
        let of = SelectObject(self.dc, h);
        let extra = SetTextCharacterExtra(self.dc, (f.spec().2 * self.s).round() as i32);
        let r = run();
        SetTextCharacterExtra(self.dc, extra);
        SelectObject(self.dc, of);
        DeleteObject(h);
        r
    }
    pub(crate) unsafe fn text(&self, s: &str, b: Box4, f: Font, color: u32, flags: u32) {
        let b = self.low(b);
        self.with_font(f, || {
            SetTextColor(self.dc, color);
            SetBkMode(self.dc, TRANSPARENT as i32);
            let mut r = RECT { left: self.px(b[0]), top: self.px(b[1]), right: self.px(b[2]), bottom: self.px(b[3]) };
            let mut flags = flags;
            if flags & DT_CENTER != 0 && f.spec().2 != 0.0 {
                // DrawText centres as if the letters were not pulled together: measure without that and centre by hand
                let extra = SetTextCharacterExtra(self.dc, 0);
                let mut m: RECT = zeroed();
                DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut m, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                SetTextCharacterExtra(self.dc, extra);
                let w = m.right + extra * (s.chars().count() as i32 - 1).max(0);
                r.left += ((r.right - r.left - w) / 2).max(0);
                flags = flags & !DT_CENTER | DT_LEFT;
            }
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        })
    }
    /// Width of a single line of text, logical px.
    pub(crate) unsafe fn width(&self, s: &str, f: Font) -> f32 {
        self.with_font(f, || {
            let mut r: RECT = zeroed();
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            r.right as f32 / self.s
        })
    }
}

const WHITE: u32 = rgb(255, 255, 255);
const PEACH: u32 = rgb(255, 214, 190);
const GREY: u32 = rgb(172, 164, 160);
const EMBER: u32 = rgb(244, 98, 50);
const RED: u32 = rgb(255, 92, 80);
/// The night around the shell.
const NIGHT: u32 = rgb(12, 4, 2);

fn tone(t: Tone) -> u32 {
    match t { Tone::White => WHITE, Tone::Peach => PEACH, Tone::Grey => GREY }
}

/// What moves at the moment a page is painted.
pub(crate) struct Moving<'a> {
    /// Where the shell is on its way to `View::sun`.
    pub sun: f32,
    /// 0..1: how far a new page has come in.
    pub shown: f32,
    /// 0 off, 1 on: where a switch's knob is.
    pub knob: &'a dyn Fn(Id, bool) -> f32,
}
impl Moving<'_> {
    /// Everything where it belongs.
    pub(crate) fn still(v: &View) -> Self {
        Self { sun: v.sun.unwrap_or(0.0), shown: 1.0, knob: &|_, on| on as u8 as f32 }
    }
}

/// Paints a whole page. `focus`: the item the keyboard is on.
pub(crate) unsafe fn page(ui: &Ui, v: &View, hover: Option<Id>, focus: Option<Id>, m: &Moving) {
    match v.sun {
        Some(_) => shell::paint(ui, m.sun, 1.0),
        None => ui.shape([-1.0, -1.0, WIN_W + 1.0, WIN_H + 1.0], 0.0, argb(rgb(24, 14, 11), 255)),
    }
    ui.low.set((1.0 - m.shown) * 14.0);
    for (b, rows) in &v.groups {
        ui.shape(*b, 14.0, argb(WHITE, 20));
        let h = (b[3] - b[1]) / *rows as f32;
        for k in 1..*rows {
            let y = b[1] + h * k as f32;
            ui.line((b[0] + 16.0, y), (b[2] - 16.0, y), 1.0, argb(WHITE, 24));
        }
    }
    if let Some((b, f)) = v.bar {
        ui.shape(b, 2.0, argb(WHITE, 44));
        ui.shape([b[0], b[1], b[0] + (b[2] - b[0]) * f.max(0.02), b[3]], 2.0, argb(WHITE, 255));
    }
    for t in &v.texts {
        let flags = if t.center { DT_CENTER } else { DT_LEFT } | if t.wrap { DT_WORDBREAK | DT_EDITCONTROL } else { DT_SINGLELINE | DT_VCENTER } | DT_END_ELLIPSIS;
        ui.text(&t.s, t.b, t.font, tone(t.tone), flags);
    }
    for i in v.items.iter().filter(|i| i.look != Look::Cross) {
        item(ui, i, hover == Some(i.id), focus == Some(i.id), m);
    }
    ui.low.set(0.0);
    if m.shown < 1.0 && v.sun.is_some() {
        shell::paint(ui, m.sun, 1.0 - m.shown); // the empty night over the page: it fades in
    }
    for i in v.items.iter().filter(|i| i.look == Look::Cross) {
        item(ui, i, hover == Some(i.id), focus == Some(i.id), m);
    }
}

unsafe fn item(ui: &Ui, i: &Item, hot: bool, focus: bool, m: &Moving) {
    let (b, mid) = (i.b, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    let round = match i.look { Look::Link | Look::RedLink => 6.0, _ => (b[3] - b[1]) / 2.0 };
    if focus && i.look != Look::Cross {
        let grow = |x: f32, y: f32| [b[0] - x, b[1] - y, b[2] + x, b[3] + y];
        // a link has no shape of its own: its ring stands further off at the sides
        let (x, y) = if matches!(i.look, Look::Link | Look::RedLink) { (9.0, 0.0) } else { (3.0, 3.0) };
        ui.shape(grow(x + 2.0, y + 2.0), round + 5.0, argb(EMBER, 255));
        ui.shape(grow(x, y), round + 3.0, argb(NIGHT, 255));
    }
    let pill = |fill: u32, alpha: u8, fg: u32| {
        ui.shape(b, round, argb(fill, alpha));
        ui.text(&i.label, b, Font::Row, fg, mid);
    };
    match i.look {
        Look::Primary => pill(if hot { PEACH } else { WHITE }, 255, NIGHT),
        Look::Danger => pill(if hot { rgb(232, 36, 44) } else { rgb(212, 24, 34) }, 255, WHITE),
        Look::Quiet => pill(WHITE, if hot { 58 } else { 38 }, WHITE),
        Look::Off => pill(WHITE, 20, rgb(140, 132, 128)),
        Look::Link | Look::RedLink => {
            let c = if i.look == Look::RedLink { RED } else { rgb(255, 160, 112) };
            ui.text(&i.label, b, Font::Row, if hot { lerp(c, WHITE, 0.6) } else { c }, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }
        Look::Toggle(on) => {
            let k = (m.knob)(i.id, on);
            let track = lerp(rgb(84, 76, 72), EMBER, k.clamp(0.0, 1.0));
            ui.shape(b, round, argb(if hot { lerp(track, WHITE, 0.12) } else { track }, 255));
            let x = b[0] + 2.0 + (b[2] - b[0] - 25.0) * k.clamp(-0.05, 1.05);
            ui.shape([x, b[1] + 2.0, x + 21.0, b[3] - 2.0], 10.5, argb(WHITE, 255));
        }
        Look::Cross => {
            if hot || focus {
                ui.shape(b, 0.0, argb(rgb(196, 43, 28), 255));
            }
            let c = argb(WHITE, if hot || focus { 255 } else { 170 });
            let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            ui.line((x - 5.0, y - 5.0), (x + 5.0, y + 5.0), 1.1, c);
            ui.line((x - 5.0, y + 5.0), (x + 5.0, y - 5.0), 1.1, c);
        }
    }
}
