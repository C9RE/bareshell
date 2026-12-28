//! rust-explorer: things inside a .zip as files on disk, for the clipboard, a drag and "open".

use super::*;
use crate::exact as fs;

/// Things from an archive as real files in a temp folder: the clipboard, drag and "open with" need files on disk. One path per name.
/// Untouched folders of earlier days are cleaned up here.
pub(crate) fn materialize(arc: &Path, names: &[String]) -> Result<Vec<PathBuf>, String> {
    let out = temp_out();
    zipx::extract_some(arc, names, &out)?;
    Ok(taken_out(&out, names))
}

/// A new temp folder for things from an archive.
fn temp_out() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let root = env::temp_dir().join("WinRust-zip");
    clean_old(&root, std::time::SystemTime::now());
    // never into a folder an earlier run (same process id) left behind
    loop {
        let out = root.join(format!("{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        if !out.exists() { break out; }
    }
}

/// `names` are in the temp folder `out` now: one path for each.
pub(crate) fn taken_out(out: &Path, names: &[String]) -> Vec<PathBuf> {
    let _ = std::fs::write(out.with_extension("done"), ""); // newer than anything just taken out
    // where the extraction put them: a name Windows cannot store was changed on the way out
    names.iter().filter_map(|n| zipx::safe_path(out, n.rsplit('/').next().unwrap_or(n)).ok().flatten()).collect()
}

/// Much to take out of an archive: a job with its progress and Cancel does it, then opens the file or fills the clipboard.
/// False: not in an archive, or small enough to do at once.
pub(super) fn taken_by_job(h: HWND, paths: &[PathBuf], open: bool) -> bool {
    const BIG: u64 = 32 << 20;
    let Some((arc, names)) = zip_names(paths).filter(|(arc, names)| zipx::size_of(arc, names) > BIG) else { return false };
    jobs::take_out(h as isize, arc, names, temp_out(), open);
    true
}

/// A drag needs the files on disk before it starts, and taking much out of an archive froze the window (#3529): the job
/// takes it out to the clipboard instead, and the user is told to paste.
pub(crate) fn drag_taken_by_job(h: HWND, paths: &[PathBuf]) -> bool {
    let busy = jobs::busy(); // then the job is refused with its own words
    if !taken_by_job(h, paths, false) { return false; }
    if !busy { warn(h, t!("Это слишком много, чтобы перетащить из архива сразу. Файлы распаковываются в буфер обмена: когда закончится, вставьте их (Ctrl+V).", "This is too much to drag out of the archive at once. It is being taken out to the clipboard: when that is done, paste it (Ctrl+V).", ja: "一度にドラッグして取り出すには大きすぎます。クリップボードに展開しています。完了したら貼り付けてください (Ctrl+V)。", pt: "É grande demais para arrastar do arquivo de uma vez. Está sendo extraído para a área de transferência: ao terminar, cole (Ctrl+V).", zh: "内容太大，无法直接从压缩包中拖出。正在解压到剪贴板：完成后请粘贴 (Ctrl+V)。", es: "Es demasiado para arrastrarlo del archivo de una vez. Se está extrayendo al portapapeles: cuando termine, péguelo (Ctrl+V).", tw: "內容太大，無法直接從壓縮檔中拖出。正在解壓縮到剪貼簿：完成後請貼上 (Ctrl+V)。", uk: "Це забагато, щоб перетягнути з архіву одразу. Файли розпаковуються в буфер обміну: коли завершиться, вставте їх (Ctrl+V).", fr: "C’est trop volumineux pour être glissé hors de l’archive d’un coup. L’extraction vers le presse-papiers est en cours : une fois terminée, collez (Ctrl+V).", de: "Das ist zu viel, um es direkt aus dem Archiv zu ziehen. Es wird in die Zwischenablage entpackt: danach einfügen (Strg+V).", tr: "Arşivden tek seferde sürüklemek için fazla büyük. Panoya çıkarılıyor: bitince yapıştırın (Ctrl+V).", cs: "Na přetažení z archivu najednou je toho příliš. Rozbaluje se do schránky: po dokončení vložte (Ctrl+V).", ko: "압축 파일에서 한 번에 끌어내기에는 너무 큽니다. 클립보드로 압축을 푸는 중입니다. 끝나면 붙여넣으세요(Ctrl+V).")); }
    true
}

/// Copy / Cut of `paths`, things in an archive too.
pub(crate) fn copy_paths(h: HWND, paths: &[PathBuf], cut: bool) {
    if taken_by_job(h, paths, false) { return; }
    match real_paths(paths) {
        Ok(p) => if let Err(e) = sh::clip_set(h, &p, cut && !in_zip()) { warn(h, &e.message()) },
        Err(e) => warn(h, &e),
    }
}

/// Deletes the extractions finished more than a day before `now` that nobody has touched since: a file edited or put there
/// exists nowhere else. One without its marker is unfinished or of unknown age, and stays.
pub(super) fn clean_old(root: &Path, now: std::time::SystemTime) {
    let Some(before) = now.checked_sub(std::time::Duration::from_secs(86_400)) else { return };
    if !touched(root).is_ok_and(|(folder, _)| folder) { return; }
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_some_and(is_marker) { let _ = remove_untouched(&e.path(), before); }
    }
}

/// `<process id>-<counter>.done`, as `taken_out` names it.
fn is_marker(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(".done").and_then(|s| s.split_once('-')).is_some_and(|(pid, n)| number(pid) && number(n))
}

/// Any doubt or error leaves what is still there. Only what was seen untouched is deleted, by name and never recursively:
/// a file that arrives meanwhile keeps its folder.
fn remove_untouched(marker: &Path, before: std::time::SystemTime) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    let m = fs::symlink_metadata(marker)?;
    if !m.is_file() || m.len() != 0 || m.modified()? >= before { return Ok(()); }
    let (dir, since) = (marker.with_extension(""), m.last_write_time());
    if fs::symlink_metadata(&dir).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) { return fs::remove_file(marker); }
    let mut seen = Vec::new();
    if !untouched(&dir, since, &mut seen)? { return Ok(()); }
    for (path, folder) in seen {
        if folder { fs::remove_dir(path)?; continue; }
        if touched(&path)?.1 > since { return Ok(()); } // saved while the others were looked at
        fs::remove_file(path)?;
    }
    fs::remove_file(marker)
}

/// Nothing in `path`, nor itself, was touched after `since`. `seen`: all of it, a folder after its contents.
fn untouched(path: &Path, since: u64, seen: &mut Vec<(PathBuf, bool)>) -> std::io::Result<bool> {
    let (folder, at) = touched(path)?;
    if at > since { return Ok(false); }
    if folder {
        for e in fs::read_dir(path)? {
            if !untouched(&e?.path(), since, seen)? { return Ok(false); }
        }
    }
    seen.push((path.to_path_buf(), folder));
    Ok(true)
}

/// Whether `path` is a folder, and when it last changed (FILETIME). A file moved or copied here keeps its old write time, but
/// not its change time (0 where the file system has none). A link is an error: what it leads to is not ours.
fn touched(path: &Path) -> std::io::Result<(bool, u64)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let f = fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(fs::exact(path))?;
    let mut i: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandleEx(f.as_raw_handle(), FileBasicInfo, &mut i as *mut _ as _, size_of::<FILE_BASIC_INFO>() as u32) } == 0 { return Err(std::io::Error::last_os_error()); }
    if i.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { return Err(std::io::ErrorKind::Unsupported.into()); }
    Ok((i.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0, i.LastWriteTime.max(i.ChangeTime) as u64))
}

/// `paths` as files on disk: unchanged, or taken out of the archive they are in first.
pub(crate) fn real_paths(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    match zip_names(paths) {
        Some((arc, names)) => materialize(&arc, &names),
        None => Ok(paths.to_vec()),
    }
}

/// Such a job is done: the file opens, or the files are on the clipboard.
pub(crate) fn taken(h: HWND, mut files: Vec<PathBuf>, open: bool) {
    if open { unsafe { activate(h, files.remove(0), false) } } else if let Err(e) = sh::clip_set(h, &files, false) { warn(h, &e.message()) }
}
