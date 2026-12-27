//! topbar: easing, hover and press animation, the bar sliding in and out.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

// the dock answers the pointer: in in a fifth of a second, out in a seventh (WinRust's bar keeps its calmer pace).
// The wall-clock slide keeps these per style: same curve, the durations the two styles always had.
const DOCK_SHOW_MS: f32 = 200.0;
const DOCK_HIDE_MS: f32 = 150.0;
const BAR_SHOW_MS: f32 = 380.0;
const BAR_HIDE_MS: f32 = 240.0;
const BAR_TIMER_MS: u32 = 4;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct BarSlide {
    t0: u64,
    p0: f32,
    target: f32,
    show_ms: f32,
    hide_ms: f32,
    last_pos: Option<(i32, i32)>,
    turn: Option<f32>, // sent back on its way: the speed it had then (progress per ms)
}

impl BarSlide {
    fn progress(self, now: u64) -> f32 {
        let span = (self.target - self.p0).abs();
        if span <= f32::EPSILON {
            return self.target;
        }
        let dur = span * if self.target > self.p0 { self.show_ms } else { self.hide_ms };
        let ms = now.saturating_sub(self.t0) as f32;
        let t = (ms / dur).clamp(0.0, 1.0);
        // turned around, it first loses the speed it had: it swings back instead of bouncing off
        let carry = self.turn.map_or(0.0, |v| (v - (self.target - self.p0) / dur) * ms * (1.0 - t) * (1.0 - t));
        (self.p0 + (self.target - self.p0) * t + carry).clamp(0.0, 1.0)
    }

    /// Its speed now, in progress per ms.
    fn speed(self, now: u64) -> f32 {
        (self.progress(now + 1) - self.progress(now.saturating_sub(1).max(self.t0))) / (now + 1 - now.saturating_sub(1).max(self.t0)) as f32
    }

    pub(super) fn overdue(self, now: u64) -> bool { self.progress(now) == self.target }
}

thread_local! {
    pub(super) static BAR_SLIDE: Cell<Option<BarSlide>> = const { Cell::new(None) };
    pub(super) static PRESS: Cell<(i32, u64)> = const { Cell::new((i32::MIN, 0)) }; // last clicked element and when
}

pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t) as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

pub(super) fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

static CLOCK_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
const CLOCK_BASE_MS: u64 = 1_000_000;

/// Monotonic millisecond clock with 1 ms resolution (backed by QueryPerformanceCounter via Instant).
/// Starts above zero so zero-initialized timestamp sentinels never look recent at startup.
pub(super) unsafe fn now_ms() -> u64 {
    CLOCK_BASE_MS + CLOCK_EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Eased 0..1 hover value of one element: glides toward `on` (1) / off (0) instead of jumping. Sets BUSY while it moves,
/// the painter then schedules another frame. With Windows' animation effects off it is there at once.
pub(super) unsafe fn hv(key: i32, on: bool) -> f32 {
    let target = if on { 1.0 } else { 0.0 };
    if !winrust_common::motion::enabled() {
        return target;
    }
    let now = now_ms();
    let v = HV.with_borrow_mut(|m| {
        let e = m.entry(key).or_insert((0.0, now));
        let dt = now.saturating_sub(e.1).min(50) as f32; // a long pause must not make the first frame jump
        e.1 = now;
        let (up, down) = if mac() { (85.0, 150.0) } else { (130.0, 180.0) };
        e.0 = if e.0 < target { (e.0 + dt / up).min(target) } else { (e.0 - dt / down).max(target) };
        e.0
    });
    if v != target {
        BUSY.set(true);
    }
    ease(v)
}

/// Rounded highlight that fades in and out; `from` is the colour it sits on. A click also flashes it in the accent colour.
pub(super) unsafe fn glow(dc: HDC, key: i32, on: bool, r: RECT, from: u32, to: u32, rad: i32) {
    // The notification area is a single selection. Never retain a trail across cells.
    let tray = (TAPP..TAPP + 100).contains(&key);
    let to = if tray || matches!(key, LANG | CLOCK | BELL) { crate::tray::hover::color() } else { to };
    let t = if tray { on as u8 as f32 } else { hv(key, on) };
    let p = if tray && !on { 0.0 } else { press_t(key) };
    if t > 0.01 || p > 0.0 {
        fill(dc, r, mix(mix(from, to, t), pal().accent, 0.5 * p), rad);
    }
}

/// Marks `key` as just clicked / dropped on: its highlight flashes and its icon squeezes for a moment.
pub(super) unsafe fn press(key: i32) {
    PRESS.set((key, now_ms()));
}

/// 1.0 right after the click, easing to 0 over 320 ms (keeps the painter running meanwhile). No flash with Windows'
/// animation effects off.
pub(super) unsafe fn press_t(key: i32) -> f32 {
    if !winrust_common::motion::enabled() {
        return 0.0;
    }
    let (k, t0) = PRESS.get();
    let t = now_ms().saturating_sub(t0) as f32 / 320.0;
    if k != key || t >= 1.0 {
        return 0.0;
    }
    BUSY.set(true);
    (1.0 - t) * (1.0 - t)
}

/// How far the bar sits below its place: it rises in at start and drops out of the way (and back) when a fullscreen
/// window takes the screen.
pub(super) fn bar_off() -> i32 {
    // the dock decelerates into place and accelerates away (a pointer at the edge sees it move at once)
    if leans() {
        return 0; // it lies down where it stands
    }
    let p = BAR_P.get();
    let e = if mac_dock() { 1.0 - (1.0 - p) * (1.0 - p) * (1.0 - p) } else { ease(p) };
    ((1.0 - e) * (bar_h() + dock_gap()) as f32) as i32
}

/// The dock gets out of an app's way by lying down into its notch instead of sliding off the screen (the setting).
/// A fullscreen game or video still makes it slide: nothing of it is to be left there.
fn leans() -> bool {
    shelf::on() && !FULLSCREEN.load(Relaxed)
}

/// How far the dock lies down (0 it stands, 1 flat) when its way out or in is `p` done.
pub(crate) fn lie(p: f32) -> f32 {
    (1.0 - p) * (1.0 - p)
}

/// 0 below `a`, 1 above `b`, smooth between.
pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

thread_local! {
    static SLID_ONCE: Cell<bool> = const { Cell::new(false) }; // the dock has slid in before (it has a frame to show)
}

fn slide_durations() -> (f32, f32) {
    if !winrust_common::motion::enabled() { return (1.0, 1.0); } // Windows' animation effects off: there at once
    if mac_dock() { (DOCK_SHOW_MS, DOCK_HIDE_MS) } else { (BAR_SHOW_MS, BAR_HIDE_MS) }
}

pub(super) fn bar_target() -> f32 {
    // hides for a fullscreen game or video, and with "auto-hide" on while the pointer is away (never otherwise: not over the desktop,
    // not in any style) — and the macOS dock while it lies over an app that fills the screen (fs_update sets DESK_HIDE for mac::covered)
    if FULLSCREEN.load(Relaxed) || ((i18n::style::autohide() || mac_dock()) && DESK_HIDE.load(Relaxed)) { 0.0 } else { 1.0 }
}

pub(super) fn bar_sliding() -> bool { BAR_SLIDE.get().is_some() }
pub(super) unsafe fn bar_slide_overdue() -> bool { BAR_SLIDE.get().is_some_and(|s| s.overdue(now_ms())) }

pub(super) fn should_start_slide(active: Option<BarSlide>, cur: f32, target: f32) -> bool {
    cur != target && !active.is_some_and(|s| s.target == target)
}

/// On top of the other topmost windows once: when it comes back from hidden, or turns round on its way out.
pub(super) fn should_raise_on_step(shown: bool, p: f32, target: f32, first_step: bool, fullscreen: bool) -> bool {
    !fullscreen && p > 0.0 && (shown || (target > 0.0 && first_step))
}

unsafe fn set_hi_res_timer(on: bool) {
    thread_local!(static ACTIVE: Cell<bool> = const { Cell::new(false) });
    if ACTIVE.replace(on) == on {
        return;
    }
    type TimePeriod = unsafe extern "system" fn(u32) -> u32;
    static FNS: std::sync::OnceLock<(Option<TimePeriod>, Option<TimePeriod>)> = std::sync::OnceLock::new();
    let (begin, end) = *FNS.get_or_init(|| {
        let dll = LoadLibraryW(wide("winmm.dll").as_ptr());
        if dll.is_null() {
            return (None, None);
        }
        let load = |name: &[u8]| GetProcAddress(dll, name.as_ptr()).map(|f| std::mem::transmute::<_, TimePeriod>(f));
        (load(b"timeBeginPeriod\0"), load(b"timeEndPeriod\0"))
    });
    if let Some(f) = if on { begin } else { end } {
        f(1);
    }
}

unsafe fn finish_bar_slide(hwnd: HWND) {
    BAR_SLIDE.set(None);
    set_hi_res_timer(false);
    KillTimer(hwnd, 5);
    if WIN_DIRTY.get() {
        SetTimer(hwnd, 8, 1, None);
    }
}

pub(super) unsafe fn bar_anim(hwnd: HWND) {
    let target = bar_target();
    let cur = BAR_P.get();
    if !should_start_slide(BAR_SLIDE.get(), cur, target) {
        if cur == target {
            finish_bar_slide(hwnd);
            if target > 0.0 && IsWindowVisible(hwnd) == 0 {
                // all the way out, and yet its window is hidden: nothing else would show it
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                InvalidateRect(hwnd, null(), 0);
            }
        } else if bar_slide_overdue() { bar_step(hwnd); }
        return;
    }
    let (show_ms, hide_ms) = slide_durations();
    BAR_SLIDE.set(Some(BarSlide { t0: now_ms(), p0: cur, target, show_ms, hide_ms, last_pos: None, turn: BAR_SLIDE.get().map(|s| s.speed(now_ms())) }));
    set_hi_res_timer(true);
    SetTimer(hwnd, 5, BAR_TIMER_MS, None);
}

pub(super) unsafe fn bar_step(hwnd: HWND) {
    let target = bar_target();
    let now = now_ms();
    let Some(mut slide) = BAR_SLIDE.get() else {
        KillTimer(hwnd, 5);
        set_hi_res_timer(false);
        return;
    };
    if slide.target != target {
        let (show_ms, hide_ms) = slide_durations();
        slide = BarSlide { t0: now, p0: BAR_P.get(), target, show_ms, hide_ms, last_pos: None, turn: Some(slide.speed(now)) };
    }
    let p = slide.progress(now);
    BAR_P.set(p);
    if mac_dock() {
        // lying down or standing up, as far as it has come (before anything is painted: the first frame leans too)
        liquid::tilt(hwnd, if leans() && winrust_common::motion::enabled() { lie(p) } else { 0.0 });
    }
    let shown = p > 0.0 && IsWindowVisible(hwnd) == 0;
    if shown {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    let (px, py) = bar_pos();
    if shown || p == target || slide.last_pos != Some((px, py)) {
        // on top of the other topmost windows only when it comes back, and never while a fullscreen window is up:
        // raising the bar there knocks it out of fullscreen, which then tries again — the bar flapping in and out
        // for no reason (the flicker reports). Sliding away never raises it.
        SetWindowPos(hwnd, HWND_TOPMOST, px, py, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | if should_raise_on_step(shown, p, target, slide.last_pos.is_none(), FULLSCREEN.load(Relaxed)) { 0 } else { SWP_NOZORDER });
        slide.last_pos = Some((px, py));
    }
    if shown && mac_dock() {
        // It comes back over something else than it left: the glass looks at what is behind it now, while the dock can
        // hardly be seen. Looked at once it stood, the glass went over to its new look for a second: a shimmer.
        liquid::refresh(hwnd);
        // the first time it has no frame to slide in with: drawn before it moves
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | if SLID_ONCE.replace(true) { 0 } else { RDW_UPDATENOW });
    }
    shelf::update(); // the notch comes as the dock goes
    if mac_dock() && (shown || p == target) {
        mac::corner_place(hwnd); // the desktop corner comes and goes with the dock, not a second later
    }
    if p == target {
        finish_bar_slide(hwnd);
        InvalidateRect(hwnd, null(), 0); // a bar first painted off screen got no WM_PAINT: per-pixel it would stay blank
        if p == 0.0 {
            ShowWindow(hwnd, SW_HIDE); // not just moved away: a hidden bar cannot cover a game
            mac::corner_hide();
        }
    } else {
        BAR_SLIDE.set(Some(slide));
        winrust_common::frames::next(hwnd, 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_slide_tracks_wall_clock_without_frame_cap_or_reset() {
        let slide = BarSlide { t0: 1000, p0: 0.0, target: 1.0, show_ms: 380.0, hide_ms: 240.0, last_pos: None, turn: None };
        // A 150 ms DWM stall jumps to the real elapsed ratio rather than clamping dt to 50 ms.
        assert!((slide.progress(1190) - 0.5).abs() < 0.01);
        assert_eq!(slide.progress(1380), 1.0);
        // Re-triggering toward the same target while in flight must not reset t0.
        assert!(!should_start_slide(Some(slide), 0.5, 1.0));
        // Reversing mid-slide restarts from the current progress with proportional remaining duration.
        assert!(should_start_slide(Some(slide), 0.5, 0.0));
        let rev = BarSlide { t0: 2000, p0: 0.5, target: 0.0, show_ms: 380.0, hide_ms: 240.0, last_pos: None, turn: None };
        assert!((rev.progress(2060) - 0.25).abs() < 0.01);
        assert_eq!(rev.progress(2120), 0.0);
        // The dock keeps its faster timing: in in a fifth of a second, out in a seventh.
        let dock = BarSlide { t0: 1000, p0: 0.0, target: 1.0, show_ms: 200.0, hide_ms: 150.0, last_pos: None, turn: None };
        assert!((dock.progress(1100) - 0.5).abs() < 0.01);
        assert_eq!(dock.progress(1200), 1.0);
        let dock_out = BarSlide { t0: 2000, p0: 1.0, target: 0.0, show_ms: 200.0, hide_ms: 150.0, last_pos: None, turn: None };
        assert!((dock_out.progress(2075) - 0.5).abs() < 0.01);
        assert_eq!(dock_out.progress(2150), 0.0);
        assert!(!dock_out.overdue(2149));
        assert!(dock_out.overdue(2150));
        assert!(dock_out.overdue(5000));
    }

    #[test]
    fn a_bar_sent_back_on_its_way_turns_without_a_jolt() {
        let up = BarSlide { t0: 1000, p0: 0.0, target: 1.0, show_ms: 380.0, hide_ms: 240.0, last_pos: None, turn: None };
        let (p, v) = (up.progress(1190), up.speed(1190));
        assert!(v > 0.0);
        let back = BarSlide { t0: 1190, p0: p, target: 0.0, turn: Some(v), ..up };
        assert_eq!(back.progress(1190), p);
        assert!((back.speed(1191) - v).abs() < 0.0006, "it still has the speed it had");
        assert!(back.progress(1194) > p);
        assert_eq!(back.progress(1190 + 120), 0.0);
        let way: Vec<f32> = (0..=120).map(|t| back.progress(1190 + t)).collect();
        assert!(way.windows(2).all(|w| (w[0] - w[1]).abs() < 0.02), "no jump anywhere");
    }

    #[test]
    fn now_ms_is_monotonic_and_non_zero() {
        let a = unsafe { now_ms() };
        let b = unsafe { now_ms() };
        assert!(a >= CLOCK_BASE_MS);
        assert!(b >= a);
    }

    #[test]
    fn reveal_raises_topmost_once_and_never_while_hiding_or_fullscreen() {
        assert!(should_raise_on_step(true, 0.1, 1.0, true, false)); // from hidden: its first visible frame, not the later ones
        assert!(!should_raise_on_step(false, 0.5, 1.0, false, false));
        assert!(should_raise_on_step(false, 0.4, 1.0, true, false)); // turned round on its way out
        assert!(!should_raise_on_step(false, 0.0, 1.0, true, false)); // nothing of it to see yet
        assert!(!should_raise_on_step(false, 0.5, 0.0, true, false));
        assert!(!should_raise_on_step(true, 0.5, 1.0, true, true));
    }
}
