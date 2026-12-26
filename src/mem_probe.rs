//! Shared `VirtualQuery` memory readability and executability checks.

use std::ffi::c_void;

use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY,
};

const READABLE_MASK: u32 = PAGE_READONLY
    | PAGE_READWRITE
    | PAGE_WRITECOPY
    | PAGE_EXECUTE_READ
    | PAGE_EXECUTE_READWRITE
    | PAGE_EXECUTE_WRITECOPY;

const EXEC_MASK: u32 =
    PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;

/// Returns `true` when `addr` lies in the canonical user-mode virtual address range.
pub(crate) fn ptr_ok(addr: u64) -> bool {
    (0x10000..0x0000_7FFF_FFFF_0000).contains(&addr)
}

/// Checks via `VirtualQuery` that `[addr, addr + len)` lies entirely within committed,
/// readable (non-guard, non-noaccess) pages.
pub(crate) fn is_readable_range(addr: usize, len: usize) -> bool {
    if len == 0 || !ptr_ok(addr as u64) {
        return false;
    }
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    let mut cur = addr;
    while cur < end {
        // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain C struct safe to zero-initialize.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: queries virtual memory state for `[cur, end)`.
        if unsafe {
            VirtualQuery(
                cur as *const c_void,
                &raw mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            return false;
        }
        if mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
            return false;
        }
        if (mbi.Protect & 0xFF & READABLE_MASK) == 0 {
            return false;
        }
        let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        if region_end <= cur {
            return false;
        }
        cur = region_end;
    }
    true
}

/// Checks via `VirtualQuery` that `address` points to a committed, executable, non-guard page.
pub(crate) fn is_executable_addr(address: *const c_void) -> bool {
    if address.is_null() {
        return false;
    }
    // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain C struct where all-zero is valid.
    let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `VirtualQuery` reads virtual memory metadata for `address` into `mbi`.
    let queried =
        unsafe { VirtualQuery(address, &raw mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) };
    if queried == 0 || mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0
    {
        return false;
    }
    (mbi.Protect & EXEC_MASK) != 0
}
