//! Whose version of WinRust this is and where it lives on the web: what the About pages show and open.
use crate::{install, launch, store, t};

/// What our version is called, and the line that goes with it.
pub const NAME: &str = "Bareshell";
pub const TAGLINE: &str = "WinRust without the shit.";
pub const SITE: &str = "bareshell.app";
/// Our fork on GitHub.
pub const REPO: &str = "C9RE/bareshell";
/// The project it is built from.
pub const ORIGINAL_REPO: &str = "HuhDept/WinRust";

/// The official release this build is made from, e.g. `0.8.9`.
pub fn based_on() -> &'static str {
    include_str!("../../BASED_ON").trim()
}

/// A page about the project that a click opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link { Site, Home, News, Report, Original }

impl Link {
    pub const ALL: [Link; 5] = [Link::Site, Link::Home, Link::News, Link::Report, Link::Original];

    pub fn label(self) -> &'static str {
        match self {
            Link::Site => t!("Сайт", "Website", ja: "ウェブサイト", pt: "Site", zh: "网站", es: "Sitio web", de: "Website", fr: "Site web", tr: "Web sitesi", tw: "網站", ko: "웹사이트", uk: "Сайт"),
            Link::Home => "GitHub",
            Link::News => t!("Что нового", "What's new", ja: "新機能", pt: "Novidades", zh: "新功能", es: "Novedades", de: "Neuigkeiten", fr: "Nouveautés", tr: "Yenilikler", tw: "新功能", ko: "새로운 기능", uk: "Що нового"),
            Link::Report => t!("Сообщить о проблеме", "Report a problem", ja: "問題を報告", pt: "Relatar um problema", zh: "报告问题", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему"),
            Link::Original => t!("Спасибо WinRust", "Thank you, WinRust", ja: "WinRust に感謝", pt: "Obrigado, WinRust", zh: "感谢 WinRust", es: "Gracias, WinRust", de: "Danke, WinRust", fr: "Merci, WinRust", tr: "Teşekkürler WinRust", tw: "感謝 WinRust", ko: "고마워요, WinRust", uk: "Дякуємо, WinRust"),
        }
    }

    /// What stands dim beside the label.
    pub fn hint(self) -> String {
        match self {
            Link::Site => SITE.into(),
            Link::Home => REPO.into(),
            Link::Original => ORIGINAL_REPO.into(),
            Link::News | Link::Report => "GitHub".into(),
        }
    }

    pub fn url(self) -> String {
        match self {
            Link::Site => format!("https://{SITE}"),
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

/// The About pages' way to the updates page of Settings.
pub fn check_label() -> &'static str {
    t!("Проверить наличие обновлений", "Check for updates", ja: "更新プログラムのチェック", pt: "Verificar atualizações", zh: "检查更新", es: "Buscar actualizaciones", de: "Nach Updates suchen", fr: "Rechercher des mises à jour", tr: "Güncellemeleri denetle", tw: "檢查更新", uk: "Перевірити наявність оновлень")
}

/// The address of that page.
pub const UPDATES_PAGE: &str = "ms-settings:winrust-updates";

/// What rust-settings is started with for it: the page, and a check at once.
pub const UPDATES_ARG: &str = "winrust-updates";

/// Opens a web page in the person's browser. The bar and the installer run elevated: from there the browser must not start
/// elevated too, and `explorer.exe <address>` would leave an Explorer process behind.
pub fn open(url: &str) -> bool {
    if !crate::proc::elevated() {
        return launch::url(url);
    }
    handler_args(url).is_some_and(|args| launch::executable_cmdline(launch::system_program("rundll32.exe").as_ref(), &args))
}

/// What rundll32 gets to open `url`. It reads its command line itself: with quotes round `url.dll,FileProtocolHandler` it finds
/// no function, opens nothing and still reports success. So nothing is quoted, and an address that would need it is refused.
fn handler_args(url: &str) -> Option<String> {
    let plain = url.starts_with("https://") && !url.contains(|c: char| c == '"' || c.is_whitespace() || c.is_control());
    plain.then(|| format!("url.dll,FileProtocolHandler {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_pages_are_ours_and_the_original_is_credited() {
        for l in [Link::Home, Link::News, Link::Report] {
            assert!(l.url().starts_with("https://github.com/C9RE/bareshell"), "{l:?}");
        }
        assert_eq!(Link::Site.url(), "https://bareshell.app");
        assert_eq!(Link::Original.url(), "https://github.com/HuhDept/WinRust");
        for l in Link::ALL {
            assert_eq!(handler_args(&l.url()), Some(format!("url.dll,FileProtocolHandler {}", l.url())), "{l:?}"); // no quotes: rundll32 opens nothing then
        }
        assert_eq!(handler_args("https://a.b/c d"), None);
        assert_eq!(handler_args("https://a.b/\"x"), None);
        assert_eq!(handler_args("file:///c:/x.exe"), None);
        assert!(based_on().split('.').all(|p| p.parse::<u32>().is_ok()));
    }
}
