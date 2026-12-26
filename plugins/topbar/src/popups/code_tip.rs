//! A notification that carries a login code: its pop-up gets a button that copies the code.

use super::notice::{NoticeIcon, notice_icon, text_w, tip_xy};
use super::*;

thread_local! {
    static CODE: RefCell<Option<String>> = const { RefCell::new(None) }; // the code the pop-up on screen offers
    static BTN: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    static HOT_BTN: Cell<bool> = const { Cell::new(false) };
}

/// The pop-up on screen offers a code.
pub(crate) fn on() -> bool {
    CODE.with_borrow(Option::is_some)
}

/// The pop-up is over, and the code goes with it.
pub(crate) fn forget() {
    CODE.set(None);
}

fn label(code: &str) -> String {
    let copy = super::notice::notice_label(shot::NoticeBtn::Copy);
    format!("{copy} {code}")
}

/// The tip `s` over screen x `cx`, with a button under the text that copies `code`.
pub(crate) unsafe fn show(s: String, code: String, cx: i32) -> bool {
    if !show_tip(s, cx, false) {
        return false;
    }
    let tw = TIPWND.get();
    let mut r: RECT = zeroed();
    GetClientRect(tw, &mut r);
    let (dc, f) = (GetDC(tw), tip_font());
    let of = SelectObject(dc, f);
    let bw = text_w(dc, &label(&code)) + sc(19) + sc(24);
    SelectObject(dc, of);
    DeleteObject(f);
    ReleaseDC(tw, dc);
    let (w, h) = (r.right.max(bw + sc(16)), r.bottom + sc(36));
    BTN.set(RECT { left: sc(8), top: h - sc(38), right: w - sc(8), bottom: h - sc(8) });
    HOT_BTN.set(false);
    CODE.set(Some(code));
    place_tip(tw, w, h, cx, 14);
    InvalidateRect(tw, null(), 1);
    true
}

/// How much of the tip's height the button takes from the text.
pub(super) fn room() -> i32 {
    if on() { sc(36) } else { 0 }
}

pub(super) unsafe fn paint(dc: HDC) {
    CODE.with_borrow(|c| {
        let Some(code) = c else { return };
        let r = BTN.get();
        fill(dc, r, if HOT_BTN.get() { mix(pal().accent, pal().text, 0.25) } else { pal().accent }, sc(8));
        let l = label(code);
        let x = r.left + (r.right - r.left - sc(19) - text_w(dc, &l)) / 2; // icon + gap + words, centred
        notice_icon(dc, NoticeIcon::Copy, RECT { left: x, top: r.top, right: x + sc(14), bottom: r.bottom }, on_accent());
        text(dc, &l, RECT { left: x + sc(19), top: r.top, right: r.right, bottom: r.bottom }, on_accent(), DT_LEFT);
    });
}

unsafe fn over(h: HWND) -> bool {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    ScreenToClient(h, &mut p);
    PtInRect(&BTN.get(), p) != 0
}

/// The pop-up's mouse messages while it offers a code; None: not one of them.
pub(super) unsafe fn mouse(h: HWND, msg: u32, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_MOUSEACTIVATE => Some(MA_NOACTIVATE as LRESULT),
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), if over(h) { IDC_HAND } else { IDC_ARROW }));
            Some(1)
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let hot = msg == WM_MOUSEMOVE && over(h);
            if HOT_BTN.replace(hot) != hot {
                InvalidateRect(h, null(), 0);
            }
            if hot {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            Some(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = tip_xy(lp);
            if PtInRect(&BTN.get(), POINT { x, y }) != 0 {
                let bar = BAR.load(Relaxed) as HWND;
                let code = CODE.with_borrow(Clone::clone);
                if code.is_some_and(|c| hist::set_secret(bar, &c)) {
                    shot::say(bar, shot::copied());
                }
            }
            Some(0)
        }
        _ => None,
    }
}
