//! Our own entries in the Start menu folder: what they used to be called, and what else finds them in search.

/// (old name, name now) without `.lnk`. 1.1.0 dropped the WinRust names; 1.4.3 left two entries: Bareshell opens
/// Settings and Shortcuts as well.
pub const RENAMED: [(&str, &str); 8] = [
    ("WinRust Settings", BARESHELL),
    ("WinRust Shortcuts", BARESHELL),
    ("Bareshell Settings", BARESHELL),
    ("Bareshell Shortcuts", BARESHELL),
    ("WinRust Disk", DISK),
    ("Bareshell Disk", DISK),
    ("WinRust Explorer", "Bareshell Explorer"),
    ("WinRust Updater", "Bareshell Updater"),
];

pub const BARESHELL: &str = "Bareshell";
pub const DISK: &str = "Disk space";

/// What `new` was called before.
pub fn old_names(new: &str) -> impl Iterator<Item = &'static str> {
    RENAMED.iter().filter(move |(_, n)| *n == new).map(|(o, _)| *o)
}

/// A list of pinned paths with our own renamed shortcuts under their new names, so an older pin still opens.
pub fn follow(text: String) -> String {
    if ![r"\Programs\WinRust ", r"\Programs\Bareshell "].iter().any(|p| text.contains(p)) {
        return text;
    }
    RENAMED.iter().fold(text, |s, (o, n)| s.replace(&format!(r"\Programs\{o}.lnk"), &format!(r"\Programs\{n}.lnk")))
}

/// Other words that find the Start entry `row`, in lower case: what it opens, and its old name.
pub fn also(row: &str) -> Vec<&'static str> {
    let is = |name: &str| {
        let tail = format!(r"\start menu\programs\{name}.lnk");
        row.len().checked_sub(tail.len()).and_then(|at| row.get(at..)).is_some_and(|t| t.eq_ignore_ascii_case(&tail))
    };
    if is(BARESHELL) {
        vec![
            "bareshell settings",
            "bareshell shortcuts",
            crate::t!("настройки", "settings", ja: "設定", pt: "configurações", zh: "设置", es: "configuración", de: "einstellungen", fr: "paramètres", tr: "ayarlar", tw: "設定", ko: "설정", uk: "налаштування"),
            crate::t!("горячие клавиши", "shortcuts", ja: "ショートカット", pt: "atalhos", zh: "快捷键", es: "atajos", de: "tastenkürzel", fr: "raccourcis", tr: "kısayollar", tw: "快速鍵", ko: "단축키", uk: "гарячі клавіші"),
        ]
    } else if is(DISK) {
        vec!["bareshell disk", crate::t!("место на диске", "disk space", ja: "ディスク容量", pt: "espaço em disco", zh: "磁盘空间", es: "espacio en disco", de: "speicherplatz", fr: "espace disque", tr: "disk alanı", tw: "磁碟空間", ko: "디스크 공간", uk: "місце на диску")]
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_follow_our_own_shortcuts_only() {
        let start = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs";
        let old = format!("{start}\\WinRust Settings.lnk\n{start}\\Bareshell Disk.lnk\n{start}\\WinRust Notepad.lnk\nC:\\Me\\WinRust Settings.lnk");
        let new = format!("{start}\\Bareshell.lnk\n{start}\\Disk space.lnk\n{start}\\WinRust Notepad.lnk\nC:\\Me\\WinRust Settings.lnk");
        assert_eq!(follow(old), new);
        assert_eq!(follow(new.clone()), new);
        assert_eq!(follow(format!("{start}\\Bareshell Shortcuts.lnk")), format!("{start}\\Bareshell.lnk"));
        assert_eq!(old_names(DISK).collect::<Vec<_>>(), ["WinRust Disk", "Bareshell Disk"]);
        assert_eq!(old_names("Task manager").count(), 0);
    }

    #[test]
    fn only_our_own_entries_have_other_words() {
        assert!(also(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Bareshell.lnk").contains(&"bareshell settings"));
        assert!(also(r"C:\PROGRAMDATA\Microsoft\Windows\Start Menu\Programs\DISK SPACE.LNK").contains(&"bareshell disk"));
        for other in [r"C:\Me\Bareshell.lnk", r"C:\x\Start Menu\Programs\Tools\Bareshell.lnk", r"C:\x\Start Menu\Programs\é.lnk", "", "é"] {
            assert!(also(other).is_empty(), "{other}");
        }
    }
}
