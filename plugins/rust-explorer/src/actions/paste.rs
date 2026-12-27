use crate::*;
use super::warn;
use super::shell_transfer::{self, AfterTransfer, DropTransfer};

pub(crate) const CLOSE_TIMER: usize = 16;
pub(crate) const RESORT_TIMER: usize = 13;

pub(super) fn clipboard_sequence() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

pub(super) fn clear_cut(completed: bool, original: u32, current: u32) -> bool {
    completed && original != 0 && original == current
}

/// Closing the window while a job or background Shell transfer runs, or pastes wait: it only hides, and closes once
/// they are done. The progress dialog, async-drop handles and the queue live on this thread.
pub(crate) fn defer_job_close(h: HWND) -> bool {
    if !at_work() || unsafe { SetTimer(h, CLOSE_TIMER, 500, None) } == 0 { return false; }
    CLOSING.set(Some(0));
    unsafe { ShowWindow(h, SW_HIDE) };
    true
}

fn at_work() -> bool { jobs::busy() || QUEUED.with_borrow(|q| !q.is_empty()) || shell_transfer::busy() }

/// CLOSE_TIMER: closes the hidden window after two idle ticks in a row, as WM_JOB comes a moment after the job's end, and
/// not under a message box about it.
pub(crate) fn finish_close(h: HWND) {
    let Some(idle) = CLOSING.get() else { return };
    if at_work() || unsafe { IsWindowEnabled(h) } == 0 { return CLOSING.set(Some(0)); }
    if idle == 0 { return CLOSING.set(Some(1)); }
    CLOSING.set(None);
    unsafe { KillTimer(h, CLOSE_TIMER); PostMessageW(h, WM_CLOSE, 0, 0); }
}

/// Another program or start asks this window for a folder: one hidden by `defer_job_close` comes back.
pub(crate) fn keep_open(h: HWND) {
    if CLOSING.take().is_some() { unsafe { KillTimer(h, CLOSE_TIMER); ShowWindow(h, SW_SHOW); } }
}

/// Transfers that arrived while a `jobs::copy` was running: one fast job at a time (see `start_transfer`).
struct Queued {
    paths: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    clipboard: u32,
    after: AfterTransfer,
    async_drop: Option<u64>,
}

thread_local! {
    static QUEUED: RefCell<Vec<Queued>> = const { RefCell::new(Vec::new()) };
    static JOB_DROPS: RefCell<std::collections::HashMap<u64, u64>> = RefCell::new(std::collections::HashMap::new()); // job -> the drop it carries out
    static CLOSING: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) }; // hidden until the jobs are done: idle ticks seen
    static CUT_PENDING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Our own copier can take `paths` into `dir` directly: no name clash other than the items themselves, and writable.
fn direct_copy(paths: &[PathBuf], dir: &Path, cut: bool) -> bool {
    // our copier leaves folder links out (no loops): one copied on its own goes to the shell, which copies what it shows
    if !cut && paths.iter().any(|p| jobs::is_folder_link(p)) { return false; }
    !(cut && paths.iter().all(|p| jobs::same_volume(p, dir))) && jobs::can_fast_copy(paths, dir) && !jobs::clashes(paths, dir) && jobs::writable(dir)
}

/// A dropped folder may hold folder links further down, which our copier leaves out: the shell copies those, as it always
/// did for drops.
fn drop_needs_shell(paths: &[PathBuf], cut: bool, after: &AfterTransfer) -> bool {
    !cut && matches!(after, AfterTransfer::Refresh) && paths.iter().any(|p| p.is_dir())
}

/// Starts a copy or move without blocking the UI thread: clean local copies/cross-volume moves use our parallel copier
/// (`jobs::copy`); conflicts, same-volume moves, folder links, protected folders and portable devices run `IFileOperation`
/// on a background STA worker thread (`shell_transfer`). Returns `true` if a transfer was started or queued.
pub(crate) fn start_transfer(
    h: HWND,
    paths: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    clipboard: u32,
    after: AfterTransfer,
    async_drop: Option<u64>,
) -> bool {
    let fast = !drop_needs_shell(&paths, cut, &after) && direct_copy(&paths, &dir, cut);
    let seq = cut.then_some(clipboard);
    if fast && !jobs::busy() {
        if jobs::copy(h as isize, paths, dir, seq) {
            if let Some(drop) = async_drop { JOB_DROPS.with_borrow_mut(|m| { m.insert(jobs::last_started(), drop); }); }
            if clipboard != 0 && cut { CUT_PENDING.set(clipboard); }
            true
        } else {
            sh::end_async_drop(async_drop, false);
            false
        }
    } else if fast {
        // One fast job runs at a time: hold this transfer until the running one finishes.
        QUEUED.with_borrow_mut(|q| q.push(Queued { paths, dir, cut, clipboard, after, async_drop }));
        if clipboard != 0 && cut { CUT_PENDING.set(clipboard); }
        true
    } else {
        shell_transfer::start_fileop(h, cut, paths, dir, if cut { clipboard } else { 0 }, after, async_drop)
    }
}

/// Handles a deferred drag-and-drop transfer posted by `IDropTarget::Drop` (`WM_DROP_TRANSFER`).
pub(crate) fn run_drop(h: HWND, drop: DropTransfer) {
    super::pasted::remember_selection();
    start_transfer(h, drop.paths, drop.dir, drop.cut, 0, drop.after, drop.async_drop);
}

/// Starts a non-blocking drop transfer directly from the UI thread (e.g. desktop icon dropped onto a folder icon).
pub(crate) fn start_drop(h: HWND, paths: Vec<PathBuf>, dir: PathBuf, cut: bool, async_drop: Option<u64>, after: AfterTransfer) {
    start_transfer(h, paths, dir, cut, 0, after, async_drop);
}

/// WM_JOB of job `id`: a drag source that waits for its files hears that they are done.
pub(crate) fn finish_job_transfer(id: u64, ok: bool) {
    let drop = JOB_DROPS.with_borrow_mut(|m| m.remove(&id));
    sh::end_async_drop(drop, ok);
}

/// Pastes what is on the system clipboard (files copied or cut here or in any other file manager).
/// Returns `true` when an asynchronous transfer was started or queued.
pub(crate) fn paste(h: HWND, dir: &PathBuf) -> bool {
    if zipx::split_zip(dir).is_some() { return false; } // an archive is read-only here
    let clipboard = clipboard_sequence();
    if shell_transfer::has_clipboard(clipboard) { return true; }
    // this cut is already on its way (the clipboard keeps it until it has arrived)
    if clipboard != 0 && CUT_PENDING.get() == clipboard && (jobs::busy() || QUEUED.with_borrow(|q| !q.is_empty())) { return true; }
    // shortcut: "cut" on a phone pastes as a copy, the originals stay
    let Some((paths, cut)) = sh::clip_get() else {
        if !sh::has_files() {
            // nothing to paste: nothing happens, as in Explorer
            if crate::clipboard_file::available() { crate::clipboard_file::paste_data(h, dir); }
            return false;
        }
        return shell_transfer::start_paste_items(h, dir.clone());
    };
    start_transfer(h, paths, dir.clone(), cut, clipboard, AfterTransfer::Paste, None)
}

/// "Paste shortcut", as in Explorer: a `.lnk` in `dir` for each file or folder on the clipboard ("name - Shortcut",
/// numbered when taken). The clipboard keeps what it holds, also after a cut. Returns the shortcuts made.
pub(crate) fn paste_shortcuts(h: HWND, dir: &PathBuf) -> Vec<PathBuf> {
    if zipx::split_zip(dir).is_some() { return Vec::new(); } // an archive is read-only here
    let Some((paths, _)) = sh::clip_get() else { return Vec::new() };
    make_shortcuts(h, &paths, dir)
}

/// A shortcut in `dir` to each of `paths` ("Paste shortcut", "Create shortcut"). Returns the ones made.
pub(crate) fn make_shortcuts(h: HWND, paths: &[PathBuf], dir: &Path) -> Vec<PathBuf> {
    let mut made = Vec::new();
    for p in paths {
        match sh::create_shortcut(p, dir) {
            Ok(lnk) => made.push(lnk),
            Err(e) => {
                warn(h, &e); // one box, not one per item: the rest would fail the same way (a read-only folder)
                break;
            }
        }
    }
    made
}

/// Whether "Create shortcut" can work on `paths`, shown in `dir`: a drive, This PC and the Recycle Bin have no file to
/// point a `.lnk` at, and This PC is no folder to put one in.
pub(crate) fn can_make_shortcuts(paths: &[PathBuf], dir: &Path) -> bool {
    !this_pc(dir) && !paths.is_empty() && paths.iter().all(|p| p.is_absolute() && p.file_name().is_some() && !is_bin(p))
}

pub(crate) fn create_shortcut_label() -> &'static str {
    t!("Создать ярлык", "Create shortcut", ja: "ショートカットの作成", pt: "Criar atalho", zh: "创建快捷方式", cs: "Vytvořit zástupce", es: "Crear acceso directo", de: "Verknüpfung erstellen", fr: "Créer un raccourci", tr: "Kısayol oluştur", tw: "建立捷徑", ko: "바로 가기 만들기", uk: "Створити ярлик")
}

pub(crate) fn paste_shortcut_label() -> &'static str {
    t!("Вставить ярлык", "Paste shortcut", ja: "ショートカットの貼り付け", pt: "Colar atalho", zh: "粘贴快捷方式", cs: "Vložit zástupce", es: "Pegar acceso directo", de: "Verknüpfung einfügen", fr: "Coller le raccourci", tr: "Kısayol yapıştır", tw: "貼上捷徑", ko: "바로 가기 붙여넣기", uk: "Вставити ярлик")
}

/// A job moved everything that was cut: the clipboard is emptied, unless something else was copied meanwhile.
pub(crate) fn cut_arrived(clipboard: u32) {
    if clear_cut(true, clipboard, clipboard_sequence()) { sh::clip_clear(); }
}

/// Starts pastes held while another job was running (see `start_transfer`); called when a job finishes.
pub(crate) fn drain_queued(h: HWND) {
    if jobs::busy() { return; }
    while let Some(Queued { paths, dir, cut, clipboard, after, async_drop }) = QUEUED.with_borrow_mut(|q| (!q.is_empty()).then(|| q.remove(0))) {
        // The disk may have changed while it waited (a name appeared, a source went away): judge it again as a fresh transfer.
        let _ = start_transfer(h, paths, dir, cut, clipboard, after, async_drop);
        if jobs::busy() { return; }
    }
    CUT_PENDING.set(0); // nothing is on its way any more: a cut that was cancelled can be pasted again
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_link_is_not_left_to_our_copier() {
        use std::os::windows::process::CommandExt;
        let d = std::env::temp_dir().join(format!("rx-linkcopy-{}", std::process::id()));
        let (real, link, to) = (d.join("real"), d.join("link"), d.join("to"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(&to).unwrap();
        let ok = std::process::Command::new("cmd").creation_flags(0x0800_0000).args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().unwrap().status.success();
        assert!(ok, "mklink /J");
        assert!(direct_copy(std::slice::from_ref(&real), &to, false));
        assert!(!direct_copy(&[real, link.clone()], &to, false));
        let _ = fs::remove_dir(&link);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_dropped_folder_is_copied_by_the_shell() {
        let d = std::env::temp_dir().join(format!("rx-dropdir-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let file = d.join("a.txt");
        fs::write(&file, b"a").unwrap();
        assert!(drop_needs_shell(&[file.clone(), d.clone()], false, &AfterTransfer::Refresh));
        assert!(!drop_needs_shell(std::slice::from_ref(&file), false, &AfterTransfer::Refresh));
        assert!(!drop_needs_shell(std::slice::from_ref(&d), false, &AfterTransfer::Paste));
        assert!(!drop_needs_shell(std::slice::from_ref(&d), true, &AfterTransfer::Refresh), "a move tells about links itself");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cancelled_cut_can_be_pasted_again() {
        CUT_PENDING.set(7);
        drain_queued(ptr::null_mut());
        assert_eq!(CUT_PENDING.get(), 0);
    }

    #[test]
    fn shortcuts_are_offered_for_files_and_folders_only() {
        let dir = Path::new(r"C:\work");
        let (file, folder) = (dir.join("a.txt"), dir.join("sub"));
        assert!(can_make_shortcuts(&[file.clone(), folder], dir));
        assert!(!can_make_shortcuts(&[], dir));
        assert!(!can_make_shortcuts(&[PathBuf::from(r"D:\")], dir), "a drive has no name to give the shortcut");
        assert!(!can_make_shortcuts(&[file.clone(), PathBuf::from(BIN)], dir));
        assert!(!can_make_shortcuts(&[file], Path::new(THIS_PC)));
    }

    #[test]
    fn cancelled_or_superseded_cut_stays_on_clipboard() {
        assert!(clear_cut(true, 10, 10));
        assert!(!clear_cut(false, 10, 10));
        assert!(!clear_cut(true, 10, 11));
        assert!(!clear_cut(true, 0, 0));
    }
}
