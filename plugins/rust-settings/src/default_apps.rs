//! rust-settings: the Default apps page. Windows lets only the user change a default, so this page reads the current
//! handlers (UserChoiceLatest/UserChoice for each extension) and opens Windows Settings on the app's own page, where one click makes it the default.

use super::*;
use winrust_common::assoc::{PV_APP, PV_EXTS, PV_PROG};

/// True when `rel` is a file under Program Files, where the installer puts our tools.
fn installed(rel: &str) -> bool {
    std::path::PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join(rel).is_file()
}

/// The ProgId the user picked for a type: UserChoiceLatest on newer Windows 11, else UserChoice.
fn choice(ext: &str) -> Option<String> {
    let base = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}");
    sys::string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoiceLatest"), "ProgId").or_else(|| sys::string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoice"), "ProgId"))
}

/// The user's handler for `ext` is `prog`.
fn is_ours(prog: &str, choice: Option<&str>) -> bool {
    choice.is_some_and(|p| p.eq_ignore_ascii_case(prog))
}

fn not_installed() -> String {
    t!("Не установлено", "Not installed", ja: "未インストール", pt: "Não instalado", zh: "未安装", es: "No instalado", de: "Nicht installiert", fr: "Non installé", tr: "Yüklenmedi", tw: "尚未安裝", ko: "설치되지 않음", uk: "Не встановлено").into()
}

fn default_text() -> String {
    t!("По умолчанию", "Default", ja: "既定", pt: "Padrão", zh: "默认", es: "Predeterminada", de: "Standard", fr: "Par défaut", tr: "Varsayılan", tw: "預設", ko: "기본값", uk: "За замовчуванням").into()
}

fn other_app() -> String {
    t!("Другая программа", "Other app", ja: "別のアプリ", pt: "Outro aplicativo", zh: "其他应用", es: "Otra aplicación", de: "Andere App", fr: "Autre application", tr: "Başka uygulama", tw: "其他應用程式", ko: "다른 앱", uk: "Інша програма").into()
}

/// "Default", "Default for 4 of 6", "Other app" or "Not installed".
fn status_text(installed: bool, ours: usize, total: usize) -> String {
    if !installed {
        not_installed()
    } else if ours == total {
        default_text()
    } else if ours == 0 {
        other_app()
    } else {
        tf!("По умолчанию: {} из {}", "Default for {} of {}", ja: "既定: {} / {}", pt: "Padrão para {} de {}", zh: "已默认 {} / {} 项", es: "Predeterminada para {} de {}", de: "Standard für {} von {}", fr: "Par défaut pour {} sur {}", tr: "{} / {} için varsayılan", tw: "預設：{} / {} 項", ko: "{} / {}개 기본값", uk: "За замовчуванням: {} із {}", ours, total)
    }
}

/// The display name of a handler; its registered name stays the same in every language.
fn app_label(app: &str) -> String {
    match app {
        "WinRust Photo Viewer" => t!("Просмотр фотографий WinRust", "WinRust Photo Viewer", ja: "WinRust フォト ビューアー", pt: "WinRust Visualizador de Fotos", zh: "WinRust 照片查看器", es: "WinRust Visor de fotos", de: "WinRust Fotoanzeige", fr: "WinRust Visionneuse de photos", tr: "WinRust Fotoğraf Görüntüleyici", tw: "WinRust 相片檢視器", ko: "WinRust 사진 뷰어", uk: "Перегляд фотографій WinRust").into(),
        other => other.to_string(),
    }
}

/// Opens Windows Settings on the app's Default apps page. Direct: common::settings::open swaps rust-explorer's desktop
/// for Explorer, and security::open_uri only lets Defender links through.
pub(super) unsafe fn open(hwnd: HWND, app: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let (op, uri) = (wide("open"), wide(&winrust_common::settings::default_apps_uri(app)));
    unsafe { ShellExecuteW(hwnd, op.as_ptr(), uri.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub(super) fn rows() -> Vec<Row> {
    let pv = installed(r"photoview\photoview.exe");
    let ours = PV_EXTS.iter().filter(|e| is_ours(PV_PROG, choice(e).as_deref())).count();
    let (label, status) = (app_label(PV_APP), status_text(pv, ours, PV_EXTS.len()));
    if !pv {
        return vec![Row::Info(label, status)];
    }
    vec![
        Row::Header(t!("Нажмите на строку приложения WinRust, чтобы открыть её в параметрах Windows.", "Click a WinRust app row to open it in Windows Settings.", ja: "WinRust アプリの行をクリックすると Windows の設定で開きます。", pt: "Clique em uma linha de aplicativo WinRust para abri-la nas Configurações do Windows.", zh: "点击 WinRust 应用行可在 Windows 设置中打开。", es: "Haz clic en una fila de aplicación WinRust para abrirla en Configuración de Windows.", de: "Klicke auf eine Zeile einer WinRust-App, um sie in den Windows-Einstellungen zu öffnen.", fr: "Cliquez sur une application WinRust pour l’ouvrir dans les paramètres Windows.", tr: "Bir WinRust uygulama satırına tıklayarak Windows Ayarları'nda aç.", tw: "按一下 WinRust 應用程式列即可在 Windows 設定中開啟。", ko: "WinRust 앱 행을 클릭하면 Windows 설정에서 열립니다.", uk: "Натисніть на рядок програми WinRust, щоб відкрити її в параметрах Windows.").into()),
        Row::Header(t!("В списке приложений выбирайте photoview.exe.", "In the app list, choose photoview.exe.", ja: "アプリの一覧では photoview.exe を選んでください。", pt: "Na lista de aplicativos, escolha photoview.exe.", zh: "在应用列表中请选择 photoview.exe。", es: "En la lista de aplicaciones, elige photoview.exe.", de: "Wähle in der App-Liste photoview.exe.", fr: "Dans la liste des applications, choisissez photoview.exe.", tr: "Uygulama listesinde photoview.exe seç.", tw: "在應用程式清單中請選擇 photoview.exe。", ko: "앱 목록에서 photoview.exe를 선택하세요.", uk: "У списку програм вибирайте photoview.exe.").into()),
        Row::Item(label, status, Cmd::DefaultApps(PV_APP.to_string(), ours == PV_EXTS.len())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_matches_our_progid_in_any_case() {
        assert!(is_ours("WinRustPhoto", Some("WinRustPhoto")));
        assert!(is_ours("WinRustPhoto", Some("winrustphoto")));
        assert!(!is_ours("WinRustPhoto", Some("AppX4ztfk9wxr86nxmzzq47px0nh0e58b8fw")));
        assert!(!is_ours("WinRustPhoto", None));
    }

    #[test]
    fn status_names_whether_our_app_is_the_default() {
        let partial = status_text(true, 4, 6);
        assert!(partial.contains('4') && partial.contains('6'));
        assert_eq!(status_text(true, 6, 6), default_text());
        assert_eq!(status_text(true, 0, 6), other_app());
        assert_eq!(status_text(false, 6, 6), not_installed()); // a missing tool is never "Default"
        assert_ne!(partial, default_text());
    }
}
