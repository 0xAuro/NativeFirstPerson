//! Briefly suspend other threads in this process while patching title code.

struct SuspendedThreads(Vec<*mut std::ffi::c_void>);

impl Drop for SuspendedThreads {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            // SAFETY: every handle in `self.0` was opened with `THREAD_SUSPEND_RESUME` and
            // successfully suspended in `suspend_other_threads`.
            unsafe {
                windows_sys::Win32::System::Threading::ResumeThread(h);
                windows_sys::Win32::Foundation::CloseHandle(h);
            }
        }
    }
}

/// Suspends all other threads in the current process for the duration of `f`,
/// resuming them on return or unwind.
///
/// Callers MUST NOT perform user-mode heap allocations (`Vec`, `String`, `Box`)
/// or acquire locks that a suspended thread could hold while inside `f`
/// (`crate::callhook::redirect_call` and `crate::callhook::patch_bytes` are allocation-free).
pub fn with_other_threads_paused<R>(f: impl FnOnce() -> R) -> R {
    let _guard = SuspendedThreads(suspend_other_threads());
    f()
}

fn suspend_other_threads() -> Vec<*mut std::ffi::c_void> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetCurrentThreadId, OpenThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };

    let mut out = Vec::new();
    // SAFETY: Toolhelp snapshot enumerates threads of this process; every opened handle is either
    // pushed into `out` (resumed/closed by `SuspendedThreads::drop`) or closed immediately.
    unsafe {
        let pid = GetCurrentProcessId();
        let self_tid = GetCurrentThreadId();
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut ok = Thread32First(snap, &raw mut entry);
        while ok != 0 {
            if entry.th32OwnerProcessID == pid && entry.th32ThreadID != self_tid {
                let h = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if !h.is_null() {
                    if SuspendThread(h) == u32::MAX {
                        CloseHandle(h);
                    } else {
                        out.push(h);
                    }
                }
            }
            ok = Thread32Next(snap, &raw mut entry);
        }
        CloseHandle(snap);
    }
    out
}
