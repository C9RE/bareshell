use crate::*;


/// Process-wide lock so overlapping manual and scheduled runs never race on staging files.
pub(super) struct UpdateLock(HANDLE);

impl UpdateLock {
    pub(super) fn acquire() -> Option<Self> {
        Self::wait(0)
    }

    pub(super) fn wait(secs: u32) -> Option<Self> {
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        let name = wide(r"Global\WinRust-AutoUpdate");
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        match unsafe { WaitForSingleObject(handle, secs * 1000) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Self(handle)),
            _ => {
                unsafe { CloseHandle(handle) };
                None
            }
        }
    }
}

/// Held while components are installed or removed: the hourly check swaps the same files, and its sweep deletes half-done ones.
/// Let go before starting a copy of this program that updates: it waits for the same lock.
pub(crate) fn changing_components() -> Result<impl Drop, String> {
    UpdateLock::wait(120).ok_or_else(|| "An update is already running. Try again in a minute.".to_string())
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Threading::ReleaseMutex;
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
