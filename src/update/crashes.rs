//! Whether a new version keeps crashing: Windows' own exit codes decide, so closing a program, ending it in Task Manager or
//! shutting the PC down never counts. Pure; also a test target (std only).
use std::time::Duration;

/// The desktop's keeper starts a dead bar again within a few seconds; after this long nobody will.
const NOBODY_STARTS_IT: Duration = Duration::from_secs(8);

/// An error code of Windows' as the exit code: a panic (0xC0000409), an access violation, a missing DLL. Not the two a
/// program gets while the session ends.
pub(crate) fn crashed(code: u32) -> bool {
    const CONTROL_C_EXIT: u32 = 0xC000_013A;
    const DLL_INIT_FAILED: u32 = 0xC000_0142;
    code >= 0xC000_0000 && code != CONTROL_C_EXIT && code != DLL_INIT_FAILED
}

/// Whether to start the bar ourselves: it is gone for good and nobody closed it. `ended` is the exit code it was last seen
/// with; None = it came and went between two looks, and our own start then tells why.
pub(crate) fn start_bar(gone_for: Duration, ended: Option<u32>) -> bool {
    gone_for >= NOBODY_STARTS_IT && ended.is_none_or(crashed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_crash_is_a_crash() {
        for code in [0xC000_0409, 0xC000_0005, 0xC000_0135, 0xC000_00FD, 0xE06D_7363] {
            assert!(crashed(code), "{code:#x}");
        }
        // closed, ended by Task Manager or taskkill, the end of the session
        for code in [0, 1, 2, 0x4001_0004, 0xC000_013A, 0xC000_0142] {
            assert!(!crashed(code), "{code:#x}");
        }
    }

    #[test]
    fn a_closed_bar_stays_closed() {
        let long = Duration::from_secs(60);
        assert!(!start_bar(long, Some(0)) && !start_bar(long, Some(1)));
        assert!(start_bar(long, Some(0xC000_0409)) && start_bar(long, None));
        assert!(!start_bar(Duration::from_secs(5), Some(0xC000_0409)), "its keeper comes first");
    }
}
