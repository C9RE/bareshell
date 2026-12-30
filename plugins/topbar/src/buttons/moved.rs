//! "Only this monitor's windows": a window moved to another display changes bars, and no window event says so (the
//! foreground stays the same), so the bar looks on its one second tick.

use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Which display each window is on, as one number.
fn places(wins: impl Iterator<Item = HWND>, monitor: impl Fn(HWND) -> isize) -> u64 {
    let mut h = DefaultHasher::new();
    wins.for_each(|w| (w as usize, monitor(w)).hash(&mut h));
    h.finish()
}

/// Puts the buttons on the right bars again after a window changed displays.
pub(crate) unsafe fn follow_moved_windows(bar: HWND) {
    thread_local!(static SEEN: Cell<u64> = const { Cell::new(0) });
    if opt(Opt::OwnMonitor) == 0 || second::bars().is_empty() {
        return;
    }
    let now = BTNS.with_borrow(|b| places(b.iter().flat_map(|b| b.wins.iter().copied()), |w| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) as isize));
    if SEEN.replace(now) != now {
        refresh_windows();
        InvalidateRect(bar, null(), 0);
        second::invalidate();
    }
}

#[cfg(test)]
#[test]
fn a_window_on_another_display_changes_the_number() {
    let wins = [10usize as HWND, 20usize as HWND];
    let sig = |second: isize| places(wins.into_iter(), |w| if w == wins[1] { second } else { 1 });
    assert_eq!(sig(1), sig(1));
    assert_ne!(sig(1), sig(2));
}
