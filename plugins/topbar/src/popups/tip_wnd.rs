//! Tooltip, volume OSD, and screenshot notice window procedure.

use super::*;
use super::notice::{notice_btn_at, tip_xy};
use super::notice_draw::paint_notice_bar;
use super::vol_osd::paint_vol_osd;

/// The size of a tooltip for `text` with `pad` around it, no higher than `cap` and its monitor: an app can give its tray
/// icon or window a text of any length. What does not fit ends in an ellipsis.
pub(super) fn popup_size(text: (i32, i32), pad: (i32, i32), mon_h: i32, cap: i32) -> (i32, i32) {
    let limit = cap.min(mon_h - pad.1).max(pad.1);
    (text.0.max(0) + pad.0, (text.1.max(0) + pad.1).min(limit))
}

#[test]
fn a_long_tooltip_stays_below_the_cap_and_on_its_monitor() {
    let size = |text, mon_h| popup_size(text, (16, 10), mon_h, 240);
    assert_eq!(size((120, 18), 1080), (136, 28));
    assert_eq!(size((260, 110), 1080), (276, 120));
    assert_eq!(size((280, 1800), 1080), (296, 240));
    assert_eq!(size((280, 500), 200), (296, 190));
    assert_eq!(size((-4, -2), 0), (16, 10));
}

pub(crate) unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if TIP_VOL_OSD.get() {
        match msg {
            WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
            WM_ERASEBKGND => return 1,
            _ => {}
        }
    }
    if shot::notice_on() {
        // the notice of a screenshot: a click on its text opens the picture for editing, a button acts
        match msg {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_SETCURSOR => {
                // WM_SETCURSOR's lParam is a hit-test code, not a point: ask the cursor where it is
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                ScreenToClient(hwnd, &mut p);
                SetCursor(LoadCursorW(null_mut(), if notice_btn_at(p.x, p.y).is_some() { IDC_ARROW } else { IDC_HAND }));
                return 1;
            }
            WM_LBUTTONDOWN => {
                let (x, y) = tip_xy(lp);
                if notice_btn_at(x, y).is_none() {
                    SetCapture(hwnd); // it may become a drag, and the pointer leaves the bar fast
                    shot::drag_press(Some((x, y)));
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                let (x, y) = tip_xy(lp);
                if wp & 1 != 0 { // MK_LBUTTON
                    shot::drag_move(BAR.load(Relaxed) as HWND, hwnd, x, y);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                let bar = BAR.load(Relaxed) as HWND;
                let (x, y) = tip_xy(lp);
                if shot::drag_press(None) {
                    ReleaseCapture();
                    if !popups::pointer_on_tip() {
                        return 0; // pressed on the shot, let go beside it
                    }
                }
                match notice_btn_at(x, y) {
                    Some(b) => shot::notice_btn(bar, b),
                    None => shot::notice_click(bar),
                }
                return 0;
            }
            _ => {}
        }
    }
    if msg == WM_CAPTURECHANGED || msg == WM_LBUTTONUP {
        // also when something else took the notice's place with the button down
        if shot::drag_press(None) && msg == WM_LBUTTONUP { ReleaseCapture(); }
    }
    if code_tip::on() && let Some(r) = code_tip::mouse(hwnd, msg, lp) {
        return r;
    }
    if msg == WM_ERASEBKGND {
        return 1; // the paint below covers every pixel: an erase between the fade's frames would flash
    }
    if msg != WM_PAINT {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    if TIP_VOL_OSD.get() {
        paint_vol_osd(hwnd, wdc, r);
        EndPaint(hwnd, &ps);
        return 0;
    }
    if mac() {
        // a label of glass over the dock (liquid.rs)
        if r.right <= 0 || r.bottom <= 0 {
            EndPaint(hwnd, &ps);
            return 0;
        }
        let (bmp, bits) = mac::dib(wdc, r.right, r.bottom);
        let dc = CreateCompatibleDC(wdc);
        if dc.is_null() || bmp.is_null() || bits.is_null() {
            if !bmp.is_null() { DeleteObject(bmp); }
            if !dc.is_null() { DeleteDC(dc); }
            EndPaint(hwnd, &ps);
            return 0;
        }
        let old = SelectObject(dc, bmp);
        liquid::base(hwnd, bits, r.right, r.bottom, sc(9), liquid::Mat::Label, false);
        if shot::notice_on() {
            paint_notice_bar(dc, r);
        } else {
            let f = tip_font();
            let of = SelectObject(dc, f);
            SetBkMode(dc, TRANSPARENT as i32);
            let tr = RECT { left: sc(8), top: sc(5), right: r.right - sc(8), bottom: r.bottom - sc(5) - code_tip::room() };
            TIP.with_borrow(|s| winrust_common::dwrite::draw_text(dc, s, tr, pal().text, DT_CENTER | DT_NOPREFIX | DT_WORDBREAK | DT_END_ELLIPSIS));
            code_tip::paint(dc);
            SelectObject(dc, of);
            DeleteObject(f);
        }
        liquid::present(hwnd, dc, bits, r.right, r.bottom);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
        return 0;
    }
    // the paint lands on a memory picture and goes to the screen as one Blt: the fade line and the hover
    // states move several times a second, and painting their steps straight onto the window would flicker
    let (bmp, _) = mac::dib(wdc, r.right, r.bottom);
    let mdc = CreateCompatibleDC(wdc);
    let old = SelectObject(mdc, bmp);
    if shot::notice_on() {
        paint_notice_bar(mdc, r);
    } else {
        fill(mdc, r, pal().line, sc(8));
        fill(mdc, RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 }, pal().bg, sc(8));
        let f = tip_font();
        let of = SelectObject(mdc, f);
        SetBkMode(mdc, TRANSPARENT as i32);
        let tr = RECT { left: sc(8), top: sc(5), right: r.right - sc(8), bottom: r.bottom - sc(5) - code_tip::room() };
        TIP.with_borrow(|s| winrust_common::dwrite::draw_text(mdc, s, tr, pal().text, DT_LEFT | DT_NOPREFIX | DT_WORDBREAK | DT_END_ELLIPSIS));
        code_tip::paint(mdc);
        SelectObject(mdc, of);
        DeleteObject(f);
    }
    BitBlt(wdc, 0, 0, r.right, r.bottom, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(bmp);
    DeleteDC(mdc);
    EndPaint(hwnd, &ps);
    0
}

