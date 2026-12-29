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

/// Whether the installed `version` is one of our own releases: ours.txt names it. An official WinRust put over ours writes
/// version.txt only, so the two no longer agree. An official WinRust.exe kept here would bring its own updater back.
pub(crate) fn ours(home: &Path, version: &str) -> bool {
    fs::read_to_string(home.join("ours.txt")).is_ok_and(|s| !version.is_empty() && s.lines().any(|l| l.trim() == version))
}

/// Called before version.txt changes to `version`, one of ours. The new exe marks itself too, but only once it has run: cut
/// off before that (a power failure, an antivirus), our own release would pass for a newer official one, and no update
/// would touch it again.
pub(crate) fn expect(home: &Path, version: &str) -> std::io::Result<()> {
    let now = recorded(home).filter(|v| ours(home, v)).map(|v| v + "\n").unwrap_or_default();
    fs::write(home.join("ours.txt"), now + version)
}

/// Called by our own WinRust.exe of version `own`, once it is the installed one.
pub(crate) fn mark_ours(home: &Path, own: &str) {
    if recorded(home).as_deref() == Some(own) && !fs::read_to_string(home.join("ours.txt")).is_ok_and(|s| s.trim() == own) {
        let _ = fs::write(home.join("ours.txt"), own);
    }
}

/// The version somebody went back from: it is not installed again, or offered, unless they ask for it.
pub(crate) fn left(home: &Path) -> Option<String> {
    fs::read_to_string(home.join("left.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn leave(home: &Path, version: &str) -> std::io::Result<()> {
    fs::write(home.join("left.txt"), version)
}

/// The installed version before an update that may come; its copy becomes the kept one only when the version did change.
pub(crate) struct Aside { home: PathBuf, was: Option<String> }

/// Before every check, the hourly ones too: nothing is copied until `copy` is called.
pub(crate) fn set_aside(home: &Path) -> Aside {
    let _ = fs::remove_dir_all(home.join("previous.new"));
    Aside { home: home.into(), was: recorded(home) }
}

/// From before WinRust.exe is replaced until version.txt names the new one.
pub(crate) fn replacing(home: &Path, on: bool) {
    let mark = home.join("replacing.txt");
    let _ = if on { fs::write(mark, "") } else { fs::remove_file(mark) };
}

/// An update stopped between the two: which version WinRust.exe is cannot be told, so it is not one to go back to.
pub(crate) fn cut_off(home: &Path) -> bool {
    home.join("replacing.txt").exists()
}

/// Called when a newer version is about to replace WinRust.exe.
pub(crate) fn copy(home: &Path) {
    let next = home.join("previous.new");
    let v = recorded(home).unwrap_or_default();
    let _ = fs::remove_dir_all(&next);
    let copied = ours(home, &v) && fs::create_dir_all(&next).and_then(|_| fs::copy(home.join(EXE), next.join(EXE)))
        // on the disk for real: after a power cut an empty exe here would be what "go back" puts in place
        .and_then(|_| fs::OpenOptions::new().write(true).open(next.join(EXE))?.sync_all())
        .and_then(|_| fs::write(next.join("version.txt"), v)).is_ok(); // last: without it the copy does not count
    if !copied { let _ = fs::remove_dir_all(&next); }
}

impl Aside {
    pub(crate) fn keep_if_replaced(self) {
        let next = self.home.join("previous.new");
        if recorded(&self.home) != self.was {
            let _ = fs::remove_dir_all(dir(&self.home));
            let _ = fs::remove_file(self.home.join("left.txt"));
            if next.join("version.txt").is_file() {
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
        mark_ours(d, version);
    }

    #[test]
    fn an_update_keeps_the_version_before_it() {
        let d = home("update", "v1.0.1");
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.2");
        a.keep_if_replaced();
        let (v, exe) = kept(&d).unwrap();
        assert_eq!((v.as_str(), fs::read_to_string(exe).unwrap().as_str()), ("v1.0.1", "v1.0.1"));
        assert!(!d.join("previous.new").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_check_that_changes_nothing_leaves_the_kept_one_alone() {
        let d = home("same", "v1.0.1");
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.2");
        a.keep_if_replaced();
        let a = set_aside(&d);
        copy(&d); // the download failed
        a.keep_if_replaced();
        set_aside(&d).keep_if_replaced(); // up to date
        assert_eq!(kept(&d).unwrap().0, "v1.0.1");
        assert!(!d.join("previous.new").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_copy_a_kept_version_that_is_no_longer_the_one_before_goes() {
        let d = home("silent", "v1.0.1");
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.2");
        a.keep_if_replaced();
        fs::write(dir(&d).join("passed"), "").unwrap();
        set_aside(&d).keep_if_replaced(); // an hourly check without news
        assert_eq!(kept(&d).unwrap().0, "v1.0.1");
        assert!(dir(&d).join("passed").exists());
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.3");
        a.keep_if_replaced();
        assert_eq!(kept(&d).unwrap().0, "v1.0.2");
        assert!(!dir(&d).join("passed").exists(), "every version has to pass by itself");
        let a = set_aside(&d);
        install(&d, "v1.0.4"); // put in some other way, or the disk was full
        a.keep_if_replaced();
        assert!(kept(&d).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_version_left_is_remembered_until_another_one_is_installed() {
        let d = home("left", "v1.0.1");
        leave(&d, "v1.0.2").unwrap();
        set_aside(&d).keep_if_replaced();
        assert_eq!(left(&d).as_deref(), Some("v1.0.2"));
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.3");
        a.keep_if_replaced();
        assert_eq!(left(&d), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_update_cut_off_leaves_its_mark_until_one_goes_through() {
        let d = home("mark", "v1.0.1");
        assert!(!cut_off(&d));
        replacing(&d, true);
        assert!(cut_off(&d));
        replacing(&d, false);
        assert!(!cut_off(&d));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_official_release_is_not_something_to_go_back_to() {
        let d = home("official", "v0.8.9");
        fs::remove_file(d.join("ours.txt")).unwrap();
        let a = set_aside(&d);
        copy(&d);
        install(&d, "v1.0.1");
        a.keep_if_replaced();
        assert!(kept(&d).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_update_cut_off_before_the_new_exe_ran_is_still_ours() {
        let d = home("cut", "v1.0.1");
        expect(&d, "v1.0.2").unwrap();
        assert!(ours(&d, "v1.0.1")); // cut before version.txt was written
        fs::write(d.join("version.txt"), "v1.0.2").unwrap();
        assert!(ours(&d, "v1.0.2")); // and after
        mark_ours(&d, "v1.0.2");
        assert!(!ours(&d, "v1.0.1")); // done: an official release of that number would be somebody else's
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_official_release_does_not_become_ours_by_the_next_update() {
        let d = home("theirs", "v1.0.1");
        fs::write(d.join("version.txt"), "v1.0.5").unwrap();
        expect(&d, "v1.0.6").unwrap();
        assert!(!ours(&d, "v1.0.5"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_official_release_put_over_ours_is_not_taken_for_ours() {
        let d = home("over", "v1.0.0");
        assert!(ours(&d, "v1.0.0"));
        fs::write(d.join("version.txt"), "v1.2.0").unwrap(); // what the official installer does
        assert!(!ours(&d, "v1.2.0"));
        mark_ours(&d, "v1.0.0"); // an old copy of ours still running
        assert!(!ours(&d, "v1.2.0"));
        let _ = fs::remove_dir_all(&d);
    }
}
