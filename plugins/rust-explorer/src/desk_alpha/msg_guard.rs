//! Keeps the desktop alive when another program sends its icon list a message with a pointer of its own: comctl32 takes any
//! address for one of this process and faults while it writes there (seen: a 32-bit program asking for icon positions).
//! Programs that do it right allocate the memory in this process first, and pass.
use super::*;

/// All of it is memory comctl32 may write to. Not a guard page: touching one, even just to look, breaks the stack it belongs to.
unsafe fn writable(p: usize, need: usize) -> bool {
    use windows_sys::Win32::System::Memory::*;
    let Some(end) = p.checked_add(need).filter(|_| p != 0) else { return false };
    let mut at = p;
    while at < end {
        let mut m: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if VirtualQuery(at as *const _, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) == 0 || m.State != MEM_COMMIT { return false; }
        if m.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 || m.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) == 0 { return false; }
        at = m.BaseAddress as usize + m.RegionSize; // the next pages can have been allocated apart
    }
    true
}

/// The pointers inside an LVITEM, once the item itself can be read.
unsafe fn item(m: u32, lp: LPARAM) -> bool {
    if !writable(lp as usize, size_of::<LVITEMW>()) { return false; }
    let it = std::ptr::read_unaligned(lp as *const LVITEMW); // LVITEMA has the same shape
    let (text_message, wide) = (matches!(m, LVM_GETITEMTEXTW | LVM_GETITEMTEXTA), matches!(m, LVM_GETITEMTEXTW | LVM_GETITEMW));
    // no name is longer: a caller that says more than it has worked before
    let text = it.cchTextMax.clamp(0, 260) as usize * if wide { 2 } else { 1 };
    if (text_message || it.mask & LVIF_TEXT != 0) && !it.pszText.is_null() && !writable(it.pszText as usize, text) { return false; }
    if text_message { return true; }
    let columns = it.cColumns.min(64) as usize * 4;
    let ok = |flag: u32, p: usize| it.mask & flag == 0 || p == 0 || columns == 0 || unsafe { writable(p, columns) };
    ok(LVIF_COLUMNS, it.puColumns as usize) && ok(LVIF_COLFMT, it.piColFmt as usize)
}

/// Some(answer): the message cannot be passed on.
pub(super) unsafe fn guard(m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let ok = match m {
        LVM_GETITEMPOSITION | LVM_GETORIGIN => writable(lp as usize, size_of::<POINT>()),
        LVM_GETITEMRECT | LVM_GETSUBITEMRECT | LVM_GETVIEWRECT => writable(lp as usize, size_of::<RECT>()),
        LVM_GETWORKAREAS => wp == 0 || writable(lp as usize, wp.saturating_mul(size_of::<RECT>())),
        LVM_HITTEST | LVM_SUBITEMHITTEST => writable(lp as usize, size_of::<LVHITTESTINFO>()),
        LVM_GETITEMW | LVM_GETITEMA | LVM_GETITEMTEXTW | LVM_GETITEMTEXTA => item(m, lp),
        _ => true,
    };
    (!ok).then_some(if matches!(m, LVM_HITTEST | LVM_SUBITEMHITTEST) { -1 } else { 0 }) // no item there; failed
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::*;

    #[test]
    fn only_memory_of_this_process_is_written_to() {
        unsafe {
            let page = VirtualAlloc(ptr::null(), 0x3000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
            let mut old = 0;
            // [writable][guard][read only]
            assert!(VirtualProtect((page + 0x1000) as _, 0x1000, PAGE_READWRITE | PAGE_GUARD, &mut old) != 0);
            assert!(VirtualProtect((page + 0x2000) as _, 0x1000, PAGE_READONLY, &mut old) != 0);
            assert_eq!(guard(LVM_GETITEMPOSITION, 0, page as isize), None);
            let page = page as isize;
            for bad in [0, 0x10, -8, page + 0xFFC, page + 0x1000, page + 0x2000] {
                assert_eq!(guard(LVM_GETITEMPOSITION, 0, bad), Some(0), "{bad:x}");
                assert_eq!(guard(LVM_HITTEST, 0, bad), Some(-1), "{bad:x}");
            }
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery((page + 0x1000) as _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>());
            assert!(info.Protect & PAGE_GUARD != 0, "looking did not use up the guard");

            let mut text = [0u16; 8];
            let mut it: LVITEMW = std::mem::zeroed();
            (it.pszText, it.cchTextMax) = (text.as_mut_ptr(), 8);
            let ask = |it: &mut LVITEMW, m: u32| guard(m, 0, it as *mut _ as isize);
            assert_eq!(ask(&mut it, LVM_GETITEMTEXTW), None);
            it.pszText = 0x10 as _;
            assert_eq!(ask(&mut it, LVM_GETITEMTEXTW), Some(0));
            assert_eq!(ask(&mut it, LVM_GETITEMW), None, "no text was asked for");
            it.mask = LVIF_TEXT;
            assert_eq!(ask(&mut it, LVM_GETITEMW), Some(0));
            assert_eq!(guard(LVM_GETITEMCOUNT, 0, 0), None);
            VirtualFree(page as _, 0, MEM_RELEASE);
        }
    }
}
