use crate::*;

/// The `startup` lines: at the card's own start (logon).
pub(crate) unsafe fn run_startups(mods: &[winrust_common::mods::Mod]) {
    for m in mods {
        if let winrust_common::mods::Mod::Startup { cmd, .. } = m {
            run_mod_cmd(cmd);
        }
    }
}

/// A mod's command: a script mod's closure (on a worker thread, so a slow script never freezes the card), else a command line.
pub(crate) unsafe fn run_mod_cmd(cmd: &str) {
    let Some(rest) = cmd.strip_prefix(quick::SCRIPT) else {
        let (file, args) = command_parts(cmd);
        start_cmd(file, args, false, None);
        return;
    };
    let Some((si, which)) = rest.split_once(':') else { return };
    let Some(sc) = si.parse::<usize>().ok().and_then(|i| st(|s| s.scripts.get(i).and_then(|x| x.2.clone()))) else { return };
    let (hot, idx) = (which.starts_with('h'), which[1..].parse::<usize>().unwrap_or(usize::MAX));
    std::thread::spawn(move || {
        let f = if hot { sc.hotkeys.get(idx).map(|x| &x.1) } else { sc.commands.get(idx).map(|x| &x.1) };
        if let Some(Err(e)) = f.map(|f| sc.call(f, ())) {
            note(&winrust_common::tf!("Ошибка в моде: {e}", "Mod error: {e}", ja: "MOD のエラー: {e}", pt: "Erro no mod: {e}", zh: "模组错误：{e}", es: "Error del mod: {e}", de: "Mod-Fehler: {e}", fr: "Erreur du mod : {e}", tr: "Mod hatası: {e}", tw: "模組錯誤：{e}", uk: "Помилка в моді: {e}"), MB_ICONERROR);
        }
    });
}

/// What Enter does on an instant row (quick.rs).
pub(crate) unsafe fn quick_act(h: HWND, act: &str) {
    if let Some(text) = act.strip_prefix("copy:") {
        let equation = if GetKeyState(VK_SHIFT as i32) < 0 {
            let q = st(|s| String::from_utf16_lossy(&s.text));
            quick::expression(&q).filter(|_| quick::calc(&q).is_some()).map(|(e, _)| format!("{e}={text}"))
        } else { None };
        set_clip(equation.as_deref().unwrap_or(text));
    } else if let Some(url) = act.strip_prefix("sopen:") {
        if script::may_open(url) {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL); // a mod's search row: sandbox rules
        }
    } else if let Some(cmd) = act.strip_prefix("run:") {
        run_mod_cmd(cmd);
    } else if let Some(pid) = act.strip_prefix("kill:").and_then(|p| p.parse().ok()) {
        winrust_common::proc::kill(pid);
    } else if act == "issue" {
        issue_win::open(h);
    } else if act == "mods" {
        if let Some(d) = winrust_common::mods::dir() {
            let _ = fs::create_dir_all(&d);
            open_path(d.to_string_lossy().into_owned());
        }
    }
}

pub(crate) unsafe fn get_clip() -> String {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    if OpenClipboard(null_mut()) == 0 {
        return String::new();
    }
    let g = GetClipboardData(13); // CF_UNICODETEXT
    let mut s = String::new();
    if !g.is_null() {
        let p = GlobalLock(g as _) as *const u16;
        if !p.is_null() {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            GlobalUnlock(g as _);
        }
    }
    CloseClipboard();
    s
}

pub(crate) unsafe fn set_clip(text: &str) {
    let _ = try_copy(GetActiveWindow(), text);
}
pub(crate) unsafe fn try_copy(h: HWND, text: &str) -> bool {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    let w = wide(text);
    if OpenClipboard(h) == 0 {
        return false;
    }
    EmptyClipboard();
    let mut ok = false;
    let g = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if !g.is_null() {
        let data = GlobalLock(g);
        if !data.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), data as *mut u16, w.len());
            GlobalUnlock(g);
            ok = !SetClipboardData(13, g as _).is_null();
        }
        if !ok {
            GlobalFree(g);
        }
    }
    CloseClipboard();
    ok
}

// Mod hotkeys: ids from MOD_KEY0 up, re-registered on every open so an edited mod file takes effect without a restart.
