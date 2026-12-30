//! topbar: Dynamic Island: a browser has finished a download. Browsers write into a file with an ending of their own and
//! rename it when it is complete: Windows tells of that rename, so nothing is read or polled.
use super::*;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW};

static DONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A file no browser has finished yet: Chrome, Edge and their kin, Firefox, Opera.
fn unfinished(name: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    matches!(end.as_str(), "crdownload" | "part" | "opdownload")
}

/// The finished files in one batch of folder news. `old`: the last name something was renamed from, which may stand at the
/// end of the batch before.
fn finished(news: &[(u32, String)], old: &mut Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    for (action, name) in news {
        match *action {
            FILE_ACTION_RENAMED_OLD_NAME => *old = Some(name.clone()),
            FILE_ACTION_RENAMED_NEW_NAME => {
                if old.take().is_some_and(|o| unfinished(&o)) && !unfinished(name) { out.push(name.clone()); }
            }
            _ => {}
        }
    }
    out
}

/// FILE_NOTIFY_INFORMATION entries: next offset, action, name length in bytes, name.
fn parse(d: &[u8]) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    loop {
        let u = |o: usize| d.get(at + o..at + o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let (Some(next), Some(action), Some(len)) = (u(0), u(4), u(8)) else { return out };
        let Some(name) = d.get(at + 12..at + 12 + len as usize) else { return out };
        out.push((action, String::from_utf16_lossy(&name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())));
        if next == 0 { return out; }
        at += next as usize;
    }
}

/// Watches the Downloads folder, once, from the first time the island tells of changes. The thread sleeps in Windows.
pub(super) fn watch() {
    static WATCHING: AtomicBool = AtomicBool::new(false);
    if WATCHING.swap(true, Relaxed) { return; }
    let started = crate::shared::spawn(|| unsafe {
        let Some(dir) = folder() else { return };
        let h = CreateFileW(wide(&dir).as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut());
        if h == INVALID_HANDLE_VALUE { return; }
        let mut buf = vec![0u32; 4096]; // the entries are DWORD-aligned
        let mut old = None;
        loop {
            let mut n = 0;
            if ReadDirectoryChangesW(h, buf.as_mut_ptr().cast(), 16_384, 0, FILE_NOTIFY_CHANGE_FILE_NAME, &mut n, null_mut(), None) == 0 { break; }
            let bytes = std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), (n as usize).min(16_384));
            if !hud_on() { break; } // switched off: update() starts it again
            let done = finished(&parse(bytes), &mut old);
            let isl = HWND_ISL.load(Relaxed) as HWND;
            if !done.is_empty() && !isl.is_null() {
                DONE.lock().unwrap().extend(done);
                PostMessageW(isl, WM_DOWNLOADED, 0, 0);
            }
        }
        CloseHandle(h);
        WATCHING.store(false, Relaxed); // also when the folder is gone or its drive went away
    });
    if !started { WATCHING.store(false, Relaxed); }
}

unsafe fn folder() -> Option<String> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath}};
    let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    s
}

/// On the bar's thread: says which one is there.
pub(super) fn tell() {
    let done = std::mem::take(&mut *DONE.lock().unwrap());
    let Some(name) = done.last() else { return };
    announce(G_DOWN, &tf!("Загружено: {name}", "Downloaded {name}", ja: "ダウンロード完了: {name}", pt: "Baixado: {name}", zh: "已下载 {name}", cs: "Staženo: {name}", es: "Descargado: {name}", de: "Heruntergeladen: {name}", fr: "Téléchargé : {name}", tr: "İndirildi: {name}", tw: "已下載 {name}", ko: "다운로드 완료: {name}", uk: "Завантажено: {name}"), 4000);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(next: u32, action: u32, name: &str) -> Vec<u8> {
        let n: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut v = [next, action, n.len() as u32].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        v.extend(n);
        v.resize(next.max(v.len() as u32) as usize, 0);
        v
    }

    #[test]
    fn only_a_browsers_finished_file_is_told() {
        let (from, to) = (FILE_ACTION_RENAMED_OLD_NAME, FILE_ACTION_RENAMED_NEW_NAME);
        let mut old = None;
        let news = |v: &[(u32, &str)]| v.iter().map(|(a, n)| (*a, n.to_string())).collect::<Vec<_>>();
        assert_eq!(finished(&news(&[(from, "Unconfirmed 12.crdownload"), (to, "a.zip")]), &mut old), ["a.zip"]);
        assert_eq!(finished(&news(&[(from, "x.PART"), (to, "b.iso"), (from, "b.iso"), (to, "c.iso")]), &mut old), ["b.iso"]); // the second is the user's own rename
        assert!(finished(&news(&[(from, "random.tmp"), (to, "Unconfirmed 3.crdownload")]), &mut old).is_empty());
        assert!(finished(&news(&[(from, "d.crdownload")]), &mut old).is_empty()); // the rest comes with the next batch
        assert_eq!(finished(&news(&[(to, "d.pdf")]), &mut old), ["d.pdf"]);
    }

    #[test]
    fn folder_news_is_read_and_never_past_its_end() {
        let mut d = entry(32, 4, "a.part");
        d.extend(entry(0, 5, "é.zip"));
        assert_eq!(parse(&d), [(4, "a.part".to_string()), (5, "é.zip".to_string())]);
        assert!(parse(&[]).is_empty()); // too much at once: Windows sends nothing
        assert_eq!(parse(&d[..40]).len(), 1);
        assert_eq!(parse(&entry(9000, 4, "a")[..14]).len(), 1);
    }
}
