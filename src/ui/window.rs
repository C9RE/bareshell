//! The window: a frame of its own (Windows still gives it the shadow and round corners), mouse, keyboard, painting.
use super::*;

/// Pixels per logical px: the screen's DPI, shrunk so the whole window fits the work area (small screens, big DPI).
pub(crate) fn scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let mut s = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) != 0 {
            s = s.min(((wa.bottom - wa.top - 16) as f32 / WIN_H).min((wa.right - wa.left - 16) as f32 / WIN_W).max(0.5));
        }
        s
    }
}

pub(crate) fn open() {
    refresh();
    look_around();
    reset_picks();
    PAGE.set(home_page());
    unsafe {
        let hi = GetModuleHandleW(null());
        let cls = wide("WinRust");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() });
        let s = scale();
        let (w, h) = ((WIN_W * s).round() as i32, (WIN_H * s).round() as i32);
        let mut wa: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0);
        let (x, y) = ((wa.left + wa.right - w) / 2, (wa.top + wa.bottom - h) / 2);
        let hwnd = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, null_mut(), null_mut(), hi, null());
        winrust_common::icons::apply(hwnd, 1);
        DwmSetWindowAttribute(hwnd, 33, &2i32 as *const i32 as *const _, 4); // round corners (Win11; ignored on Win10)
        // the frame is asked for again now that WM_NCCALCSIZE gives it all to the page
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_FRAMECHANGED | SWP_NOZORDER);
        ShowWindow(hwnd, SW_SHOW);
        look(hwnd);
        let mut m: MSG = zeroed();
        while winrust_common::msg::next(&mut m) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Runs `f` with a painter on an off-screen picture of `size` logical px, then hands the picture over.
pub(crate) unsafe fn with_ui<T>(screen: HDC, size: (f32, f32), s: f32, f: impl FnOnce(&Ui) -> T, then: impl FnOnce(HDC, HBITMAP)) -> T {
    let (w, h) = ((size.0 * s).round() as i32, (size.1 * s).round() as i32);
    let dc = CreateCompatibleDC(screen);
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() }, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(dc, bmp);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let r = f(&Ui { dc, g, s, low: Cell::new(0.0) });
    GdipDeleteGraphics(g);
    then(dc, bmp);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    r
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let m = model();
    with_ui(hdc, (WIN_W, WIN_H), scale(), |ui| {
        let v = view(&m, &|s, f| ui.width(s, f));
        let now = tick();
        let going = MOTION.with_borrow_mut(|k| {
            k.meet(m.page, &v, now);
            k.paint(now, |m| page(ui, &v, HOVER.get(), FOCUS.get(), m));
            k.going(now)
        });
        if going {
            SetTimer(hwnd, FRAMES, 10, None);
        } else {
            KillTimer(hwnd, FRAMES);
        }
        VIEW.with(|c| c.replace(v));
    }, |dc, _| { BitBlt(hdc, 0, 0, rc.right, rc.bottom, dc, 0, 0, SRCCOPY); });
    EndPaint(hwnd, &ps);
}

thread_local! {
    /// The page as last painted: what is on screen is what can be pressed.
    static VIEW: std::cell::RefCell<View> = std::cell::RefCell::new(View::default());
}

/// Paints the next frame while something moves; it stops by itself.
const FRAMES: usize = 2;
thread_local! { static MOTION: std::cell::RefCell<Motion> = const { std::cell::RefCell::new(Motion::new()) }; }

fn live(i: &Item) -> bool {
    i.look != Look::Off
}

fn hit(lp: isize) -> Option<Id> {
    VIEW.with_borrow(|v| at(v, lp, scale()))
}

/// The item under a mouse message's point.
pub(crate) fn at(v: &View, lp: isize, s: f32) -> Option<Id> {
    let (x, y) = ((lp & 0xFFFF) as i16 as f32 / s, ((lp >> 16) & 0xFFFF) as i16 as f32 / s);
    v.items.iter().filter(|i| live(i)).find(|i| x >= i.b[0] && x < i.b[2] && y >= i.b[1] && y < i.b[3]).map(|i| i.id)
}

/// Tab order: as the page lists them, the cross last.
fn tab(back: bool) {
    let ids: Vec<Id> = VIEW.with_borrow(|v| v.items.iter().filter(|i| live(i) && i.id != Id::Close).map(|i| i.id).collect());
    if ids.is_empty() {
        return;
    }
    let n = ids.len();
    let at = FOCUS.get().and_then(|f| ids.iter().position(|i| *i == f));
    FOCUS.set(Some(ids[match (at, back) { (None, false) => 0, (None, true) => n - 1, (Some(k), false) => (k + 1) % n, (Some(k), true) => (k + n - 1) % n }]));
}

/// What Enter presses without a focus: the blue button. Never the red one.
fn default_id() -> Option<Id> {
    VIEW.with_borrow(|v| v.items.iter().find(|i| i.look == Look::Primary).map(|i| i.id))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let repaint = || { InvalidateRect(hwnd, null(), 0); };
    match msg {
        WM_NCCALCSIZE if wp != 0 => {}
        WM_NCACTIVATE => return DefWindowProcW(hwnd, msg, wp, -1), // -1: no old-style frame drawn over the page
        WM_NCHITTEST => {
            let mut p = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(hwnd, &mut p);
            let client = (p.x as u16 as isize) | (p.y as u16 as isize) << 16;
            return if hit(client).is_none() && (p.y as f32) < 60.0 * scale() { HTCAPTION } else { HTCLIENT } as LRESULT;
        }
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let h = hit(lp);
            if h != HOVER.get() {
                HOVER.set(h);
                repaint();
            }
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 });
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(null_mut(), if HOVER.get().is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_MOUSELEAVE => {
            HOVER.set(None);
            repaint();
        }
        WM_LBUTTONUP => {
            FOCUS.set(None);
            if let Some(id) = hit(lp) {
                press(hwnd, id);
            }
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_TAB => tab(GetKeyState(VK_SHIFT as i32) < 0),
                VK_RETURN | VK_SPACE => {
                    let id = FOCUS.get().or(if wp as u16 == VK_RETURN { default_id() } else { None });
                    // held down, a key must not press the next page's button too
                    if let Some(id) = id.filter(|_| lp >> 30 & 1 == 0) {
                        press(hwnd, id);
                    }
                }
                VK_ESCAPE if VIEW.with_borrow(|v| v.items.iter().any(|i| i.id == Id::Back)) => press(hwnd, Id::Back),
                _ => {}
            }
            repaint();
        }
        WM_DONE => finished(hwnd),
        WM_TIMER if wp == 1 => {
            let (to, now) = (JOB.lock().unwrap().done, SHOWN_PROGRESS.get());
            // slower the closer it gets: a long step still moves
            SHOWN_PROGRESS.set(now + (to - now).max(0.0) * 0.02);
            repaint();
        }
        WM_TIMER if wp == FRAMES && IsIconic(hwnd) != 0 => { KillTimer(hwnd, FRAMES); } // nothing is painted, so nothing would stop it
        WM_TIMER if wp == FRAMES => repaint(),
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
        }
        WM_CLOSE if BUSY.load(Relaxed) => {} // closing mid-install would leave the system half-changed
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

/// `WINRUST_SHOTS=<folder>` (debug builds): every page as a .bmp, without a screen, an install or a change to the PC.
#[cfg(debug_assertions)]
pub(crate) fn shots(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let failed = |name: &str, why: &str, taken| Failed { name: name.into(), what: "the file manager", why: why.into(), taken, did: Did::Install };
    let base = |page, any| Model { page, admin: true, any, version: current().into(), own: current().into(), based_on: based_on(), picks: PARTS.map(|p| p.first), have: if any { PARTS.map(|p| p.first) } else { [false; PARTS.len()] }, keep_search: false, update: Update::Online("v1.0.1".into()), tell: true, silent: false, keeps: true, previous: any.then(|| "v0.9.9".into()), warn: "StartAllBack builds on File Explorer and will not work while Bareshell's file manager is in its place.".into(), doing: "Installing the file manager".into(), progress: 0.62, failed: vec![], defender: true, message: String::new() };
    let all = [
        ("1-welcome", base(Page::Welcome, false), Some(Id::Install)),
        ("1b-error", Model { message: "The taskbar could not be started: the system cannot find the file specified. Something on this PC removed it after it was unpacked. (os error 2)".into(), ..base(Page::Welcome, false) }, Some(Id::Choose)),
        ("2-choose", base(Page::Choose, false), None),
        ("3-choose-search", Model { picks: [true; PARTS.len()], keep_search: true, ..base(Page::Choose, true) }, Some(Id::KeepSearch)),
        ("4-warn", base(Page::Warn, false), None),
        ("5-working", base(Page::Working, false), None),
        ("6-installed", base(Page::Installed, true), None),
        ("7-defender", Model { failed: vec![failed("rust-explorer.exe", "Removed while it was being installed", true)], ..base(Page::Trouble, false) }, None),
        ("8-failed", Model { failed: vec![failed("Task Manager", "Access is denied. (os error 5)", false), failed("Taskbar", "The disk is full. (os error 112)", false)], ..base(Page::Trouble, false) }, None),
        ("9-remove", base(Page::AskRemove, true), None),
        ("a-removed", base(Page::Removed, false), None),
        ("c-back", base(Page::WentBack, true), None),
    ];
    for s in [1.0f32, 1.5] {
        for (name, m, focus) in &all {
            unsafe {
                let screen = GetDC(null_mut());
                let mut file = Vec::new();
                with_ui(screen, (WIN_W, WIN_H), s, |ui| { let v = view(m, &|t, f| ui.width(t, f)); page(ui, &v, None, *focus, &Moving::still(&v)) }, |dc, bmp| file = bmp_file(dc, bmp));
                ReleaseDC(null_mut(), screen);
                fs::write(dir.join(format!("{name}@{s}.bmp")), file)?;
            }
        }
        unsafe {
            let screen = GetDC(null_mut());
            let mut file = Vec::new();
            with_ui(screen, (POPUP_W, POPUP_H), s, |ui| { let v = popup("v1.0.1", &|t, f| ui.width(t, f)); page(ui, &v, None, None, &Moving::still(&v)) }, |dc, bmp| file = bmp_file(dc, bmp));
            ReleaseDC(null_mut(), screen);
            fs::write(dir.join(format!("b-popup@{s}.bmp")), file)?;
        }
    }
    Ok(())
}

#[cfg(debug_assertions)]
unsafe fn bmp_file(dc: HDC, bmp: HBITMAP) -> Vec<u8> {
    let mut b: BITMAP = zeroed();
    GetObjectW(bmp, size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _);
    GdiFlush();
    let (w, h) = (b.bmWidth, b.bmHeight);
    let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() }, ..zeroed() };
    let mut px = vec![0u8; (w * h * 4) as usize];
    GetDIBits(dc, bmp, 0, h as u32, px.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
    let mut f = b"BM".to_vec();
    f.extend((54 + px.len() as u32).to_le_bytes());
    f.extend([0; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(std::slice::from_raw_parts(&info.bmiHeader as *const _ as *const u8, 40));
    f.extend(px);
    f
}
