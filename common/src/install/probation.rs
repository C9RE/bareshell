//! A new version is on probation for its first minutes (src/update/probation.rs in the installer).
use super::{home, self_exe};
use std::fs;

/// The version before the last update is kept, and the new one has not yet run for a few minutes without crashing.
pub fn on_probation() -> bool {
    let kept = home().join("previous");
    kept.join("version.txt").is_file() && !kept.join("passed").is_file()
}

/// Written next to the kept version, so that the next update starts a new probation.
pub fn probation_passed() {
    let _ = fs::write(home().join("previous").join("passed"), "");
}

/// Watches a new version for its first minutes and goes back when it keeps crashing (src/update/probation.rs). Needs
/// administrator rights, which the bar has; without them nothing happens.
pub fn start() {
    use std::os::windows::process::CommandExt;
    if on_probation() {
        let _ = std::process::Command::new(self_exe()).args(["autoupdate", "probation"]).creation_flags(0x0800_0000).spawn();
    }
}
