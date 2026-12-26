//! Closes the explorer.exe processes Windows leaves behind. An app that opens a folder makes Windows start one
//! (`/factory,{...} -Embedding`); it stays after its window is gone and holds about 100 MB.
//! One is ended only after `IDLE` with no window, no work done and nothing of its own on the clipboard: files copied in it
//! could not be pasted once it is gone.
use std::{collections::HashMap, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HWND},
    System::{DataExchange::GetClipboardOwner, Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION}},
    UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
};
use winrust_common::proc;

const EVERY: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(180);

pub(crate) struct Leftovers { next: Instant, quiet: HashMap<u32, (u64, Instant)> }

impl Leftovers {
    pub(crate) fn new(now: Instant) -> Self {
        Self { next: now + EVERY, quiet: HashMap::new() }
    }

    /// Called often; looks once a minute. Returns how many were ended.
    pub(crate) fn tick(&mut self, now: Instant) -> usize {
        if now < self.next {
            return 0;
        }
        self.next = now + EVERY;
        let seen = proc::pids("explorer.exe").into_iter().filter(|&p| proc::is_folder_host(p)).map(|p| (p, if in_use(p) { None } else { cpu(p) })).collect::<Vec<_>>();
        self.idle(&seen, now).into_iter().filter(|&p| !in_use(p) && proc::kill_folder_host(p)).count()
    }

    /// `seen`: every folder host with the processor time it has used, None while it is in use.
    fn idle(&mut self, seen: &[(u32, Option<u64>)], now: Instant) -> Vec<u32> {
        self.quiet.retain(|p, _| seen.iter().any(|(s, c)| s == p && c.is_some()));
        let mut done = vec![];
        for &(pid, used) in seen {
            let Some(used) = used else { continue };
            let since = self.quiet.entry(pid).or_insert((used, now));
            if since.0 != used {
                *since = (used, now);
            } else if now.duration_since(since.1) >= IDLE {
                done.push(pid);
            }
        }
        done
    }
}

fn in_use(pid: u32) -> bool {
    unsafe extern "system" fn visit(h: HWND, pid: isize) -> i32 {
        (unsafe { IsWindowVisible(h) } == 0 || owner(h) != pid as u32) as i32 // 0 stops: it shows a window
    }
    unsafe { EnumWindows(Some(visit), pid as isize) == 0 || owner(GetClipboardOwner()) == pid }
}

fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    if !h.is_null() {
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
    }
    pid
}

/// Processor time used so far, in 100 ns. None: it cannot be read, so the process is left alone.
fn cpu(pid: u32) -> Option<u64> {
    let n = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut made, mut end, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
        let ok = GetProcessTimes(h, &mut made, &mut end, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        ok.then(|| n(kernel) + n(user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_that_stays_idle_long_enough_is_ended() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut l = Leftovers::new(t);
        assert!(l.idle(&[(7, Some(10)), (8, Some(5))], at(0)).is_empty());
        assert!(l.idle(&[(7, Some(10)), (8, Some(6))], at(60)).is_empty()); // 8 did something
        assert_eq!(l.idle(&[(7, Some(10)), (8, Some(6))], at(180)), [7]);
        assert_eq!(l.idle(&[(8, Some(6))], at(240)), [8]);
    }

    #[test]
    fn a_window_or_the_clipboard_starts_the_wait_again() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut l = Leftovers::new(t);
        l.idle(&[(7, Some(10))], at(0));
        assert!(l.idle(&[(7, None)], at(120)).is_empty());
        assert!(l.idle(&[(7, Some(10))], at(180)).is_empty());
        assert_eq!(l.idle(&[(7, Some(10))], at(360)), [7]);
    }
}
