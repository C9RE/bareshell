//! The shot on the notice's bar can be dragged: into a chat, a mail, a folder. The file itself travels, as from a folder
//! window, so every program that takes files takes it. A press that does not move is still the click that opens it.

use super::notice::{notice_done, notice_sel_path};
use super::*;
use windows::Win32::System::{Com::IDataObject, Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE, OleInitialize}};
use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop};

thread_local! {
    static DOWN: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; // where the button went down on the shot
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

/// The shot is being dragged: the notice's time stands still.
pub(super) fn dragging() -> bool {
    DRAGGING.get()
}

/// The button went down on the shot (`Some`), or came up or was lost (`None`). Returns whether it had been down.
pub(crate) fn drag_press(at: Option<(i32, i32)>) -> bool {
    DOWN.replace(at).is_some()
}

/// Has a press at `from` become a drag at `to`? `slack`: Windows' own drag threshold.
fn moved(from: (i32, i32), to: (i32, i32), slack: (i32, i32)) -> bool {
    (from.0 - to.0).abs() > slack.0 || (from.1 - to.1).abs() > slack.1
}

/// The pointer moves with the button down on the shot: past the threshold the file goes with it until it is dropped.
/// Dropped somewhere that took it, the shot leaves the bar, as after Copy.
pub(crate) unsafe fn drag_move(bar: HWND, tip: HWND, x: i32, y: i32) {
    let Some(from) = DOWN.get() else { return };
    if !moved(from, (x, y), (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG))) {
        return;
    }
    DOWN.set(None);
    ReleaseCapture();
    let Some(file) = notice_sel_path() else { return };
    DRAGGING.set(true);
    let taken = drag_file(tip, &file);
    DRAGGING.set(false);
    if taken {
        notice_done(bar, &file);
    }
}

/// Windows' own drag of one file, with its picture under the pointer. Returns once it is over: did anything take it?
unsafe fn drag_file(from: HWND, file: &std::path::Path) -> bool {
    let run = || -> windows::core::Result<bool> {
        let _ = OleInitialize(None); // the bar's thread has it already as a drop target; a second time does no harm
        let item: IShellItem = SHCreateItemFromParsingName(&windows::core::HSTRING::from(file), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let to = SHDoDragDrop(Some(windows::Win32::Foundation::HWND(from)), &data, None, DROPEFFECT_COPY)?;
        Ok(to != DROPEFFECT_NONE)
    };
    run().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn a_shaky_click_is_still_a_click() {
        assert!(!moved((100, 40), (104, 36), (4, 4)));
        assert!(moved((100, 40), (105, 40), (4, 4)));
        assert!(moved((100, 40), (100, 35), (4, 4)));
    }
}
