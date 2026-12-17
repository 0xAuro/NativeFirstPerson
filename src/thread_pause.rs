//! Briefly suspend other threads in this process while patching title code.

pub fn with_other_threads_paused<R>(f: impl FnOnce() -> R) -> R {
    let suspended = suspend_other_threads();
    let out = f();
    for h in suspended {
        unsafe {
            windows_sys::Win32::System::Threading::ResumeThread(h);
            windows_sys::Win32::Foundation::CloseHandle(h);
        }
    }
    out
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
    let pid = unsafe { GetCurrentProcessId() };
    let self_tid = unsafe { GetCurrentThreadId() };
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return out;
    }
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
    let mut ok = unsafe { Thread32First(snap, &mut entry) };
    while ok != 0 {
        if entry.th32OwnerProcessID == pid && entry.th32ThreadID != self_tid {
            let h = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if !h.is_null() {
                if unsafe { SuspendThread(h) } != u32::MAX {
                    out.push(h);
                } else {
                    unsafe { CloseHandle(h) };
                }
            }
        }
        ok = unsafe { Thread32Next(snap, &mut entry) };
    }
    unsafe {
        CloseHandle(snap);
    }
    out
}