//! Whose WinRust this is and where it lives on the web: what the About pages show and open.
use crate::{install, launch, store, t};

/// Our fork on GitHub.
pub const REPO: &str = "C9RE/winrust-without-the-shit";
/// The project it is built from.
pub const ORIGINAL_REPO: &str = "HuhDept/WinRust";

/// The official release this build is made from, e.g. `0.8.9`.
pub fn based_on() -> &'static str {
    include_str!("../../BASED_ON").trim()
}

/// A page about the project that a click opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link { Home, News, Report, Original }

impl Link {
    pub const ALL: [Link; 4] = [Link::Home, Link::News, Link::Report, Link::Original];

    pub fn label(self) -> &'static str {
        match self {
            Link::Home => "GitHub",
            Link::News => t!("Что нового", "What's new", ja: "新機能", pt: "Novidades", zh: "新功能", es: "Novedades", de: "Neuigkeiten", fr: "Nouveautés", tr: "Yenilikler", tw: "新功能", ko: "새로운 기능", uk: "Що нового"),
            Link::Report => t!("Сообщить о проблеме", "Report a problem", ja: "問題を報告", pt: "Relatar um problema", zh: "报告问题", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему"),
            Link::Original => t!("Исходный проект", "Original project", ja: "元のプロジェクト", pt: "Projeto original", zh: "原始项目", es: "Proyecto original", de: "Ursprüngliches Projekt", fr: "Projet d’origine", tr: "Özgün proje", tw: "原始專案", ko: "원본 프로젝트", uk: "Початковий проєкт"),
        }
    }

    /// What stands dim beside the label.
    pub fn hint(self) -> String {
        match self {
            Link::Home => REPO.into(),
            Link::Original => ORIGINAL_REPO.into(),
            Link::News | Link::Report => String::new(),
        }
    }

    pub fn url(self) -> String {
        match self {
            Link::Home => format!("https://github.com/{REPO}"),
            Link::News => format!("{}/latest", install::RELEASE_BASE),
            Link::Report => {
                let version = install::installed_version().unwrap_or_else(|| "unknown".into());
                store::issue_url(REPO, "", &store::issue_tool_body("Bug", "", &version, crate::windows_build(), None))
            }
            Link::Original => format!("https://github.com/{ORIGINAL_REPO}"),
        }
    }

    pub fn open(self) -> bool {
        open(&self.url())
    }
}

/// Opens a web page in the person's browser. The bar and the installer run elevated: from there the browser must not start
/// elevated too, and `explorer.exe <address>` would leave an Explorer process behind.
pub fn open(url: &str) -> bool {
    if !crate::proc::elevated() {
        return launch::url(url);
    }
    url.starts_with("https://") && launch::executable_args(launch::system_program("rundll32.exe").as_ref(), &["url.dll,FileProtocolHandler", url])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_pages_are_ours_and_the_original_is_credited() {
        for l in [Link::Home, Link::News, Link::Report] {
            assert!(l.url().starts_with("https://github.com/C9RE/winrust-without-the-shit"), "{l:?}");
        }
        assert_eq!(Link::Original.url(), "https://github.com/HuhDept/WinRust");
        assert!(based_on().split('.').all(|p| p.parse::<u32>().is_ok()));
    }
}
