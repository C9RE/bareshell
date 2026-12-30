//! The whole window, at its own place and size, while the pointer rests on its preview (topbar-no-peek.txt). It is a live
//! picture by DWM in a window of ours that clicks go through: the real one is neither moved nor activated.
use super::*;
use super::preview_state::{DRAG_CARD, PV, PVWND};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DwmGetWindowAttribute, DwmSetWindowAttribute};

pub(super) const TIMER: usize = 3; // of the previews' window
const REST_MS: u32 = 450;

struct Peek { of: HWND, thumb: isize }

thread_local! {
    static WND: Cell<HWND> = const { Cell::new(null_mut()) };
    static SHOWN: RefCell<Option<Peek>> = const { RefCell::new(None) };
}

/// The window the pointer's card stands for.
fn under_pointer() -> Option<HWND> {
    PV.with_borrow(|p| p.sel.and_then(|k| p.cards.get(k)?.window_hwnd()))
}

/// The pointer came to another card, or to none. The first look waits; from then on it goes from window to window.
pub(super) unsafe fn moved(pv: HWND) {
    KillTimer(pv, TIMER);
    if opt(Opt::NoPeek) != 0 || DRAG_CARD.get().is_some() || under_pointer().is_none() { return hide(); }
    if SHOWN.with_borrow(Option::is_some) { show(pv); } else { SetTimer(pv, TIMER, REST_MS, None); }
}

/// The pointer is off the previews: coming back to the same card counts as new.
pub(super) unsafe fn left(pv: HWND) {
    hide();
    let old = PV.with_borrow_mut(|p| p.sel.take());
    if old.is_some() { PV.with_borrow(|p| invalidate_cards(pv, &p.rects, &[old])); }
}

/// The window has closed under its picture.
pub(super) unsafe fn hide_if_gone() {
    if SHOWN.with_borrow(|s| s.as_ref().is_some_and(|p| IsWindow(p.of) == 0)) { hide(); }
}

pub(super) unsafe fn hide() {
    if !PVWND.get().is_null() { KillTimer(PVWND.get(), TIMER); }
    if let Some(p) = SHOWN.take() {
        DwmUnregisterThumbnail(p.thumb);
        ShowWindow(WND.get(), SW_HIDE);
    }
}

/// Where window `w` stands, or would when it is minimized; and whether it is maximized there.
unsafe fn place_of(w: HWND) -> Option<(RECT, bool)> {
    let mut r: RECT = zeroed();
    let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..zeroed() };
    if IsIconic(w) == 0 {
        let ok = DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size_of::<RECT>() as u32) == 0 || GetWindowRect(w, &mut r) != 0;
        return (ok && r.right > r.left && r.bottom > r.top).then_some((r, IsZoomed(w) != 0));
    }
    if GetWindowPlacement(w, &mut wp) == 0 { return None; }
    r = wp.rcNormalPosition;
    let max = wp.flags & WPF_RESTORETOMAXIMIZED != 0;
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    if GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return None; }
    Some((restored(r, max, &mi), max))
}

/// A minimized window's place: `normal` is counted from the work area, not from the screen.
fn restored(normal: RECT, max: bool, mi: &MONITORINFO) -> RECT {
    if max { return mi.rcWork; }
    let (dx, dy) = (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top);
    RECT { left: normal.left + dx, top: normal.top + dy, right: normal.right + dx, bottom: normal.bottom + dy }
}

unsafe fn window() -> HWND {
    if WND.get().is_null() {
        let (hi, class) = (GetModuleHandleW(null()), wide("topbar_peek"));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: hi, hbrBackground: GetStockObject(BLACK_BRUSH), lpszClassName: class.as_ptr(), ..zeroed() });
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let h = CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null());
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        WND.set(h);
    }
    WND.get()
}

/// Shows the window of the card under the pointer, under the previews themselves.
pub(super) unsafe fn show(pv: HWND) {
    KillTimer(pv, TIMER);
    let Some(w) = under_pointer().filter(|_| DRAG_CARD.get().is_none()) else { return hide() };
    if SHOWN.with_borrow(|s| s.as_ref().is_some_and(|p| p.of == w)) { return; }
    let mut affinity = WDA_NONE;
    let secret = GetWindowDisplayAffinity(w, &mut affinity) != 0 && affinity != WDA_NONE; // no picture of it may be made
    let host = window();
    let mut thumb = 0isize;
    let place = (!secret && !host.is_null()).then(|| place_of(w)).flatten();
    let Some((r, max)) = place.filter(|_| DwmRegisterThumbnail(host, w, &mut thumb) == 0) else { return hide() };
    if let Some(old) = SHOWN.replace(Some(Peek { of: w, thumb })) { DwmUnregisterThumbnail(old.thumb); }
    let (cx, cy) = (r.right - r.left, r.bottom - r.top);
    let p = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT { left: 0, top: 0, right: cx, bottom: cy },
        rcSource: zeroed(), opacity: 255, fVisible: 1, fSourceClientAreaOnly: 0,
    };
    DwmUpdateThumbnailProperties(thumb, &p);
    let corners: u32 = if max { 1 } else { 0 }; // DWMWCP_DONOTROUND, DWMWCP_DEFAULT
    DwmSetWindowAttribute(host, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corners).cast(), 4);
    SetWindowPos(host, pv, r.left, r.top, cx, cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimized_window_peeks_where_it_would_come_back() {
        let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
        // the second monitor, with a 40 px bar at its top
        let mi = MONITORINFO { cbSize: 0, rcMonitor: rect(1920, 0, 3840, 1080), rcWork: rect(1920, 40, 3840, 1080), dwFlags: 0 };
        let at = |r: RECT| (r.left, r.top, r.right, r.bottom);
        assert_eq!(at(restored(rect(2000, 100, 2800, 700), false, &mi)), (2000, 140, 2800, 740));
        assert_eq!(at(restored(rect(2000, 100, 2800, 700), true, &mi)), (1920, 40, 3840, 1080));
    }
}
