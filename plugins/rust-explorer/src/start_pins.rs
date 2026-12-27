//! "Pin to Start" in the file menu: the bar's own list, `%APPDATA%\topbar-start.txt`, which it reads again each time Start
//! opens. One path per line; a `[Group]` line holds the indented paths below it (topbar's `start_pins::PinLayout`, which
//! also dissolves a group left with one app or none).

use std::path::{Path, PathBuf};
use winrust_common::t;

pub(crate) fn label(path: &Path) -> &'static str {
    if is_pinned(path) {
        t!("Открепить от меню «Пуск»", "Unpin from Start", ja: "スタートからピン留めを解除", pt: "Desafixar do Iniciar", zh: "从开始菜单取消固定", es: "Desanclar de Inicio", de: "Vom Start lösen", fr: "Désépingler de Démarrer", tr: "Başlat'tan kaldır", tw: "從開始功能表取消釘選", uk: "Відкріпити від «Пуску»")
    } else {
        t!("Закрепить в меню «Пуск»", "Pin to Start", ja: "スタートにピン留め", pt: "Fixar no Iniciar", zh: "固定到开始菜单", es: "Anclar a Inicio", de: "An Start anheften", fr: "Épingler à Démarrer", tr: "Başlat'a sabitle", tw: "釘選到開始功能表", uk: "Закріпити в «Пуску»")
    }
}

/// Start holds programs and shortcuts.
pub(crate) fn can_pin(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("exe")) && path.is_file()
}

fn is_pinned(path: &Path) -> bool {
    load().is_ok_and(|text| text.lines().any(|line| is_pin(line, &path.to_string_lossy())))
}

/// Pins `path`, or takes it off when it is there.
pub(crate) fn toggle(path: &Path) -> std::io::Result<()> {
    let text = toggled(&load()?, &path.to_string_lossy());
    winrust_common::style::write_atomic_bytes(&file()?, text.as_bytes())
}

fn file() -> std::io::Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA is not available"))?;
    Ok(PathBuf::from(appdata).join("topbar-start.txt"))
}

/// An unreadable list is an error: saving over it would lose the pins.
fn load() -> std::io::Result<String> {
    match std::fs::read_to_string(file()?) {
        Ok(text) => Ok(winrust_common::names::follow(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

fn is_pin(line: &str, path: &str) -> bool {
    line.trim().to_lowercase() == path.trim().to_lowercase()
}

fn toggled(text: &str, path: &str) -> String {
    let mut lines: Vec<&str> = text.lines().filter(|line| !is_pin(line, path)).collect();
    if lines.len() == text.lines().count() { lines.push(path); }
    lines.join("\n")
}

#[test]
fn pinning_keeps_the_other_pins_and_their_groups() {
    let text = "A.lnk\n[Dev]\n  B.lnk\n  C.lnk";
    let pinned = toggled(text, r"C:\work\new.lnk");
    assert_eq!(pinned, format!("{text}\n{}", r"C:\work\new.lnk")); // not indented: outside the group
    assert_eq!(toggled(&pinned, r"c:\WORK\New.lnk"), text);
    assert_eq!(toggled(text, "b.lnk"), "A.lnk\n[Dev]\n  C.lnk");
    assert_eq!(toggled("", "A.lnk"), "A.lnk");
    assert_eq!(toggled("A.lnk", "A.lnk"), "");
}
