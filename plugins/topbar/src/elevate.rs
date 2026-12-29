//! "Run as administrator" from the bar. The bar runs elevated, so its own `runas` shows no UAC prompt, and a program planted
//! behind a user-writable shortcut would get admin rights silently. A copy of the bar with the desktop user's token asks
//! instead (`topbar --runas <file> <args>`): Windows then always shows the prompt. The "Run" box works the same way.
use super::*;

const FLAG: &str = "--runas";
const RUN_BOX: &str = "--runbox";

/// Runs `file` (a path, or the `shell:` address of a Store app) with the command line `args` as administrator, after the UAC
/// prompt.
pub(crate) unsafe fn runas(file: &str, args: &str) {
    AllowSetForegroundWindow(u32::MAX); // else the prompt only flashes behind other windows
    if !winrust_common::proc::elevated() || no_uac() {
        return ask(file, args);
    }
    // No other way than the desktop user's token: nothing starting is better than starting without a prompt, or without
    // the rights that were asked for (what `runas /trustlevel` gives, see `run_child`).
    if winrust_common::launch::has_session_user_token() && let Ok(me) = std::env::current_exe() {
        winrust_common::launch::executable_args(&me, &[FLAG, file, args]);
    }
}

/// The Windows "Run" box in a copy with the desktop user's rights: what is typed into the bar's own box would start as
/// administrator without a prompt. false = the bar may show it itself, as it has no more rights than the user's programs.
pub(crate) unsafe fn run_box() -> bool {
    if !winrust_common::proc::elevated() || no_uac() {
        return false;
    }
    AllowSetForegroundWindow(u32::MAX);
    if winrust_common::launch::has_session_user_token() && let Ok(me) = std::env::current_exe() {
        winrust_common::launch::executable_args(&me, &[RUN_BOX]);
    }
    true
}

/// UAC is off, or this is the built-in Administrator: every program of the user has admin rights and nothing ever asks.
fn no_uac() -> bool {
    use windows_sys::Win32::{
        Security::{GetTokenInformation, TOKEN_QUERY, TokenElevationType, TokenElevationTypeDefault},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let (mut token, mut kind, mut n) = (null_mut(), 0i32, 0u32);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let ok = GetTokenInformation(token, TokenElevationType, &mut kind as *mut _ as _, size_of::<i32>() as u32, &mut n);
        CloseHandle(token);
        ok != 0 && kind == TokenElevationTypeDefault && !winrust_common::launch::has_session_user_token()
    }
}

unsafe fn ask(file: &str, args: &str) {
    if file.starts_with("shell:") {
        return fly::Launcher::invoke_packaged(file); // a Store app has no file to run: its shell item's own verb
    }
    let (verb, file, args) = (wide("runas"), wide(file), wide(args));
    let mut i: SHELLEXECUTEINFOW = zeroed();
    i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    i.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI; // NOASYNC: the copy ends right after
    i.lpVerb = verb.as_ptr();
    i.lpFile = file.as_ptr();
    i.lpParameters = args.as_ptr();
    i.nShow = SW_SHOWNORMAL;
    ShellExecuteExW(&mut i);
}

fn parse(mut argv: impl Iterator<Item = std::ffi::OsString>) -> Option<(String, String)> {
    if argv.next()? != FLAG {
        return None;
    }
    let file = argv.next()?.into_string().ok()?;
    Some((file, argv.next().unwrap_or_default().into_string().ok()?))
}

/// The copy's side: false when this process was not started for it.
pub(crate) fn run_child() -> bool {
    if std::env::args_os().nth(1).is_some_and(|a| a == RUN_BOX) {
        if !winrust_common::proc::elevated() {
            use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
            unsafe {
                SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                crate::run::show_run_dialog();
            }
            thread::sleep(std::time::Duration::from_secs(2)); // the shell may still be starting the program on its own thread
        }
        return true;
    }
    if std::env::args_os().nth(1).is_none_or(|a| a != FLAG) {
        return false;
    }
    // An elevated copy would pass without a prompt, and the "basic user" token (it counts as elevated too) would start the
    // program without admin rights
    if let Some((file, args)) = parse(std::env::args_os().skip(1)) && !winrust_common::proc::elevated() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            AllowSetForegroundWindow(u32::MAX);
            ask(&file, &args);
        }
    }
    true
}

#[test]
fn the_copy_reads_back_what_the_bar_asked_for() {
    let argv = |v: &[&str]| parse(v.iter().map(std::ffi::OsString::from));
    assert_eq!(argv(&["--runas", r"C:\a b\x.exe", r#"-p "a b""#]), Some((r"C:\a b\x.exe".into(), r#"-p "a b""#.into())));
    assert_eq!(argv(&["--runas", "x.exe"]), Some(("x.exe".into(), String::new())));
    assert_eq!(argv(&["--runas"]), None);
    assert_eq!(argv(&["--shot", "x.exe"]), None);
}
