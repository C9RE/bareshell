//! Reports of a problem: pre-filled GitHub issue addresses and the private security page.
use std::fmt::Write as _;

/// Build a pre-filled GitHub issue URL. `repo` is like "owner/name".
pub fn issue_url(repo: &str, title: &str, body: &str) -> String {
    let mut s = format!("https://github.com/{repo}/issues/new?");
    let _ = write!(s, "title={}", url_encode(title));
    let _ = write!(s, "&body={}", url_encode(body));
    s
}

/// A small percent-encoder for query values (ASCII-safe).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{:02X}", b);
            }
        }
    }
    out
}

/// Open a URL in the default browser. Returns true on success.
pub fn open_in_browser(url: &str) -> bool {
    crate::launch::url(url)
}

/// Build the body for the issue tool: type, description, version info, optional logs.
pub fn issue_tool_body(kind: &str, description: &str, version: &str, win_build: u32, logs: Option<&str>) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Type: {kind}");
    let _ = writeln!(s);
    let _ = writeln!(s, "{description}");
    let _ = writeln!(s);
    let _ = writeln!(s, "---");
    let _ = writeln!(s, "Bareshell: {version}");
    let _ = writeln!(s, "Windows build: {win_build}");
    if let Some(l) = logs {
        if !l.trim().is_empty() {
            let _ = writeln!(s);
            let _ = writeln!(s, "<details><summary>Logs</summary>");
            let _ = writeln!(s, "```text");
            let _ = writeln!(s, "{l}");
            let _ = writeln!(s, "```");
            let _ = writeln!(s, "</details>");
        }
    }
    s
}

/// Security reports go to the private advisory page, not a public issue.
pub fn advisory_url(repo: &str) -> String {
    format!("https://github.com/{repo}/security/advisories/new")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_and_issue() {
        let u = issue_url("o/r", "hi there", "line1\nline2");
        assert!(u.starts_with("https://github.com/o/r/issues/new?"));
        assert!(u.contains("title=hi+there"));
    }

    #[test]
    fn issue_tool_body_includes_versions() {
        let b = issue_tool_body("Bug", "it broke", "0.8.8", 22000, Some("log line"));
        assert!(b.contains("Type: Bug"));
        assert!(b.contains("Bareshell: 0.8.8"));
        assert!(b.contains("Windows build: 22000"));
        assert!(b.contains("log line"));
    }

    #[test]
    fn advisory_url_is_private() {
        assert_eq!(advisory_url("o/r"), "https://github.com/o/r/security/advisories/new");
    }
}
