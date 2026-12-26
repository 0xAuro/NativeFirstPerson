//! Self-contained x86-64 `call rel32` redirect and byte-patch helpers.
//!
//! Each redirected call site jumps to a position-independent thunk placed on a
//! page within `rel32` reach of the call site. Thunk allocation and protection
//! happen **before** pausing other threads (`prepare_redirect`), while only the
//! minimal verified byte commit (`commit_redirect` / `commit_byte_patch`) runs
//! under thread suspension.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, PoisonError};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
    MEM_FREE, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Allocation-free error returned by low-level hook operations so callers inside
/// `thread_pause::with_other_threads_paused_guarding` never touch the process heap lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookError {
    ThunkTooLarge,
    NoNearPage { near_to: usize },
    ProtectThunkFailed { win32_err: u32 },
    ProtectCodeFailed { win32_err: u32 },
    OutOfRel32Reach,
    CallTargetMismatch { site: usize, target: usize },
    BytePatchMismatch { at: usize },
}

impl fmt::Display for HookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            HookError::ThunkTooLarge => write!(f, "hook thunk too large"),
            HookError::NoNearPage { near_to } => write!(
                f,
                "VirtualAlloc failed to find a page within rel32 reach of {near_to:#x}"
            ),
            HookError::ProtectThunkFailed { win32_err } => {
                write!(f, "VirtualProtect(hook thunk) failed (win32={win32_err})")
            }
            HookError::ProtectCodeFailed { win32_err } => {
                write!(f, "VirtualProtect(code) failed (win32={win32_err})")
            }
            HookError::OutOfRel32Reach => write!(f, "hook thunk out of rel32 reach"),
            HookError::CallTargetMismatch { site, target } => {
                write!(f, "bytes at {site:#x} are not a call to {target:#x}")
            }
            HookError::BytePatchMismatch { at } => {
                write!(f, "unexpected bytes at patch site {at:#x}")
            }
        }
    }
}

/// General-purpose registers saved by the call-hook thunk (lowest address first).
/// `ret` is the return address pushed by the `call` instruction.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Regs {
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub flags: u64,
    pub ret: u64,
}

/// Callback invoked before the redirected call target with saved registers.
pub type Before = unsafe extern "C" fn(*mut Regs);

/// Callback invoked on return when a `Before` hook replaced [`Regs::ret`] with
/// an [`after_stub`]. Receives the callee's `rax` and a slot to write the real
/// return address into.
pub type After = unsafe extern "C" fn(u64, *mut u64);

/// Record of a committed 5-byte code patch, used for rollback on partial install failure
/// and restoration on plugin shutdown/hot-reload.
#[derive(Clone, Copy, Debug)]
pub struct CommittedPatch {
    pub site: usize,
    pub original: [u8; 5],
    pub patched: [u8; 5],
}

/// A pre-allocated, RX-protected redirect thunk ready to commit inside thread suspension.
pub struct PreparedRedirect {
    site: usize,
    thunk: usize,
    original: [u8; 5],
    patched: [u8; 5],
    committed: bool,
}

impl PreparedRedirect {
    pub fn site(&self) -> usize {
        self.site
    }
}

impl Drop for PreparedRedirect {
    fn drop(&mut self) {
        if !self.committed && self.thunk != 0 {
            // SAFETY: `self.thunk` was allocated by `place_near` and never exposed to any thread.
            unsafe { free_page(self.thunk) };
        }
    }
}

static COMMITTED_PATCHES: Mutex<Vec<CommittedPatch>> = Mutex::new(Vec::new());

/// Pins this DLL in the host process before the first code patch is committed so VISE
/// hot-reload / `FreeLibrary` cannot unmap live thunk targets or in-flight `after_stub` frames.
pub fn pin_self_module() {
    static PINNED: Once = Once::new();
    PINNED.call_once(|| {
        let mut hmod = std::ptr::null_mut();
        // SAFETY: passes a valid code address inside this module and an aligned output pointer.
        unsafe {
            let _ = GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                pin_self_module as *const u16,
                &raw mut hmod,
            );
        }
    });
}

/// Records committed patches for clean byte restoration on `vise_plugin_shutdown`.
pub fn record_committed_patches(patches: &[CommittedPatch]) {
    let mut guard = COMMITTED_PATCHES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    guard.extend_from_slice(patches);
}

/// Restores all recorded code patches whose bytes still match what we wrote, enabling
/// a hot-reloaded generation to re-install cleanly while our pinned thunks stay valid for
/// any thread already returning from a call.
pub fn restore_all_committed_patches() {
    let patches: Vec<CommittedPatch> = {
        let mut guard = COMMITTED_PATCHES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    };
    if patches.is_empty() {
        return;
    }
    let mut guarded = [(0usize, 0usize); 16];
    let n = patches.len().min(guarded.len());
    for (dst, p) in guarded.iter_mut().zip(patches.iter()).take(n) {
        *dst = (p.site, 5);
    }
    let mut restored = false;
    let _ = crate::thread_pause::with_other_threads_paused_guarding(&guarded[..n], || {
        restored = true;
        for p in &patches {
            // SAFETY: `p.site` was verified mapped executable code and threads are paused.
            unsafe {
                let current = std::slice::from_raw_parts(p.site as *const u8, 5);
                if current == p.patched {
                    let _ = write_code_5(p.site, &p.original);
                }
            }
        }
    });
    if !restored {
        let mut guard = COMMITTED_PATCHES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.extend(patches);
    }
}

/// Returns `true` if the 5 bytes in `code` at `site` encode `call rel32` to `target`.
pub fn is_call_to(code: &[u8], site: usize, target: usize) -> bool {
    code.len() >= 5
        && code[0] == 0xE8
        && (site as i64 + 5 + i64::from(i32::from_le_bytes([code[1], code[2], code[3], code[4]])))
            as usize
            == target
}

const BEFORE_THUNK_CAP: usize = 160;

/// Encodes a position-independent `Before` thunk into a fixed stack buffer without heap allocation.
fn before_thunk_stack(
    before: usize,
    replaced: &[u8],
    resume: usize,
) -> Result<([u8; BEFORE_THUNK_CAP], usize), HookError> {
    let mut buf = [0u8; BEFORE_THUNK_CAP];
    let mut n = 0usize;
    let mut push = |bytes: &[u8]| -> Result<(), HookError> {
        if n + bytes.len() > buf.len() {
            return Err(HookError::ThunkTooLarge);
        }
        buf[n..n + bytes.len()].copy_from_slice(bytes);
        n += bytes.len();
        Ok(())
    };

    push(&[
        0x9C, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53,
    ])?;
    push(&[0x48, 0x81, 0xEC, 0x88, 0, 0, 0])?; // sub rsp, 0x88
    for x in 0..6u8 {
        push(&[0xF3, 0x0F, 0x7F, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x])?;
    }
    push(&[0x48, 0x8D, 0x8C, 0x24, 0x88, 0, 0, 0])?; // lea rcx, [rsp+0x88]
    push(&[0x48, 0xB8])?;
    push(&(before as u64).to_le_bytes())?; // mov rax, before
    push(&[0xFF, 0xD0])?; // call rax
    for x in 0..6u8 {
        push(&[0xF3, 0x0F, 0x6F, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x])?;
    }
    push(&[0x48, 0x81, 0xC4, 0x88, 0, 0, 0])?; // add rsp, 0x88
    push(&[
        0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x41, 0x58, 0x5A, 0x59, 0x58, 0x9D,
    ])?;
    push(replaced)?;
    push(&[0xFF, 0x25, 0, 0, 0, 0])?; // jmp [rip]
    push(&(resume as u64).to_le_bytes())?;
    Ok((buf, n))
}

const AFTER_THUNK_CAP: usize = 64;

fn after_code_stack(after: usize) -> ([u8; AFTER_THUNK_CAP], usize) {
    let mut buf = [0u8; AFTER_THUNK_CAP];
    let mut n = 0usize;
    let mut push = |bytes: &[u8]| {
        buf[n..n + bytes.len()].copy_from_slice(bytes);
        n += bytes.len();
    };
    push(&[0x48, 0x83, 0xEC, 0x08, 0x50, 0x48, 0x83, 0xEC, 0x30]);
    push(&[0xF3, 0x0F, 0x7F, 0x44, 0x24, 0x20]); // movdqu [rsp+0x20], xmm0
    push(&[0x48, 0x89, 0xC1, 0x48, 0x8D, 0x54, 0x24, 0x38]); // mov rcx, rax; lea rdx, [rsp+0x38]
    push(&[0x48, 0xB8]);
    push(&(after as u64).to_le_bytes()); // mov rax, after
    push(&[0xFF, 0xD0]); // call rax
    push(&[0xF3, 0x0F, 0x6F, 0x44, 0x24, 0x20]); // movdqu xmm0, [rsp+0x20]
    push(&[0x48, 0x83, 0xC4, 0x30, 0x58, 0xC3]); // add rsp, 0x30; pop rax; ret
    (buf, n)
}

fn try_alloc_at(addr: usize) -> Option<*mut u8> {
    // SAFETY: probes a single 4096-byte committed RW page at `addr`; null means unavailable.
    let ptr = unsafe {
        VirtualAlloc(
            addr as *const _,
            4096,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        )
    };
    (!ptr.is_null()).then_some(ptr.cast::<u8>())
}

fn alloc_near_page(near_to: usize) -> Result<*mut u8, HookError> {
    const GRANULARITY: usize = 0x1_0000;
    const MAX_DELTA: usize = 0x7000_0000;
    let lo_bound = near_to.saturating_sub(MAX_DELTA).max(GRANULARITY);
    let hi_bound = near_to.saturating_add(MAX_DELTA);

    // Search forward from `near_to` skipping whole occupied regions via `VirtualQuery`.
    let mut cursor = (near_to.saturating_add(GRANULARITY)) & !(GRANULARITY - 1);
    while cursor < hi_bound {
        // SAFETY: `MEMORY_BASIC_INFORMATION` is a POD struct safe to zero-initialize.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: queries virtual memory state at `cursor`.
        if unsafe {
            VirtualQuery(
                cursor as _,
                &raw mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            break;
        }
        let reg_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        if mbi.State == MEM_FREE {
            let aligned = cursor.div_ceil(GRANULARITY).saturating_mul(GRANULARITY);
            if aligned < reg_end && aligned <= hi_bound {
                if let Some(p) = try_alloc_at(aligned) {
                    return Ok(p);
                }
            }
        }
        let next = reg_end.div_ceil(GRANULARITY).saturating_mul(GRANULARITY);
        if next <= cursor {
            break;
        }
        cursor = next;
    }

    // Search backward from `near_to` skipping whole occupied regions via `VirtualQuery`.
    let mut back = (near_to & !(GRANULARITY - 1)).saturating_sub(GRANULARITY);
    while back >= lo_bound {
        // SAFETY: `MEMORY_BASIC_INFORMATION` is a POD struct safe to zero-initialize.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: queries virtual memory state at `back`.
        if unsafe {
            VirtualQuery(
                back as _,
                &raw mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            break;
        }
        let reg_base = mbi.BaseAddress as usize;
        if mbi.State == MEM_FREE {
            let aligned = back & !(GRANULARITY - 1);
            if aligned >= reg_base && aligned >= lo_bound {
                if let Some(p) = try_alloc_at(aligned) {
                    return Ok(p);
                }
            }
        }
        if reg_base < lo_bound.saturating_add(GRANULARITY) {
            break;
        }
        let next = (reg_base & !(GRANULARITY - 1)).saturating_sub(GRANULARITY);
        if next >= back {
            break;
        }
        back = next;
    }

    Err(HookError::NoNearPage { near_to })
}

unsafe fn free_page(page: usize) {
    // SAFETY: `page` was returned by `VirtualAlloc(..., MEM_RESERVE | MEM_COMMIT, ...)` above.
    unsafe {
        VirtualFree(page as *mut _, 0, MEM_RELEASE);
    }
}

fn finalize_code_page(page: *mut u8, code: &[u8]) -> Result<usize, HookError> {
    let mut old = 0;
    // SAFETY: `page` is a freshly allocated 4096-byte RW page with `code.len() <= 4096`; we copy
    // the thunk bytes, flip protection to RX, and flush the instruction cache (freeing on error).
    unsafe {
        std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
        if VirtualProtect(page.cast(), 4096, PAGE_EXECUTE_READ, &raw mut old) == 0 {
            let win32_err = GetLastError();
            free_page(page as usize);
            return Err(HookError::ProtectThunkFailed { win32_err });
        }
        FlushInstructionCache(GetCurrentProcess(), page.cast(), code.len());
    }
    Ok(page as usize)
}

fn place_near(near_to: usize, code: &[u8]) -> Result<usize, HookError> {
    if code.len() > 4096 {
        return Err(HookError::ThunkTooLarge);
    }
    let page = alloc_near_page(near_to)?;
    finalize_code_page(page, code)
}

fn place_anywhere(code: &[u8]) -> Result<usize, HookError> {
    if code.len() > 4096 {
        return Err(HookError::ThunkTooLarge);
    }
    // SAFETY: allocates a fresh 4096-byte committed RW page anywhere in address space.
    let ptr = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            4096,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        )
    };
    if ptr.is_null() {
        return Err(HookError::NoNearPage { near_to: 0 });
    }
    finalize_code_page(ptr.cast::<u8>(), code)
}

/// Writes 5 bytes at `at` while other threads are paused, using a single aligned 64-bit
/// atomic store whenever `[at, at + 5)` sits within one 8-byte aligned qword.
unsafe fn write_code_5(at: usize, bytes: &[u8; 5]) -> Result<(), HookError> {
    let mut old = 0;
    // SAFETY: caller guarantees `at` is mapped code while other threads are paused.
    unsafe {
        if VirtualProtect(at as _, 5, PAGE_EXECUTE_READWRITE, &raw mut old) == 0 {
            let win32_err = GetLastError();
            return Err(HookError::ProtectCodeFailed { win32_err });
        }
        let aligned = at & !7usize;
        let offset = at - aligned;
        if offset <= 3 {
            let slot = &*(aligned as *const AtomicU64);
            let cur = slot.load(Ordering::Acquire);
            let mut q = cur.to_le_bytes();
            q[offset..offset + 5].copy_from_slice(bytes);
            slot.store(u64::from_le_bytes(q), Ordering::Release);
        } else {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, 5);
        }
        VirtualProtect(at as _, 5, old, &raw mut old);
        FlushInstructionCache(GetCurrentProcess(), at as _, 5);
    }
    Ok(())
}

fn rel32(from_end: usize, to: usize) -> Result<[u8; 4], HookError> {
    let rel = to as i64 - from_end as i64;
    i32::try_from(rel)
        .map(i32::to_le_bytes)
        .map_err(|_| HookError::OutOfRel32Reach)
}

/// Validates `site` and allocates/protects the redirect thunk **before** pausing threads.
///
/// # Safety
/// `site` must point to at least 5 bytes of committed readable executable code.
pub unsafe fn prepare_redirect(
    site: usize,
    target: usize,
    before: Before,
) -> Result<PreparedRedirect, HookError> {
    // SAFETY: caller guarantees `site` points to at least 5 readable code bytes.
    let found = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    if !is_call_to(found, site, target) {
        return Err(HookError::CallTargetMismatch { site, target });
    }
    let mut original = [0u8; 5];
    original.copy_from_slice(found);
    let (thunk_buf, thunk_len) = before_thunk_stack(before as usize, &[], target)?;
    let thunk = place_near(site, &thunk_buf[..thunk_len])?;
    let disp = match rel32(site + 5, thunk) {
        Ok(d) => d,
        Err(e) => {
            // SAFETY: `thunk` was allocated above and has not been exposed to any thread.
            unsafe { free_page(thunk) };
            return Err(e);
        }
    };
    let mut patched = [0u8; 5];
    patched[0] = 0xE8;
    patched[1..5].copy_from_slice(&disp);
    Ok(PreparedRedirect {
        site,
        thunk,
        original,
        patched,
        committed: false,
    })
}

/// Commits a [`PreparedRedirect`] inside thread suspension with zero heap allocations.
///
/// # Safety
/// Must be called while all other threads in this process are paused and outside `[site, site+5)`.
pub unsafe fn commit_redirect(
    prepared: &mut PreparedRedirect,
) -> Result<CommittedPatch, HookError> {
    // SAFETY: caller paused other threads and verified `prepared.site` is mapped code.
    let current = unsafe { std::slice::from_raw_parts(prepared.site as *const u8, 5) };
    if current != prepared.original {
        return Err(HookError::BytePatchMismatch { at: prepared.site });
    }
    // SAFETY: caller paused other threads and guarded `[site, site+5)`.
    unsafe { write_code_5(prepared.site, &prepared.patched) }?;
    prepared.committed = true;
    Ok(CommittedPatch {
        site: prepared.site,
        original: prepared.original,
        patched: prepared.patched,
    })
}

/// Replaces `expected` 5 bytes at `at` with `new`, refusing if the bytes differ.
///
/// # Safety
/// `at` must point to mapped code while all other threads are paused.
pub unsafe fn commit_byte_patch(
    at: usize,
    expected: &[u8; 5],
    new: &[u8; 5],
) -> Result<CommittedPatch, HookError> {
    // SAFETY: caller guarantees `at` points to mapped code of at least 5 bytes.
    let found = unsafe { std::slice::from_raw_parts(at as *const u8, 5) };
    if found != expected {
        return Err(HookError::BytePatchMismatch { at });
    }
    // SAFETY: caller paused other threads and guarded `[at, at+5)`.
    unsafe { write_code_5(at, new) }?;
    Ok(CommittedPatch {
        site: at,
        original: *expected,
        patched: *new,
    })
}

/// Rolls back a previously committed 5-byte patch inside thread suspension.
///
/// # Safety
/// Must be called while all other threads are paused.
pub unsafe fn rollback_patch(patch: CommittedPatch) {
    // SAFETY: `patch.site` was verified mapped code and threads are paused.
    let _ = unsafe { write_code_5(patch.site, &patch.original) };
}

/// Allocates (once per callback) a return stub anywhere in address space that invokes `after`
/// and returns to the real caller.
pub fn after_stub(after: After) -> Result<usize, HookError> {
    static MADE: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&(_, stub)) = made.iter().find(|m| m.0 == after as usize) {
        return Ok(stub);
    }
    let (buf, len) = after_code_stack(after as usize);
    let stub = place_anywhere(&buf[..len])?;
    made.push((after as usize, stub));
    Ok(stub)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_call_to_matches_valid_rel32() {
        let site = 0x1_4000_1000usize;
        let target = 0x1_4000_2500usize;
        let rel = (target as i64 - (site as i64 + 5)) as i32;
        let mut bytes = [0xE8u8, 0, 0, 0, 0];
        bytes[1..5].copy_from_slice(&rel.to_le_bytes());
        assert!(is_call_to(&bytes, site, target));
        assert!(!is_call_to(&bytes, site, target + 1));
        bytes[0] = 0xE9;
        assert!(!is_call_to(&bytes, site, target));
    }

    #[test]
    fn rel32_rejects_out_of_range() {
        assert!(rel32(0x1000, 0x2000).is_ok());
        assert!(rel32(0x1000, 0x1_0000_0000).is_err());
    }

    #[test]
    fn thunks_encode_expected_tail_and_return() {
        let (b_buf, b_len) =
            before_thunk_stack(0x1122_3344_5566_7788, &[], 0x8877_6655_4433_2211).unwrap();
        assert!(b_buf[..b_len].ends_with(&0x8877_6655_4433_2211u64.to_le_bytes()));
        assert!(before_thunk_stack(0, &[0x90; BEFORE_THUNK_CAP], 0).is_err());

        let (a_buf, a_len) = after_code_stack(0x1122_3344_5566_7788);
        assert_eq!(*a_buf[..a_len].last().unwrap(), 0xC3);
    }
}
