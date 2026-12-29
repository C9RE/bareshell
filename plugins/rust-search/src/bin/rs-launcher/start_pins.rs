//! "Add to Start" in the menu of a search result.
use std::fs;

/// topbar's Start list: one path per line, and `[Name]` before the apps of a group, which are indented by two spaces (the
/// same file topbar reads when its Start panel opens, see its `start_pins`).
pub(crate) fn start_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-start.txt")
}

fn same_pin(line: &str, path: &str) -> bool {
    line.trim_start_matches('\u{feff}').trim().to_lowercase() == path.trim().to_lowercase()
}

pub(crate) fn start_pinned(p: &str) -> bool {
    fs::read_to_string(start_file()).is_ok_and(|s| s.lines().any(|l| same_pin(l, p)))
}

/// The Start list with `path` added at the end, or taken out wherever it is.
fn toggled(list: &str, path: &str) -> String {
    let mut lines: Vec<&str> = list.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).collect();
    let before = lines.len();
    lines.retain(|l| !same_pin(l, path));
    if lines.len() == before {
        lines.push(path);
        return lines.join("\n");
    }
    let member = |i: usize| lines.get(i).is_some_and(|l| l.starts_with([' ', '\t']));
    let mut out = vec![];
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with('[') && line.trim_end().ends_with(']') && !(member(i + 1) && member(i + 2)) {
            continue; // the group has one app left, which is a pin of its own then, or none
        }
        let alone = member(i) && !member(i + 1) && (i == 0 || !member(i - 1));
        out.push(if alone { line.trim() } else { line });
    }
    out.join("\n")
}

pub(crate) fn start_toggle(p: &str) {
    // unreadable: a list with this one app would replace all pins
    let Ok(list) = winrust_common::style::read_or_missing(&start_file()) else { return };
    let _ = winrust_common::style::write_atomic_bytes(&start_file(), toggled(&list, p).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::{same_pin, toggled};

    const LIST: &str = "C:\\a.lnk\n[Tools]\n  C:\\b.lnk\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk";

    #[test]
    fn a_pin_inside_a_group_is_found_and_taken_out() {
        assert!(LIST.lines().any(|l| same_pin(l, r"c:\B.lnk")));
        assert_eq!(toggled(LIST, r"c:\B.lnk"), "C:\\a.lnk\n[Tools]\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk");
        assert_eq!(toggled(LIST, r"C:\a.lnk"), "[Tools]\n  C:\\b.lnk\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk");
        assert_eq!(toggled(LIST, r"C:\new.lnk"), format!("{LIST}\nC:\\new.lnk"));
    }

    #[test]
    fn a_group_with_one_app_left_becomes_a_plain_pin() {
        let two = "[Tools]\r\n  C:\\b.lnk\r\n  C:\\c.lnk\r\nC:\\e.lnk\r\n";
        assert_eq!(toggled(two, r"C:\b.lnk"), "C:\\c.lnk\nC:\\e.lnk");
        assert_eq!(toggled("[Tools]\n  C:\\b.lnk", r"C:\b.lnk"), "");
        assert_eq!(toggled("[One]\n  C:\\b.lnk\n  C:\\c.lnk\n[Two]\n  C:\\f.lnk\n  C:\\g.lnk", r"C:\g.lnk"), "[One]\n  C:\\b.lnk\n  C:\\c.lnk\nC:\\f.lnk");
    }

    #[test]
    fn a_byte_order_mark_and_other_letters_do_not_hide_a_pin() {
        assert!(same_pin("\u{feff}C:\\a.lnk", r"C:\a.lnk") && same_pin(r"  C:\ИГРА.lnk", r"C:\игра.lnk"));
        assert_eq!(toggled("\u{feff}C:\\a.lnk\nC:\\e.lnk", r"C:\a.lnk"), "C:\\e.lnk");
        assert_eq!(toggled("", r"C:\a.lnk"), r"C:\a.lnk");
    }
}
