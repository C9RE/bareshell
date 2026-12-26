//! The Start menu entries that were called WinRust before 1.1.0, and what they are called now.

/// (old name, new name) of our own shortcuts in the Start menu folder, without `.lnk`.
pub const RENAMED: [(&str, &str); 5] = [
    ("WinRust Settings", "Bareshell Settings"),
    ("WinRust Shortcuts", "Bareshell Shortcuts"),
    ("WinRust Explorer", "Bareshell Explorer"),
    ("WinRust Disk", "Bareshell Disk"),
    ("WinRust Updater", "Bareshell Updater"),
];

/// What `new` was called before the rename.
pub fn old_name(new: &str) -> Option<&'static str> {
    RENAMED.iter().find(|(_, n)| *n == new).map(|(o, _)| *o)
}

/// A list of pinned paths with our own renamed shortcuts under their new names, so a pin made before 1.1.0 still opens.
pub fn follow(text: String) -> String {
    if !text.contains(r"\Programs\WinRust ") {
        return text;
    }
    RENAMED.iter().fold(text, |s, (o, n)| s.replace(&format!(r"\Programs\{o}.lnk"), &format!(r"\Programs\{n}.lnk")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_follow_our_own_shortcuts_only() {
        let start = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs";
        let old = format!("{start}\\WinRust Settings.lnk\n{start}\\WinRust Notepad.lnk\nC:\\Me\\WinRust Settings.lnk");
        let new = format!("{start}\\Bareshell Settings.lnk\n{start}\\WinRust Notepad.lnk\nC:\\Me\\WinRust Settings.lnk");
        assert_eq!(follow(old), new);
        assert_eq!(follow(new.clone()), new);
        assert_eq!(old_name("Bareshell Disk"), Some("WinRust Disk"));
        assert_eq!(old_name("Task manager"), None);
    }
}
