//! The first minutes of a new version: when its taskbar or desktop keeps crashing, the version before it comes back by
//! itself. Started by the bar (at every start until the version has passed) and after an update has restarted it.
use super::{crashes::{crashed, start_bar}, guard::tell, *};
use i18n::install::{component_exe_paths, probation::{on_probation, probation_passed}};
use std::{collections::HashMap, os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle}, time::{Duration, Instant}};

/// So many crashes while a new version is watched, and the one before it comes back.
const TOO_MANY: u32 = 3;
const WATCH: Duration = Duration::from_secs(300);

/// The programs that must not crash, open since they were first seen: a held handle keeps the exit code.
#[derive(Default)]
struct Watched { open: HashMap<u32, (OwnedHandle, bool)>, bar_ended: Option<u32> }

fn exe(id: &str, name: &str) -> PathBuf {
    component_exe_paths(id).into_iter().find(|p| p.ends_with(name)).unwrap_or_default()
}

impl Watched {
    /// Opens what runs from `path`. A copy an update has renamed is not this version's.
    fn look(&mut self, path: &Path, bar: bool) {
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        for pid in winrust_common::proc::pids(&name) {
            if self.open.contains_key(&pid) || !winrust_common::proc::exe_path(pid).is_some_and(|p| Path::new(&p.to_lowercase()) == Path::new(&path.to_string_lossy().to_lowercase())) {
                continue;
            }
            let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
            if !h.is_null() {
                self.open.insert(pid, (unsafe { OwnedHandle::from_raw_handle(h.cast()) }, bar));
            }
        }
    }

    /// How many of them have crashed since the last look.
    fn crashes(&mut self) -> u32 {
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        let mut n = 0;
        let bar_ended = &mut self.bar_ended;
        self.open.retain(|_, (h, bar)| {
            let h = h.as_raw_handle() as HANDLE;
            if unsafe { WaitForSingleObject(h, 0) } != 0 {
                return true; // still running
            }
            let mut code = 0;
            if unsafe { GetExitCodeProcess(h, &mut code) } != 0 {
                n += u32::from(crashed(code));
                if *bar { *bar_ended = Some(code); }
            }
            false
        });
        n
    }

    fn bar_runs(&self) -> bool {
        self.open.values().any(|(_, bar)| *bar)
    }
}

/// `autoupdate probation`, with administrator rights in the user's session.
pub(crate) fn probation() -> Result<String, String> {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let h = unsafe { CreateMutexW(null(), 0, wide(r"Local\WinRust-Probation").as_ptr()) }; // held until this process ends
    if h.is_null() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(String::new());
    }
    let ours = || on_probation() && fs::read_to_string(version_file()).is_ok_and(|v| v.trim() == current());
    let (bar, desktop) = (exe("topbar", "topbar.exe"), exe("rust-explorer", "rs-shell.exe"));
    let (mut seen, mut crashes) = (Watched::default(), 0);
    let (mut until, mut bar_seen) = (Instant::now() + WATCH, Instant::now());
    while Instant::now() < until {
        if !ours() {
            return Ok(String::new()); // updated again, or somebody went back by hand
        }
        seen.look(&bar, true);
        seen.look(&desktop, false);
        let n = seen.crashes();
        if n > 0 {
            crashes += n;
            log(&format!("{}: a crash after the update ({crashes} of {TOO_MANY})", current()));
            until = Instant::now() + WATCH;
        }
        if crashes >= TOO_MANY {
            return back();
        }
        if seen.bar_runs() {
            bar_seen = Instant::now();
        } else if start_bar(bar_seen.elapsed(), seen.bar_ended) && bar.is_file() {
            bar_seen = Instant::now();
            seen.bar_ended = None;
            match Command::new(&bar).spawn() {
                Ok(c) => { seen.open.insert(c.id(), (c.into(), true)); }
                Err(e) => { log(&format!("{}: {e}", bar.display())); seen.bar_ended = Some(1); } // an antivirus: guard.rs
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    probation_passed();
    Ok(String::new())
}

fn back() -> Result<String, String> {
    let bad = current().trim_start_matches('v');
    let good = previous_version().unwrap_or_default();
    let mut r = go_back();
    for _ in 0..3 {
        if r.is_ok() || !on_probation() { break; }
        std::thread::sleep(Duration::from_secs(20)); // the hourly check may hold the lock
        r = go_back();
    }
    // also after a failure: whatever is in place now has to run
    let _ = updater_ui::restart_all_stale();
    for id in ["topbar", "rust-explorer"] {
        if (component_exe_paths(id).iter().any(|p| p.is_file())) && part_running(id).is_empty() {
            start(id);
        }
    }
    let text = match &r {
        Ok(()) => format!("Bareshell {bad} kept crashing on this PC, so version {} is back. {bad} will not install itself again. The next version will.", good.trim_start_matches('v')),
        Err(e) => format!("Bareshell {bad} keeps crashing on this PC, and the version before it could not be put back: {e}"),
    };
    if let Some(b) = tell(&text) { let _ = b.join(); }
    r.map(|()| format!("back to {good}"))
}

/// By the WinRust.exe that is installed now, never by this one: its repair would put this version's programs back.
fn start(id: &str) {
    let done = Command::new(self_exe()).args(["part", "restart", id]).creation_flags(0x0800_0000).status();
    if !done.is_ok_and(|s| s.success()) && part_running(id).is_empty() {
        let _ = crate::task::run(if id == "topbar" { "topbar" } else { "rs-overlay" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process that ends with `code`, seen as the bar or as the desktop.
    fn ended(w: &mut Watched, code: i32, bar: bool) {
        let mut c = Command::new("cmd.exe").args(["/d", "/c", "exit", &code.to_string()]).spawn().unwrap();
        c.wait().unwrap();
        w.open.insert(c.id(), (c.into(), bar));
    }

    #[test]
    fn a_crash_is_told_from_a_close_by_the_real_exit_code() {
        let mut w = Watched::default();
        ended(&mut w, 0xC000_0409u32 as i32, false);
        ended(&mut w, 0, false);
        ended(&mut w, 1, true);
        assert_eq!(w.crashes(), 1);
        assert_eq!(w.bar_ended, Some(1), "ended by hand: it stays closed");
        assert_eq!(w.crashes(), 0, "each one counts once");
        ended(&mut w, 0xC000_0005u32 as i32, true);
        assert_eq!((w.crashes(), w.bar_ended), (1, Some(0xC000_0005)));
    }

    #[test]
    fn a_program_is_found_by_its_own_path_only() {
        let me = std::env::current_exe().unwrap();
        let mut w = Watched::default();
        w.look(&me.with_file_name("other").join(me.file_name().unwrap()), true);
        assert!(!w.bar_runs());
        w.look(&me, true);
        assert!(w.bar_runs() && w.crashes() == 0);
    }
}
