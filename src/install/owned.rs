//! Which files in a Program Files folder are ours. The folder names are ordinary words (purge, topbar), so a folder can
//! belong to somebody else or hold their files too. Also a test target, and part of rust-search (std only).
use std::{fs, io::{self, ErrorKind}, path::{Path, PathBuf}, thread, time::Duration};

/// What update/swap.rs leaves next to `exe`: `.new`, `.old`, `.old<number>`; `wt_retire` writes `.old-<pid>`. Lower case.
fn swap_file(name: &str, exe: &str) -> bool {
    let Some(ext) = name.strip_prefix(exe) else { return false };
    let number = |n: &str| !n.starts_with('0') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    matches!(ext, ".new" | ".old") || ext.strip_prefix(".old").is_some_and(|n| number(n.strip_prefix('-').unwrap_or(n)))
}

/// `name` is `before`, a drive letter, `after`. Lower case.
pub(crate) fn per_drive(name: &str, before: &str, after: &str) -> bool {
    name.strip_prefix(before).and_then(|s| s.strip_suffix(after)).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_lowercase())
}

/// The files of `exes` in `dir`, swap files included, and those whose lower-case name `extra` knows. The exes come last, in
/// the order given: an `.old` left behind without its exe would be put back by the next update check.
pub(crate) fn found(dir: &Path, exes: &[&str], extra: impl Fn(&str) -> bool) -> Result<Vec<PathBuf>, String> {
    let list = |dir: &Path| -> io::Result<Vec<(usize, PathBuf)>> {
        let mut v = vec![];
        for e in fs::read_dir(dir)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_lowercase();
            let exe = exes.iter().position(|x| x.eq_ignore_ascii_case(&name));
            if (exe.is_some() || extra(&name) || exes.iter().any(|x| swap_file(&name, &x.to_lowercase()))) && e.file_type()?.is_file() {
                v.push((exe.map_or(0, |i| i + 1), e.path()));
            }
        }
        Ok(v)
    };
    match list(dir) {
        Ok(mut v) => {
            v.sort();
            Ok(v.into_iter().map(|(_, p)| p).collect())
        }
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

/// Runs a delete again for ~6 s while Windows or an antivirus still holds a file of a process that was just ended (#422).
/// Gone already counts as done.
fn retry(p: &Path, f: impl Fn(&Path) -> io::Result<()>) -> Result<(), String> {
    for left in (0..=30).rev() {
        match f(p) {
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(e) if left > 0 && matches!(e.raw_os_error(), Some(5 | 32 | 145)) => thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(format!("{}: {e}", p.display())),
            Ok(()) => break,
        }
    }
    Ok(())
}

pub(crate) fn remove_file(p: &Path) -> Result<(), String> {
    retry(p, |p| fs::remove_file(p))
}

/// Deletes `files`, then `dir` if nothing else is in it. Stops at the first file that stays, so the main exe (the last one)
/// is still there and the uninstall can be repeated.
pub(crate) fn remove(dir: &Path, files: &[PathBuf]) -> Result<(), String> {
    files.iter().try_for_each(|f| remove_file(f))?;
    if fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()) {
        retry(dir, |d| fs::remove_dir(d))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn dir(n: &str, files: &[&str]) -> Dir {
        let d = std::env::temp_dir().join(format!("winrust-owned-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        files.iter().for_each(|f| fs::write(d.join(f), f).unwrap());
        Dir(d)
    }
    fn names(v: &[PathBuf]) -> Vec<String> {
        v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }
    const NONE: fn(&str) -> bool = |_| false;

    #[test]
    fn a_folder_without_our_programs_is_not_ours() {
        let d = dir("foreign", &["PhotoView 3.exe", "photoview.ini", "photoview.exe.config", "photoview.exe.old.notes", "photoview.exe.old01", "my photoview.exe"]);
        fs::create_dir(d.0.join("photoview.exe.old")).unwrap();
        assert!(found(&d.0, &["photoview.exe"], NONE).unwrap().is_empty());
        assert!(found(&d.0.join("missing"), &["photoview.exe"], NONE).unwrap().is_empty());
        remove(&d.0, &[]).unwrap();
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 7);
    }

    #[test]
    fn an_antivirus_that_took_the_main_exe_leaves_evidence() {
        let d = dir("taken", &["reshell.exe"]);
        assert_eq!(names(&found(&d.0, &["reshell.exe", "topbar.exe"], NONE).unwrap()), ["reshell.exe"]);
        let d = dir("taken-old", &["PURGE.EXE.OLD1764"]);
        assert_eq!(names(&found(&d.0, &["purge.exe"], NONE).unwrap()), ["PURGE.EXE.OLD1764"]);
    }

    #[test]
    fn the_main_exe_goes_last_and_other_files_stay() {
        let d = dir("mixed", &["Topbar.exe", "topbar.exe.old", "reshell.exe", "reshell.exe.new", "topbar.cfg", "notes.txt", "wintools.exe.old-12"]);
        fs::create_dir(d.0.join("documents")).unwrap();
        fs::write(d.0.join("documents").join("topbar.exe"), "theirs").unwrap();
        let v = found(&d.0, &["reshell.exe", "topbar.exe"], |n| n == "topbar.cfg").unwrap();
        assert_eq!(names(&v), ["reshell.exe.new", "topbar.cfg", "topbar.exe.old", "reshell.exe", "Topbar.exe"]);
        remove(&d.0, &v).unwrap();
        remove(&d.0, &v).unwrap(); // a repeat finds them gone
        assert!(v.iter().all(|p| !p.exists()));
        assert!(d.0.join("notes.txt").exists() && d.0.join("documents").join("topbar.exe").exists());
        assert_eq!(names(&found(&d.0, &["wintools.exe"], NONE).unwrap()), ["wintools.exe.old-12"]);
    }

    #[test]
    fn an_empty_folder_goes_and_a_file_that_stays_is_reported_before_the_main_exe() {
        let d = dir("empty", &["purge.exe"]);
        remove(&d.0, &found(&d.0, &["purge.exe"], NONE).unwrap()).unwrap();
        assert!(!d.0.exists());
        let d = dir("stays", &["a.exe"]);
        let stuck = d.0.join("a.exe.old");
        fs::create_dir(&stuck).unwrap(); // remove_file cannot take a folder
        fs::write(stuck.join("x"), "x").unwrap();
        assert!(remove(&d.0, &[stuck, d.0.join("a.exe")]).unwrap_err().contains("a.exe.old"));
        assert!(d.0.join("a.exe").exists());
    }

    #[test]
    fn only_a_drive_letter_fits_a_drive_file() {
        assert!(per_drive("serve-c.log", "serve-", ".log"));
        for n in ["serve-.log", "serve-cd.log", "serve-1.log", "serve-c.log.bak", "my serve-c.log"] {
            assert!(!per_drive(n, "serve-", ".log"), "{n}");
        }
    }
}
