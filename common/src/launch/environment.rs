//! Programs started from the desktop and the search inherit our environment, and we run from sign-in on: an installer that
//! adds itself to PATH was not found by a new terminal until the next sign-in. Explorer reads the variables again when Windows
//! says they changed (WM_SETTINGCHANGE "Environment"), and so do we.
use std::{collections::BTreeMap, sync::Mutex};

type Vars = BTreeMap<String, String>;

/// Call on every WM_SETTINGCHANGE with its lParam.
///
/// # Safety
/// `lp` must be the lParam of a WM_SETTINGCHANGE: 0 or a UTF-16 string that ends with 0.
pub unsafe fn on_setting_change(lp: isize) {
    let named = lp != 0 && "Environment\0".encode_utf16().enumerate().all(|(i, c)| unsafe { *(lp as *const u16).add(i) } == c);
    if named && let Some(now) = user_block() {
        static LAST: Mutex<Option<Vars>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        for name in gone(last.as_ref(), &now) {
            unsafe { std::env::remove_var(name) };
        }
        for (name, value) in &now {
            unsafe { std::env::set_var(name, value) };
        }
        *last = Some(now);
    }
}

/// Variables that were in the last block and are not in this one. What the program was started with but no block ever had is
/// somebody's choice for this process and stays.
fn gone(last: Option<&Vars>, now: &Vars) -> Vec<String> {
    last.into_iter().flat_map(|l| l.keys()).filter(|k| !now.keys().any(|n| n.eq_ignore_ascii_case(k))).cloned().collect()
}

/// The environment Windows would give a new sign-in of this user.
fn user_block() -> Option<Vars> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
        System::{
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    unsafe {
        let mut tok = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut tok) == 0 {
            return None;
        }
        let mut block: *mut core::ffi::c_void = std::ptr::null_mut();
        let ok = CreateEnvironmentBlock(&mut block, tok, 0) != 0;
        CloseHandle(tok);
        if !ok || block.is_null() {
            return None;
        }
        let (mut p, mut vars) = (block as *const u16, Vars::new());
        while *p != 0 {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            if let Some((name, value)) = split(&String::from_utf16_lossy(std::slice::from_raw_parts(p, len))) {
                vars.insert(name, value);
            }
            p = p.add(len + 1);
        }
        DestroyEnvironmentBlock(block);
        Some(vars)
    }
}

/// `NAME=value`; the hidden `=C:=C:\folder` entries are not variables.
fn split(line: &str) -> Option<(String, String)> {
    line.split_once('=').filter(|(n, _)| !n.is_empty()).map(|(n, v)| (n.into(), v.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_variables_windows_removed_are_removed() {
        let vars = |names: &[&str]| names.iter().map(|n| (n.to_string(), "x".to_string())).collect::<Vars>();
        assert_eq!(gone(None, &vars(&["Path"])), Vec::<String>::new(), "the first time nothing is known to be gone");
        assert_eq!(gone(Some(&vars(&["Path", "JAVA_HOME"])), &vars(&["PATH"])), ["JAVA_HOME"]);
    }

    #[test]
    fn a_line_of_the_block_is_a_name_and_a_value() {
        assert_eq!(split("Path=C:\\a;C:\\b=c"), Some(("Path".into(), "C:\\a;C:\\b=c".into())));
        assert_eq!(split("=C:=C:\\Users"), None);
    }

    #[test]
    fn this_users_block_has_the_windows_folder() {
        assert!(user_block().unwrap().keys().any(|k| k.eq_ignore_ascii_case("SystemRoot")));
    }
}
