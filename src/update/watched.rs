//! Watches the programs of a new version and counts their crashes (probation.rs says what follows). Also a test target.
use std::{collections::HashMap, os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle}, path::{Path, PathBuf}, process::Child, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::HANDLE, System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject}};
use winrust_common::proc;

pub(crate) const BAR: usize = 0;
/// rs-shell.exe: it starts the bar and the desktop again.
pub(crate) const KEEPER: usize = 1;
/// So many crashes while a new version is watched, and the one before it comes back.
const TOO_MANY: u32 = 3;

/// An error code of Windows' as the exit code: a panic (0xC0000409), an access violation, a missing DLL. So closing a
/// program, ending it in Task Manager or shutting the PC down never counts, nor do the two codes a program gets while the
/// session ends.
pub(crate) fn crashed(code: u32) -> bool {
    const CONTROL_C_EXIT: u32 = 0xC000_013A;
    const DLL_INIT_FAILED: u32 = 0xC000_0142;
    code >= 0xC000_0000 && code != CONTROL_C_EXIT && code != DLL_INIT_FAILED
}

/// `topbar.exe` with arguments is a helper of a moment (`--restore`), not the bar.
fn is_bar(command_line: &str) -> bool {
    command_line.trim_end().trim_end_matches('"').to_lowercase().ends_with("topbar.exe")
}

/// What runs from `path` now. A copy an update has renamed is not this version's.
pub(crate) fn running(path: &Path, bar: bool) -> Vec<u32> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let path = path.to_string_lossy().to_lowercase();
    proc::pids(&name).into_iter()
        .filter(|&pid| proc::exe_path(pid).is_some_and(|p| p.to_lowercase() == path) && (!bar || proc::cmdline(pid).is_none_or(|c| is_bar(&c))))
        .collect()
}

/// The programs that must not crash, open since they were first seen: a held handle keeps the exit code.
#[derive(Default)]
struct Watched { open: HashMap<u32, (OwnedHandle, usize)>, ended: [Option<u32>; 3] }

impl Watched {
    fn look(&mut self, path: &Path, which: usize) {
        for pid in running(path, which == BAR) {
            if self.open.contains_key(&pid) { continue; }
            let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
            if !h.is_null() {
                self.open.insert(pid, (unsafe { OwnedHandle::from_raw_handle(h.cast()) }, which));
            }
        }
    }

    /// How many of them have crashed since the last look.
    fn crashes(&mut self) -> u32 {
        let mut n = 0;
        let ended = &mut self.ended;
        self.open.retain(|_, (h, which)| {
            let h = h.as_raw_handle() as HANDLE;
            if unsafe { WaitForSingleObject(h, 0) } != 0 {
                return true; // still running
            }
            let mut code = 0;
            if unsafe { GetExitCodeProcess(h, &mut code) } != 0 {
                n += u32::from(crashed(code));
                ended[*which] = Some(code);
            }
            false
        });
        n
    }

    fn up(&self, which: usize) -> bool {
        self.open.values().any(|(_, w)| *w == which)
    }
}

pub(crate) struct Watch<'a> {
    /// The bar, the keeper and the desktop.
    pub exes: [PathBuf; 3],
    /// Whether the version is still the one on probation.
    pub ours: &'a dyn Fn() -> bool,
    /// Starts the bar or the keeper; the process when it is a child of this one.
    pub start: &'a dyn Fn(usize) -> std::io::Result<Option<Child>>,
    pub log: &'a dyn Fn(&str),
    /// How long it has to go well, counted again after every crash.
    pub time: Duration,
    /// The keeper starts a dead bar again within a few seconds; after this long nobody will.
    pub patience: Duration,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Outcome { Passed, Crashing, NotOurs }

impl Watch<'_> {
    pub(crate) fn run(&self) -> Outcome {
        let (mut seen, mut crashes) = (Watched::default(), 0);
        let now = Instant::now();
        let (mut until, mut last_up, mut closely) = (now + self.time, [now; 2], now);
        while Instant::now() < until {
            if !(self.ours)() {
                return Outcome::NotOurs; // updated again, removed, or somebody went back by hand
            }
            self.exes.iter().enumerate().for_each(|(i, p)| seen.look(p, i));
            let n = seen.crashes();
            if n > 0 {
                crashes += n;
                (self.log)(&format!("a crash after the update ({crashes} of {TOO_MANY})"));
                until = Instant::now() + self.time;
            }
            if crashes >= TOO_MANY {
                return Outcome::Crashing;
            }
            for i in [BAR, KEEPER] {
                if seen.up(i) {
                    last_up[i] = Instant::now();
                    continue;
                }
                // nobody closed it. The bar asked for this probation, so it has to run even when it was never seen
                let died = seen.ended[i].map_or(i == BAR, crashed);
                if !died || last_up[i].elapsed() < self.patience || !self.exes[i].is_file() {
                    continue;
                }
                last_up[i] = Instant::now();
                closely = last_up[i] + Duration::from_secs(3); // one that dies at once has to be seen
                match (self.start)(i) {
                    Ok(Some(c)) => { seen.open.insert(c.id(), (c.into(), i)); }
                    Ok(None) => {}
                    Err(e) => { (self.log)(&format!("{}: {e}", self.exes[i].display())); seen.ended[i] = Some(1); } // an antivirus: guard.rs
                }
            }
            std::thread::sleep(Duration::from_millis(if Instant::now() < closely { 50 } else { 1000 }));
        }
        Outcome::Passed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, process::{Command, Stdio}};

    const DIE: &str = "WINRUST_TEST_DIE";

    #[test]
    fn only_a_crash_is_a_crash() {
        for code in [0xC000_0409, 0xC000_0005, 0xC000_0135, 0xC000_00FD, 0xE06D_7363] {
            assert!(crashed(code), "{code:#x}");
        }
        // closed, ended by Task Manager or taskkill, the end of the session
        for code in [0, 1, 2, 0x4001_0004, 0xC000_013A, 0xC000_0142] {
            assert!(!crashed(code), "{code:#x}");
        }
    }

    #[test]
    fn a_helper_is_not_the_bar() {
        assert!(is_bar(r#""C:\Program Files\topbar\topbar.exe""#) && is_bar(r"C:\Program Files\topbar\TopBar.exe "));
        assert!(!is_bar(r#""C:\Program Files\topbar\topbar.exe" --restore"#));
    }

    /// This test program under the bar's name: started without arguments it runs this test too, and ends as DIE says.
    #[test]
    fn a_pretend_bar_dies() {
        match std::env::var(DIE).as_deref() {
            Ok("crash") => std::process::abort(),
            Ok("close") => std::process::exit(0),
            Ok("stay") => { std::thread::sleep(Duration::from_secs(20)); std::process::exit(0) }
            _ => {}
        }
    }

    /// Runs a watch over a pretend bar that ends in that way every time. How it went, and how often the bar was started.
    fn watch(name: &str, die: &str, first: bool) -> (Outcome, u32) {
        let dir = std::env::temp_dir().join(format!("winrust-watched-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bar = dir.join("topbar.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &bar).unwrap();
        let started = Cell::new(0);
        let start = || Command::new(&bar).env(DIE, die).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let mut own = first.then(|| start().unwrap());
        let r = Watch {
            exes: [bar.clone(), dir.join("rs-shell.exe"), dir.join("rust-explorer.exe")],
            ours: &|| true,
            start: &|_| { started.set(started.get() + 1); start().map(Some) },
            log: &|_| {},
            time: Duration::from_secs(6),
            patience: Duration::from_millis(500),
        }.run();
        for pid in running(&bar, false) { proc::kill(pid); }
        if let Some(c) = &mut own { let _ = c.wait(); }
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&dir);
        (r, started.get())
    }

    #[test]
    fn a_bar_that_crashes_every_time_is_given_up_after_three() {
        if std::env::var_os(DIE).is_some() { return; }
        assert_eq!(watch("crash", "crash", false), (Outcome::Crashing, 3));
    }

    #[test]
    fn a_bar_that_was_closed_stays_closed_and_the_version_passes() {
        if std::env::var_os(DIE).is_some() { return; }
        assert_eq!(watch("close", "close", false), (Outcome::Passed, 1));
    }

    #[test]
    fn a_bar_that_runs_is_left_alone() {
        if std::env::var_os(DIE).is_some() { return; }
        assert_eq!(watch("stay", "stay", true), (Outcome::Passed, 0));
    }
}
