//! rtaskmgr-win32: replaces Task Manager through an IFEO Debugger; ships rs-du (disk cleaner) next to it.
use crate::*;

pub(crate) const TM_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

/// Another replacement's Debugger (Process Explorer's "Replace Task Manager" writes the same value), saved once, put back on uninstall.
pub(crate) const TM_STATE: &str = r"HKLM\SOFTWARE\plugin-launcher\rtaskmgr-win32";

/// Ours only: a Debugger set by another program is not this plugin.
pub(crate) fn tm_installed() -> bool {
    reg_str(TM_KEY, "Debugger").is_some_and(|d| d.to_lowercase().contains("rtaskmgr"))
}

pub(crate) fn tm_dir() -> PathBuf {
    program_files().join("rtaskmgr")
}

// Image File Execution Options "Debugger": Windows starts our exe instead of taskmgr.exe (the system file stays untouched, so this is fully reversible).
pub(crate) fn tm_install() -> Result<(), String> {
    if let Some(old) = i18n::reg::get_text(TM_KEY, "Debugger").filter(|_| !tm_installed() && reg_str(TM_STATE, "Debugger").is_none()) {
        run("reg", &["add", TM_STATE, "/v", "Debugger", "/t", "REG_SZ", "/d", &old, "/f"])?;
    }
    with_payload(&["Task manager.exe", "rs-du.exe"], |d| {
        let dst = tm_dir().join("rtaskmgr-win32.exe");
        let _ = run("taskkill", &["/f", "/im", "rtaskmgr-win32.exe"]); // an update: a running exe cannot be overwritten
        fs::create_dir_all(tm_dir()).map_err(|e| e.to_string())?;
        put(&d.join("Task manager.exe"), &dst)?;
        put(&d.join("rs-du.exe"), &tm_dir().join("rs-du.exe"))?;
        // no debloat.exe (see payload.txt); one from an official install stays, --undo-speed needs it
        // the search (and the bar's Start panel) lists Start Menu shortcuts only, so without one the task manager is invisible to them
        soft(t!("ярлык в меню Пуск не создан, поиск не увидит диспетчер", "Start menu shortcut was not created, search will not find the task manager", ja: "スタート メニューのショートカットを作成できませんでした。検索でタスク マネージャーが見つかりません", pt: "O atalho do menu Iniciar não foi criado; a pesquisa não encontrará o gerenciador de tarefas", zh: "开始菜单快捷方式未创建，搜索将找不到任务管理器", es: "no se creó el acceso directo del menú Inicio; la búsqueda no encontrará el administrador de tareas", de: "Die Startmenü-Verknüpfung wurde nicht erstellt, die Suche findet den Task-Manager nicht", fr: "le raccourci du menu Démarrer n’a pas été créé ; le Gestionnaire des tâches ne sera pas trouvé par la recherche", tr: "Başlat menüsü kısayolu oluşturulamadı; arama Görev Yöneticisi'ni bulamayacak", tw: "未建立「開始」功能表捷徑，搜尋將找不到工作管理員", uk: "ярлик у меню «Пуск» не створено, пошук не побачить диспетчер завдань"), shortcut(&start_lnk("Task manager"), &dst, ""));
        // elevated start without a UAC prompt (the exe re-launches itself through this task), so it can end protected processes
        soft(t!("задача rtaskmgr не создана, запуск от администратора будет через UAC", "rtaskmgr task was not created, launching as administrator will go through UAC", ja: "rtaskmgr タスクを作成できませんでした。管理者として起動すると UAC が表示されます", pt: "a tarefa rtaskmgr não foi criada; abrir como administrador passará pelo UAC", zh: "rtaskmgr 计划任务未创建，以管理员身份启动时会经过 UAC", es: "no se creó la tarea rtaskmgr; abrirlo como administrador pasará por el UAC", de: "Die Aufgabe rtaskmgr wurde nicht erstellt, der Start als Administrator läuft über die Benutzerkontensteuerung", fr: "la tâche rtaskmgr n’a pas été créée ; son lancement en tant qu’administrateur passera par l’UAC", tr: "rtaskmgr görevi oluşturulamadı; yönetici olarak açarken UAC devreye girecek", tw: "未建立 rtaskmgr 排程工作，以系統管理員身分啟動時將會經過 UAC 提示", uk: "завдання rtaskmgr не створено, запуск від імені адміністратора відбуватиметься через UAC"), user_task("rtaskmgr", &dst, "", true, crate::task::When::OnDemand));
        run("reg", &["add", TM_KEY, "/v", "Debugger", "/t", "REG_SZ", "/d", &format!("\"{}\"", dst.display()), "/f"])
    })
}

pub(crate) fn tm_uninstall() -> Result<(), String> {
    // first what the Speed page switched on (profile, shell blocks, debloat groups): it needs the exe and debloat.exe next to it.
    // On failure everything stays, so uninstalling again retries.
    let exe = tm_dir().join("rtaskmgr-win32.exe");
    if exe.is_file() {
        let _ = run("taskkill", &["/f", "/im", "rtaskmgr-win32.exe"]);
        out(&exe.display().to_string(), &["--undo-speed"])?;
    }
    // registry before the files, the shortcut and the task: with the exe gone, taskmgr.exe would not start at all, and when
    // Windows refuses the change everything is still there for a retry. Only our value: the key may hold
    // other IFEO settings (e.g. mitigation policies) that are not ours to remove. The replacement found at install comes back.
    match i18n::reg::get_text(TM_STATE, "Debugger") { // native read: reg.exe prints in the OEM code page
        Some(old) => run("reg", &["add", TM_KEY, "/v", "Debugger", "/t", "REG_SZ", "/d", &old, "/f"])?,
        None if tm_installed() => run("reg", &["delete", TM_KEY, "/v", "Debugger", "/f"])?,
        None => {}
    }
    let _ = run("reg", &["delete", TM_STATE, "/f"]);
    let _ = fs::remove_file(start_lnk("Task manager"));
    let _ = crate::task::delete("rtaskmgr");
    let _ = run("taskkill", &["/f", "/im", "rtaskmgr-win32.exe"]);
    let removed = super::owned::found(&tm_dir(), &["debloat.exe", "rtaskmgr-win32.exe"], |_| false).and_then(|f| super::owned::remove(&tm_dir(), &f));
    cleaner_release(bar_dir().join("topbar.exe").is_file());
    removed
}

/// rs-du (disk cleaner) lives in the task manager folder and is shared by rtaskmgr-win32 and the topbar menu:
/// it goes away only when the other plugin is gone too.
pub(crate) fn cleaner_release(other_installed: bool) {
    if !other_installed && quarantine_back() {
        let _ = fs::remove_file(tm_dir().join("rs-du.exe"));
    }
    let _ = fs::remove_dir(tm_dir()); // only succeeds when empty
}

/// What the cleaner put aside goes back to its place before rs-du is deleted: the folder is closed to the user and only rs-du
/// knows where each file belongs. False when something could not go back; rs-du and its list stay then.
fn quarantine_back() -> bool {
    let (exe, mut all) = (tm_dir().join("rs-du.exe"), true);
    for drive in 'A'..='Z' {
        let list = tm_dir().join(format!("quarantine-{drive}.tsv"));
        let holds = || fs::metadata(&list).is_ok_and(|m| m.len() > 0);
        if holds() {
            let _ = run(&exe.to_string_lossy(), &[&format!("{drive}:"), "--restore"]);
        }
        if holds() {
            all = false;
            WARN.lock().unwrap().push(tf!("не все файлы из карантина очистки вернулись на диск {drive}: они остались в {drive}:\\.rs-du-quarantine, вернуть их может {}", "some files the disk cleaner put aside could not go back on drive {drive}: they are still in {drive}:\\.rs-du-quarantine, and {} can restore them", ja: "ディスク クリーナーが退避した一部のファイルをドライブ {drive} に戻せませんでした。{drive}:\\.rs-du-quarantine に残っており、{} で復元できます", pt: "alguns arquivos que a limpeza de disco separou não puderam voltar à unidade {drive}: ainda estão em {drive}:\\.rs-du-quarantine, e {} pode restaurá-los", zh: "磁盘清理隔离的部分文件未能放回驱动器 {drive}：它们仍在 {drive}:\\.rs-du-quarantine 中，可用 {} 恢复", es: "algunos archivos que apartó el limpiador de disco no pudieron volver a la unidad {drive}: siguen en {drive}:\\.rs-du-quarantine y {} puede restaurarlos", de: "Einige Dateien, die die Datenträgerbereinigung beiseitegelegt hat, konnten nicht auf Laufwerk {drive} zurück: Sie liegen noch in {drive}:\\.rs-du-quarantine, {} kann sie wiederherstellen", fr: "certains fichiers mis de côté par le nettoyage de disque n’ont pas pu revenir sur le lecteur {drive} : ils sont toujours dans {drive}:\\.rs-du-quarantine et {} peut les restaurer", tr: "disk temizleyicinin ayırdığı bazı dosyalar {drive} sürücüsüne geri konulamadı: hâlâ {drive}:\\.rs-du-quarantine içindeler ve {} onları geri yükleyebilir", tw: "磁碟清理移開的部分檔案無法放回磁碟機 {drive}：它們仍在 {drive}:\\.rs-du-quarantine，可用 {} 還原", ko: "디스크 정리가 따로 옮겨 둔 일부 파일을 {drive} 드라이브로 되돌리지 못했습니다. {drive}:\\.rs-du-quarantine에 남아 있으며 {}(으)로 복원할 수 있습니다", uk: "не всі файли з карантину очищення повернулися на диск {drive}: вони лишилися в {drive}:\\.rs-du-quarantine, повернути їх може {}", exe.display()));
        } else {
            let _ = fs::remove_file(&list);
            let _ = fs::remove_file(list.with_extension("lock"));
        }
    }
    all
}
