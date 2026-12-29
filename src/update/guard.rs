//! Watches the programs for a few minutes after an update has restarted them. An antivirus may judge a new exe only once it
//! runs, and takes its sign-in task along: without this there would be no taskbar and no word about why.
use super::{kept_files as kept, *};
use std::{path::Path, time::{Duration, Instant}};

const WATCH: Duration = Duration::from_secs(180);

/// `rs-du.exe` belongs to the bar and to Task Manager: without it only the one that is installed is mended.
fn lost_files(p: &Plugin) -> Vec<&'static str> {
    plugin_files(p.name).into_iter().filter(|(n, path)| kept::lost(&home(), n, path) && (*n != "rs-du.exe" || (p.installed)())).map(|(n, _)| n).collect()
}

/// A program is gone since the last update and its old version is there to be put back.
pub(super) fn needed() -> bool {
    PLUGINS.iter().any(|p| !lost_files(p).is_empty())
}

pub(super) fn keep(name: &str, installed: &Path) {
    kept::keep(&home(), name, installed);
}

/// The component was removed or installed by hand: its kept files must not bring an old one back.
pub(crate) fn forget(plugin: &str) {
    kept::forget(&home(), plugin_files(plugin).into_iter().map(|(n, _)| n));
}

pub(super) fn tell(text: &str) -> Option<std::thread::JoinHandle<()>> {
    log(&format!("autoupdate: {text}"));
    save_state(None, text);
    let text = wide(text);
    (!i18n::install::is_fullscreen_or_busy()).then(|| std::thread::spawn(move || {
        unsafe { MessageBoxW(null_mut(), text.as_ptr(), wide("Bareshell").as_ptr(), MB_ICONWARNING) };
    }))
}

/// Installs the component again from the files kept before the update: that also makes its task again and starts it.
fn mend(p: &Plugin) -> Option<String> {
    let _lock = changing_components().ok()?;
    let gone = lost_files(p);
    let (inst, _) = p.actions.filter(|_| !gone.is_empty())?;
    let r = init().and_then(|_| {
        *PAYLOAD_FROM.lock().unwrap() = Some(kept::dir(&home()));
        let r = inst();
        *PAYLOAD_FROM.lock().unwrap() = None;
        r
    });
    forget(p.name);
    let gone = gone.join(", ");
    Some(match r {
        Ok(()) => format!("Your antivirus removed {gone} after the update. Bareshell put the previous version back. Update your antivirus before you update Bareshell again."),
        Err(e) => format!("Your antivirus removed {gone} after the update, and the previous version could not be put back: {e}"),
    })
}

/// `autoupdate guard`: started after a restart, or by the hourly check in the user's session.
pub(crate) fn guard() -> Result<String, String> {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let h = unsafe { CreateMutexW(null(), 0, wide(r"Local\WinRust-Guard").as_ptr()) }; // held while it watches
    if !h.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(String::new());
    }
    let (mut until, mut boxes) = (Instant::now() + WATCH, vec![]);
    let mut gave_back = false;
    loop {
        for p in PLUGINS {
            if !lost_files(p).is_empty() && let Some(text) = mend(p) {
                boxes.extend(tell(&text));
                until = Instant::now() + WATCH; // the old one is watched as well
            }
        }
        if !gave_back && bar_gone() && let Ok(_lock) = changing_components() && bar_gone() {
            gave_back = true;
            taskbar_back();
            boxes.extend(tell("Your antivirus removed the Bareshell taskbar, so the Windows taskbar is back. Update your antivirus, then install the taskbar again from Bareshell."));
        }
        if Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    unsafe { CloseHandle(h) }; // a box nobody answers must not keep the next guard away
    boxes.into_iter().for_each(|b| drop(b.join()));
    Ok(String::new())
}
