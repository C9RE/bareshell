use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*}, UI::Shell::*}};

thread_local! {
    static ASYNC_DROPS: RefCell<HashMap<u64, (IDataObjectAsyncCapability, DROPEFFECT)>> = RefCell::new(HashMap::new());
}
static NEXT_ASYNC_DROP: AtomicU64 = AtomicU64::new(1);

/// Effect returned synchronously from `IDropTarget::Drop` once the transfer has been queued for background execution.
/// Copies report `DROPEFFECT_COPY`; moves report `DROPEFFECT_NONE` (optimized move) so no drag source prematurely deletes
/// source files while the background move is still running or if the user cancels it.
pub(crate) fn drop_return_effect(copy: bool, eff: DROPEFFECT) -> DROPEFFECT {
    if copy { eff } else { DROPEFFECT_NONE }
}

fn begin_async_drop(o: Option<&IDataObject>, eff: DROPEFFECT) -> Option<u64> {
    let cap: IDataObjectAsyncCapability = o?.cast().ok()?;
    let async_mode = unsafe { cap.GetAsyncMode().ok()?.as_bool() };
    if !async_mode { return None; }
    unsafe { cap.StartOperation(None).ok()? };
    let id = NEXT_ASYNC_DROP.fetch_add(1, Ordering::Relaxed);
    ASYNC_DROPS.with_borrow_mut(|m| { m.insert(id, (cap, drop_return_effect(eff == DROPEFFECT_COPY, eff))); });
    Some(id)
}

/// Completes a drag source's `IDataObjectAsyncCapability` on the UI thread once the background transfer ends.
pub fn end_async_drop(id: Option<u64>, ok: bool) {
    let Some(id) = id else { return };
    let Some((cap, eff)) = ASYNC_DROPS.with_borrow_mut(|m| m.remove(&id)) else { return };
    let (hr, done_eff) = if ok { (S_OK, eff.0) } else { (E_FAIL, DROPEFFECT_NONE.0) };
    unsafe { let _ = cap.EndOperation(hr, None, done_eff); }
}

/// A file on its way out of an archive (7-Zip, WinRAR...) lies in the temporary folder, and the program it is dragged
/// from deletes it as soon as the drop returns. One that cannot be told to wait has to be answered when all is done.
fn from_temp(paths: &[PathBuf], temp: &std::path::Path) -> bool {
    let full = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    let temp = full(temp);
    let temp = std::path::Path::new(&temp);
    paths.iter().any(|p| std::path::Path::new(&full(p)).starts_with(temp))
}

/// Hands a dropped file transfer to `target`'s UI loop and returns immediately so neither the drag source (`SHDoDragDrop`)
/// nor the drop target (`IDropTarget::Drop`) blocks on file I/O.
pub(crate) fn dispatch_drop(
    target: isize,
    o: Option<&IDataObject>,
    paths: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    eff: DROPEFFECT,
    after: crate::actions::AfterTransfer,
) -> DROPEFFECT {
    let async_drop = begin_async_drop(o, eff);
    if async_drop.is_none() && from_temp(&paths, &std::env::temp_dir()) {
        let done = crate::actions::run_now(target as _, cut, paths, dir);
        return if done { drop_return_effect(!cut, eff) } else { DROPEFFECT_NONE };
    }
    let transfer = crate::actions::DropTransfer { paths, dir, cut, async_drop, after };
    if crate::wm::DROP_TRANSFER.post(target, transfer).is_ok() {
        drop_return_effect(!cut, eff)
    } else {
        end_async_drop(async_drop, false);
        DROPEFFECT_NONE
    }
}

#[cfg(test)]
mod async_drop_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[implement(IDataObject, IDataObjectAsyncCapability)]
    struct MockAsyncData {
        async_mode: bool,
        started: Arc<Mutex<u32>>,
        ended: Arc<Mutex<Vec<(HRESULT, u32)>>>,
    }

    impl IDataObject_Impl for MockAsyncData_Impl {
        fn GetData(&self, _: *const FORMATETC) -> Result<STGMEDIUM> { Err(E_NOTIMPL.into()) }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn QueryGetData(&self, _: *const FORMATETC) -> HRESULT { DV_E_FORMATETC }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT { E_NOTIMPL }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> { Err(E_NOTIMPL.into()) }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    }

    impl IDataObjectAsyncCapability_Impl for MockAsyncData_Impl {
        fn SetAsyncMode(&self, _: BOOL) -> Result<()> { Ok(()) }
        fn GetAsyncMode(&self) -> Result<BOOL> { Ok(BOOL::from(self.async_mode)) }
        fn StartOperation(&self, _: Ref<'_, IBindCtx>) -> Result<()> {
            *self.started.lock().unwrap() += 1;
            Ok(())
        }
        fn InOperation(&self) -> Result<BOOL> { Ok(BOOL::from(true)) }
        fn EndOperation(&self, hresult: HRESULT, _: Ref<'_, IBindCtx>, dweffects: u32) -> Result<()> {
            self.ended.lock().unwrap().push((hresult, dweffects));
            Ok(())
        }
    }

    #[test]
    fn drop_return_effect_uses_optimized_move_and_preserves_copy() {
        assert_eq!(drop_return_effect(true, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drop_return_effect(false, DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }

    #[test]
    fn files_out_of_an_archive_are_known_by_the_temporary_folder() {
        let base = std::env::temp_dir().join(format!("rx-from-temp-{}", std::process::id()));
        let (temp, home) = (base.join("Temp"), base.join("home"));
        for d in [&temp, &home] { std::fs::create_dir_all(d).unwrap(); }
        let (t, u) = (temp.join("7zO1"), home.join("a.txt"));
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(t.join("a.txt"), "x").unwrap();
        std::fs::write(&u, "x").unwrap();
        assert!(from_temp(&[t.join("a.txt")], &temp));
        assert!(from_temp(&[u.clone(), PathBuf::from(t.join("a.txt").to_string_lossy().to_uppercase())], &temp));
        assert!(!from_temp(&[u], &temp));
        assert!(!from_temp(&[], &temp));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_source_that_cannot_wait_gets_its_answer_when_the_files_are_there() {
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        unsafe { OleInitialize(None).unwrap() };
        let base = std::env::temp_dir().join(format!("rx-drop-now-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, dst) = (base.join("7zO2"), base.join("dst"));
        for d in [&src, &dst] { std::fs::create_dir_all(d).unwrap(); }
        std::fs::write(src.join("a.txt"), "from an archive").unwrap();
        let obj: IDataObject = MockAsyncData { async_mode: false, started: Default::default(), ended: Default::default() }.into();
        let eff = dispatch_drop(0, Some(&obj), vec![src.join("a.txt")], dst.clone(), false, DROPEFFECT_COPY, crate::actions::AfterTransfer::Refresh);
        std::fs::remove_dir_all(&src).unwrap(); // what 7-Zip does now
        assert_eq!(eff, DROPEFFECT_COPY);
        assert_eq!(std::fs::read_to_string(dst.join("a.txt")).unwrap(), "from an archive");
        let _ = std::fs::remove_dir_all(&base);
        unsafe { OleUninitialize() };
    }

    #[test]
    fn dispatch_drop_starts_and_finishes_async_capability_without_blocking() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        let started = Arc::new(Mutex::new(0u32));
        let ended = Arc::new(Mutex::new(Vec::new()));
        let obj: IDataObject = MockAsyncData { async_mode: true, started: started.clone(), ended: ended.clone() }.into();

        // Failed post (null HWND) immediately ends the async operation with E_FAIL and returns NONE.
        let eff = dispatch_drop(0, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), false, DROPEFFECT_COPY, crate::actions::AfterTransfer::Refresh);
        assert_eq!(eff, DROPEFFECT_NONE);
        assert_eq!(*started.lock().unwrap(), 1);
        assert_eq!(*ended.lock().unwrap(), vec![(E_FAIL, DROPEFFECT_NONE.0)]);

        // Valid HWND posts WM_DROP_TRANSFER immediately and defers EndOperation until transfer completion.
        let cls = crate::w("RxDispatchDropTestWnd");
        let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null())
        };
        assert!(!hwnd.is_null());

        let eff = dispatch_drop(hwnd as isize, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), true, DROPEFFECT_MOVE, crate::actions::AfterTransfer::Refresh);
        assert_eq!(eff, DROPEFFECT_NONE, "move drop reports NONE (optimized move)");
        assert_eq!(*started.lock().unwrap(), 2);
        assert_eq!(ended.lock().unwrap().len(), 1, "EndOperation waits for background transfer completion");

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { PeekMessageW(&mut msg, hwnd, crate::wm::WM_DROP_TRANSFER, crate::wm::WM_DROP_TRANSFER, PM_REMOVE) }, 0);
        let drop_req = unsafe { crate::wm::DROP_TRANSFER.take(msg.wParam) };
        assert!(drop_req.cut);
        assert!(drop_req.async_drop.is_some());
        end_async_drop(drop_req.async_drop, true);
        assert_eq!(ended.lock().unwrap().last().copied(), Some((S_OK, DROPEFFECT_NONE.0)), "a move is ours alone: the source must not delete what was skipped");
        unsafe { DestroyWindow(hwnd) };
    }
}
