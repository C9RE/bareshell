//! Shell integration through COM (windows crate): file operations, context menu, drag and drop.

use std::ffi::c_void;
use std::path::PathBuf;
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*}, UI::Shell::*}};

mod portable;
#[allow(clippy::duplicate_mod)]
mod fileop;
mod copy_sink;
mod delete;
mod rename_sink;
mod clip;
#[allow(clippy::duplicate_mod)]
mod menu_util;
#[allow(clippy::duplicate_mod)]
mod menu;
mod drop_async;
mod drop_util;
mod drop;
mod tab_drop;

pub use portable::{PORTABLE, is_portable, paste_target, portable_devices, portable_rows, open_portable, portable_unclear, PortablePidl, marshal_portable, enter_portable};

pub(crate) use fileop::{tracked_fileop, tracked_copy_as};
pub use fileop::{only_virtual_files, paste_items, fileop, move_as, copy_as, rename};
pub use delete::{DeleteResult, delete_all, delete_recycle};
#[cfg(test)]
pub use fileop::test_provider_conflicts;

pub use clip::{start_thumbs, image, pad_group, clip_set, has_files, can_paste, can_paste_link, clip_get, clip_clear, clip_text, clip_text_get, data_object_for, when_free};

pub use menu_util::{menu_msg, MenuChoice};
pub(crate) use menu_util::{top_windows, keep_on_screen};

pub use menu::show;
#[cfg(test)]
pub use menu_util::menu_dump;

pub use drop_util::{drag, takes_files, open_with_files, create_shortcut, write_shortcut};
pub use drop_async::end_async_drop;
pub use drop::register_drop;
pub use tab_drop::register_tab_drop;

#[derive(Clone, Copy)]
pub enum Op { Copy, Move, Erase } // Erase: for good, the shell asks first

/// The three outcomes a Shell file operation can have. Cancelling one of its confirmation boxes can still
/// return S_OK from PerformOperations; GetAnyOperationsAborted is the authoritative cancellation flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Done, Cancelled, Failed(String) }

pub(super) fn failed(e: Error) -> Outcome {
    if matches!(e.code(), COPYENGINE_E_USER_CANCELLED | COPYENGINE_E_CANCELLED | E_ABORT)
        || e.code() == ERROR_CANCELLED.to_hresult() { Outcome::Cancelled }
    else { Outcome::Failed(Some(e.message()).filter(|m| !m.trim().is_empty()).unwrap_or_else(|| format!("{:#010X}", e.code().0))) } // never an empty box
}

pub(super) unsafe fn finish(fo: &IFileOperation, r: Result<()>) -> Outcome {
    match r {
        // after a cancel on a phone or in a box of the provider the error can be any code
        Err(e) => if unsafe { fo.GetAnyOperationsAborted() }.is_ok_and(|a| a.as_bool()) { Outcome::Cancelled } else { failed(e) },
        Ok(()) => match unsafe { fo.GetAnyOperationsAborted() } {
            Ok(aborted) if aborted.as_bool() => Outcome::Cancelled,
            Ok(_) => Outcome::Done,
            Err(e) => Outcome::Failed(e.message()),
        },
    }
}

pub(super) unsafe fn perform(fo: IFileOperation) -> Outcome {
    let r = unsafe { fo.PerformOperations() };
    unsafe { finish(&fo, r) }
}

/// [user Desktop, public Desktop] (the user one may be redirected, e.g. to OneDrive).
pub fn desktop_dirs() -> Vec<PathBuf> {
    [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].iter().filter_map(|id| unsafe {
        let p = SHGetKnownFolderPath(*id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }).collect()
}

/// A known folder where Windows says it is (it may be moved to another drive).
pub fn known_dir(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn init() { unsafe { let _ = OleInitialize(None); } }
