//! The card in the corner of the screen when a new version is out: view.rs lays it out, draw.rs paints it.
use super::toast::launch_update;
use crate::*;

const TIMER_DISMISS: usize = 1;

#[derive(Default)]
struct Card {
    version: String,
    scale: f32,
    hover: Option<Id>,
    /// As last painted: what is on screen is what can be pressed.
    view: View,
}

thread_local! {
    static CARD: std::cell::RefCell<Card> = std::cell::RefCell::new(Card::default());
}

fn spx(s: f32, v: f32) -> i32 {
    (v * s).round() as i32
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    CARD.with_borrow_mut(|c| {
        let (w, h) = (spx(c.scale, POPUP_W), spx(c.scale, POPUP_H));
        c.view = with_ui(hdc, (POPUP_W, POPUP_H), c.scale, |ui| {
            let v = popup(&c.version, &|t, f| ui.width(t, f));
            page(ui, &v, c.hover, None, &Moving::still(&v));
            v
        }, |dc, _| { BitBlt(hdc, 0, 0, w, h, dc, 0, 0, SRCCOPY); });
    });
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_TIMER if wp == TIMER_DISMISS => {
            // not while the mouse is on it
            if CARD.with_borrow(|c| c.hover.is_none()) {
                DestroyWindow(hwnd);
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let changed = CARD.with_borrow_mut(|c| {
                let h = if msg == WM_MOUSEMOVE { at(&c.view, lp, c.scale) } else { None };
                std::mem::replace(&mut c.hover, h) != h
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            if msg == WM_MOUSEMOVE {
                TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 });
            }
        }
        WM_LBUTTONUP => {
            let Some((id, version)) = CARD.with_borrow(|c| Some((at(&c.view, lp, c.scale)?, c.version.clone()))) else { return 0 };
            match id {
                Id::Install => launch_update(&version),
                Id::Changes => {
                    // the card stays while they read
                    winrust_common::project::open(&format!("{}/tag/{version}", update::BASE));
                    SetTimer(hwnd, TIMER_DISMISS, 300_000, None);
                    return 0;
                }
                _ => {}
            }
            DestroyWindow(hwnd);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

pub(super) fn show_custom_popup(version: &str) {
    let s = ui::scale();
    CARD.set(Card { version: version.to_string(), scale: s, ..Card::default() });
    unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        let hi = GetModuleHandleW(null());
        let cls = wide("WinRustUpdateNotify");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() });

        let (w, h) = (spx(s, POPUP_W), spx(s, POPUP_H));
        let mut wa = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0);
        let x = wa.right - w - spx(s, 14.0);
        let mut y = wa.bottom - h - spx(s, 14.0);
        // Keep the popup clear of a bottom-docked bar/taskbar (e.g. floating topbar) if it sits inside the work area.
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        if !tray.is_null() && IsWindowVisible(tray) != 0 {
            let mut tr = RECT::default();
            if GetWindowRect(tray, &mut tr) != 0 && tr.top > wa.top + h && tr.top < y + h {
                y = tr.top - h - spx(s, 12.0);
            }
        }
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(ex, cls.as_ptr(), wide("Bareshell Update").as_ptr(), WS_POPUP | WS_VISIBLE, x, y, w, h, null_mut(), null_mut(), hi, null());
        let corner: i32 = 2; // DWMWCP_ROUND on Win11 (harmlessly ignored on Win10)
        DwmSetWindowAttribute(hwnd, 33, (&corner as *const i32).cast(), 4);
        SetTimer(hwnd, TIMER_DISMISS, 20_000, None);
        let mut m: MSG = zeroed();
        while winrust_common::msg::next(&mut m) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
