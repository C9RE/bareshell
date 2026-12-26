//! The previews glide from one app button to the next instead of jumping there. A pointer that moves on in between only
//! sends them somewhere else: they turn from where they are.

use super::*;
use winrust_common::motion::Spring;

pub(super) const TIMER: usize = 2;

thread_local! {
    static WAY: Cell<Option<Spring>> = const { Cell::new(None) }; // the middle of the popup on its way, screen x
}

/// Puts the popup at its place, or on its way there when it is on screen already, on the same monitor.
pub(super) unsafe fn place(pv: HWND, x: i32, y: i32, w: i32, h: i32) {
    let now = now_ms();
    let mut old: RECT = zeroed();
    let shown = IsWindowVisible(pv) != 0 && GetWindowRect(pv, &mut old) != 0;
    let new = RECT { left: x, top: y, right: x + w, bottom: y + h };
    let near = shown && MonitorFromRect(&old, MONITOR_DEFAULTTONEAREST) == MonitorFromRect(&new, MONITOR_DEFAULTTONEAREST);
    let (from, to) = ((old.left + old.right) as f32 / 2.0, x as f32 + w as f32 / 2.0);
    let way = if near && winrust_common::motion::enabled() && (from - to).abs() >= 1.0 {
        Some(WAY.get().map_or(Spring::new(from, 0.0, to, now), |s| s.turn(to, now)))
    } else {
        None
    };
    WAY.set(way);
    let left = way.map_or(x, |s| (s.at(now).0 - w as f32 / 2.0).round() as i32);
    SetWindowPos(pv, HWND_TOPMOST, left, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if way.is_some() {
        winrust_common::frames::next(pv, TIMER);
    }
}

/// One frame of the way.
pub(super) unsafe fn step(pv: HWND) {
    KillTimer(pv, TIMER);
    let Some(s) = WAY.get() else { return };
    let now = now_ms();
    let done = s.settled(now, 0.5);
    let mut r: RECT = zeroed();
    GetWindowRect(pv, &mut r);
    let mid = if done { s.to } else { s.at(now).0 };
    SetWindowPos(pv, null_mut(), (mid - (r.right - r.left) as f32 / 2.0).round() as i32, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    if done {
        WAY.set(None);
    } else {
        winrust_common::frames::next(pv, TIMER);
    }
}

/// The previews are gone: the next ones come up at their own place.
pub(super) fn stop() {
    WAY.set(None);
}
