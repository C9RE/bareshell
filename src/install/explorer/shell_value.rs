//! The sign-in shell a user got from `rs-shell --enable`.
use crate::*;

/// `rs-shell --enable` made our program somebody's shell: with its exe gone that user would sign in to an empty screen.
/// The value holds the full path of the copy that was run, so the name decides; another program's shell stays.
pub(super) fn clear_shell_values() {
    for user in i18n::reg::subkeys("HKU") {
        let key = format!(r"HKU\{user}\Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
        if i18n::reg::get_text(&key, "Shell").is_some_and(|v| v.trim().trim_matches('"').to_lowercase().ends_with(r"\rs-shell.exe")) {
            soft("Winlogon Shell", run("reg", &["delete", &key, "/v", "Shell", "/f"]));
        }
    }
}
