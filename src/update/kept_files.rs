//! The programs an update replaces, kept one by one until the next update: an antivirus that takes the new one away leaves
//! something to go back to. Also a test target (std only).
use std::{fs, path::{Path, PathBuf}};

pub(crate) fn dir(home: &Path) -> PathBuf {
    home.join("before")
}

/// Copies the installed `name` aside before it is replaced. A failure costs only the way back.
pub(crate) fn keep(home: &Path, name: &str, installed: &Path) {
    let _ = fs::create_dir_all(dir(home)).and_then(|_| fs::copy(installed, dir(home).join(name)));
}

/// `target` was installed at the last update and is gone now, although nobody removed it.
pub(crate) fn lost(home: &Path, name: &str, target: &Path) -> bool {
    target.try_exists().is_ok_and(|e| !e) && dir(home).join(name).is_file()
}

/// Called when the component is removed, or its kept files were used: they are put back once, not again and again.
pub(crate) fn forget<'a>(home: &Path, names: impl IntoIterator<Item = &'a str>) {
    for n in names {
        let _ = fs::remove_file(dir(home).join(n));
    }
    let _ = fs::remove_dir(dir(home)); // only when empty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_vanished_after_an_update_is_noticed_once() {
        let home = std::env::temp_dir().join(format!("winrust-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let bar = home.join("topbar.exe");
        fs::write(&bar, "old").unwrap();
        assert!(!lost(&home, "topbar.exe", &home.join("none.exe")), "never updated: nothing to go back to");
        keep(&home, "topbar.exe", &bar);
        fs::write(&bar, "new").unwrap();
        assert!(!lost(&home, "topbar.exe", &bar));
        fs::remove_file(&bar).unwrap(); // the antivirus
        assert!(lost(&home, "topbar.exe", &bar));
        assert_eq!(fs::read_to_string(dir(&home).join("topbar.exe")).unwrap(), "old");
        forget(&home, ["topbar.exe"]);
        assert!(!lost(&home, "topbar.exe", &bar) && !dir(&home).exists());
        let _ = fs::remove_dir_all(&home);
    }
}
