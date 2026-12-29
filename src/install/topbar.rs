//! topbar: the bottom bar instead of the taskbar, plus reshell hotkeys and the PowerShell profile block.
use crate::*;

pub(crate) fn bar_dir() -> PathBuf {
    program_files().join("topbar")
}

/// Its programs, the main one last.
const BAR_EXES: [&str; 3] = ["reshell.exe", "oxid-settings.exe", "topbar.exe"];

/// Something of the bar is still there: one of its programs, or, when an antivirus took all of them, a hidden Windows
/// taskbar or a start at sign-in.
pub(super) fn bar_left() -> bool {
    super::owned::found(&bar_dir(), &BAR_EXES, |_| false).is_ok_and(|f| !f.is_empty()) || taskbar_saved() || ["topbar", "reshell"].iter().any(|n| starts_at_logon(n))
}

/// The task or Run value `n` starts our program of that name.
fn starts_at_logon(n: &str) -> bool {
    let exe = bar_dir().join(format!("{n}.exe")).to_string_lossy().to_lowercase();
    let task = Path::new(&winrust_common::launch::system_program("cmd.exe")).with_file_name("Tasks").join(n);
    // Windows keeps a task as a UTF-16 file
    let task = fs::read(task).map(|b| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
    task.is_ok_and(|t| t.to_lowercase().contains(&exe)) || reg_str(RUN_KEY, n).is_some_and(|v| v.to_lowercase().contains(&exe))
}

pub(crate) const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

// PowerShell profile block (profile.ps1 next to this file: zoxide, grep->rg, ll->eza, cat->bat) that lives exactly as long as topbar is installed.
// Written to Windows PowerShell 5.1 and, if installed, pwsh 7 (each has its own $PROFILE).
// The profile is the signed-in user's (session.rs), also when UAC was answered with another administrator.
// $o = the profile as it is, $t = without our block, $c = the encoding to write it back with. PowerShell 5.1's Get-Content takes
// UTF-8 without a BOM for ANSI, so the file is read through .NET: UTF-8 or a BOM; anything else byte for byte as Latin-1.
pub(crate) fn ps_strip() -> String {
    format!(r"$ErrorActionPreference='Stop'; {} $c=New-Object Text.UTF8Encoding($true,$true); $o=''; if(Test-Path -LiteralPath $p){{try{{$r=New-Object IO.StreamReader($p,$c,$true); try{{$o=$r.ReadToEnd(); $c=$r.CurrentEncoding}}finally{{$r.Close()}}}}catch{{$c=[Text.Encoding]::GetEncoding(28591); $o=[IO.File]::ReadAllText($p,$c)}}}}; $t=[regex]::Replace($o,'(?s)# >>> topbar >>>.*?# <<< topbar <<<\r?\n?','');", profile_path())
}
pub(crate) const PS_BLOCK: &str = include_str!("profile.ps1");
pub(crate) const SHELLS: [&str; 2] = ["powershell", "pwsh"];

// Where scripts are not allowed (the Windows default is Restricted) a profile only prints an error in every new window, so
// there the block is not written and an earlier one is taken out. Process scope is ours, not the user's: skipped.
pub(crate) fn profile_install() -> Result<(), String> {
    let add = "New-Item -Force -ItemType Directory (Split-Path $p) | Out-Null; [IO.File]::WriteAllText($p, $t.TrimEnd() + [Environment]::NewLine + $b + [Environment]::NewLine, $c)";
    let remove = "if($t.Trim()){[IO.File]::WriteAllText($p, $t, $c)}else{Remove-Item -LiteralPath $p}";
    shells_run(&format!("{}$b=@'\n{PS_BLOCK}'@; $e=Get-ExecutionPolicy -List | Where-Object {{$_.Scope -ne 'Process' -and $_.ExecutionPolicy -ne 'Undefined'}} | Select-Object -First 1; if([string]$e.ExecutionPolicy -match '^(RemoteSigned|Unrestricted|Bypass)$'){{{add}}}elseif($o.Contains('# >>> topbar >>>')){{{remove}}}", ps_strip()))
}

pub(crate) fn profile_uninstall() -> Result<(), String> {
    // a profile without our block is left as it is; one with nothing but the block is deleted
    shells_run(&format!("{} if($t -ne $o){{if($t.Trim()){{[IO.File]::WriteAllText($p, $t, $c)}}else{{Remove-Item -LiteralPath $p}}}}", ps_strip()))
}

/// Runs `script` in every shell. Only the first (always present) can fail the call: a missing pwsh is not an error.
pub(crate) fn shells_run(script: &str) -> Result<(), String> {
    let r = run(&winrust_common::launch::system_program(SHELLS[0]), &["-NoProfile", "-Command", script]);
    let _ = run(&winrust_common::launch::system_program(SHELLS[1]), &["-NoProfile", "-Command", script]);
    r
}

pub(crate) fn bar_install() -> Result<(), String> {
    let had = bar_dir().join("topbar.exe").is_file();
    let r = with_payload(&["topbar.exe", "rs-du.exe", "reshell.exe", "oxid-settings.exe"], |d| {
        fs::create_dir_all(bar_dir()).map_err(|e| e.to_string())?;
        let _ = run("taskkill", &["/f", "/im", "oxid-settings.exe"]);
        put(&d.join("oxid-settings.exe"), &bar_dir().join("oxid-settings.exe"))?;
        let dst = bar_dir().join("topbar.exe");
        let _ = run("taskkill", &["/f", "/im", "topbar.exe"]);
        put(&d.join("topbar.exe"), &dst)?;
        fs::create_dir_all(tm_dir()).map_err(|e| e.to_string())?;
        put(&d.join("rs-du.exe"), &tm_dir().join("rs-du.exe"))?; // topbar menu "Чистильщик диска"
        let rsh = bar_dir().join("reshell.exe"); // Win+1/2/3 desktop hotkeys, no args = hotkeys
        let _ = run("taskkill", &["/f", "/im", "reshell.exe"]);
        put(&d.join("reshell.exe"), &rsh)?;
        if logon_task("reshell", &rsh) {
            let _ = run("reg", &["delete", RUN_KEY, "/v", "reshell", "/f"]);
        } else {
            run("reg", &["add", RUN_KEY, "/v", "reshell", "/t", "REG_SZ", "/d", &format!("\"{}\"", rsh.display()), "/f"])?; // fallback
        }
        let _ = winrust_common::launch::program(&rsh.to_string_lossy());
        run(dst.to_str().unwrap(), &["--restore"])?; // clean state in case a killed instance left the taskbar hidden
        // The bar runs elevated (a task with the highest run level starts it at logon without a UAC prompt): that lets it close
        // elevated windows and click elevated apps' tray icons. It starts everything else through explorer, i.e. unelevated.
        // Fallback when the task cannot be made: the plain Run key and a normal-rights bar.
        if user_task("topbar", &dst, "", true, crate::task::When::Logon).is_ok() && crate::task::run("topbar").is_ok() {
            let _ = run("reg", &["delete", RUN_KEY, "/v", "topbar", "/f"]);
        } else {
            WARN.lock().unwrap().push(t!("задача topbar не создана: запуск через Run, без прав администратора", "topbar task was not created: it starts via Run, without administrator rights", ja: "topbar タスクを作成できませんでした: 管理者権限なしで Run 経由で起動します", pt: "a tarefa topbar não foi criada: ela inicia pelo Run, sem direitos de administrador", zh: "topbar 计划任务未创建：它将通过 Run 启动，没有管理员权限", es: "no se creó la tarea topbar: se inicia mediante Run, sin permisos de administrador", de: "Aufgabe topbar wurde nicht erstellt: Sie startet über Run, ohne Administratorrechte", fr: "la tâche topbar n’a pas été créée : elle démarre via Run, sans droits d’administrateur", tr: "topbar görevi oluşturulamadı: yönetici izni olmadan Çalıştır üzerinden başlayacak", tw: "未建立 topbar 排程工作：它將透過 Run 機碼啟動，且不具系統管理員權限", uk: "завдання topbar не створено: запуск через Run, без прав адміністратора").into());
            run("reg", &["add", RUN_KEY, "/v", "topbar", "/t", "REG_SZ", "/d", &format!("\"{}\"", dst.display()), "/f"])?;
            let _ = winrust_common::launch::program(&dst.to_string_lossy()); // normal user token, like rs-launcher
        }
        soft(t!("профиль PowerShell не записан", "PowerShell profile was not written", ja: "PowerShell プロファイルを書き込めませんでした", pt: "o perfil do PowerShell não foi gravado", zh: "PowerShell 配置文件未写入", es: "no se escribió el perfil de PowerShell", de: "Das PowerShell-Profil wurde nicht geschrieben", fr: "le profil PowerShell n’a pas été écrit", tr: "PowerShell profili yazılamadı", tw: "未寫入 PowerShell 設定檔", uk: "профіль PowerShell не записано"), profile_install()); // a shell nicety, must not fail the bar install
        Ok(())
    });
    // An update that stopped halfway (disk full, an antivirus) has already closed the bar, and a bar closed that way does not
    // give the Windows taskbar back: the installed one starts again, or there is no taskbar until the next sign-in.
    if r.is_err() && had && bar_dir().join("topbar.exe").is_file() && crate::task::run("topbar").is_err() {
        let _ = winrust_common::launch::program(&bar_dir().join("topbar.exe").to_string_lossy());
    }
    r
}

/// The bar hid the Windows taskbar and the mode the user had is still written down.
fn taskbar_saved() -> bool {
    env::var_os("APPDATA").is_some_and(|d| Path::new(&d).join("topbar-taskbar-state.txt").is_file())
}

/// The bar has not given the Windows taskbar back: its mode is still written down, or the window is there but not shown.
fn taskbar_hidden() -> bool {
    let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
    taskbar_saved() || (!tray.is_null() && unsafe { IsWindowVisible(tray) } == 0)
}

/// The bar's exe is gone and the Windows taskbar is still hidden: there is none at all.
pub(crate) fn bar_gone() -> bool {
    bar_dir().is_dir() && bar_dir().join("topbar.exe").try_exists().is_ok_and(|e| !e) && taskbar_hidden()
}

/// An antivirus took the bar: the one carried here gives the Windows taskbar back; if that one is taken too, a restarted
/// Explorer shows its own again.
pub(crate) fn taskbar_back() {
    let r = with_payload(&["topbar.exe"], |d| staged(&d.join("topbar.exe")).and_then(|_| run(&d.join("topbar.exe").display().to_string(), &["--restore"])));
    if let Err(e) = r {
        log(&format!("topbar --restore: {e}"));
        if !rx_dir().join("rust-explorer.exe").is_file() {
            winrust_common::settings::restart_explorer_shell();
        }
    }
}

pub(crate) fn bar_uninstall() -> Result<(), String> {
    let _ = run("reg", &["delete", RUN_KEY, "/v", "topbar", "/f"]);
    let _ = crate::task::delete("topbar");
    let _ = run("reg", &["delete", RUN_KEY, "/v", "reshell", "/f"]);
    let _ = crate::task::delete("reshell");
    let _ = run("taskkill", &["/f", "/im", "reshell.exe"]);
    let _ = run("taskkill", &["/f", "/im", "topbar.exe"]);
    let _ = run("taskkill", &["/f", "/im", "oxid-settings.exe"]);
    let _ = profile_uninstall();
    let exe = bar_dir().join("topbar.exe"); // a killed bar cannot restore the taskbar itself
    let r = if exe.is_file() {
        run(exe.to_str().unwrap(), &["--restore"])
    } else if !taskbar_hidden() {
        Ok(()) // the bar never ran (a failed first install): the user's taskbar stays as they set it
    } else {
        taskbar_back();
        Ok(())
    };
    if !rx_dir().join("rust-explorer.exe").is_file() {
        winrust_common::settings::ensure_explorer_shell(); // with rust-explorer still there, rs-shell keeps the session
        if r.is_ok() && !winrust_common::settings::ensure_taskbar_drawn() {
            log("the Windows taskbar came back empty: Explorer was started again");
        }
    }
    // topbar.cfg: written by old launchers. A failed restore keeps the exe, so the uninstall can be repeated
    let r = r.and_then(|_| super::owned::found(&bar_dir(), &BAR_EXES, |f| f == "topbar.cfg")).and_then(|f| super::owned::remove(&bar_dir(), &f));
    cleaner_release(tm_dir().join("rtaskmgr-win32.exe").is_file());
    r
}
