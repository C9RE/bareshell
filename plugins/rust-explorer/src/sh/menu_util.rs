use std::{cell::RefCell, mem::size_of, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, UI::{Shell::*, WindowsAndMessaging::*}}};
#[cfg(test)]
use super::clip::{selection_ui, ui};

pub(super) const CMIC_MASK_ASYNCOK: u32 = 0x0010_0000;
pub(super) const CMIC_MASK_NOASYNC: u32 = 0x0000_0100;
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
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

pub(super) fn is_plain_command(ftype: u32, has_submenu: bool, id: u32) -> bool {
    (1..=0x7FFF).contains(&id) && !has_submenu && (ftype & (MFT_SEPARATOR.0 | MFT_OWNERDRAW.0)) == 0
}

/// The shell commands we carry out ourselves.
pub(super) fn own_verb(verb: Option<&str>, paths: &[PathBuf], undoable: bool, explorer_ready: bool) -> Option<MenuChoice> {
    match (verb?, paths) {
        // the bin's own "properties" verb answers "not available" when invoked from here; ShellExecuteEx opens it (#1106)
      ("properties", [p]) if crate::is_bin(p) || (p.is_absolute() && !super::is_portable(p)) => Some(MenuChoice::Custom(crate::MENU_PROPERTIES)),
        // its question and progress need a thread with a message loop; this one has none and ends after the call (#4225)
        ("empty", [p]) if crate::is_bin(p) => Some(MenuChoice::EmptyBin),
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

#[test]
fn emptying_is_ours_only_for_the_recycle_bin() {
    let (bin, file) = (PathBuf::from(crate::BIN), PathBuf::from(r"C:\Windows\empty.txt"));
    let ours = |verb, paths: &[PathBuf]| matches!(own_verb(Some(verb), paths, false, true), Some(MenuChoice::EmptyBin));
    assert!(ours("empty", std::slice::from_ref(&bin)));
    assert!(!ours("open", std::slice::from_ref(&bin)));
    assert!(!ours("empty", std::slice::from_ref(&file)));
    assert!(!ours("empty", &[bin, file]));
    assert!(!ours("empty", &[]));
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

pub enum MenuChoice { Dismissed, Shell { mutates: bool }, Delete, Rename, Paste, EmptyBin, Custom(u32) }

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
                // the rows of "Send to" stay as they are: its handler finds the chosen one by position (#4086)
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

/// The folder a command on `paths` starts in: the one the clicked item is in, or the drive itself. None (Windows chooses) for a
/// phone or a virtual item, and for a folder no program can start in: too long a path, or a name only `\\?\` can say.
pub(super) fn start_folder(paths: &[PathBuf]) -> Option<Vec<u16>> {
    let item = paths.first().filter(|p| p.is_absolute() && !super::is_portable(p))?;
    let dir = item.parent().unwrap_or(item);
    let wide = super::fileop::wide(&dir.to_path_buf());
    (wide.len() < MAX_PATH as usize && !crate::exact::beyond_shell(dir)).then_some(wide)
}

/// The same path for handlers that read only the ANSI fields; None when the code page cannot say it.
pub(super) fn ansi(wide: &[u16]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Globalization::{CP_ACP, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte};
    let (mut out, mut lost) = (vec![0u8; wide.len() * 4], 0);
    let n = unsafe { WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, wide.as_ptr(), wide.len() as i32, out.as_mut_ptr(), out.len() as i32, std::ptr::null(), &mut lost) };
    (n > 0 && lost == 0).then_some(out)
}

/// `wait`: CMIC_MASK_ASYNCOK on a thread with a message loop, CMIC_MASK_NOASYNC on one that ends after the call.
pub(super) unsafe fn invoke_shell_verb(cm: &IContextMenu, hwnd: HWND, id: i32, paths: &[PathBuf], pt: POINT, wait: u32) -> Result<()> {
    let dir = start_folder(paths);
    let dir_ansi = dir.as_deref().and_then(ansi);
    let ci = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE | wait,
        hwnd,
        lpVerb: PCSTR((id - 1) as usize as *const u8),
        lpVerbW: PCWSTR((id - 1) as usize as *const u16), // with CMIC_MASK_UNICODE a handler may read either
        lpDirectory: dir_ansi.as_ref().map_or(PCSTR::null(), |d| PCSTR(d.as_ptr())),
        lpDirectoryW: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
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
