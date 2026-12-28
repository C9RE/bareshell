//! What the answer of Windows to "set the start mode back" means for the journal. Also a test target (std only).

const ERROR_SERVICE_DOES_NOT_EXIST: u32 = 1060;

/// Stripped builds may have lost the service since the install: nothing to restore. Any other error (access denied, the
/// service manager does not answer) leaves the service as we set it, so the journal has to stay for a retry.
pub(crate) fn restored(name: &str, mode: &str, r: Result<(), u32>) -> Result<(), String> {
    match r {
        Ok(()) | Err(ERROR_SERVICE_DOES_NOT_EXIST) => Ok(()),
        Err(code) => Err(format!("{name} -> {mode}: {}", std::io::Error::from_raw_os_error(code as i32))),
    }
}

#[cfg(test)]
mod tests {
    use super::restored;

    #[test]
    fn only_a_service_that_is_gone_needs_no_restore() {
        assert_eq!(restored("WSearch", "delayed-auto", Ok(())), Ok(()));
        assert_eq!(restored("WSearch", "delayed-auto", Err(1060)), Ok(()));
        // access denied, RPC server unavailable, marked for deletion
        for code in [5, 1722, 1072] {
            let e = restored("WSearch", "delayed-auto", Err(code)).unwrap_err();
            assert!(e.contains("WSearch") && e.contains(&format!("os error {code}")), "{e}");
        }
    }
}
