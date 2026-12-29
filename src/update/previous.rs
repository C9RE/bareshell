//! Going back to the version before the last update.
use super::*;

use super::previous_files as files;

pub(super) fn set_aside() -> files::Aside {
    files::set_aside(&home())
}

pub(super) fn copy() {
    files::copy(&home());
}

/// version.txt names the WinRust.exe that is in place.
pub(super) fn in_place() {
    files::replacing(&home(), false);
}

pub(crate) fn previous_version() -> Option<String> {
    files::kept(&home()).filter(|_| newer_official().is_none()).map(|(v, _)| v)
}

/// Whether `version` is the one somebody went back from.
pub(super) fn was_left(version: &str) -> bool {
    files::left(&home()).as_deref() == Some(version)
}

pub(super) fn left() -> Option<String> {
    files::left(&home())
}

/// Whether an update keeps the installed version to go back to: only one of ours can be kept.
pub(crate) fn keeps_installed() -> bool {
    fs::read_to_string(version_file()).is_ok_and(|v| files::ours(&home(), v.trim()))
}

/// The official WinRust release this one is built from.
pub(crate) fn based_on() -> &'static str {
    concat!("v", env!("WINRUST_BASED_ON"))
}

/// The installed version is older than this copy, and this copy may go over it.
pub(crate) fn outdated_by_us() -> bool {
    newer_official().is_none() && marker_outdated(&tracked_version(), current())
}

/// Also at the start of every hourly check: an update by 1.0.0, or one cut off, may have left it undone.
pub(super) fn mark_ours() {
    files::mark_ours(&home(), current());
}

/// An official WinRust newer than the one ours is built from: putting ours over it would mix two versions.
pub(crate) fn newer_official() -> Option<String> {
    fs::read_to_string(version_file()).ok().map(|s| s.trim().to_string()).filter(|v| self_exe().is_file() && !files::ours(&home(), v) && marker_outdated(based_on(), v))
}

/// Puts the kept WinRust.exe back in place and lets it install the programs it carries, as after an update. The version just
/// left is neither installed nor offered again. `only_from`: nothing happens unless that is the version being left, which an
/// update may have replaced a moment ago.
pub(crate) fn go_back(only_from: Option<&str>) -> Result<(), String> {
    if let Some(v) = newer_official() {
        return Err(format!("The original WinRust {} is on this PC and is newer. Remove it first.", v.trim_start_matches('v')));
    }
    let lock = UpdateLock::acquire().ok_or("An update is running. Try again in a minute.")?;
    // read under the lock: an update that has just finished keeps another version
    let (version, exe) = files::kept(&home()).ok_or("The previous version is no longer there")?;
    // version.txt, not tracked_version(): after an update that stopped halfway the latter is still the old one
    let left = fs::read_to_string(version_file()).map(|s| s.trim().to_string()).unwrap_or_default();
    if only_from.is_some_and(|v| left != v && left != version) { // the kept one: an earlier try stopped halfway
        return Err(format!("{left} is installed now"));
    }
    // before anything is swapped: the hourly check may start the moment the lock is free
    if !left.is_empty() && left != version {
        files::leave(&home(), &left).map_err(|e| format!("left.txt: {e}"))?;
    }
    if self_exe().is_file() {
        super::swap::swap_all(&exe, &[self_exe()])?;
    } else {
        put(&exe, &self_exe())?; // an antivirus took it
    }
    files::expect(&home(), &version).map_err(|e| format!("ours.txt: {e}"))?;
    fs::write(version_file(), &version).map_err(|e| format!("version.txt: {e}"))?;
    files::replacing(&home(), false);
    old_disk_name(); // before 1.4.3 a removal looked for that one
    let _ = fs::remove_file(home().join("plugins.txt")); // else the old copy believes its programs are in place
    sync_arp_version(&version);
    drop(lock); // the copy that takes over may ask for it
    let done = run_self_apply();
    log(&format!("autoupdate: back from {left} to {version}: {done:?}"));
    done?;
    let _ = fs::remove_dir_all(files::dir(&home()));
    let _ = fs::remove_dir_all(super::kept_files::dir(&home())); // the programs of the version just left
    Ok(())
}
