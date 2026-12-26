//! Briefly suspend other threads in this process while patching title code.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::CONTEXT;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ReleaseMutex, ResumeThread,
    Sleep, SuspendThread, WaitForSingleObject, THREAD_GET_CONTEXT,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

const MAX_SUSPENDED_THREADS: usize = 1024;
const CONTEXT_CONTROL_AMD64: u32 = 0x0010_0001;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_ABANDONED: u32 = 0x0000_0080;

#[link(name = "kernel32")]
extern "system" {
    fn GetProcessIdOfThread(thread: HANDLE) -> u32;
    fn GetThreadContext(thread: HANDLE, context: *mut CONTEXT) -> i32;
}

#[repr(C, align(16))]
struct AlignedContext(CONTEXT);

struct PatchMutexGuard {
    handle: HANDLE,
    acquired: bool,
}

impl PatchMutexGuard {
    fn acquire() -> Self {
        // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
        let pid = unsafe { GetCurrentProcessId() };
        let name: Vec<u16> = format!("Local\\VISE.HookPatch.{pid:08X}\0")
            .encode_utf16()
            .collect();
        // SAFETY: `name` is NUL-terminated UTF-16; handle is released/closed in `Drop`.
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Self {
                handle: std::ptr::null_mut(),
                acquired: false,
            };
        }
        // SAFETY: `handle` is a valid Win32 mutex owned by this guard.
        let wait = unsafe { WaitForSingleObject(handle, 2_000) };
        let acquired = wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED;
        Self { handle, acquired }
    }
}

impl Drop for PatchMutexGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is a live Win32 mutex handle owned exclusively by this guard.
            unsafe {
                if self.acquired {
                    ReleaseMutex(self.handle);
                }
                CloseHandle(self.handle);
            }
        }
    }
}

/// Fixed stack-backed set of suspended thread handles (zero heap allocations during pause).
struct SuspendedThreads {
    handles: [HANDLE; MAX_SUSPENDED_THREADS],
    tids: [u32; MAX_SUSPENDED_THREADS],
    len: usize,
    overflowed: bool,
}

impl SuspendedThreads {
    const fn empty() -> Self {
        Self {
            handles: [std::ptr::null_mut(); MAX_SUSPENDED_THREADS],
            tids: [0; MAX_SUSPENDED_THREADS],
            len: 0,
            overflowed: false,
        }
    }

    fn contains_tid(&self, tid: u32) -> bool {
        self.tids[..self.len].contains(&tid)
    }

    fn any_rip_in_ranges(&self, ranges: &[(usize, usize)]) -> bool {
        if ranges.is_empty() {
            return false;
        }
        for &h in &self.handles[..self.len] {
            // SAFETY: `CONTEXT` is a plain C struct aligned to 16 bytes for `GetThreadContext`.
            let mut ctx = AlignedContext(unsafe { std::mem::zeroed() });
            ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
            // SAFETY: `h` was opened with `THREAD_GET_CONTEXT` and is currently suspended.
            if unsafe { GetThreadContext(h, &raw mut ctx.0) } == 0 {
                // Conservative: if we cannot read RIP, treat as unsafe to patch.
                return true;
            }
            if rip_in_ranges(ctx.0.Rip as usize, ranges) {
                return true;
            }
        }
        false
    }
}

impl Drop for SuspendedThreads {
    fn drop(&mut self) {
        for &h in self.handles.iter().take(self.len) {
            if !h.is_null() {
                // SAFETY: every stored handle was opened with `THREAD_SUSPEND_RESUME` and
                // successfully suspended in `suspend_other_threads`.
                unsafe {
                    ResumeThread(h);
                    CloseHandle(h);
                }
            }
        }
    }
}

fn rip_in_ranges(rip: usize, ranges: &[(usize, usize)]) -> bool {
    ranges
        .iter()
        .any(|&(start, len)| len > 0 && rip >= start && rip < start.saturating_add(len))
}

/// Suspends all other threads in this process while holding VISE's cross-component patch mutex,
/// verifying via `GetThreadContext` that no suspended thread's `Rip` sits inside any range in
/// `guarded_sites`. Retries briefly if a thread was mid-instruction.
///
/// Callers MUST NOT perform user-mode heap allocations (`Vec`, `String`, `Box`) or acquire
/// locks that a suspended thread could hold while inside `f`.
pub fn with_other_threads_paused_guarding<R>(
    guarded_sites: &[(usize, usize)],
    f: impl FnOnce() -> R,
) -> Option<R> {
    let mutex = PatchMutexGuard::acquire();
    if !mutex.acquired {
        return None;
    }
    let mut f_opt = Some(f);
    for attempt in 0..4 {
        let guard = suspend_other_threads();
        if !guard.overflowed && !guard.any_rip_in_ranges(guarded_sites) {
            let result = f_opt.take().map(|func| func());
            drop(guard);
            return result;
        }
        drop(guard);
        if attempt < 3 {
            // SAFETY: yields 1 ms outside suspension so any thread inside a target range exits it.
            unsafe { Sleep(1) };
        }
    }
    None
}

fn suspend_other_threads() -> SuspendedThreads {
    let mut out = SuspendedThreads::empty();
    // SAFETY: Toolhelp snapshot enumerates threads of this process with zero heap allocations;
    // every opened handle is either stored in `out` (resumed/closed by `Drop`) or closed immediately.
    unsafe {
        let pid = GetCurrentProcessId();
        let self_tid = GetCurrentThreadId();
        let access = THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION;

        // Re-snapshot up to 3 times until no newly spawned threads appear in this process.
        for _ in 0..3 {
            let before = out.len;
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                break;
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            let mut ok = Thread32First(snap, &raw mut entry);
            while ok != 0 {
                let tid = entry.th32ThreadID;
                if entry.th32OwnerProcessID == pid && tid != self_tid && !out.contains_tid(tid) {
                    if out.len >= MAX_SUSPENDED_THREADS {
                        out.overflowed = true;
                        break;
                    }
                    let h = OpenThread(access, 0, tid);
                    if !h.is_null() {
                        if GetProcessIdOfThread(h) != pid || SuspendThread(h) == u32::MAX {
                            CloseHandle(h);
                        } else {
                            out.handles[out.len] = h;
                            out.tids[out.len] = tid;
                            out.len += 1;
                        }
                    }
                }
                ok = Thread32Next(snap, &raw mut entry);
            }
            CloseHandle(snap);
            if out.overflowed || out.len == before {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::rip_in_ranges;

    #[test]
    fn rip_in_ranges_detects_exact_bounds() {
        let ranges = [(0x1000usize, 5usize), (0x2000usize, 5usize)];
        assert!(!rip_in_ranges(0x0FFF, &ranges));
        assert!(rip_in_ranges(0x1000, &ranges));
        assert!(rip_in_ranges(0x1004, &ranges));
        assert!(!rip_in_ranges(0x1005, &ranges));
        assert!(rip_in_ranges(0x2002, &ranges));
        assert!(!rip_in_ranges(0x2005, &ranges));
    }
}
