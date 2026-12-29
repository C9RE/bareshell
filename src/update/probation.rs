//! The first minutes of a new version: when its taskbar or desktop keeps crashing, the version before it comes back by
//! itself. Started by the bar (at every start until the version has passed), after an update has restarted it, and by the
//! hourly check when the bar dies while Windows loads it.
//!
//! A program with the user's own rights can end these programs with any exit code. All that brings it is the version of a few
//! minutes ago, our own and kept under Program Files, and a box that says so.
use super::{guard::tell, watched::{BAR, KEEPER, Outcome, Watch, crashed, running}, *};
use i18n::install::{component_exe_paths, probation::{on_probation, probation_passed}};
use std::time::Duration;

/// (plugin, program). The desktop is a rust-explorer.exe.
const PROGRAMS: [(&str, &str); 3] = [("topbar", "topbar.exe"), ("rust-explorer", "rs-shell.exe"), ("rust-explorer", "rust-explorer.exe")];

fn exe(which: usize) -> PathBuf {
    let (id, name) = PROGRAMS[which];
    component_exe_paths(id).into_iter().find(|p| p.ends_with(name)).unwrap_or_default()
}

fn runs(which: usize) -> bool {
    !running(&exe(which), which == BAR).is_empty()
}

/// Installed, dead, and its task says it crashed: it could not start the probation of its version itself.
pub(super) fn bar_needs_it() -> bool {
    ours() && exe(BAR).is_file() && !runs(BAR) && crate::task::last_result("topbar").is_some_and(crashed)
}

/// This is the new version, and there is one to go back to.
fn ours() -> bool {
    on_probation() && fs::read_to_string(version_file()).is_ok_and(|v| v.trim() == current()) && previous_version().is_some_and(|v| v != current())
}

/// `autoupdate probation`, with administrator rights in the user's session.
pub(crate) fn probation() -> Result<String, String> {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let h = unsafe { CreateMutexW(null(), 0, wide(r"Local\WinRust-Probation").as_ptr()) };
    if h.is_null() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(String::new());
    }
    let r = Watch {
        exes: [exe(0), exe(1), exe(2)],
        ours: &ours,
        // the keeper gets the user's rights from its task
        start: &|i| if i == BAR { Command::new(exe(BAR)).spawn().map(Some) } else { crate::task::run("rs-overlay").map(|()| None).map_err(std::io::Error::other) },
        log: &|t| log(&format!("{}: {t}", current())),
        time: Duration::from_secs(300),
        patience: Duration::from_secs(8),
    }.run();
    if r == Outcome::Passed { probation_passed(); }
    unsafe { CloseHandle(h) }; // before anything starts again: a version put in meanwhile has its own probation
    if r == Outcome::Crashing { back() } else { Ok(String::new()) }
}

fn back() -> Result<String, String> {
    let bad = current().trim_start_matches('v');
    let good = previous_version().unwrap_or_default();
    let mut r = go_back(Some(current()));
    for _ in 0..3 {
        if r.is_ok() || !on_probation() { break; }
        std::thread::sleep(Duration::from_secs(20)); // the hourly check may hold the lock
        r = go_back(Some(current()));
    }
    // also after a failure: whatever is in place now has to run
    let _ = updater_ui::restart_all_stale();
    std::thread::sleep(Duration::from_secs(2));
    for i in [BAR, KEEPER] {
        if exe(i).is_file() && !runs(i) { start(i); }
    }
    if r.is_err() && fs::read_to_string(version_file()).is_ok_and(|v| v.trim() != current() && v.trim() != good) {
        return Ok("updated meanwhile".into()); // a newer one came in while this one crashed: it gets its own chance
    }
    let text = match &r {
        Ok(()) => format!("Bareshell {bad} kept crashing on this PC, so version {} is back. {bad} will not install itself again. The next version will.", good.trim_start_matches('v')),
        Err(e) => format!("Bareshell {bad} keeps crashing on this PC, and the version before it could not be put back: {e}"),
    };
    if let Some(b) = tell(&text) { let _ = b.join(); }
    r.map(|()| format!("back to {good}"))
}

/// By the WinRust.exe that is installed now, never by this one: its repair would put this version's programs back.
fn start(which: usize) {
    let done = Command::new(self_exe()).args(["part", "restart", PROGRAMS[which].0]).creation_flags(0x0800_0000).status();
    if !done.is_ok_and(|s| s.success()) && !runs(which) {
        let _ = crate::task::run(if which == BAR { "topbar" } else { "rs-overlay" });
    }
}
