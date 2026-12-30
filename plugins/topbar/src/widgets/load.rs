//! topbar: widgets: how busy the processor and the memory are.
use super::*;

static TIMES: Mutex<(u64, u64)> = Mutex::new((0, 0)); // (idle, total) processor time at the last look

/// Percent busy between two (idle, total) readings.
pub(super) fn busy(was: (u64, u64), now: (u64, u64)) -> u64 {
    let (idle, total) = (now.0.saturating_sub(was.0), now.1.saturating_sub(was.1));
    if total == 0 { 0 } else { (total.saturating_sub(idle) * 100 + total / 2) / total }
}

/// (idle, total) processor time so far.
pub(super) fn cpu_times() -> (u64, u64) {
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut t: [FILETIME; 3] = unsafe { zeroed() };
    let [idle, kernel, user] = &mut t;
    unsafe { GetSystemTimes(idle, kernel, user) };
    let n = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    (n(&t[0]), n(&t[1]) + n(&t[2])) // kernel time includes the idle time
}

fn memory() -> windows_sys::Win32::System::SystemInformation::MEMORYSTATUSEX {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    m
}

/// Percent of the physical memory in use.
pub(super) fn mem_load() -> u32 { memory().dwMemoryLoad }

/// Physical memory in GB: in use, and all of it.
pub(super) fn mem_gb() -> (f64, f64) {
    let m = memory();
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    (gb(m.ullTotalPhys.saturating_sub(m.ullAvailPhys)), gb(m.ullTotalPhys))
}

/// Percent of the processor in use since the last look.
pub(super) fn cpu_now() -> u8 {
    let now = cpu_times();
    busy(std::mem::replace(&mut *TIMES.lock().unwrap(), now), now) as u8
}
