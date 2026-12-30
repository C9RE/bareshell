//! The signal of a connected adapter. The full connection details count as a location request on Windows 11 24H2.
use super::*;
use std::mem::{offset_of, size_of};

// wlan_intf_opcode_realtime_connection_quality, not in windows-sys: a DOT11_PHY_TYPE, then the quality 0..100
const REALTIME_QUALITY: (WLAN_INTF_OPCODE, usize) = (19, 4);

/// What to ask on this Windows build, and where the quality is in the answer. Unknown builds get the one without location.
pub(super) fn request(build: u32) -> (WLAN_INTF_OPCODE, usize) {
    if (10240..=22631).contains(&build) {
        (wlan_intf_opcode_current_connection, offset_of!(WLAN_CONNECTION_ATTRIBUTES, wlanAssociationAttributes.wlanSignalQuality))
    } else {
        REALTIME_QUALITY
    }
}

pub(super) fn decode(data: &[u8], offset: usize) -> Option<i32> {
    let q = u32::from_ne_bytes(data.get(offset..offset + size_of::<u32>())?.try_into().ok()?);
    (q <= 100).then_some(q as i32)
}

pub(super) unsafe fn read(h: HANDLE, guid: &windows_sys::core::GUID) -> Option<i32> {
    let (opcode, offset) = request(winrust_common::windows_build());
    let (mut size, mut data) = (0u32, null_mut());
    if WlanQueryInterface(h, guid, opcode, null(), &mut size, &mut data, null_mut()) != 0 || data.is_null() {
        return None;
    }
    let q = decode(std::slice::from_raw_parts(data as *const u8, size as usize), offset);
    WlanFreeMemory(data);
    q
}

/// A failed read is still Wi-Fi, never "cable" (#174): another adapter's signal, else the lowest bar until the next poll.
pub(super) fn connected(previous: i32, q: Option<i32>) -> i32 {
    q.unwrap_or(previous.max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_older_windows_is_asked_for_the_connection_details() {
        for build in [10240, 19045, 22631] {
            assert_eq!(request(build).0, wlan_intf_opcode_current_connection);
        }
        for build in [0, 22632, 26100] {
            assert_eq!(request(build), (19, 4));
        }
    }

    #[test]
    fn a_short_or_senseless_answer_is_no_signal() {
        let mut b = [0u8; 8];
        b[4..].copy_from_slice(&67u32.to_ne_bytes());
        assert_eq!(decode(&b, 4), Some(67));
        assert_eq!(decode(&b[..7], 4), None);
        b[4..].copy_from_slice(&101u32.to_ne_bytes());
        assert_eq!(decode(&b, 4), None);
    }

    #[test]
    fn a_failed_read_stays_connected() {
        assert_eq!(connected(-1, None), 0);
        assert_eq!(connected(54, None), 54);
        assert_eq!(connected(0, Some(92)), 92);
    }
}
