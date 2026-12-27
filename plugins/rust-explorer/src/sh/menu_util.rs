use std::{cell::RefCell, ffi::c_void, mem::size_of, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::fileop::wide;
#[cfg(test)]
use super::clip::{selection_ui, ui};

pub(super) const CMIC_MASK_ASYNCOK: u32 = 0x0010_0000;
pub(super) const CMIC_MASK_NOASYNC: u32 = 0x0000_0100;
pub(super) const QUERY_TIMEOUT_MS: u64 = 4_000;

#[derive(Clone)]
pub(super) enum MenuMessages {
    Native(IContextMenu2),
    Themed(IContextMenu3),
}

thread_local! { static MENU_MESSAGES: RefCell<Option<MenuMessages>> = const { RefCell::new(None) }; }
pub(super) static SHELL_MENU_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static MENU_HOST_REG: std::sync::Once = std::sync::Once::new();

pub(super) struct MenuMessagesGuard;
impl MenuMessagesGuard {
    pub(super) fn set(msg: Option<MenuMessages>) -> Self { MENU_MESSAGES.set(msg); Self }
}
impl Drop for MenuMessagesGuard {
    fn drop(&mut self) { MENU_MESSAGES.set(None); }
}

/// Forward popup initialization and drawing back to the Shell, including dynamic submenus.
/// Clones the COM interface out of TLS before invoking it so nested Shell callbacks cannot re-enter RefCell.
pub fn menu_msg(m: u32, wp: usize, lp: isize) -> Option<isize> {
    let handled = if matches!(m, crate::WM_DRAWITEM | crate::WM_MEASUREITEM) { 1 } else { 0 };
    let active = MENU_MESSAGES.with_borrow(|c| c.clone())?;
    unsafe {
        match active {
            MenuMessages::Themed(cm) => {
                let mut result = LRESULT(handled);
                cm.HandleMenuMsg2(m, WPARAM(wp), LPARAM(lp), Some(&mut result)).ok()?;
                Some(if handled != 0 { handled } else { result.0 })
            }
            MenuMessages::Native(cm) if m != crate::WM_MENUCHAR => cm.HandleMenuMsg(m, WPARAM(wp), LPARAM(lp)).ok().map(|_| handled),
            _ => None,
        }
    }
}

/// Localized display name of Windows' "Send to > Compressed (zipped) folder", cached once to avoid per-click disk I/O.
pub(crate) fn system_zip_name() -> Option<String> {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let dir = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\SendTo");
        let f = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ZFSendToTarget")))?;
        let mut fi: crate::SHFILEINFOW = unsafe { std::mem::zeroed() };
        let ok = unsafe { crate::SHGetFileInfoW(wide(&f).as_ptr(), 0, &mut fi, size_of::<crate::SHFILEINFOW>() as u32, crate::SHGFI_DISPLAYNAME) };
        if ok != 0 {
            let end = fi.szDisplayName.iter().position(|&c| c == 0).unwrap_or(fi.szDisplayName.len());
            let s = String::from_utf16_lossy(&fi.szDisplayName[..end]);
            if !s.is_empty() { return Some(s); }
        }
        f.file_stem().map(|s| s.to_string_lossy().into_owned())
    }).clone()
}

/// Strips matching Windows "Compressed (zipped) folder" rows from a single populated menu level without expanding submenus.
pub(crate) unsafe fn strip_system_zip(menu: HMENU) {
    let Some(name) = system_zip_name() else { return };
    unsafe { strip_menu_name(menu, &name); }
}

pub(super) unsafe fn strip_menu_name(menu: HMENU, name: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{DeleteMenu, GetMenuItemCount, GetMenuStringW, MF_BYPOSITION};
    unsafe {
        for i in (0..GetMenuItemCount(Some(menu)).max(0)).rev() {
            let mut b = [0u16; 256];
            let n = GetMenuStringW(menu, i as u32, Some(&mut b), MF_BYPOSITION);
            if String::from_utf16_lossy(&b[..n.max(0) as usize]).replace('&', "").eq_ignore_ascii_case(name) {
                let _ = DeleteMenu(menu, i as u32, MF_BYPOSITION);
            }
        }
    }
}

pub(super) fn is_plain_command(ftype: u32, has_submenu: bool, id: u32) -> bool {
    (1..=0x7FFF).contains(&id) && !has_submenu && (ftype & (MFT_SEPARATOR.0 | MFT_OWNERDRAW.0)) == 0
}

/// The shell commands we carry out ourselves.
pub(super) fn own_verb(verb: Option<&str>, paths: &[PathBuf], undoable: bool, explorer_ready: bool) -> Option<MenuChoice> {
    match (verb?, paths) {
        // the bin's own "properties" verb answers "not available" when invoked from here; ShellExecuteEx opens it (#1106)
        ("properties", [p]) if crate::is_bin(p) => Some(MenuChoice::Custom(crate::MENU_PROPERTIES)),
        // without Explorer as the shell, Windows' "openas" starts an OpenWith.exe nobody sees (#3559, #3710)
        ("openas", [p]) if !explorer_ready && p.is_file() => Some(MenuChoice::Custom(crate::MENU_OPEN_WITH)),
        ("delete", _) if undoable => Some(MenuChoice::Delete),
        ("rename", _) if undoable => Some(MenuChoice::Rename),
        ("paste", _) if undoable => Some(MenuChoice::Paste),
        _ => None,
    }
}

#[test]
fn open_with_is_ours_only_for_one_file_without_explorer() {
    let file = std::env::temp_dir().join(format!("rx-openwith-{}.mp4", std::process::id()));
    std::fs::write(&file, b"video").unwrap();
    let ours = |paths: &[PathBuf], explorer| matches!(own_verb(Some("openas"), paths, true, explorer), Some(MenuChoice::Custom(id)) if id == crate::MENU_OPEN_WITH);
    assert!(ours(std::slice::from_ref(&file), false));
    assert!(!ours(std::slice::from_ref(&file), true));
    assert!(!ours(&[file.clone(), file.clone()], false));
    assert!(!ours(&[std::env::temp_dir()], false));
    assert!(matches!(own_verb(Some("delete"), std::slice::from_ref(&file), true, true), Some(MenuChoice::Delete)));
    assert!(own_verb(Some("delete"), std::slice::from_ref(&file), false, true).is_none());
    let _ = std::fs::remove_file(file);
}

/// Takes out the shell's pin verbs that an item of ours replaces, without probing submenus, separators, or third-party owner-draw entries.
pub(super) fn hide_shell_pins(cm: &IContextMenu, menu: HMENU, extra: impl Iterator<Item = u32>) {
    let ours: Vec<&str> = extra.flat_map(replaced_verbs).copied().collect();
    if ours.is_empty() { return; }
    unsafe {
        for pos in (0..GetMenuItemCount(Some(menu)).max(0)).rev() {
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
            if GetMenuItemInfoW(menu, pos as u32, true, &mut mi).is_err() { continue; }
            if !is_plain_command(mi.fType.0, !mi.hSubMenu.is_invalid(), mi.wID) { continue; }
            let mut verb = [0u16; 64];
            if cm.GetCommandString((mi.wID - 1) as usize, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).is_err() { continue; }
            let end = verb.iter().position(|&c| c == 0).unwrap_or(verb.len());
            let verb = String::from_utf16_lossy(&verb[..end]);
            if ours.iter().any(|v| verb.eq_ignore_ascii_case(v)) {
                let _ = DeleteMenu(menu, pos as u32, MF_BYPOSITION);
            }
        }
    }
}

/// Windows' own Start pins fail outside Explorer (access denied) and go to its Start, not to ours.
fn replaced_verbs(id: u32) -> &'static [&'static str] {
    match id {
        crate::MENU_PIN => &["pintohome", "unpinfromhome"],
        crate::MENU_START_PIN => &["pintostartscreen", "unpinfromstartscreen", "pintostart", "unpinfromstart"],
        _ => &[],
    }
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    unsafe { (*(lp.0 as *mut Vec<isize>)).push(h.0 as isize); }
    TRUE
}

pub(crate) fn top_windows() -> Vec<isize> {
    let mut v: Vec<isize> = vec![];
    unsafe { let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize)); }
    v
}

/// OpenWith.exe stays running and shows its old window again, so the chooser is never a "new" window (#3336).
fn is_open_with(h: isize) -> bool {
    let mut class = [0u16; 16];
    let n = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(h as _, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..n.max(0) as usize]) == "Open With"
}

/// Dialogs the shell opens for a command ("Open with" > choose another app, Properties) can land partly or fully off
/// screen on some setups. For a few seconds after the command, any new window that sticks out of its monitor is centered
/// back inside the monitor's work area (works on any resolution, DPI, and multi-monitor layout).
pub(crate) fn keep_on_screen(before: Vec<isize>) {
    std::thread::spawn(move || {
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            for h in top_windows().into_iter().filter(|&h| !before.contains(&h) || is_open_with(h)) {
                let _ = winrust_common::place::reposition_dialog(h as _, false);
            }
        }
    });
}

pub enum MenuChoice { Dismissed, Shell { mutates: bool }, Delete, Rename, Paste, Custom(u32) }

pub(super) fn command_verb(cm: &IContextMenu, id: i32) -> Option<String> {
    unsafe {
        let mut verb = [0u16; 128];
        cm.GetCommandString((id - 1) as usize, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).ok()?;
        let end = verb.iter().position(|&c| c == 0).unwrap_or(verb.len());
        Some(String::from_utf16_lossy(&verb[..end]).to_ascii_lowercase())
    }
}

/// Shell verbs that only open, inspect, print or copy data. Unknown extension verbs are treated as possibly
/// changing files: clearing undo history is safer than later undoing an operation older than such a change.
pub(super) fn shell_verb_is_read_only(verb: &str) -> bool {
    matches!(verb,
        "open" | "openas" | "openwith" | "opennew" | "opencontaining" | "explore" | "find" |
        "properties" | "copy" | "cut" | "copyaspath" | "print" | "printto" | "preview" | "share" |
        "pintohome" | "unpinfromhome" | "pintostart" | "unpinfromstart" | "pin" | "unpin" |
        "link" | "edit" | "play" | "browse" | "select" | "view" | "refresh" | "customize" | "tiles" | "window"
    )
}

pub(super) unsafe extern "system" fn menu_host_proc(h: windows_sys::Win32::Foundation::HWND, m: u32, wp: windows_sys::Win32::Foundation::WPARAM, lp: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::Win32::Foundation::LRESULT {
    unsafe {
        match m {
            crate::WM_DRAWITEM | crate::WM_MEASUREITEM if crate::menu::message(h, m, lp) => 1,
            crate::WM_INITMENUPOPUP => {
                let res = menu_msg(m, wp, lp);
                strip_system_zip(HMENU(wp as *mut c_void));
                if crate::menu::themed_shell_active() { crate::menu::init_shell_popup(wp as _); }
                res.unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp))
            }
            crate::WM_MENUCHAR if crate::menu::themed_shell_active() => menu_msg(m, wp, lp).filter(|&r| r != 0)
                .or_else(|| crate::menu::menu_char(lp as _, wp as u16))
                .unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp)),
            crate::WM_DRAWITEM | crate::WM_MEASUREITEM => menu_msg(m, wp, lp)
                .unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp)),
            _ => windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp),
        }
    }
}

/// `wait`: CMIC_MASK_ASYNCOK on a thread with a message loop, CMIC_MASK_NOASYNC on one that ends after the call.
pub(super) unsafe fn invoke_shell_verb(cm: &IContextMenu, hwnd: HWND, id: i32, pt: POINT, wait: u32) -> Result<()> {
    let ci = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_PTINVOKE | wait,
        hwnd,
        lpVerb: PCSTR((id - 1) as usize as *const u8),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: pt,
        ..Default::default()
    };
    let before = top_windows();
    let res = unsafe { cm.InvokeCommand(&ci as *const _ as *const CMINVOKECOMMANDINFO) };
    if res.is_ok() { keep_on_screen(before); }
    res
}

#[test]
fn mixed_desktop_selection_keeps_same_named_files_distinct() {
    use std::fs;
    use super::drop_util::hdrop_paths;
    use windows::Win32::System::Com::IDataObject;

    super::init();
    let root = std::env::temp_dir().join(format!("rx-mixed-desktop-{}", std::process::id()));
    let paths = [root.join("user").join("same.txt"), root.join("public").join("same.txt")];
    for path in &paths {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"desktop selection fixture").unwrap();
    }
    unsafe {
        let data: IDataObject = selection_ui(HWND::default(), &paths, true).unwrap();
        let selected = hdrop_paths(&data).unwrap();
        let cm: IContextMenu = selection_ui(HWND::default(), &paths, true).unwrap();
        let menu = CreatePopupMenu().unwrap();
        let loaded = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
        let menu_items = GetMenuItemCount(Some(menu));
        DestroyMenu(menu).unwrap();
        // the shell answers with long names, TEMP may be a short one (RUNNER~1 on CI)
        let real = |v: &[PathBuf]| { let mut v: Vec<PathBuf> = v.iter().map(|p| fs::canonicalize(p).unwrap()).collect(); v.sort(); v };
        let (got, want) = (real(&selected), real(&paths));
        let search: IDataObject = selection_ui(HWND::default(), &paths, false).unwrap();
        let search = real(&hdrop_paths(&search).unwrap());
        fs::remove_dir_all(root).unwrap();
        assert_eq!(got, want);
        assert_eq!(search, want);
        loaded.ok().unwrap();
        assert!(menu_items > 0);
    }
}

#[cfg(test)]
pub fn menu_dump(paths: &[PathBuf]) -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemID, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
    fn walk(cm2: Option<&IContextMenu2>, m: HMENU, depth: usize, out: &mut Vec<String>) {
        unsafe {
            strip_system_zip(m);
            for i in 0..GetMenuItemCount(Some(m)).max(0) as u32 {
                let mut b = [0u16; 256];
                let n = GetMenuStringW(m, i, Some(&mut b), MF_BYPOSITION);
                out.push(format!("{}{} (id {})", "  ".repeat(depth), String::from_utf16_lossy(&b[..n.max(0) as usize]), GetMenuItemID(m, i as i32)));
                let sub = GetSubMenu(m, i as i32);
                if !sub.is_invalid() {
                    if let Some(c2) = cm2 { let _ = c2.HandleMenuMsg(0x0117, WPARAM(sub.0 as usize), LPARAM(0)); }
                    walk(cm2, sub, depth + 1, out);
                }
            }
        }
    }
    let mut out = vec![];
    unsafe {
        let cm: IContextMenu = ui(HWND::default(), paths).unwrap();
        let menu = CreatePopupMenu().unwrap();
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok().unwrap();
        let cm2 = cm.cast::<IContextMenu2>().ok();
        walk(cm2.as_ref(), menu, 0, &mut out);
    }
    out
}
