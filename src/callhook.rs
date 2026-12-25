//! Self-contained x86-64 `call rel32` redirect and byte-patch helpers.
//!
//! Each redirected call site jumps to a position-independent thunk placed on a
//! page within `rel32` reach of the call site. The thunk preserves volatile
//! GPRs, RFLAGS, and XMM0..XMM5, invokes a `Before` callback on a 16-byte
//! aligned stack with Win64 shadow space, restores registers, and tail-jumps
//! to the original target.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Allocation-free error returned by low-level hook operations so callers inside
/// `thread_pause::with_other_threads_paused` never touch the process heap lock.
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

fn alloc_near_page(near_to: usize) -> Result<*mut u8, HookError> {
    const GRANULARITY: usize = 0x1_0000;
    const MAX_DELTA: usize = 0x7000_0000;
    let base = near_to & !(GRANULARITY - 1);
    let mut delta = GRANULARITY;
    while delta <= MAX_DELTA {
        for cand in [base.checked_add(delta), base.checked_sub(delta)] {
            let Some(addr) = cand else {
                continue;
            };
            if addr < GRANULARITY {
                continue;
            }
            // SAFETY: probes a single committed RW page near `near_to`; null indicates address
            // unavailable and is retried on the next 64 KiB step.
            let ptr = unsafe {
                VirtualAlloc(
                    addr as *const _,
                    4096,
                    MEM_RESERVE | MEM_COMMIT,
                    PAGE_READWRITE,
                )
            };
            if !ptr.is_null() {
                return Ok(ptr.cast::<u8>());
            }
        }
        delta += GRANULARITY;
    }
    Err(HookError::NoNearPage { near_to })
}

unsafe fn free_page(page: usize) {
    // SAFETY: `page` was returned by `VirtualAlloc(..., MEM_RESERVE | MEM_COMMIT, ...)` above.
    unsafe {
        VirtualFree(page as *mut _, 0, MEM_RELEASE);
    }
}

fn place(near_to: usize, code: &[u8]) -> Result<usize, HookError> {
    if code.len() > 4096 {
        return Err(HookError::ThunkTooLarge);
    }
    let page = alloc_near_page(near_to)?;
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

unsafe fn write_code(at: usize, bytes: &[u8]) -> Result<(), HookError> {
    let mut old = 0;
    // SAFETY: caller guarantees `at` is mapped code while other threads are paused; we temporarily
    // mark the range RWX, write `bytes`, restore original protection, and flush icache.
    unsafe {
        if VirtualProtect(at as _, bytes.len(), PAGE_EXECUTE_READWRITE, &raw mut old) == 0 {
            let win32_err = GetLastError();
            return Err(HookError::ProtectCodeFailed { win32_err });
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(at as _, bytes.len(), old, &raw mut old);
        FlushInstructionCache(GetCurrentProcess(), at as _, bytes.len());
    }
    Ok(())
}

fn rel32(from_end: usize, to: usize) -> Result<[u8; 4], HookError> {
    let rel = to as i64 - from_end as i64;
    i32::try_from(rel)
        .map(i32::to_le_bytes)
        .map_err(|_| HookError::OutOfRel32Reach)
}

/// Redirects the `call target` at `site` to a thunk that runs `before` then jumps to `target`.
///
/// Performs zero user-mode heap allocations so it is safe to call while other threads are paused.
///
/// # Safety
/// `site` must point to mapped executable code while no other thread executes it.
pub unsafe fn redirect_call(site: usize, target: usize, before: Before) -> Result<(), HookError> {
    // SAFETY: caller guarantees `site` points to at least 5 bytes of mapped code.
    let found = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    if !is_call_to(found, site, target) {
        return Err(HookError::CallTargetMismatch { site, target });
    }
    let (thunk_buf, thunk_len) = before_thunk_stack(before as usize, &[], target)?;
    let thunk = place(site, &thunk_buf[..thunk_len])?;
    let disp = match rel32(site + 5, thunk) {
        Ok(d) => d,
        Err(e) => {
            // SAFETY: `thunk` was allocated by `place` above and has not been exposed yet.
            unsafe { free_page(thunk) };
            return Err(e);
        }
    };
    let mut call = [0u8; 5];
    call[0] = 0xE8;
    call[1..5].copy_from_slice(&disp);
    // SAFETY: caller guarantees `site` is mapped code while no other thread executes it.
    if let Err(e) = unsafe { write_code(site, &call) } {
        // SAFETY: `write_code` failed, so `thunk` is unreachable and owned exclusively here.
        unsafe { free_page(thunk) };
        return Err(e);
    }
    Ok(())
}

/// Replaces `expected` bytes at `at` with `new`, refusing if the bytes differ.
///
/// Performs zero user-mode heap allocations so it is safe to call while other threads are paused.
///
/// # Safety
/// `at` must point to mapped code while no other thread executes it.
pub unsafe fn patch_bytes(at: usize, expected: &[u8], new: &[u8]) -> Result<(), HookError> {
    // SAFETY: caller guarantees `at` points to mapped code of at least `expected.len()` bytes.
    let found = unsafe { std::slice::from_raw_parts(at as *const u8, expected.len()) };
    if found != expected {
        return Err(HookError::BytePatchMismatch { at });
    }
    // SAFETY: caller guarantees `at` is mapped code while no other thread executes it.
    unsafe { write_code(at, new) }
}

/// Allocates (once per callback) a return stub that invokes `after` and returns to the real caller.
pub fn after_stub(after: After) -> Result<usize, HookError> {
    static MADE: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    static NEAR: AtomicUsize = AtomicUsize::new(0);
    let mut made = MADE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&(_, stub)) = made.iter().find(|m| m.0 == after as usize) {
        return Ok(stub);
    }
    let near_to = match NEAR.load(Ordering::Relaxed) {
        0 => after as usize,
        n => n,
    };
    let (buf, len) = after_code_stack(after as usize);
    let stub = place(near_to, &buf[..len])?;
    NEAR.store(stub, Ordering::Relaxed);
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
