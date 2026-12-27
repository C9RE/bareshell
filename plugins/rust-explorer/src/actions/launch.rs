//! Opening a file through the Windows shell from a short-lived worker thread (upstream #3710, #3728).

use super::*;
use windows_sys::Win32::Foundation::{ERROR_CANCELLED, GetLastError};
use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};

/// Pairs `CoInitializeEx(COINIT_APARTMENTTHREADED)` with `CoUninitialize` when the worker ends.
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn init_sta() -> Self {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 { unsafe { windows::Win32::System::Com::CoUninitialize() } }
    }
}

/// Trying "open": the launch finishes before the thread ends, and a type without that verb shows no error of its own.
const OPEN_FLAGS: u32 = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;

/// The default verb, last: with its error or its "How do you want to open this file?". Without arguments it resolves the
/// way a double-click in Explorer does (shell namespace and DelegateExecute handlers).
const fn default_flags(has_args: bool) -> u32 {
    if has_args { SEE_MASK_NOASYNC } else { SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC }
}

/// Whether to run the default verb after "open" gave `ok`, with the thread's last `error`.
fn try_default_verb(ok: bool, error: u32) -> bool {
    !ok && error != ERROR_CANCELLED // declined UAC prompt: no means no
}

unsafe fn exec(hw: HWND, verb: Option<&[u16]>, file: &[u16], args: Option<&[u16]>, dir: Option<&[u16]>, flags: u32) -> (bool, u32) {
    let p = |s: Option<&[u16]>| s.map_or(ptr::null(), |s| s.as_ptr());
    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = flags;
        sei.hwnd = hw;
        sei.lpVerb = p(verb);
        sei.lpFile = file.as_ptr();
        sei.lpParameters = p(args);
        sei.lpDirectory = p(dir);
        sei.nShow = SW_SHOWNORMAL;
        let ok = ShellExecuteExW(&mut sei) != 0;
        (ok, if ok { 0 } else { GetLastError() })
    }
}

/// Opens `path` ("open", or the default verb of a type that has none) in its own folder, on the caller's worker thread.
pub(crate) unsafe fn launch(hw: HWND, path: &Path, args: Option<&str>) {
    use std::os::windows::ffi::OsStrExt;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    // like Explorer: the program starts in the file's folder (games look for files next to it)
    let (file, args, dir) = (wide(path.as_os_str()), args.map(w), path.parent().map(|d| wide(d.as_os_str())));
    let run = |verb: Option<&[u16]>, flags| unsafe { exec(hw, verb, &file, args.as_deref(), dir.as_deref(), flags) };
    let (ok, error) = run(Some(&w("open")), OPEN_FLAGS);
    if try_default_verb(ok, error) { run(None, default_flags(args.is_some())); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_NO_ASSOCIATION;

    #[test]
    fn a_declined_uac_prompt_is_not_asked_again() {
        assert!(!try_default_verb(false, ERROR_CANCELLED)); // the user said no
        assert!(try_default_verb(false, ERROR_NO_ASSOCIATION)); // the type has no "open"
        assert!(!try_default_verb(true, ERROR_NO_ASSOCIATION)); // it started
    }

    #[test]
    fn a_worker_waits_for_the_launch_and_only_the_last_try_shows_errors() {
        assert_eq!(OPEN_FLAGS, SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI);
        for has_args in [false, true] {
            let flags = default_flags(has_args);
            assert!(flags & SEE_MASK_NOASYNC != 0 && flags & SEE_MASK_FLAG_NO_UI == 0);
            assert_eq!(flags & SEE_MASK_INVOKEIDLIST != 0, !has_args);
        }
    }
}
