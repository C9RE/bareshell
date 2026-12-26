//! The version before the last update, kept whole: one WinRust.exe carries every program of its release. Also a test
//! target (std only).
use std::{fs, path::{Path, PathBuf}};

const EXE: &str = "WinRust.exe";

pub(crate) fn dir(home: &Path) -> PathBuf {
    home.join("previous")
}

/// (version, exe) of the kept copy.
pub(crate) fn kept(home: &Path) -> Option<(String, PathBuf)> {
    let exe = dir(home).join(EXE);
    let v = fs::read_to_string(dir(home).join("version.txt")).ok()?.trim().to_string();
    (!v.is_empty() && exe.is_file()).then_some((v, exe))
}

fn recorded(home: &Path) -> Option<String> {
    fs::read_to_string(home.join("version.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Only our own releases have a fourth number. An official WinRust.exe would bring its own updater back.
pub(crate) fn ours(v: &str) -> bool {
    v.split('.').count() == 4
}

/// The version somebody went back from: it is not installed again, or offered, unless they ask for it.
pub(crate) fn left(home: &Path) -> Option<String> {
    fs::read_to_string(home.join("left.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn leave(home: &Path, version: &str) -> std::io::Result<()> {
    fs::write(home.join("left.txt"), version)
}

/// A copy of the installed WinRust.exe made before it is replaced; it becomes the kept one only when the version did change.
pub(crate) struct Aside { home: PathBuf, was: Option<String>, copied: bool }

/// `copy` = false (a silent check, every hour) makes no copy: the kept one goes when the version changes under it, since it
/// would no longer be the version before.
pub(crate) fn set_aside(home: &Path, copy: bool) -> Aside {
    let was = recorded(home);
    let next = home.join("previous.new");
    let _ = fs::remove_dir_all(&next);
    let v = was.as_deref().unwrap_or("");
    let copied = copy && ours(v) && fs::create_dir_all(&next).and_then(|_| fs::copy(home.join(EXE), next.join(EXE))).and_then(|_| fs::write(next.join("version.txt"), v)).is_ok();
    Aside { home: home.into(), was, copied }
}

impl Aside {
    pub(crate) fn keep_if_replaced(self) {
        let next = self.home.join("previous.new");
        if recorded(&self.home) != self.was {
            let _ = fs::remove_dir_all(dir(&self.home));
            let _ = fs::remove_file(self.home.join("left.txt"));
            if self.copied {
                let _ = fs::rename(&next, dir(&self.home));
            }
        }
        let _ = fs::remove_dir_all(&next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(n: &str, version: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-previous-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        install(&d, version);
        d
    }
    fn install(d: &Path, version: &str) {
        fs::write(d.join(EXE), version).unwrap();
        fs::write(d.join("version.txt"), version).unwrap();
    }

    #[test]
    fn an_update_keeps_the_version_before_it() {
        let d = home("update", "v0.8.9.1");
        let a = set_aside(&d, true);
        install(&d, "v0.8.9.2");
        a.keep_if_replaced();
        let (v, exe) = kept(&d).unwrap();
        assert_eq!((v.as_str(), fs::read_to_string(exe).unwrap().as_str()), ("v0.8.9.1", "v0.8.9.1"));
        assert!(!d.join("previous.new").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_check_that_changes_nothing_leaves_the_kept_one_alone() {
        let d = home("same", "v0.8.9.1");
        let a = set_aside(&d, true);
        install(&d, "v0.8.9.2");
        a.keep_if_replaced();
        set_aside(&d, true).keep_if_replaced(); // up to date, or the download failed
        assert_eq!(kept(&d).unwrap().0, "v0.8.9.1");
        assert!(!d.join("previous.new").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_silent_update_drops_a_kept_version_that_is_no_longer_the_one_before() {
        let d = home("silent", "v0.8.9.1");
        let a = set_aside(&d, true);
        install(&d, "v0.8.9.2");
        a.keep_if_replaced();
        let a = set_aside(&d, false);
        a.keep_if_replaced(); // an hourly check without news
        assert_eq!(kept(&d).unwrap().0, "v0.8.9.1");
        let a = set_aside(&d, false);
        install(&d, "v0.8.9.3");
        a.keep_if_replaced();
        assert!(kept(&d).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_version_left_is_remembered_until_another_one_is_installed() {
        let d = home("left", "v0.8.9.1");
        leave(&d, "v0.8.9.2").unwrap();
        set_aside(&d, true).keep_if_replaced();
        assert_eq!(left(&d).as_deref(), Some("v0.8.9.2"));
        let a = set_aside(&d, true);
        install(&d, "v0.8.9.3");
        a.keep_if_replaced();
        assert_eq!(left(&d), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_official_release_is_not_something_to_go_back_to() {
        let d = home("official", "v0.8.9");
        let a = set_aside(&d, true);
        install(&d, "v0.8.9.1");
        a.keep_if_replaced();
        assert!(kept(&d).is_none());
        let _ = fs::remove_dir_all(&d);
    }
}
