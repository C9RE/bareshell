//! topbar: does a window cover its whole monitor?

use super::*;

/// A window with no frame left at all, neither a title nor a sizing border. Maximized and as big as the monitor it is
/// an app in full screen: Chromium browsers and some players stay "maximized" when their video takes the screen,
/// and they take off both. An app that is frameless by design keeps the sizing border while it is merely maximized.
pub(crate) fn bare(style: u32) -> bool {
    style & WS_CAPTION != WS_CAPTION && style & WS_THICKFRAME == 0
}

/// Does `w` cover whole the monitor it is on (a fullscreen game, video or viewer)?
/// Fails closed (returns true) if monitor info cannot be queried during a display mode switch.
pub(super) unsafe fn covers_own_monitor(w: HWND) -> bool {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return true; }
    window_covers_monitor(w, mi.rcMonitor, GetWindowLongW(w, GWL_STYLE) as u32, IsZoomed(w) != 0)
}

pub(super) unsafe fn window_covers_monitor(w: HWND, monitor: RECT, style: u32, zoomed: bool) -> bool {
    if zoomed && !bare(style) {
        return false;
    }
    let mut outer: RECT = zeroed();
    if GetWindowRect(w, &mut outer) == 0 {
        return false;
    }
    covers_monitor(outer, monitor, style & WS_CAPTION == WS_CAPTION, zoomed, || {
        let mut client: RECT = zeroed();
        let mut origin = POINT { x: 0, y: 0 };
        if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
            return None;
        }
        Some(RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom })
    })
}

/// A framed maximized window overhangs the monitor (#88). A windowed game can also place its
/// title bar above the screen, but in that case the client area itself covers the monitor.
pub(crate) fn covers_monitor(outer: RECT, monitor: RECT, caption: bool, zoomed: bool, client: impl FnOnce() -> Option<RECT>) -> bool {
    let covers = |r: RECT| r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom;
    if !covers(outer) || (caption && zoomed) {
        return false;
    }
    if caption && (outer.left < monitor.left - 1 || outer.top < monitor.top - 1) {
        return client().is_some_and(covers);
    }
    true
}

/// Every monitor, in the caller's DPI context, like the one-monitor queries above; the `fallback` monitor if the
/// enumeration gives none (a display mode switch in flight), so detection never loses the monitor it had.
pub(super) unsafe fn all_monitors(fallback: HMONITOR) -> Vec<RECT> {
    let mut v: Vec<RECT> = crate::barmon::all().into_iter().map(|(_, m, _)| second::rect(m)).collect();
    if v.is_empty() {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(fallback, &mut mi) != 0 {
            v.push(mi.rcMonitor);
        }
    }
    v
}

/// Every monitor `w` covers whole, by its own rect and style: the per-monitor form of `window_covers_monitor`.
pub(super) unsafe fn window_covered_monitors(w: HWND, monitors: &[RECT]) -> Vec<RECT> {
    let style = GetWindowLongW(w, GWL_STYLE) as u32;
    let zoomed = IsZoomed(w) != 0;
    if zoomed && !bare(style) {
        return Vec::new();
    }
    let mut outer: RECT = zeroed();
    if GetWindowRect(w, &mut outer) == 0 {
        return Vec::new();
    }
    let mut client: RECT = zeroed();
    let mut origin = POINT { x: 0, y: 0 };
    let client = if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
        None
    } else {
        Some(RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom })
    };
    covered_monitors(outer, style & WS_CAPTION == WS_CAPTION, zoomed, client, monitors)
}

/// Every monitor in `monitors` that `outer` covers whole, judged per monitor by `covers_monitor`: a window spanning
/// two monitors counts on both, one leaving a strip uncovered on neither. An empty rect, or an empty monitor in the
/// list, covers nothing and is covered by nothing.
fn covered_monitors(outer: RECT, caption: bool, zoomed: bool, client: Option<RECT>, monitors: &[RECT]) -> Vec<RECT> {
    if outer.right <= outer.left || outer.bottom <= outer.top {
        return Vec::new();
    }
    monitors.iter().copied()
        .filter(|&mon| mon.right > mon.left && mon.bottom > mon.top && covers_monitor(outer, mon, caption, zoomed, || client))
        .collect()
}

/// `covered` with the window's own (nearest) monitor `own` kept, once: an exclusive fullscreen window counts on its
/// own monitor even when its rect fully covers only a smaller adjacent one, as it did before per-monitor coverage.
pub(super) fn with_own_monitor(mut covered: Vec<RECT>, own: RECT) -> Vec<RECT> {
    if !covered.iter().any(|r| r.left == own.left && r.top == own.top && r.right == own.right && r.bottom == own.bottom) {
        covered.push(own);
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spanning_window_covers_each_monitor_it_fully_covers() {
        // #4317: mstsc "use all my monitors" is one borderless rect over a 2560x1440 primary and, left of it, a
        // 1920x1080 secondary; each bar must judge its own monitor, not the one MonitorFromWindow names.
        let primary = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let secondary = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let mons = [primary, secondary];
        let arr = |v: Vec<RECT>| v.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect::<Vec<[i32; 4]>>();
        let (pa, sa) = ([0, 0, 2560, 1440], [-1920, 0, 0, 1080]);
        let span = RECT { left: -1920, top: 0, right: 2560, bottom: 1440 };
        assert_eq!(arr(covered_monitors(span, false, false, None, &mons)), vec![pa, sa]);
        // flush with the primary only: it touches the secondary's right edge but does not cover it
        assert_eq!(arr(covered_monitors(primary, false, false, None, &mons)), vec![pa]);
        // the secondary only, exact fit
        assert_eq!(arr(covered_monitors(secondary, false, false, None, &mons)), vec![sa]);
        // into the primary but not over it: only the secondary is covered whole
        let into_primary = RECT { left: -1920, top: 0, right: 1000, bottom: 1440 };
        assert_eq!(arr(covered_monitors(into_primary, false, false, None, &mons)), vec![sa]);
        // wider than both but short of their full height: covers neither
        let short = RECT { left: -1920, top: 0, right: 2560, bottom: 1032 };
        assert!(covered_monitors(short, false, false, None, &mons).is_empty());
        // a framed maximized window is still no fullscreen window, spanning or not
        assert!(covered_monitors(span, true, true, Some(span), &mons).is_empty());
        // mixed DPI: the rects are already real pixels per monitor, the rule needs no scale of its own
        let hidpi = RECT { left: 0, top: 0, right: 2880, bottom: 1620 };
        let wide_span = RECT { left: -1920, top: 0, right: 2880, bottom: 1620 };
        assert_eq!(arr(covered_monitors(wide_span, false, false, None, &[hidpi, secondary])), vec![[0, 0, 2880, 1620], sa]);
        // zero rects are safe: an empty window covers nothing, an empty monitor is never covered
        let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        assert!(covered_monitors(zero, false, false, None, &mons).is_empty());
        assert_eq!(arr(covered_monitors(span, false, false, None, &[zero, primary])), vec![pa]);
    }

    #[test]
    fn an_exclusive_window_keeps_its_own_monitor_beside_the_covered_one() {
        // QUNS exclusive: the window's rect fully covers only the smaller monitor, but its own (nearest, largest
        // overlap) monitor is the bigger neighbour: both bars hide, with no duplicate when it is already covered.
        let small = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        let own = RECT { left: 1280, top: 0, right: 3840, bottom: 1440 };
        let arr = |v: Vec<RECT>| v.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect::<Vec<[i32; 4]>>();
        assert_eq!(arr(with_own_monitor(vec![small], own)), vec![[0, 0, 1280, 720], [1280, 0, 3840, 1440]]);
        assert_eq!(arr(with_own_monitor(vec![own, small], own)), vec![[1280, 0, 3840, 1440], [0, 0, 1280, 720]]);
        assert_eq!(arr(with_own_monitor(vec![], own)), vec![[1280, 0, 3840, 1440]]);
    }
}
