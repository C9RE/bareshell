//! Deleting to the Recycle Bin through the shell.
use std::{ffi::c_void, path::PathBuf, sync::{Arc, Mutex}};
use windows::{core::*, Win32::{Foundation::*, System::Com::*, UI::Shell::*}};
use super::{Outcome, failed, fileop::item, finish, portable::name_of};

/// Delete to the Recycle Bin with a progress sink, so the undo record knows exactly which items succeeded and
/// where the shell put them without scanning every drive twice. `asked`: the user agreed in our own box already.
pub fn delete_recycle(h: *mut c_void, from: &PathBuf, asked: bool, job: Arc<crate::jobs::Progress>) -> DeleteResult {
    delete(h, std::slice::from_ref(from), asked, job, false).0
}

/// All of `from` in one operation, so that Windows asks once about what a drive without a bin deletes for good. It stops at
/// the first failure; also returns the item that failed, when it is known. An item the shell does not find (gone since, or a
/// name it cannot take) does not hold up the others: it is the failure once they are deleted.
pub fn delete_all(h: *mut c_void, from: &[PathBuf], asked: bool, job: Arc<crate::jobs::Progress>) -> (DeleteResult, Option<PathBuf>) {
    delete(h, from, asked, job, true)
}

fn delete(h: *mut c_void, from: &[PathBuf], asked: bool, job: Arc<crate::jobs::Progress>, many: bool) -> (DeleteResult, Option<PathBuf>) {
    let items = Arc::new(Mutex::new(Deleted::default()));
    let mut lost: Option<(Error, PathBuf)> = None;
    unsafe {
        let run = || -> Result<IFileOperation> {
            let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            fo.SetOwnerWindow(HWND(h))?;
            // The job owns errors and progress, but never approves elevation or permanent deletion.
            // After our own question the shell keeps only its warning about what cannot be recycled.
            let quiet = if asked { FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING } else { FILEOPERATION_FLAGS(0) };
            fo.SetOperationFlags(FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI | FOFX_EARLYFAILURE | FOFX_SHOWELEVATIONPROMPT | quiet)?;
            let mut queued = false;
            for p in from {
                match item(p).and_then(|it| fo.DeleteItem(&it, None)) {
                    Ok(()) => queued = true,
                    Err(e) => { lost.get_or_insert((e, p.clone())); }
                }
            }
            if !queued && let Some((e, _)) = &lost { return Err(e.clone()); }
            let sink: IFileOperationProgressSink = DeleteSink { items: items.clone(), job, many }.into();
            let cookie = fo.Advise(&sink)?;
            let result = fo.PerformOperations();
            let _ = fo.Unadvise(cookie);
            result?;
            Ok(fo)
        };
        let result = run();
        let Deleted { deleted, new_paths, failure } = std::mem::take(&mut *items.lock().unwrap());
        let bad = failure.as_ref().map_or_else(|| lost.as_ref().map(|l| l.1.clone()), |f| f.1.clone());
        let at = || bad.clone().or_else(|| from.first().cloned());
        // PerformOperations may return S_OK despite a failing PostDeleteItem.
        let (outcome, locked) = match (failure, result) {
            (Some((hr, _)), _) if crate::in_use::locked(hr.0) => (failed(Error::from_hresult(hr)), at()),
            (_, Err(e)) if crate::in_use::locked(e.code().0) => (failed(e), at()),
            (Some((hr, _)), _) => (failed(Error::from_hresult(hr)), None),
            (_, Err(e)) => (failed(e), None),
            (_, Ok(fo)) => match (finish(&fo, Ok(())), lost) {
                (Outcome::Done, Some((e, _))) => { let locked = crate::in_use::locked(e.code().0); (failed(e), locked.then(at).flatten()) }
                (outcome, _) => (outcome, None),
            },
        };
        (DeleteResult { outcome, new_paths, deleted, locked }, bad)
    }
}

pub struct DeleteResult {
    pub outcome: Outcome,
    pub new_paths: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
    pub locked: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct Deleted {
    new_paths: Vec<PathBuf>,
    deleted: Vec<PathBuf>,
    failure: Option<(HRESULT, Option<PathBuf>)>,
}

#[implement(IFileOperationProgressSink)]
pub(super) struct DeleteSink {
    items: std::sync::Arc<std::sync::Mutex<Deleted>>,
    job: std::sync::Arc<crate::jobs::Progress>,
    many: bool, // one operation for everything: the progress moves with each item in it
}

impl DeleteSink {
    fn wait(&self) -> Result<()> {
        if !self.job.wait() { return Err(E_ABORT.into()); }
        Ok(())
    }
}

impl IFileOperationProgressSink_Impl for DeleteSink_Impl {
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, hr: HRESULT) -> Result<()> {
        if hr.is_err() { self.items.lock().unwrap().failure.get_or_insert((hr, None)); }
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreDeleteItem(&self, _: u32, psiitem: Ref<IShellItem>) -> Result<()> {
        if self.many {
            if let Some(name) = psiitem.ok().ok().and_then(|it| unsafe { name_of(it, SIGDN_DESKTOPABSOLUTEPARSING) }) { self.job.set_current(&PathBuf::from(name)); }
        }
        self.wait()
    }
    fn PostDeleteItem(&self, _: u32, psiitem: Ref<IShellItem>, hrdelete: HRESULT, psinewlycreated: Ref<IShellItem>) -> Result<()> {
        let path = |it: &IShellItem| unsafe { name_of(it, SIGDN_DESKTOPABSOLUTEPARSING).map(PathBuf::from) };
        let source = psiitem.ok().ok().and_then(path);
        if hrdelete.is_err() {
            self.items.lock().unwrap().failure.get_or_insert((hrdelete, source));
        } else if hrdelete != COPYENGINE_S_USER_IGNORED {
            let created = psinewlycreated.ok().ok().and_then(path);
            let mut items = self.items.lock().unwrap();
            items.deleted.extend(source);
            items.new_paths.extend(created);
        }
        if self.many && hrdelete.is_ok() { self.job.one_more(); }
        self.wait()
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { self.wait() }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}
