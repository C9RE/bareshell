//! "Something not right?" on the Bareshell page: start a part again, the normal Windows desktop, go back or remove.

use super::*;
use super::winrust_apply::{ElevatedErr, run_elevated_hidden};
use super::winrust_updates::{WR_CHECK, WrCheck, current_wr_state};

pub(super) fn rows(busy: bool) -> Vec<Row> {
    let there = |id: &str| winrust_common::install::installed_components().iter().any(|c| c.0 == id);
    let mut rows = vec![Row::Header(t!("Что-то не так?", "Something not right?", ja: "うまく動かないとき", pt: "Algo não está certo?", zh: "遇到问题？", es: "¿Algo no va bien?", de: "Stimmt etwas nicht?", fr: "Un problème ?", tr: "Bir sorun mu var?", tw: "遇到問題？", ko: "문제가 있나요?", uk: "Щось не так?").into())];
    if !busy {
        if there("topbar") {
            rows.push(Row::Item(t!("Перезапустить панель задач", "Restart the taskbar", ja: "タスクバーを再起動", pt: "Reiniciar a barra de tarefas", zh: "重启任务栏", es: "Reiniciar la barra de tareas", de: "Taskleiste neu starten", fr: "Redémarrer la barre des tâches", tr: "Görev çubuğunu yeniden başlat", tw: "重新啟動工作列", ko: "작업 표시줄 다시 시작", uk: "Перезапустити панель завдань").into(), String::new(), Cmd::RestartPart("topbar")));
        }
        if there("rust-explorer") {
            rows.push(Row::Item(t!("Перезапустить рабочий стол", "Restart the desktop", ja: "デスクトップを再起動", pt: "Reiniciar a área de trabalho", zh: "重启桌面", es: "Reiniciar el escritorio", de: "Desktop neu starten", fr: "Redémarrer le bureau", tr: "Masaüstünü yeniden başlat", tw: "重新啟動桌面", ko: "바탕 화면 다시 시작", uk: "Перезапустити робочий стіл").into(), t!("Открытые папки закроются", "Closes open folders", ja: "開いているフォルダーは閉じます", pt: "Fecha as pastas abertas", zh: "会关闭打开的文件夹", es: "Cierra las carpetas abiertas", de: "Schließt offene Ordner", fr: "Ferme les dossiers ouverts", tr: "Açık klasörleri kapatır", tw: "會關閉開啟的資料夾", ko: "열린 폴더가 닫힙니다", uk: "Відкриті теки закриються").into(), Cmd::RestartPart("rust-explorer")));
        }
        if there("rust-search") {
            rows.push(Row::Item(t!("Перезапустить поиск", "Restart search", ja: "検索を再起動", pt: "Reiniciar a pesquisa", zh: "重启搜索", es: "Reiniciar la búsqueda", de: "Suche neu starten", fr: "Redémarrer la recherche", tr: "Aramayı yeniden başlat", tw: "重新啟動搜尋", ko: "검색 다시 시작", uk: "Перезапустити пошук").into(), String::new(), Cmd::RestartPart("rust-search")));
        }
        rows.push(Row::Item(t!("Показать обычный рабочий стол Windows", "Show the normal Windows desktop", ja: "通常の Windows デスクトップを表示", pt: "Mostrar a área de trabalho normal do Windows", zh: "显示普通的 Windows 桌面", es: "Mostrar el escritorio normal de Windows", de: "Normalen Windows-Desktop zeigen", fr: "Afficher le bureau Windows normal", tr: "Normal Windows masaüstünü göster", tw: "顯示一般的 Windows 桌面", ko: "일반 Windows 바탕 화면 표시", uk: "Показати звичайний робочий стіл Windows").into(), t!("До следующего входа", "Until you next sign in", ja: "次のサインインまで", pt: "Até o próximo logon", zh: "直到下次登录", es: "Hasta el próximo inicio de sesión", de: "Bis zur nächsten Anmeldung", fr: "Jusqu’à la prochaine connexion", tr: "Bir sonraki oturum açmaya kadar", tw: "直到下次登入", ko: "다음 로그인까지", uk: "До наступного входу").into(), Cmd::WindowsDesktop));
        rows.push(Row::Item(t!("Вернуть прошлую версию или удалить", "Go back a version or remove", ja: "前のバージョンに戻す / 削除", pt: "Voltar uma versão ou remover", zh: "回到上一版本或移除", es: "Volver a la versión anterior o quitar", de: "Vorherige Version oder entfernen", fr: "Revenir à la version précédente ou supprimer", tr: "Önceki sürüme dön veya kaldır", tw: "回到上一版本或移除", ko: "이전 버전으로 돌아가기 또는 제거", uk: "Повернути попередню версію або видалити").into(), String::new(), Cmd::Installer));
    }
    rows.push(Row::Item(t!("Сообщить о проблеме", "Report a problem", ja: "問題を報告", pt: "Relatar um problema", zh: "报告问题", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему").into(), "GitHub".into(), Cmd::Web(winrust_common::project::Link::Report)));
    rows
}

/// Has WinRust.exe start the part again, or with None show the Windows desktop. Asks for administrator rights.
pub(crate) fn run_part(id: Option<&'static str>) {
    let latest = current_wr_state().latest; // an update found before stays on offer
    let show = move |busy: bool, is_error: bool, note: String| {
        *WR_CHECK.lock().unwrap() = Some(WrCheck { busy, is_error, prog_label: busy.then(|| note.clone()), prog_pct: if busy { 40 } else { 0 }, latest: latest.clone(), note });
        ping();
    };
    if WR_CHECK.lock().unwrap().as_ref().is_some_and(|c| c.busy) {
        return;
    }
    show(true, false, t!("Один момент…", "One moment…", ja: "少々お待ちください…", pt: "Um momento…", zh: "请稍候…", es: "Un momento…", de: "Einen Moment…", fr: "Un instant…", tr: "Bir dakika…", tw: "請稍候…", ko: "잠시만요…", uk: "Одну мить…").into());
    std::thread::spawn(move || {
        let args = id.map_or("part windows".to_string(), |id| format!("part restart {id}"));
        let (is_error, note) = match run_elevated_hidden(&winrust_common::install::self_exe(), &args) {
            Ok(0) if id.is_some() => (false, t!("Готово, снова работает.", "Done, it is running again.", ja: "完了しました。再び動作しています。", pt: "Pronto, está funcionando de novo.", zh: "完成，已重新运行。", es: "Listo, vuelve a funcionar.", de: "Fertig, es läuft wieder.", fr: "C’est fait, tout refonctionne.", tr: "Tamam, yeniden çalışıyor.", tw: "完成，已重新執行。", ko: "완료, 다시 실행 중입니다.", uk: "Готово, знову працює.")),
            Ok(0) => (false, t!("Это рабочий стол Windows. Перезапустите панель задач и рабочий стол, чтобы вернуть Bareshell.", "This is the Windows desktop. Restart the taskbar and the desktop to bring Bareshell back.", ja: "Windows のデスクトップです。Bareshell に戻すにはタスクバーとデスクトップを再起動してください。", pt: "Esta é a área de trabalho do Windows. Reinicie a barra de tarefas e a área de trabalho para voltar ao Bareshell.", zh: "这是 Windows 桌面。重启任务栏和桌面即可恢复 Bareshell。", es: "Este es el escritorio de Windows. Reinicia la barra de tareas y el escritorio para volver a Bareshell.", de: "Das ist der Windows-Desktop. Taskleiste und Desktop neu starten, um Bareshell zurückzuholen.", fr: "Voici le bureau Windows. Redémarrez la barre des tâches et le bureau pour retrouver Bareshell.", tr: "Bu, Windows masaüstü. Bareshell'e dönmek için görev çubuğunu ve masaüstünü yeniden başlatın.", tw: "這是 Windows 桌面。重新啟動工作列和桌面即可恢復 Bareshell。", ko: "Windows 바탕 화면입니다. Bareshell로 돌아오려면 작업 표시줄과 바탕 화면을 다시 시작하세요.", uk: "Це робочий стіл Windows. Перезапустіть панель завдань і робочий стіл, щоб повернути Bareshell.")),
            Err(ElevatedErr::Canceled) => (true, t!("Отменено.", "Canceled.", ja: "キャンセルしました。", pt: "Cancelado.", zh: "已取消。", es: "Cancelado.", de: "Abgebrochen.", fr: "Annulé.", tr: "İptal edildi.", tw: "已取消。", ko: "취소되었습니다.", uk: "Скасовано.")),
            Err(ElevatedErr::Missing | ElevatedErr::Blocked) => (true, t!("WinRust.exe нет на месте: возможно, его удалил антивирус. Скачайте Bareshell заново с bareshell.app.", "WinRust.exe is gone, an antivirus may have taken it. Get Bareshell again from bareshell.app.", ja: "WinRust.exe がありません。ウイルス対策ソフトが削除した可能性があります。bareshell.app から入手し直してください。", pt: "O WinRust.exe sumiu; talvez um antivírus o tenha removido. Baixe o Bareshell de novo em bareshell.app.", zh: "WinRust.exe 不见了，可能被杀毒软件删除。请从 bareshell.app 重新下载 Bareshell。", es: "WinRust.exe ya no está; puede que un antivirus lo haya quitado. Descarga Bareshell de nuevo en bareshell.app.", de: "WinRust.exe fehlt, vielleicht hat ein Antivirenprogramm sie entfernt. Bareshell neu von bareshell.app laden.", fr: "WinRust.exe a disparu, un antivirus l’a peut-être supprimé. Téléchargez Bareshell à nouveau sur bareshell.app.", tr: "WinRust.exe yok; bir antivirüs silmiş olabilir. Bareshell'i bareshell.app adresinden yeniden indirin.", tw: "WinRust.exe 不見了，可能被防毒軟體刪除。請從 bareshell.app 重新下載 Bareshell。", ko: "WinRust.exe가 없습니다. 백신이 삭제했을 수 있습니다. bareshell.app에서 다시 받으세요.", uk: "WinRust.exe немає на місці: можливо, його видалив антивірус. Завантажте Bareshell знову з bareshell.app.")),
            _ => (true, t!("Не получилось. Выйдите из Windows и войдите снова.", "That did not work. Sign out of Windows and in again.", ja: "うまくいきませんでした。Windows からサインアウトし、もう一度サインインしてください。", pt: "Não funcionou. Saia do Windows e entre de novo.", zh: "未成功。请注销 Windows 后重新登录。", es: "No funcionó. Cierra la sesión de Windows y vuelve a entrar.", de: "Das hat nicht geklappt. Bitte bei Windows ab- und wieder anmelden.", fr: "Cela n’a pas fonctionné. Déconnectez-vous de Windows puis reconnectez-vous.", tr: "Olmadı. Windows oturumunu kapatıp yeniden açın.", tw: "未成功。請登出 Windows 後重新登入。", ko: "되지 않았습니다. Windows에서 로그아웃한 뒤 다시 로그인하세요.", uk: "Не вийшло. Вийдіть із Windows і ввійдіть знову.")),
        };
        show(false, is_error, note.into());
    });
}

/// The Bareshell window has the rest: what is installed, going back a version, removing it. Windows asks for its rights.
pub(crate) fn open_installer(hwnd: HWND) {
    let exe = wide(&winrust_common::install::self_exe().to_string_lossy());
    unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(hwnd, wide("open").as_ptr(), exe.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}
