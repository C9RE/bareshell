//! Install logic, shared by the window and the command line so both do exactly the same thing:
//! process/registry helpers, the embedded payload, and one file per plugin with its install/uninstall pair.
use crate::*;
mod explorer;
mod journal;
mod owned;
mod parts;
mod put;
mod search;
mod session;
mod sid;
mod taskmgr;
mod tools;
mod topbar;
mod trial;
mod wintools_links;
pub(crate) use {explorer::*, journal::*, parts::*, put::*, search::*, session::*, sid::*, taskmgr::*, tools::*, topbar::*, trial::*};

pub(crate) fn out(prog: &str, args: &[&str]) -> Result<String, String> {
    // reg.exe: HKCU means the signed-in user's, not the elevated account's (see session.rs)
    let owned: Vec<String> = if prog == "reg" { i18n::reg::user_args(args) } else { args.iter().map(|a| a.to_string()).collect() };
    let o = Command::new(winrust_common::launch::system_program(prog)).args(&owned).creation_flags(0x0800_0000).output().map_err(|e| format!("{prog}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!("{prog} {}: {}{}", owned.join(" "), String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim()))
    }
}

pub(crate) fn run(prog: &str, args: &[&str]) -> Result<(), String> {
    out(prog, args).map(|_| ())
}

// Non-fatal failures of one install: shown as a count in the status line, spelled out in install.log.
pub(crate) static WARN: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn soft(what: &str, r: Result<(), String>) {
    if let Err(e) = r {
        WARN.lock().unwrap().push(format!("{what}: {e}"));
    }
}

pub(crate) fn program_data() -> PathBuf {
    PathBuf::from(winrust_common::launch::program_data_dir())
}

/// Start Menu shortcut: search and the bar's Start panel list Start Menu shortcuts only.
pub(crate) fn start_lnk(name: &str) -> PathBuf {
    program_data().join(format!(r"Microsoft\Windows\Start Menu\Programs\{name}.lnk"))
}

pub(crate) fn shortcut(lnk: &Path, target: &Path, args: &str) -> Result<(), String> {
    run("powershell", &["-NoProfile", "-Command", &format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.Arguments='{args}'; $s.Save()", lnk.display(), target.display())])
}

/// The Start entry "Bareshell": its page in Settings, under our own icon.
pub(crate) fn bareshell_link() {
    let (lnk, exe) = (start_lnk("Bareshell"), st_dir().join("rust-settings.exe"));
    if exe.is_file() {
        let q = |p: &Path| p.display().to_string().replace('\'', "''");
        soft("Bareshell", run("powershell", &["-NoProfile", "-Command", &format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.Arguments='{}'; $s.IconLocation='{},0'; $s.Save()", q(&lnk), q(&exe), winrust_common::project::UPDATES_ARG, q(&winrust_common::install::self_exe()))]));
    }
}

pub(crate) fn log(s: &str) {
    let d = program_data().join("plugin-launcher");
    // SYSTEM and admins append here: a folder another user made first must not stay theirs (a link in place of the log
    // would send the lines anywhere). A junction is removed, not followed: its target is somebody else's folder.
    if fs::symlink_metadata(&d).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_dir(&d);
    }
    let _ = fs::create_dir_all(&d);
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        let dir = d.display().to_string();
        let _ = run("icacls", &[&dir, "/setowner", "*S-1-5-32-544", "/Q"]);
        let _ = run("icacls", &[&dir, "/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/Q"]);
    });
    let file = d.join("install.log");
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_file(&file);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{t}] {s}"); // shortcut: unix seconds, no date formatting; upgrade if the log gets read by humans a lot
    }
}

pub(crate) fn reg_dword(key: &str, name: &str) -> Option<u32> {
    i18n::reg::dword(&out("reg", &["query", key, "/v", name]).ok()?)
}

/// A REG_SZ (or any string-like) value as text.
pub(crate) fn reg_str(key: &str, name: &str) -> Option<String> {
    i18n::reg::value(&out("reg", &["query", key, "/v", name]).ok()?).map(|(_, d)| d.to_string())
}

include!(concat!(env!("OUT_DIR"), "/payload.rs")); // PAYLOAD: the exes listed in payload.txt, embedded by build.rs

/// Update without rebuilding the launcher: from a cargo `target\release` build an exe in the repository's `payload\`
/// wins over the embedded copy (two levels up). Only that layout is trusted: a `payload\` next to the launcher could
/// be a user's Downloads folder, and an installer started from there must never unpack the user's exes into Program
/// Files and SYSTEM tasks.
pub(crate) fn disk_payload() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let d = exe.parent()?;
    d.ends_with(r"target\release").then(|| d.join(r"..\..\payload")).filter(|p| p.is_dir())
}

/// Set while the updater puts a component back: the files kept from before the update, instead of the ones carried here.
pub(crate) static PAYLOAD_FROM: Mutex<Option<PathBuf>> = Mutex::new(None);

const PAYLOAD_TMP: &str = "plugin-launcher-tmp-";

/// The folders of installs that were cut off (a killed installer, a power failure). One still at work has its programs open or
/// is this process: a folder is only taken when it is older than a day.
fn sweep_payloads(dir: &Path) {
    let old = |e: &fs::DirEntry| e.metadata().is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > 86400)));
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.strip_prefix(PAYLOAD_TMP).is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) && old(&e) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// Unpacks the `need`ed bundled plugins, runs `f` on them, deletes them. The folder is under Program Files (admin-only writable),
/// not %TEMP%: a user-level process must not be able to swap an exe that is about to be installed as a SYSTEM task.
pub(crate) fn with_payload<T>(need: &[&str], f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    sweep_payloads(&program_files());
    let d = program_files().join(format!("{PAYLOAD_TMP}{}", std::process::id()));
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let disk = PAYLOAD_FROM.lock().unwrap().clone().or_else(disk_payload);
    let unpack = |n: &&str| -> Result<(), String> {
        let bytes = PAYLOAD.iter().find(|(m, _)| m == n).ok_or(tf!("нет {n} в сборке", "{n} is missing from the build", ja: "{n} がビルドに含まれていません", pt: "{n} não está na compilação", zh: "构建中缺少 {n}", es: "falta {n} en la compilación", de: "{n} fehlt im Build", fr: "{n} est absent de la compilation", tr: "Derlemede {n} eksik", tw: "組建中缺少 {n}", uk: "{n} відсутній у збірці"))?.1;
        match disk.as_ref().map(|p| p.join(n)).filter(|p| p.is_file()) {
            Some(src) => {
                log(&tf!("{n}: из {}", "{n}: from {}", ja: "{n}: {} から", pt: "{n}: de {}", zh: "{n}：来自 {}", es: "{n}: desde {}", de: "{n}: aus {}", fr: "{n} : depuis {}", tr: "{n}: buradan {}", tw: "{n}：來自 {}", uk: "{n}: з {}", src.display()));
                fs::copy(src, d.join(n)).map(|_| ())
            }
            None => fs::write(d.join(n), bytes),
        }
        .inspect_err(|e| note_taken(Path::new(n), e))
        .map_err(|e| tf!("распаковка {n}: {e}", "unpacking {n}: {e}", ja: "{n} を展開中: {e}", pt: "descompactando {n}: {e}", zh: "正在解压 {n}：{e}", es: "desempaquetando {n}: {e}", de: "{n} wird entpackt: {e}", fr: "décompression de {n} : {e}", tr: "çıkarılıyor {n}: {e}", tw: "正在解壓縮 {n}：{e}", uk: "розпакування {n}: {e}"))
    };
    let r = need.iter().try_for_each(unpack).and_then(|_| f(&d));
    let _ = fs::remove_dir_all(&d);
    r
}

pub(crate) fn program_files() -> PathBuf {
    PathBuf::from(winrust_common::launch::program_files_dir())
}

// shortcut: Windows makes at most one restore point per 24 h and it needs System Protection on; failures are ignored.
pub(crate) fn checkpoint() -> Result<(), String> {
    // a stuck System Restore must not hold the whole install (#331); powershell is left to finish on its own
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(run("powershell", &["-NoProfile", "-Command", "Checkpoint-Computer -Description 'Plugin Launcher' -RestorePointType MODIFY_SETTINGS"])));
    rx.recv_timeout(std::time::Duration::from_secs(120)).unwrap_or_else(|_| Err("Checkpoint-Computer: > 120 s".into()))
}

// Shared by the window and the command line, so both do exactly the same thing.
pub(crate) fn install_plugin(i: usize) -> Result<String, String> {
    let _lock = changing_components()?;
    let p = &PLUGINS[i];
    let (inst, uninst) = p.actions.ok_or(t!("установка недоступна", "installation is not available", ja: "インストールは利用できません", pt: "a instalação não está disponível", zh: "安装不可用", es: "la instalación no está disponible", de: "Installation nicht verfügbar", fr: "l’installation n’est pas disponible", tr: "yükleme maalesef mevcut değil", tw: "安裝功能無法使用", uk: "установлення недоступне"))?;
    if let Some(v) = newer_official() {
        return Err(format!("The original WinRust {} is on this PC and is newer. Remove it first.", v.trim_start_matches('v')));
    }
    init().inspect_err(|e| log(&tf!("{}: ОШИБКА {e}", "{}: ERROR {e}", ja: "{}: エラー {e}", pt: "{}: ERRO {e}", zh: "{}：错误 {e}", es: "{}: ERROR {e}", de: "{}: FEHLER {e}", fr: "{} : ERREUR {e}", tr: "{}: HATA {e}", tw: "{}：錯誤 {e}", uk: "{}: ПОМИЛКА {e}", p.name)))?; // before anything is written: no user, no install
    let was = (p.installed)(); // already installed = an update: a failure must not remove the working copy
    WARN.lock().unwrap().clear();
    // one per run is enough: Windows keeps at most one a day, and each try starts PowerShell
    static POINT: AtomicBool = AtomicBool::new(false);
    if !POINT.swap(true, Relaxed) {
        soft(t!("точка восстановления не создана", "restore point was not created", ja: "復元ポイントを作成できませんでした", pt: "o ponto de restauração não foi criado", zh: "未创建还原点", es: "no se creó el punto de restauración", de: "Wiederherstellungspunkt wurde nicht erstellt", fr: "le point de restauration n’a pas été créé", tr: "geri yükleme noktası oluşturulmadı", tw: "未建立還原點", uk: "точку відновлення не створено"), checkpoint());
    }
    if let Err(e) = inst() {
        log(&tf!("{}: ОШИБКА {e}", "{}: ERROR {e}", ja: "{}: エラー {e}", pt: "{}: ERRO {e}", zh: "{}：错误 {e}", es: "{}: ERROR {e}", de: "{}: FEHLER {e}", fr: "{} : ERREUR {e}", tr: "{}: HATA {e}", tw: "{}：錯誤 {e}", uk: "{}: ПОМИЛКА {e}", p.name));
        if was {
            return Err(e);
        }
        let rollback = match uninst() {
            Ok(()) => t!("автоматический откат завершён", "automatic rollback completed", ja: "自動ロールバックが完了しました", pt: "reversão automática concluída", zh: "自动回滚已完成", es: "reversión automática completada", de: "automatisches Zurücksetzen abgeschlossen", fr: "la restauration automatique est terminée", tr: "otomatik geri yüklersin diye halletik", tw: "自動復原已完成", uk: "автоматичний відкат завершено").to_string(),
            Err(u) => tf!("ошибка автоматического отката: {u}", "automatic rollback failed: {u}", ja: "自動ロールバックに失敗しました: {u}", pt: "a reversão automática falhou: {u}", zh: "自动回滚失败：{u}", es: "falló la reversión automática: {u}", de: "automatisches Zurücksetzen fehlgeschlagen: {u}", fr: "échec de la restauration automatique : {u}", tr: "otomatik yüklersin diye yapacaktık hata aldık: {u}", tw: "自動復原失敗：{u}", uk: "помилка автоматичного відкату: {u}"),
        };
        log(&format!("{}: {rollback}", p.name));
        return Err(format!("{e} ({rollback})"));
    }
    forget_kept(p.name); // this is the version to have now
    updater_sync(); // first install: the WinRust-update task appears (a failure is a warning)
    let w = WARN.lock().unwrap().clone();
    log(&format!("{}: {} {}", p.name, if was { t!("обновлён", "updated", ja: "更新済み", pt: "atualizado", zh: "已更新", es: "actualizado", de: "aktualisiert", fr: "mis à jour", tr: "güncellendi", tw: "已更新", uk: "оновлено") } else { t!("установлен", "installed", ja: "インストール済み", pt: "instalado", zh: "已安装", es: "instalado", de: "installiert", fr: "installé", tr: "yüklendi", tw: "已安裝", uk: "установлено") }, w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { tf!(" Предупреждений: {} (см. %ProgramData%\\plugin-launcher\\install.log).", " Warnings: {} (see %ProgramData%\\plugin-launcher\\install.log).", ja: " 警告: {} 件 (%ProgramData%\\plugin-launcher\\install.log を参照)。", pt: " Avisos: {} (veja %ProgramData%\\plugin-launcher\\install.log).", zh: " 警告：{}（见 %ProgramData%\\plugin-launcher\\install.log）。", es: " Advertencias: {} (consulta %ProgramData%\\plugin-launcher\\install.log).", de: " Warnungen: {} (siehe %ProgramData%\\plugin-launcher\\install.log).", fr: " Avertissements : {} (voir %ProgramData%\\plugin-launcher\\install.log).", tr: " Uyarılar: {} (bkz. %ProgramData%\\plugin-launcher\\install.log).", tw: " 警告：{}（請參閱 %ProgramData%\\plugin-launcher\\install.log）。", uk: " Попереджень: {} (див. %ProgramData%\\plugin-launcher\\install.log).", w.len()) };
    Ok(format!("{} {}.{note}", p.name, if was { t!("обновлён", "updated", ja: "更新済み", pt: "atualizado", zh: "已更新", es: "actualizado", de: "aktualisiert", fr: "mis à jour", tr: "güncellendi", tw: "已更新", uk: "оновлено") } else { t!("установлен", "installed", ja: "インストール済み", pt: "instalado", zh: "已安装", es: "instalado", de: "installiert", fr: "installé", tr: "yüklendi", tw: "已安裝", uk: "установлено") }))
}

pub(crate) fn uninstall_plugin(i: usize) -> Result<String, String> {
    let _lock = changing_components()?;
    let p = &PLUGINS[i];
    let (_, uninst) = p.actions.ok_or(t!("удаление недоступно", "uninstall is not available", ja: "アンインストールは利用できません", pt: "a desinstalação não está disponível", zh: "卸载不可用", es: "la desinstalación no está disponible", de: "Deinstallation nicht verfügbar", fr: "la désinstallation n’est pas disponible", tr: "gerikaldırma'n mümkün değil", tw: "解除安裝功能無法使用", uk: "видалення недоступне"))?;
    WARN.lock().unwrap().clear();
    init_soft();
    forget_kept(p.name); // first: one that fails halfway must not be put together again
    uninst().inspect_err(|e| log(&tf!("{}: ОШИБКА удаления {e}", "{}: uninstall ERROR {e}", ja: "{}: アンインストール エラー {e}", pt: "{}: ERRO ao desinstalar {e}", zh: "{}：卸载错误 {e}", es: "{}: ERROR al desinstalar {e}", de: "{}: FEHLER bei der Deinstallation {e}", fr: "{} : ERREUR de désinstallation {e}", tr: "{}: kaldırma HATASI {e}", tw: "{}：解除安裝錯誤 {e}", uk: "{}: ПОМИЛКА видалення {e}", p.name)))?;
    updater_sync();
    let w = WARN.lock().unwrap().clone();
    log(&format!("{}: {} {}", p.name, t!("удалён", "removed", ja: "削除済み", pt: "removido", zh: "已移除", es: "quitado", de: "entfernt", fr: "supprimé", tr: "kaldırıldı", tw: "已移除", uk: "видалено"), w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { tf!(" Предупреждений: {} (см. %ProgramData%\\plugin-launcher\\install.log).", " Warnings: {} (see %ProgramData%\\plugin-launcher\\install.log).", ja: " 警告: {} 件 (%ProgramData%\\plugin-launcher\\install.log を参照)。", pt: " Avisos: {} (veja %ProgramData%\\plugin-launcher\\install.log).", zh: " 警告：{}（见 %ProgramData%\\plugin-launcher\\install.log）。", es: " Advertencias: {} (consulta %ProgramData%\\plugin-launcher\\install.log).", de: " Warnungen: {} (siehe %ProgramData%\\plugin-launcher\\install.log).", fr: " Avertissements : {} (voir %ProgramData%\\plugin-launcher\\install.log).", tr: " Uyarılar: {} (bkz. %ProgramData%\\plugin-launcher\\install.log).", tw: " 警告：{}（請參閱 %ProgramData%\\plugin-launcher\\install.log）。", uk: " Попереджень: {} (див. %ProgramData%\\plugin-launcher\\install.log).", w.len()) };
    Ok(tf!("{} удалён.{note}", "{} removed.{note}", ja: "{} を削除しました。{note}", pt: "{} removido.{note}", zh: "{} 已移除。{note}", es: "{} quitado.{note}", de: "{} entfernt.{note}", fr: "{} supprimé.{note}", tr: "{} kaldırıldı.{note}", tw: "{} 已移除。{note}", uk: "{} видалено.{note}", p.name))
}

/// Something of the plugin is still there although its main exe is gone (an antivirus took it): it must stay removable.
pub(crate) fn leftovers(name: &str) -> bool {
    // a folder alone proves nothing: others use these names too
    match name {
        // its uninstall replays the journal
        "rust-search" => program_files().join(r"WinRust\journal\rust-search.txt").is_file() || search_files().is_ok_and(|f| !f.is_empty()),
        "topbar" => bar_left(),
        "debloat" => false,
        _ => tool_left(name),
    }
}

pub(crate) fn rollback() -> Result<String, String> {
    let _lock = changing_components()?;
    WARN.lock().unwrap().clear();
    init_soft();
    // reverse install order: rust-explorer (which switched Explorer off) goes before topbar, else the session is left with no panel and no shell
    let mut errs: Vec<String> = vec![];
    let mut stuck = false; // the file manager would not go: without its taskbar the desktop would have none at all
    for p in PLUGINS.iter().rev().filter(|p| (p.installed)() || leftovers(p.name)) {
        let Some((_, uninst)) = p.actions.filter(|_| !(stuck && p.name == "topbar")) else { continue };
        forget_kept(p.name);
        if let Err(e) = uninst() {
            stuck |= p.name == RUST_EXPLORER;
            errs.push(format!("{}: {e}", p.name));
        }
    }
    if wt_there() {
        errs.extend(wt_retire().err());
    }
    updater_sync(); // nothing left: the update task and the installer copy go too
    let warnings = WARN.lock().unwrap().join(" | ");
    let note = if warnings.is_empty() { "" } else {
        log(&format!("rollback: {warnings}"));
        t!(" Есть предупреждения (см. %ProgramData%\\plugin-launcher\\install.log).", " See warnings in %ProgramData%\\plugin-launcher\\install.log.", ja: " 警告は %ProgramData%\\plugin-launcher\\install.log を参照してください。", pt: " Veja os avisos em %ProgramData%\\plugin-launcher\\install.log.", zh: " 警告请见 %ProgramData%\\plugin-launcher\\install.log。", es: " Consulta las advertencias en %ProgramData%\\plugin-launcher\\install.log.", de: " Warnungen siehe %ProgramData%\\plugin-launcher\\install.log.", fr: " Voir les avertissements dans %ProgramData%\\plugin-launcher\\install.log.", tr: " %ProgramData%\\plugin-launcher\\install.log dosyasındaki uyarıları inceleyin.", tw: " 請參閱 %ProgramData%\\plugin-launcher\\install.log 中的警告。", uk: " Див. попередження у %ProgramData%\\plugin-launcher\\install.log.")
    };
    if errs.is_empty() {
        Ok(tf!("Все плагины удалены.{note}", "All plugins removed.{note}", ja: "すべてのプラグインを削除しました。{note}", pt: "Todos os plugins foram removidos.{note}", zh: "所有插件已移除。{note}", es: "Se quitaron todos los plugins.{note}", de: "Alle Plugins entfernt.{note}", fr: "Tous les composants ont été supprimés.{note}", tr: "Bütün pluginler yok edildi 💥.{note}", tw: "所有外掛程式已移除。{note}", uk: "Усі плагіни видалено.{note}"))
    } else {
        Err(format!("{}{note}", errs.join("; ")))
    }
}
