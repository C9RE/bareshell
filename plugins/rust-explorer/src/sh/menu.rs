use std::{ffi::c_void, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, System::Ole::*, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::{is_portable, clip::{selection_ui, ui}, menu_util::{CMIC_MASK_ASYNCOK, CMIC_MASK_NOASYNC, QUERY_TIMEOUT_MS, MenuMessages, SHELL_MENU_BUSY, MENU_HOST_REG, MenuMessagesGuard, hide_shell_pins, MenuChoice, command_verb, own_verb, shell_verb_is_read_only, invoke_shell_verb, menu_host_proc}};
#[cfg(test)]
use super::menu_util::is_plain_command;

/// Runs the shell menu synchronously on the current thread (used only for MTP portable items whose IShellItem lives in main TLS).
unsafe fn show_inline(hwnd: HWND, paths: &[PathBuf], extra: &[(u32, &str)], pt: POINT, shift: bool, themed: bool, undoable: bool) -> Result<MenuChoice> {
    unsafe {
        let cm: IContextMenu = ui(hwnd, paths)?;
        let menu = CreatePopupMenu()?;
        let mut popup = crate::menu::Popup::new(menu.0);
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, if shift { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL }).ok()?;
        hide_shell_pins(&cm, menu, extra.iter().map(|e| e.0));
        if !extra.is_empty() {
            let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in extra.iter().rev() {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
            }
        }
        if themed { popup.apply_shell_theme(); }
        let msg = if crate::menu::themed_shell_active() { cm.cast::<IContextMenu3>().ok().map(MenuMessages::Themed) } else { None };
        let _guard = MenuMessagesGuard::set(msg.or_else(|| cm.cast::<IContextMenu2>().ok().map(MenuMessages::Native)));
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, hwnd, None).0;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        drop(_guard);
        if id == 0 || extra.iter().any(|e| e.0 as i32 == id) {
            return Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) });
        }
        if id > 0 {
            let verb = command_verb(&cm, id);
            if let Some(choice) = own_verb(verb.as_deref(), paths, undoable, winrust_common::settings::explorer_ready()) { return Ok(choice); }
            invoke_shell_verb(&cm, hwnd, id, paths, pt, CMIC_MASK_ASYNCOK)?;
            let mutates = undoable && !verb.as_deref().is_some_and(shell_verb_is_read_only);
            return Ok(MenuChoice::Shell { mutates });
        }
        Ok(MenuChoice::Dismissed)
    }
}

fn current_thread_ole_window() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};
    let tid = unsafe { GetCurrentThreadId() };
    let cls = crate::w("OleMainThreadWndClass");
    for parent in [HWND_MESSAGE, std::ptr::null_mut()] {
        let mut cur = std::ptr::null_mut();
        loop {
            cur = unsafe { FindWindowExW(parent, cur, cls.as_ptr(), std::ptr::null()) };
            if cur.is_null() {
                break;
            }
            if unsafe { GetWindowThreadProcessId(cur, std::ptr::null_mut()) } == tid {
                return cur;
            }
        }
    }
    std::ptr::null_mut()
}

unsafe fn pump_ole_messages(ole_hwnd: &mut windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        if ole_hwnd.is_null() || IsWindow(*ole_hwnd) == 0 {
            *ole_hwnd = current_thread_ole_window();
        }
        if !ole_hwnd.is_null() {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, *ole_hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
    }
}

fn wait_menu_event(done_ev: windows_sys::Win32::Foundation::HANDLE, ready: &std::sync::atomic::AtomicBool, cancelled: &std::sync::atomic::AtomicBool, timeout_ms: u64) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let started = std::time::Instant::now();
    let mut ole_hwnd: windows_sys::Win32::Foundation::HWND = std::ptr::null_mut();
    loop {
        // Service cross-STA COM calls (e.g. shell extensions querying an IDataObject we put on the clipboard)
        // without pumping unrelated mouse or app messages.
        unsafe { pump_ole_messages(&mut ole_hwnd); }
        let is_ready = ready.load(Relaxed);
        let wait_ms = if is_ready {
            100u32
        } else {
            let elapsed = started.elapsed().as_millis() as u64;
            if elapsed >= timeout_ms {
                cancelled.store(true, Relaxed);
                return false;
            }
            (timeout_ms - elapsed).min(50) as u32
        };
        let r = unsafe { MsgWaitForMultipleObjects(1, &done_ev, 0, wait_ms, QS_PAINT | QS_TIMER | QS_SENDMESSAGE | QS_POSTMESSAGE | QS_KEY) };
        if r == 0 { return true; } // WAIT_OBJECT_0: worker finished
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            // Keep the main window painting and responsive to DWM/SendMessage/COM while QueryContextMenu runs off-thread.
            pump_ole_messages(&mut ole_hwnd);
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_PAINT, WM_PAINT, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_TIMER, WM_TIMER, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE) != 0 {
                if msg.wParam == 0x1B && !ready.load(Relaxed) {
                    cancelled.store(true, Relaxed);
                    return false;
                }
            }
            let _ = PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
    }
}

pub fn show(h: *mut c_void, paths: &[PathBuf], extra: &[(u32, &str)], at: Option<windows_sys::Win32::Foundation::POINT>, undoable: bool) -> Result<MenuChoice> {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    if SHELL_MENU_BUSY.swap(true, Relaxed) { return Ok(MenuChoice::Dismissed); }
    struct BusyGuard;
    impl Drop for BusyGuard { fn drop(&mut self) { SHELL_MENU_BUSY.store(false, Relaxed); } }
    let _busy = BusyGuard;

    unsafe {
        let hwnd = HWND(h);
        let pt = match at {
            Some(at) => POINT { x: at.x, y: at.y },
            None => { let mut pt = POINT::default(); GetCursorPos(&mut pt)?; pt }
        };
        let shift = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0; // VK_SHIFT
        let desktop = crate::desk();
        let themed = desktop && crate::desktop_menu_theme().exists();
        if paths.iter().any(is_portable) {
            return show_inline(hwnd, paths, extra, pt, shift, themed, undoable);
        }

        struct EventHandle(usize);
        impl EventHandle {
            fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE { self.0 as _ }
            fn set(&self) { unsafe { SetEvent(self.raw()); } }
        }
        impl Drop for EventHandle {
            fn drop(&mut self) { if self.0 != 0 { unsafe { windows_sys::Win32::Foundation::CloseHandle(self.raw()); } } }
        }

        let done_ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
        if done_ev.is_null() { return show_inline(hwnd, paths, extra, pt, shift, themed, undoable); }
        let ev = Arc::new(EventHandle(done_ev as usize));
        let ev_w = Arc::clone(&ev);
        let main_raw = h as isize;
        let dpi = (crate::ui::sc(96) as u32).max(96);
        let paths_owned = paths.to_vec();
        let extra_owned: Vec<(u32, String)> = extra.iter().map(|&(id, s)| (id, s.to_string())).collect();
        let ready = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (ready_w, cancel_w) = (Arc::clone(&ready), Arc::clone(&cancelled));
        let (tx, rx) = mpsc::channel::<Result<MenuChoice>>();

        let spawned = std::thread::Builder::new().name("rx-shell-menu".into()).spawn(move || {
            struct OleGuard(bool);
            impl Drop for OleGuard { fn drop(&mut self) { if self.0 { unsafe { OleUninitialize(); } } } }
            struct HostGuard(HWND);
            impl Drop for HostGuard { fn drop(&mut self) { if !self.0.0.is_null() { unsafe { let _ = DestroyWindow(self.0); } } } }

            let ole_ok = OleInitialize(None).is_ok();
            let _ole = OleGuard(ole_ok);
            crate::ui::set_dpi(dpi);
            let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let cls = crate::w("RxShellMenuHost");
            MENU_HOST_REG.call_once(|| {
                let wc = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSW {
                    lpfnWndProc: Some(menu_host_proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed()
                };
                windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassW(&wc);
            });
            let host_raw = windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW,
                cls.as_ptr(), std::ptr::null(), windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP,
                pt.x, pt.y, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null(),
            );
            let host = HWND(host_raw);
            let _host = HostGuard(host);

            let signal = |res: Result<MenuChoice>| {
                let _ = tx.send(res);
                ev_w.set();
            };

            let built = (|| -> Result<(IContextMenu, crate::menu::Popup, HMENU)> {
                let cm: IContextMenu = selection_ui(host, &paths_owned, desktop)?;
                let menu = CreatePopupMenu()?;
                let popup = crate::menu::Popup::new(menu.0);
                cm.QueryContextMenu(menu, 0, 1, 0x7FFF, if shift { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL }).ok()?;
                Ok((cm, popup, menu))
            })();

            let (cm, mut popup, menu) = match built {
                Ok(v) => v,
                Err(e) => { signal(Err(e)); return; }
            };
            if cancel_w.load(Relaxed) { return; }

            hide_shell_pins(&cm, menu, extra_owned.iter().map(|e| e.0));
            if !extra_owned.is_empty() {
                let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
                for (id, text) in extra_owned.iter().rev() {
                    let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
                }
            }
            if themed { popup.apply_shell_theme(); }
            let msg = if crate::menu::themed_shell_active() { cm.cast::<IContextMenu3>().ok().map(MenuMessages::Themed) } else { None };
            let _guard = MenuMessagesGuard::set(msg.or_else(|| cm.cast::<IContextMenu2>().ok().map(MenuMessages::Native)));

            ready_w.store(true, Relaxed);
            let _ = SetForegroundWindow(host);
            let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, host, None).0;
            let _ = PostMessageW(Some(host), WM_NULL, WPARAM(0), LPARAM(0));
            drop(_guard);

            if id == 0 || extra_owned.iter().any(|e| e.0 as i32 == id) {
                if !desktop && GetForegroundWindow() == host {
                    let _ = SetForegroundWindow(HWND(main_raw as *mut c_void));
                }
                signal(Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) }));
                return;
            }
            let verb = command_verb(&cm, id);
            if let Some(choice) = own_verb(verb.as_deref(), &paths_owned, undoable, winrust_common::settings::explorer_ready()) {
                if undoable && !desktop && GetForegroundWindow() == host {
                    let _ = SetForegroundWindow(HWND(main_raw as *mut c_void));
                }
                signal(Ok(choice));
                return;
            }
            let mutates = undoable && !verb.as_deref().is_some_and(shell_verb_is_read_only);
            // Release the main UI thread immediately while InvokeCommand runs off-thread.
            signal(Ok(MenuChoice::Shell { mutates }));
            let _ = invoke_shell_verb(&cm, HWND(main_raw as *mut c_void), id, &paths_owned, pt, CMIC_MASK_NOASYNC);
            // Preserve any clipboard data (e.g. Copy / Cut / Copy as path) before OleUninitialize.
            let _ = OleFlushClipboard();
            let _ = PostMessageW(Some(HWND(main_raw as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0));
            drop(popup);
        });

        if spawned.is_err() {
            return show_inline(hwnd, paths, extra, pt, shift, themed, undoable);
        }
        let finished = wait_menu_event(ev.raw(), &ready, &cancelled, QUERY_TIMEOUT_MS);
        if !finished { return Err(E_ABORT.into()); }
        rx.recv().unwrap_or(Ok(MenuChoice::Dismissed))
    }
}

#[cfg(test)]
mod menu_hang_tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};

    #[test]
    fn plain_command_filter_skips_submenus_separators_and_owner_draw() {
        assert!(is_plain_command(MFT_STRING.0, false, 42));
        assert!(!is_plain_command(MFT_STRING.0, true, 42));
        assert!(!is_plain_command(MFT_SEPARATOR.0, false, 42));
        assert!(!is_plain_command(MFT_OWNERDRAW.0, false, 42));
        assert!(!is_plain_command(MFT_STRING.0, false, 0));
        assert!(!is_plain_command(MFT_STRING.0, false, 0x9001));
    }

    /// The handler of "Send to" finds the chosen row by its position (#4086).
    #[test]
    fn popup_messages_leave_the_shells_rows_in_place() {
        let sendto = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Windows\SendTo");
        let names: Vec<String> = std::fs::read_dir(sendto).into_iter().flatten().flatten()
            .map(|e| e.path().file_stem().unwrap().to_string_lossy().into_owned()).chain(["Compressed (zipped) folder".into()]).collect();
        unsafe {
            let m = CreatePopupMenu().unwrap();
            for (i, name) in names.iter().enumerate() {
                AppendMenuW(m, MF_STRING, i + 1, PCWSTR(crate::w(name).as_ptr())).unwrap();
            }
            menu_host_proc(std::ptr::null_mut(), crate::WM_INITMENUPOPUP, m.0 as usize, 0);
            assert_eq!(GetMenuItemCount(Some(m)) as usize, names.len());
            let _ = DestroyMenu(m);
        }
    }

    #[test]
    fn a_command_starts_in_the_folder_of_the_clicked_item() {
        use super::super::menu_util::{ansi, start_folder};
        let dir = |p: &str| start_folder(&[p.into()]).map(|w| String::from_utf16(&w).unwrap());
        assert_eq!(dir(r"C:\work\app\run.py").as_deref(), Some("C:\\work\\app\0"));
        assert_eq!(dir(r"C:\work").as_deref(), Some("C:\\\0"));
        assert_eq!(dir(r"C:\").as_deref(), Some("C:\\\0"));
        assert_eq!(dir(r"\\nas\share\docs\a.txt").as_deref(), Some("\\\\nas\\share\\docs\0"));
        assert_eq!(dir(crate::BIN), None);
        assert_eq!(dir(r"Portable devices\Phone\DCIM\a.jpg"), None);
        assert_eq!(dir(&format!(r"C:\{}\a.txt", "x".repeat(300))), None);
        assert_eq!(dir(r"C:\odd.\a.txt"), None);
        assert_eq!(start_folder(&[]), None);
        assert_eq!(ansi(&crate::w(r"C:\work")).map(|a| a.starts_with(b"C:\\work\0")), Some(true));
    }

    #[test]
    fn wait_menu_event_times_out_and_cancels_hanging_query() {
        unsafe {
            let ev = windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));
            assert!(!wait_menu_event(ev, &ready, &cancelled, 60));
            assert!(cancelled.load(Relaxed));
            windows_sys::Win32::Foundation::CloseHandle(ev);
        }
    }

    #[test]
    fn wait_menu_event_services_cross_sta_com_calls_to_waiting_thread() {
        use std::sync::mpsc;
        use windows::Win32::System::Com::{DATADIR_GET, IDataObject};
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};

        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoMarshalInterThreadInterfaceInStream(
                riid: *const GUID,
                punk: *mut c_void,
                ppstm: *mut *mut c_void,
            ) -> HRESULT;
            fn CoGetInterfaceAndReleaseStream(
                pstm: *mut c_void,
                riid: *const GUID,
                ppv: *mut *mut c_void,
            ) -> HRESULT;
        }

        let root = std::env::temp_dir().join(format!("rx-com-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("sample.txt");
        std::fs::write(&file, b"clipboard data").unwrap();

        unsafe {
            let ole_ok = OleInitialize(None).is_ok();
            let data: IDataObject = selection_ui(HWND::default(), std::slice::from_ref(&file), false).unwrap();
            let mut stream_ptr: *mut c_void = std::ptr::null_mut();
            CoMarshalInterThreadInterfaceInStream(&IDataObject::IID, data.as_raw(), &mut stream_ptr).ok().unwrap();
            let stream_raw = stream_ptr as usize;

            let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ev_raw = ev as usize;
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));
            let (tx, rx) = mpsc::channel();

            let worker = std::thread::spawn(move || {
                let w_ole = OleInitialize(None).is_ok();
                let mut proxy_ptr: *mut c_void = std::ptr::null_mut();
                let hr = CoGetInterfaceAndReleaseStream(
                    stream_raw as *mut c_void,
                    &IDataObject::IID,
                    &mut proxy_ptr,
                );
                let res = hr.ok().and_then(|()| {
                    let proxy = IDataObject::from_raw(proxy_ptr);
                    proxy.EnumFormatEtc(DATADIR_GET.0 as u32).map(|_| ())
                });
                let _ = tx.send(res);
                SetEvent(ev_raw as windows_sys::Win32::Foundation::HANDLE);
                if w_ole {
                    OleUninitialize();
                }
            });

            let finished = wait_menu_event(ev, &ready, &cancelled, 600);
            if !finished {
                // Drain OLE messages so the worker thread can unwind before join.
                let mut msg: windows_sys::Win32::UI::WindowsAndMessaging::MSG = std::mem::zeroed();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
                while rx.try_recv().is_err() && std::time::Instant::now() < deadline {
                    while windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                        &mut msg,
                        std::ptr::null_mut(),
                        0,
                        0,
                        windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
                    ) != 0
                    {
                        windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
            let call_res = rx.try_recv();
            let _ = worker.join();
            windows_sys::Win32::Foundation::CloseHandle(ev);
            drop(data);
            if ole_ok {
                OleUninitialize();
            }
            let _ = std::fs::remove_dir_all(&root);

            assert!(finished, "wait_menu_event timed out while servicing cross-STA COM call");
            assert!(!cancelled.load(Relaxed));
            assert!(matches!(call_res, Ok(Ok(()))), "cross-STA COM call failed: {call_res:?}");
        }
    }

    #[test]
    fn wait_menu_event_leaves_non_ole_posted_messages_untouched() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Threading::CreateEventW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let cls = crate::w("RxWaitNonOleTest");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            let _ = RegisterClassW(&wc);
            let dummy = CreateWindowExW(
                0,
                cls.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                inst,
                std::ptr::null(),
            );
            assert!(!dummy.is_null());

            let custom_msg = WM_USER + 42;
            assert_ne!(PostMessageW(dummy, custom_msg, 123, 456), 0);

            let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));

            assert!(!wait_menu_event(ev, &ready, &cancelled, 60));
            assert!(cancelled.load(Relaxed));

            let mut msg: MSG = std::mem::zeroed();
            let still_queued = PeekMessageW(&mut msg, dummy, custom_msg, custom_msg, PM_REMOVE) != 0;
            windows_sys::Win32::Foundation::CloseHandle(ev);
            let _ = DestroyWindow(dummy);

            assert!(still_queued, "wait_menu_event should not dispatch non-OLE posted messages");
            assert_eq!(msg.wParam, 123);
            assert_eq!(msg.lParam, 456);
        }
    }
}
