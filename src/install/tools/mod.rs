//! wiztree, photoview, rust-settings, debloat, purge: small stand-alone tools, one exe each in its own Program Files folder.
use crate::*;

mod apps;
mod wintools;

use super::owned;

pub(crate) use apps::*;
pub(crate) use wintools::{wt_retire, wt_sweep, wt_there};

// ---------- wiztree, photoview, debloat: small stand-alone tools, one exe each in its own Program Files folder ----------

/// WinRust Disk's own folder. It used to be Program Files\wiztree, which on a case-blind file system is the folder of the
/// real WizTree: installing overwrote its WizTree.exe, the updater kept doing so, and removing deleted the folder (#410).
pub(crate) fn wz_dir() -> PathBuf {
    program_files().join("winrust-disk")
}

/// Where v0.8.1 and older put WinRust Disk.
fn wz_old() -> PathBuf {
    program_files().join(r"wiztree\wiztree.exe")
}

/// Our wiztree.exe, not the real WizTree.exe that may share its path: ours carries the WinRust name in its texts.
fn ours(exe: &Path) -> bool {
    fs::read(exe).is_ok_and(|b| has_mark(&b))
}

fn has_mark(b: &[u8]) -> bool {
    b.windows(7).any(|w| w == b"WinRust")
}

/// An install of v0.8.1 or older is still in Program Files\wiztree.
pub(crate) fn wz_old_install() -> bool {
    wz_old().is_file() && ours(&wz_old())
}

/// Takes our old exe out of Program Files\wiztree. Only that file: the folder goes only if it is empty afterwards, so the
/// real WizTree living there keeps everything of its own.
pub(super) fn wz_drop_old() -> Result<(), String> {
    let old = wz_old();
    if !wz_old_install() {
        return Ok(());
    }
    i18n::proc::kill_exe(&old);
    owned::remove_file(&old)?;
    if let Some(d) = old.parent() {
        let _ = fs::remove_dir(d); // fails while anything else is in there, as it should
    }
    Ok(())
}

pub(crate) fn pv_dir() -> PathBuf {
    program_files().join("photoview")
}

pub(crate) fn st_dir() -> PathBuf {
    program_files().join("rust-settings")
}

pub(crate) fn ks_dir() -> PathBuf {
    program_files().join("rust-shortcuts")
}

pub(crate) fn pu_dir() -> PathBuf {
    program_files().join("purge")
}

pub(crate) fn db_dir() -> PathBuf {
    program_files().join("debloat")
}

/// The same shortcut under its name from before 1.1.0.
pub(crate) fn drop_old_link(new: &str) {
    if let Some(old) = i18n::names::old_name(new) {
        let _ = fs::remove_file(start_lnk(old));
    }
}

/// An update only swaps programs: our Start entries still have the names from before 1.1.0. They keep their targets.
pub(crate) fn rename_old_links() {
    for (old, new) in i18n::names::RENAMED {
        let (old, new) = (start_lnk(old), start_lnk(new));
        if new.is_file() {
            let _ = fs::remove_file(&old);
        } else if old.is_file() {
            soft(&new.display().to_string(), fs::rename(&old, &new).map_err(|e| e.to_string()));
        }
    }
}

/// Copies `exe` out of the payload into `dir` (an update: the running copy is killed first) and adds the Start Menu shortcut `lnk`.
pub(crate) fn tool_install(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    with_payload(&[exe], |d| {
        let dst = dir.join(exe);
        i18n::proc::kill_exe(&dst);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        put(&d.join(exe), &dst)?;
        if let Some(n) = lnk {
            drop_old_link(n);
            soft(&tf!("ярлык «{n}» в меню Пуск не создан, поиск его не увидит", "Start menu shortcut '{n}' was not created, search will not find it", ja: "スタート メニューのショートカット '{n}' を作成できませんでした。検索で見つかりません", pt: "O atalho '{n}' do menu Iniciar não foi criado; a pesquisa não o encontrará", zh: "开始菜单快捷方式「{n}」未创建，搜索将找不到它", es: "no se creó el acceso directo «{n}» del menú Inicio; la búsqueda no lo encontrará", de: "Die Startmenü-Verknüpfung „{n}“ wurde nicht erstellt, die Suche findet sie nicht", fr: "le raccourci « {n} » du menu Démarrer n’a pas été créé ; il ne sera pas trouvé par la recherche", tr: "Başlat menüsünde '{n}' kısayolu oluşturulamadı; aramada görünmeyecek", tw: "未建立「開始」功能表捷徑「{n}」，搜尋將找不到它", uk: "ярлик «{n}» у меню «Пуск» не створено, пошук його не побачить"), shortcut(&start_lnk(n), &dst, ""));
        }
        Ok(())
    })
}

/// The folder, programs (the main one last) and Start Menu shortcut of a tool.
fn tool(name: &str) -> Option<(PathBuf, &'static [&'static str], Option<&'static str>)> {
    Some(match name {
        "wiztree" => (wz_dir(), &["wiztree.exe"], Some("Bareshell Disk")),
        "photoview" => (pv_dir(), &["photoview.exe"], Some("Photo viewer")),
        "rust-settings" => (st_dir(), &["rs-wallpaper.exe", "rust-settings.exe"], Some("Bareshell Settings")),
        "rust-shortcuts" => (ks_dir(), &["rust-shortcuts.exe"], Some("Bareshell Shortcuts")),
        "rust-explorer-app" => (files_dir(), &[FILES_EXE], Some("Bareshell Explorer")),
        "debloat" => (db_dir(), &["debloat.exe"], None),
        "purge" => (pu_dir(), &["purge.exe"], None),
        _ => return None,
    })
}

/// Something of a tool is still there: one of its programs, or what its install wrote elsewhere when an antivirus took them.
pub(super) fn tool_left(name: &str) -> bool {
    let Some((dir, exes, lnk)) = tool(name) else { return false };
    let marked = match lnk {
        // any program may call its shortcut that: our registry key tells
        Some("Photo viewer") => i18n::reg::exists(r"HKLM\SOFTWARE\WinRust\PhotoView", None),
        Some(n) => start_lnk(n).is_file() || i18n::names::old_name(n).is_some_and(|o| start_lnk(o).is_file()),
        None => false,
    };
    marked || owned::found(&dir, exes, |_| false).is_ok_and(|f| !f.is_empty())
}

/// Ends the tool and deletes its files, then its folder if nothing else is in it. Whatever is still held after the retries
/// is reported instead of left behind silently (#422).
pub(crate) fn tool_remove(name: &str) -> Result<(), String> {
    let Some((dir, exes, lnk)) = tool(name) else { return Ok(()) };
    if let Some(n) = lnk {
        drop_old_link(n);
        let _ = fs::remove_file(start_lnk(n));
    }
    for exe in exes {
        // also a copy that an update has renamed to .old while it ran
        let path = dir.join(exe).to_string_lossy().to_lowercase();
        i18n::proc::pids(exe).into_iter().filter(|&p| i18n::proc::exe_path(p).is_some_and(|e| i18n::install::matches_exe_or_old(&e.to_lowercase(), &path))).for_each(i18n::proc::kill);
    }
    // register.reg: an install of the photo viewer that was cut off
    owned::found(&dir, exes, |f| name == "photoview" && f == "register.reg").and_then(|f| owned::remove(&dir, &f))
}
