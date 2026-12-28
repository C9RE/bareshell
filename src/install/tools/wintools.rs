//! The extra apps of the official WinRust (Notepad, Calculator, Registry Editor, Event Viewer, Device Manager, Disk
//! Management, Player, Notifications). This version leaves them to Windows, so all that is here is taking them away.
use super::*;
use super::super::wintools_links::{self, WT_LINKS};
use winrust_common::assoc::{WT_REPLACES, WT_TYPES};

pub(crate) fn wt_dir() -> PathBuf {
    program_files().join("wintools")
}

fn ifeo(exe: &str) -> String {
    format!(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}")
}

fn wt_redirected(key: &str) -> bool {
    reg_str(key, "Debugger").is_some_and(|d| d.to_lowercase().contains("wintools.exe"))
}

fn wt_restore() -> Result<(), String> {
    for name in WT_REPLACES {
        let key = ifeo(name);
        if wt_redirected(&key) {
            run("reg", &["delete", &key, "/v", "Debugger", "/f"])?;
        }
        if reg_dword(&key, "WinRustUseFilter") == Some(1) {
            run("reg", &["add", &key, "/v", "UseFilter", "/t", "REG_DWORD", "/d", "1", "/f"])?;
            run("reg", &["delete", &key, "/v", "WinRustUseFilter", "/f"])?;
        }
    }
    Ok(())
}

fn wt_unlink() {
    let exe = wt_dir().join("wintools.exe");
    let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    for (i, (ru, en, tool)) in WT_LINKS.into_iter().enumerate() {
        let names = wintools_links::names(ru, en).into_iter().map(|n| quote(&start_lnk(n))).collect::<Vec<_>>().join(",");
        let script = format!("& {{\n{}\n}} {} '{tool}' {i} {} @({names}) $true",
            include_str!("../wintools-link.ps1"), quote(&exe), quote(&start_lnk(en)));
        soft(en, run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]));
    }
}

fn wt_open_without() {
    for (prog, app, _, _, exts) in WT_TYPES {
        for e in exts {
            let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\.{e}\OpenWithProgids"), "/v", prog, "/f"]);
        }
        let _ = run("reg", &["delete", r"HKLM\SOFTWARE\RegisteredApplications", "/v", app, "/f"]);
        let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\{prog}"), "/f"]);
    }
    let _ = run("reg", &["delete", r"HKLM\SOFTWARE\WinRust\wintools", "/f"]);
}

/// Its program, also under the name `wt_retire` gives it; `list` = with the official WinRust's list of the chosen apps.
fn wt_files(list: bool) -> Vec<PathBuf> {
    owned::found(&wt_dir(), &["wintools.exe"], |f| list && f == "enabled-tools.txt").unwrap_or_default()
}

/// Something of it is still on this PC: its program, or one of Windows' programs that is still sent to it.
pub(crate) fn wt_there() -> bool {
    !wt_files(false).is_empty() || WT_REPLACES.iter().any(|n| wt_redirected(&ifeo(n)))
}

/// Gives Windows its own programs back and takes the extra apps away. A Notepad that is open right now may hold text nobody
/// saved: it is left running, only its file is renamed, and `wt_sweep` deletes that later.
pub(crate) fn wt_retire() -> Result<(), String> {
    wt_restore()?; // first: with the exe gone, Notepad and the rest would not start at all
    wt_unlink();
    wt_open_without();
    let exe = wt_dir().join("wintools.exe");
    wt_delete();
    if exe.is_file() {
        fs::rename(&exe, wt_dir().join(format!("wintools.exe.old-{}", std::process::id()))).map_err(|e| format!("{}: {e}", exe.display()))?;
    }
    Ok(())
}

/// Only its own files: another program's folder may have the same name. Tries once, an open program keeps its file.
fn wt_delete() {
    let files = wt_files(true);
    files.iter().for_each(|f| drop(fs::remove_file(f)));
    if !files.is_empty() {
        let _ = fs::remove_dir(wt_dir()); // only succeeds when empty
    }
}

/// What `wt_retire` had to leave because it was still open.
pub(crate) fn wt_sweep() {
    if !wt_dir().join("wintools.exe").is_file() && !wt_files(false).is_empty() {
        wt_delete();
    }
}
