//! Mods: small text files in %APPDATA%\WinRust\mods\*.txt that add hotkeys, search-card commands and programs to start
//! at logon. `mods` in the search card opens the folder; a mod is added by putting its file there and removed by deleting it.
//!
//! ```text
//! # Quick terminal
//! hotkey Win+Shift+T = wt.exe
//! command Restart Wi-Fi = netsh interface set interface "Wi-Fi" disable
//! startup Clipboard tool = ditto.exe
//! ```
//!
//! rs-launcher reads them (with the user's own rights, never elevated) each time the card opens.
use std::path::PathBuf;

#[derive(Debug, PartialEq, Clone)]
pub enum Mod {
    /// RegisterHotKey modifiers (MOD_ALT 1, MOD_CONTROL 2, MOD_SHIFT 4, MOD_WIN 8), virtual key, command line.
    Hotkey { mods: u32, vk: u32, cmd: String },
    Command { name: String, cmd: String },
    /// Started once when the search card starts (at logon).
    Startup { name: String, cmd: String },
}

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"WinRust\mods"))
}

/// Every mod line of every file, files in name order. Bad lines are skipped.
pub fn load() -> Vec<Mod> {
    let Some(d) = dir() else { return vec![] };
    let mut files: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))).collect();
    files.sort();
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| parse(&t)).collect()
}

pub fn parse(text: &str) -> Vec<Mod> {
    text.lines().filter_map(line).collect()
}

fn line(l: &str) -> Option<Mod> {
    let l = l.trim().trim_start_matches('\u{FEFF}');
    let (kind, rest) = l.split_once(char::is_whitespace)?;
    let (what, cmd) = rest.split_once('=')?;
    let (what, cmd) = (what.trim(), cmd.trim());
    if cmd.is_empty() || what.is_empty() {
        return None;
    }
    match kind.to_ascii_lowercase().as_str() {
        "hotkey" => combo(what).map(|(mods, vk)| Mod::Hotkey { mods, vk, cmd: cmd.into() }),
        "command" => Some(Mod::Command { name: what.into(), cmd: cmd.into() }),
        "startup" => Some(Mod::Startup { name: what.into(), cmd: cmd.into() }),
        _ => None,
    }
}

/// "Win+Shift+T" → (MOD_WIN | MOD_SHIFT, 'T'). At least one modifier: a bare key would be taken from every app.
pub fn combo(s: &str) -> Option<(u32, u32)> {
    let sc = crate::shortcuts::Shortcut::parse(s, true)?;
    (sc.mods != 0 && !sc.is_none()).then_some((sc.mods, sc.vk))
}

pub const HOWTO: &str = "https://github.com/C9RE/bareshell/blob/clean/mods/README.md";

/// A text file over HTTPS with the curl.exe that ships with Windows 10 1803+ (no window, 15 s at most).
pub fn fetch(url: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\curl.exe");
    // -g: no {a,b} / [1-9] globbing; no redirects: both would reach hosts a mod did not declare
    let o = std::process::Command::new(curl).args(["-q", "-fsSLg", "--max-redirs", "0", "--max-time", "15", "--proto", "=https", url]).creation_flags(0x0800_0000).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub const WIDGETS_FILE: &str = "widgets.txt";
pub const MAX_WIDGETS: usize = 6;
pub const MAX_WIDGET_CHARS: usize = 40;

/// %LOCALAPPDATA%\WinRust\widgets.txt, shared between rs-launcher (writer) and topbar (reader).
pub fn widgets_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|a| PathBuf::from(a).join("WinRust").join(WIDGETS_FILE))
}

/// Keeps the first non-empty trimmed line of each item, capped to `MAX_WIDGET_CHARS` characters and `MAX_WIDGETS` entries.
pub fn format_widgets<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for item in items.into_iter().filter_map(|s| s.lines().map(str::trim).find(|l| !l.is_empty())).take(MAX_WIDGETS) {
        out.extend(item.chars().take(MAX_WIDGET_CHARS));
        out.push('\n');
    }
    out
}

/// Reads up to `MAX_WIDGETS` non-empty trimmed lines, each capped to `MAX_WIDGET_CHARS` characters.
pub fn parse_widgets(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| l.chars().take(MAX_WIDGET_CHARS).collect()).take(MAX_WIDGETS).collect()
}

pub fn write_widgets_in(dir: &std::path::Path, text: &str) -> std::io::Result<()> {
    crate::style::write_atomic(dir, WIDGETS_FILE, text)
}

pub fn write_widgets(text: &str) -> std::io::Result<()> {
    let f = widgets_file().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "LOCALAPPDATA"))?;
    let dir = f.parent().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, WIDGETS_FILE))?;
    write_widgets_in(dir, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let m = parse("# comment\nhotkey Win+Shift+T = wt.exe\ncommand Restart Wi-Fi = netsh a = b\nhotkey T = x\nbogus line\ncommand = x\nstartup Tool = t.exe\n");
        assert_eq!(
            m,
            vec![
                Mod::Hotkey { mods: 12, vk: b'T' as u32, cmd: "wt.exe".into() },
                Mod::Command { name: "Restart Wi-Fi".into(), cmd: "netsh a = b".into() },
                Mod::Startup { name: "Tool".into(), cmd: "t.exe".into() },
            ]
        );
    }

    #[test]
    fn widgets_format_and_parse_enforce_caps_and_skip_blanks() {
        let items = ["", "   ", "\n  first  \nsecond", "  CPU 5%  ", "line1\nline2", "3", "4", "5", "6", "7"];
        let formatted = format_widgets(items);
        let parsed = parse_widgets(&formatted);
        assert_eq!(parsed, vec!["first", "CPU 5%", "line1", "3", "4", "5"]);
        let long = "é".repeat(MAX_WIDGET_CHARS + 10);
        let capped = format_widgets([long.as_str()]);
        assert_eq!(parse_widgets(&capped)[0].chars().count(), MAX_WIDGET_CHARS);
    }

    #[test]
    fn widgets_are_written_atomically() {
        let d = std::env::temp_dir().join(format!("winrust-widgets-publish-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        write_widgets_in(&d, "CPU 5%\n").unwrap();
        write_widgets_in(&d, "RAM 40%\n").unwrap();
        assert_eq!(parse_widgets(&std::fs::read_to_string(d.join(WIDGETS_FILE)).unwrap()), vec!["RAM 40%"]);

        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        let _ = std::fs::remove_dir_all(&d);
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
    }

    #[test]
    fn combos() {
        assert_eq!(combo("Ctrl+Alt+F5"), Some((3, 0x74)));
        assert_eq!(combo("win+space"), Some((8, 0x20)));
        assert_eq!(combo("Win+A+B"), None);
        assert_eq!(combo("Q"), None);
    }
}
