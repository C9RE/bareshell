//! Replaces installed exes with a downloaded one, all targets or none. A running exe cannot be overwritten but can be
//! renamed: the old one becomes `<name>.old` (deleted by the next run). The new file is staged as `<name>.new` first and
//! moved in with one rename, so a power cut never leaves a half-written exe. Also a test target (std only).
use std::{fs, path::{Path, PathBuf}};

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ext}", p.display()))
}

/// A free name for the old file: a previous `.old` may still belong to a running program.
fn aside(dst: &Path) -> PathBuf {
    olds(dst).iter().for_each(|(_, p)| drop(fs::remove_file(p)));
    let Some((last, _)) = olds(dst).pop() else { return with_ext(dst, "old") };
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    with_ext(dst, &format!("old{}", t.max(last.saturating_add(1)))) // the newest also when the clock was set back
}

// Integer parsing alone also accepts a leading plus and padding, which the updater never writes.
fn positive_decimal(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn is_staging_dir(name: &str) -> bool {
    name.strip_prefix("update-").is_some_and(|pid| positive_decimal(pid) && pid.parse::<u32>().is_ok())
}

/// The files `aside` has made for `dst`, the newest last.
fn olds(dst: &Path) -> Vec<(u64, PathBuf)> {
    let (Some(dir), Some(name)) = (dst.parent(), dst.file_name()) else { return vec![] };
    let prefix = format!("{}.old", name.to_string_lossy()).to_lowercase();
    let mut v: Vec<(u64, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let t = n.strip_prefix(&prefix)?;
        // aside writes only a bare .old or a positive decimal number without padding.
        if (!t.is_empty() && !positive_decimal(t)) || !e.file_type().ok()?.is_file() { return None; }
        Some((if t.is_empty() { 0 } else { t.parse().ok()? }, e.path()))
    }).collect();
    v.sort();
    v
}

/// A swap cut between its two renames leaves no exe, only `.old*` and `.new`: puts the version it had just moved aside back.
pub(crate) fn recover(t: &Path) {
    if t.try_exists().is_ok_and(|e| !e) && let Some((_, old)) = olds(t).pop() {
        let _ = fs::rename(old, t);
    }
}

/// Only remove leftovers belonging to this target. Keep the backups if recovery failed.
pub(crate) fn sweep_target(t: &Path, restore: bool) {
    if restore { recover(t); }
    let backups = olds(t);
    if restore && !backups.is_empty() && !t.is_file() { return; }
    for (_, old) in backups {
        let _ = fs::remove_file(old);
    }
    let _ = fs::remove_file(with_ext(t, "new"));
}

/// An antivirus has taken the file away, or lets nobody open it (Windows errors 225 and 226).
fn refused(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound || matches!(e.raw_os_error(), Some(225 | 226))
}

pub(crate) fn swap_all(new: &Path, targets: &[PathBuf]) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for t in targets {
        let stage = with_ext(t, "new");
        // on the disk before the renames below: after a power cut a renamed but unwritten program would be empty
        let staged = fs::copy(new, &stage).and_then(|_| fs::OpenOptions::new().write(true).open(&stage)?.sync_all());
        if let Err(e) = staged {
            targets.iter().for_each(|t| drop(fs::remove_file(with_ext(t, "new"))));
            return Err(err(t, e));
        }
    }
    let mut done: Vec<(&PathBuf, PathBuf)> = vec![];
    for t in targets {
        let old = aside(t);
        let moved = fs::rename(t, &old).map_err(|e| err(t, e)).and_then(|_| {
            fs::rename(with_ext(t, "new"), t).map_err(|e| {
                let _ = fs::rename(&old, t);
                err(t, e)
            })
        }).and_then(|_| match fs::File::open(t) {
            Err(e) if refused(&e) => {
                let _ = fs::remove_file(t);
                let _ = fs::rename(&old, t);
                Err(err(t, e))
            }
            _ => Ok(()), // anything else, such as a scan that holds it, passes
        });
        match moved {
            Ok(()) => done.push((t, old)),
            Err(e) => {
                for (d, o) in done.iter().rev() {
                    let _ = fs::rename(o, d);
                }
                targets.iter().for_each(|t| drop(fs::remove_file(with_ext(t, "new"))));
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Removes a folder, trying again for up to `tries` x 100 ms: a program that was just ended holds its exe a little longer.
pub(crate) fn remove_dir(dir: &Path, tries: u32) -> Result<(), String> {
    for left in (0..tries).rev() {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                if left == 0 {
                    return Err(format!("{}: {e}", dir.display()));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_removed_once_its_program_has_ended() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("busy");
        let hold = |p: &Path| fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(p).unwrap();
        let busy = hold(&d.join("a.exe"));
        assert!(remove_dir(&d, 2).is_err() && d.join("a.exe").exists());
        let ends = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(busy);
        });
        remove_dir(&d, 50).unwrap();
        ends.join().unwrap();
        assert!(!d.exists());
        remove_dir(&d, 1).unwrap(); // nothing there: nothing to do
    }

    struct Dir(PathBuf);
    impl std::ops::Deref for Dir {
        type Target = Path;
        fn deref(&self) -> &Path { &self.0 }
    }
    impl Drop for Dir {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn dir(n: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("winrust-swap-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    #[test]
    fn only_plain_process_ids_name_staging_directories() {
        assert!(is_staging_dir("update-123"));
        for name in ["update-", "update-0", "update-+123", "update-00123", "update-4294967296", "update-self-123"] {
            assert!(!is_staging_dir(name), "{name}");
        }
    }

    #[test]
    fn sweep_only_removes_the_targets_own_swap_files() {
        let d = dir("sweep");
        let t = d.join("app.exe");
        let keep = ["app.exe", "app.exe.older", "app.exe.old.notes", "other.exe.old", "other.exe.new",
                    "my.exe.old.zip", "app.exe.old+1", "app.exe.old01"];
        let remove = ["app.exe.old", "APP.EXE.OLD123", "app.exe.new"];
        for name in keep.into_iter().chain(remove) { fs::write(d.join(name), name).unwrap(); }
        sweep_target(&t, true);
        for name in keep { assert_eq!(fs::read_to_string(d.join(name)).unwrap(), name); }
        for name in remove { assert!(!d.join(name).exists(), "{name}"); }
    }

    #[test]
    fn sweep_keeps_backups_until_recovery_succeeds_and_respects_retired_updaters() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("sweep-recover");
        let t = d.join("app.exe");
        let old = with_ext(&t, "old");
        let newest = with_ext(&t, "old42");
        fs::write(&old, "v1").unwrap();
        fs::write(&newest, "v2").unwrap();
        let busy = fs::OpenOptions::new().read(true).share_mode(1).open(&newest).unwrap();
        sweep_target(&t, true);
        assert!(!t.exists() && old.exists() && newest.exists());
        drop(busy);
        sweep_target(&t, true);
        assert_eq!(fs::read_to_string(&t).unwrap(), "v2");
        assert!(!old.exists() && !newest.exists());
        fs::rename(&t, &old).unwrap();
        sweep_target(&t, false);
        assert!(!t.exists() && !old.exists());
    }

    #[test]
    fn the_newest_version_comes_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("newest");
        let (t, n) = (d.join("a.exe"), d.join("n"));
        fs::write(&n, "v3").unwrap();
        fs::write(&t, "v2").unwrap();
        fs::write(d.join("a.exe.old"), "v1").unwrap();
        fs::write(d.join("a.exe.older"), "not ours").unwrap();
        let runs = fs::OpenOptions::new().read(true).share_mode(1).open(d.join("a.exe.old")).unwrap(); // v1 cannot be deleted
        swap_all(&n, std::slice::from_ref(&t)).unwrap();
        fs::remove_file(&t).unwrap();
        recover(&t);
        assert_eq!(fs::read_to_string(&t).unwrap(), "v2");
        drop(runs);
        swap_all(&n, std::slice::from_ref(&t)).unwrap();
        assert_eq!(olds(&t).len(), 1, "old ones are cleaned up");
        assert!(d.join("a.exe.older").exists());
    }

    #[test]
    fn all_targets_get_the_new_file_and_keep_the_old_one_aside() {
        let d = dir("ok");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&b, "old").unwrap();
        fs::write(&n, "new").unwrap();
        swap_all(&n, &[a.clone(), b.clone()]).unwrap();
        assert_eq!((fs::read_to_string(&a).unwrap(), fs::read_to_string(&b).unwrap()), ("new".into(), "new".into()));
        assert_eq!(fs::read_to_string(d.join("a.exe.old")).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }

    #[test]
    fn a_failure_on_the_second_target_restores_the_first() {
        let d = dir("fail");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n")); // b.exe does not exist: its rename fails
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), b]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists() && !d.join("b.exe.new").exists());
    }

    #[test]
    fn an_interrupted_swap_gets_its_exe_back() {
        let d = dir("cut");
        let t = d.join("a.exe");
        fs::write(with_ext(&t, "old"), "old").unwrap();
        recover(&t);
        assert_eq!(fs::read_to_string(&t).unwrap(), "old");
        fs::write(with_ext(&t, "old"), "stale").unwrap();
        recover(&t);
        assert_eq!(fs::read_to_string(&t).unwrap(), "old");
    }

    #[test]
    fn a_failed_copy_touches_nothing() {
        let d = dir("copy");
        let (a, n) = (d.join("a.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), d.join("no-such-dir").join("b.exe")]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }
}
