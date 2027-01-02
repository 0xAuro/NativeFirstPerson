//! Briefly suspend other threads in this process while patching title code.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER,
    ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Diagnostics::Debug::CONTEXT;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread,
    ReleaseMutex, ResumeThread, Sleep, SuspendThread, WaitForSingleObject, THREAD_GET_CONTEXT,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

const MAX_SUSPENDED_THREADS: usize = 1024;
const CONTEXT_CONTROL_AMD64: u32 = 0x0010_0001;
const SYNCHRONIZE_RIGHT: u32 = 0x0010_0000;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_ABANDONED: u32 = 0x0000_0080;
const STATUS_NO_MORE_ENTRIES: i32 = -2_147_483_622; // 0x8000001A
const STATUS_THREAD_IS_TERMINATING: i32 = -1_073_741_749; // 0xC000004B
const PATCH_LOCK_WAIT_MS: u32 = 2_000;
const TERMINATING_THREAD_WAIT_MS: u32 = 1_000;
const SUSPEND_RETRY_WINDOW: Duration = Duration::from_millis(1_000);
const SUSPEND_RETRY_SLEEP_MS: u32 = 5;
const MAX_ENUM_PASSES: usize = 8;

#[link(name = "kernel32")]
extern "system" {
    fn GetProcessIdOfThread(thread: HANDLE) -> u32;
    fn GetThreadId(thread: HANDLE) -> u32;
    fn GetThreadContext(thread: HANDLE, context: *mut CONTEXT) -> i32;
}

type NtGetNextThreadFn =
    unsafe extern "system" fn(HANDLE, HANDLE, u32, u32, u32, *mut HANDLE) -> i32;
type NtQueryInformationThreadFn =
    unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;
type NtSuspendThreadFn = unsafe extern "system" fn(HANDLE, *mut u32) -> i32;

#[repr(C, align(16))]
struct AlignedContext(CONTEXT);

#[repr(C)]
struct ThreadBasicInformation {
    exit_status: isize,
    teb: *mut c_void,
    rest: [usize; 4],
}

#[derive(Clone, Copy)]
struct NtdllThreadFns {
    next: Option<NtGetNextThreadFn>,
    query: Option<NtQueryInformationThreadFn>,
    suspend: Option<NtSuspendThreadFn>,
}

impl NtdllThreadFns {
    /// Resolves `ntdll.dll` thread helpers once before any thread is suspended (loader lock safe).
    fn resolve() -> Self {
        const NTDLL_W: &[u16] = &[
            b'n' as u16,
            b't' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        // SAFETY: `ntdll.dll` is always mapped in-process and NUL-terminated ASCII names match
        // the NT kernel export signatures declared above.
        unsafe {
            let ntdll = GetModuleHandleW(NTDLL_W.as_ptr());
            if ntdll.is_null() {
                return Self {
                    next: None,
                    query: None,
                    suspend: None,
                };
            }
            let next = GetProcAddress(ntdll, c"NtGetNextThread".as_ptr().cast())
                .map(|p| std::mem::transmute::<_, NtGetNextThreadFn>(p));
            let query = GetProcAddress(ntdll, c"NtQueryInformationThread".as_ptr().cast())
                .map(|p| std::mem::transmute::<_, NtQueryInformationThreadFn>(p));
            let suspend = GetProcAddress(ntdll, c"NtSuspendThread".as_ptr().cast())
                .map(|p| std::mem::transmute::<_, NtSuspendThreadFn>(p));
            Self {
                next,
                query,
                suspend,
            }
        }
    }
}

/// Formats `Local\VISE.HookPatch.<PID>` into a fixed stack buffer without heap allocations.
fn format_patch_mutex_name(pid: u32) -> [u16; 32] {
    const PREFIX: &[u8] = b"Local\\VISE.HookPatch.";
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut buf = [0u16; 32];
    for (i, &b) in PREFIX.iter().enumerate() {
        buf[i] = u16::from(b);
    }
    let mut val = pid;
    for i in (0..8).rev() {
        buf[PREFIX.len() + i] = u16::from(HEX[(val & 0xF) as usize]);
        val >>= 4;
    }
    buf[PREFIX.len() + 8] = 0;
    buf
}

struct PatchMutexGuard {
    handle: HANDLE,
    acquired: bool,
}

impl PatchMutexGuard {
    fn acquire() -> Self {
        // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
        let pid = unsafe { GetCurrentProcessId() };
        let name = format_patch_mutex_name(pid);
        // SAFETY: `name` is NUL-terminated UTF-16; handle is released/closed in `Drop`.
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Self {
                handle: std::ptr::null_mut(),
                acquired: false,
            };
        }
        // SAFETY: `handle` is a valid Win32 mutex owned by this guard.
        let wait = unsafe { WaitForSingleObject(handle, PATCH_LOCK_WAIT_MS) };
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

/// Under Wine a thread can be listed before it starts running: it has no TEB until then, and
/// `GetThreadContext` blocks waiting for it to start (which cannot happen while its creator is
/// suspended). Unstarted threads have executed no game code and stay suspended at entry.
fn thread_not_started(query_fn: Option<NtQueryInformationThreadFn>, thread: HANDLE) -> bool {
    let Some(query) = query_fn else {
        return false;
    };
    let mut info = ThreadBasicInformation {
        exit_status: 0,
        teb: std::ptr::null_mut(),
        rest: [0; 4],
    };
    // SAFETY: `thread` was opened with `THREAD_QUERY_LIMITED_INFORMATION` and `info` matches
    // `THREAD_BASIC_INFORMATION` (`ThreadBasicInformation = 0`).
    let status = unsafe {
        query(
            thread,
            0,
            (&raw mut info).cast::<c_void>(),
            size_of::<ThreadBasicInformation>() as u32,
            std::ptr::null_mut(),
        )
    };
    status >= 0 && info.teb.is_null()
}

/// Fixed stack-backed set of suspended thread handles (zero heap allocations during pause).
struct SuspendedThreads {
    handles: [HANDLE; MAX_SUSPENDED_THREADS],
    tids: [u32; MAX_SUSPENDED_THREADS],
    len: usize,
    skipped_tids: [u32; MAX_SUSPENDED_THREADS],
    skipped_len: usize,
}

impl SuspendedThreads {
    const fn empty() -> Self {
        Self {
            handles: [std::ptr::null_mut(); MAX_SUSPENDED_THREADS],
            tids: [0; MAX_SUSPENDED_THREADS],
            len: 0,
            skipped_tids: [0; MAX_SUSPENDED_THREADS],
            skipped_len: 0,
        }
    }

    fn contains_or_skipped(&self, tid: u32) -> bool {
        self.tids[..self.len].contains(&tid) || self.skipped_tids[..self.skipped_len].contains(&tid)
    }

    fn record_skipped(&mut self, tid: u32) {
        if self.skipped_len < MAX_SUSPENDED_THREADS {
            self.skipped_tids[self.skipped_len] = tid;
            self.skipped_len += 1;
        }
    }

    fn any_rip_in_ranges(
        &self,
        ranges: &[(usize, usize)],
        query_fn: Option<NtQueryInformationThreadFn>,
    ) -> bool {
        if ranges.is_empty() {
            return false;
        }
        for &h in &self.handles[..self.len] {
            if thread_not_started(query_fn, h) {
                continue;
            }
            // SAFETY: `CONTEXT` is a plain C struct aligned to 16 bytes for `GetThreadContext`.
            let mut ctx = AlignedContext(unsafe { std::mem::zeroed() });
            ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
            // SAFETY: `h` was opened with `THREAD_GET_CONTEXT | SYNCHRONIZE` and is suspended.
            if unsafe { GetThreadContext(h, &raw mut ctx.0) } == 0 {
                // SAFETY: `h` is a valid thread handle opened with `SYNCHRONIZE`.
                if unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0 {
                    continue;
                }
                // Conservative: if we cannot read RIP of a live thread, treat as unsafe to patch.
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
                // successfully suspended in `suspend_one`.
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

fn suspend_handle(thread: HANDLE, fns: NtdllThreadFns) -> (bool, Option<i32>) {
    if let Some(nt_suspend) = fns.suspend {
        let mut prev = 0u32;
        // SAFETY: `thread` was opened with `THREAD_SUSPEND_RESUME`.
        let status = unsafe { nt_suspend(thread, &raw mut prev) };
        (status >= 0, Some(status))
    } else {
        // SAFETY: `thread` was opened with `THREAD_SUSPEND_RESUME`.
        (unsafe { SuspendThread(thread) } != u32::MAX, None)
    }
}

/// Suspends one thread belonging to `pid`. Returns `true` if suspended, already exited, or
/// safely skipped (elevated helper thread); `false` if a live thread could not be suspended.
fn suspend_one(out: &mut SuspendedThreads, pid: u32, tid: u32, fns: NtdllThreadFns) -> bool {
    let access = SYNCHRONIZE_RIGHT
        | THREAD_SUSPEND_RESUME
        | THREAD_GET_CONTEXT
        | THREAD_QUERY_LIMITED_INFORMATION;
    // SAFETY: Win32 `OpenThread` returns null on failure; non-null handles are stored or closed.
    let h = unsafe { OpenThread(access, 0, tid) };
    if h.is_null() {
        // SAFETY: `GetLastError` immediately follows the failed `OpenThread` call.
        let err = unsafe { GetLastError() };
        if err == ERROR_INVALID_PARAMETER {
            return true;
        }
        if err == ERROR_ACCESS_DENIED {
            out.record_skipped(tid);
            return true;
        }
        return false;
    }
    // SAFETY: `h` was opened with `THREAD_QUERY_LIMITED_INFORMATION`.
    let owner = unsafe { GetProcessIdOfThread(h) };
    if owner != pid {
        // SAFETY: `h` is owned exclusively here and not stored in `out`.
        unsafe { CloseHandle(h) };
        return owner != 0;
    }
    let (suspended, nt_status) = suspend_handle(h, fns);
    if suspended {
        if out.len >= MAX_SUSPENDED_THREADS {
            // SAFETY: `h` was just suspended and cannot be stored; resume and close immediately.
            unsafe {
                ResumeThread(h);
                CloseHandle(h);
            }
            return false;
        }
        out.handles[out.len] = h;
        out.tids[out.len] = tid;
        out.len += 1;
        if thread_not_started(fns.query, h) {
            return true;
        }
        // SAFETY: `CONTEXT` is POD aligned to 16 bytes; `GetThreadContext` also acts as a barrier
        // confirming kernel suspension took effect.
        let mut ctx = AlignedContext(unsafe { std::mem::zeroed() });
        ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
        // SAFETY: `h` was opened with `THREAD_GET_CONTEXT | SYNCHRONIZE`.
        return unsafe {
            GetThreadContext(h, &raw mut ctx.0) != 0 || WaitForSingleObject(h, 0) == WAIT_OBJECT_0
        };
    }
    let wait_ms = if nt_status == Some(STATUS_THREAD_IS_TERMINATING) {
        TERMINATING_THREAD_WAIT_MS
    } else {
        0
    };
    // SAFETY: `h` was opened with `SYNCHRONIZE` and is closed immediately after waiting.
    unsafe {
        let done = WaitForSingleObject(h, wait_ms) == WAIT_OBJECT_0;
        CloseHandle(h);
        done
    }
}

fn take_tid(
    out: &mut SuspendedThreads,
    pid: u32,
    self_tid: u32,
    tid: u32,
    fns: NtdllThreadFns,
) -> bool {
    if tid == 0 {
        return false;
    }
    if tid == self_tid || out.contains_or_skipped(tid) {
        return true;
    }
    out.len < MAX_SUSPENDED_THREADS && suspend_one(out, pid, tid, fns)
}

fn enumerate_pass_nt(
    out: &mut SuspendedThreads,
    pid: u32,
    self_tid: u32,
    next_thread: NtGetNextThreadFn,
    fns: NtdllThreadFns,
) -> bool {
    // SAFETY: `GetCurrentProcess` returns the pseudo-handle for this process.
    let process = unsafe { GetCurrentProcess() };
    let mut at: HANDLE = std::ptr::null_mut();
    let mut listed = true;
    while listed {
        let mut next: HANDLE = std::ptr::null_mut();
        // SAFETY: `at` is either null or a thread handle returned by the prior `NtGetNextThread`.
        let status = unsafe {
            next_thread(
                process,
                at,
                THREAD_QUERY_LIMITED_INFORMATION,
                0,
                0,
                &raw mut next,
            )
        };
        if !at.is_null() {
            // SAFETY: `at` was returned by `NtGetNextThread` and is no longer needed.
            unsafe { CloseHandle(at) };
            at = std::ptr::null_mut();
        }
        if status < 0 {
            listed = status == STATUS_NO_MORE_ENTRIES;
            break;
        }
        at = next;
        // SAFETY: `at` was opened with `THREAD_QUERY_LIMITED_INFORMATION`.
        let tid = unsafe { GetThreadId(at) };
        listed = take_tid(out, pid, self_tid, tid, fns);
    }
    if !at.is_null() {
        // SAFETY: clean up the last thread handle if `take_tid` stopped the walk early.
        unsafe { CloseHandle(at) };
    }
    listed
}

fn enumerate_pass_toolhelp(
    out: &mut SuspendedThreads,
    pid: u32,
    self_tid: u32,
    fns: NtdllThreadFns,
) -> bool {
    // SAFETY: Toolhelp fallback enumerates threads without heap allocations; snapshot is closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut listed = Thread32First(snap, &raw mut entry) != 0;
        while listed {
            if entry.th32OwnerProcessID == pid
                && !take_tid(out, pid, self_tid, entry.th32ThreadID, fns)
            {
                listed = false;
                break;
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            SetLastError(0);
            if Thread32Next(snap, &raw mut entry) == 0 {
                listed = GetLastError() == ERROR_NO_MORE_FILES;
                break;
            }
        }
        CloseHandle(snap);
        listed
    }
}

fn suspend_other_threads_once(fns: NtdllThreadFns) -> Option<(PatchMutexGuard, SuspendedThreads)> {
    let mutex = PatchMutexGuard::acquire();
    if !mutex.acquired {
        return None;
    }
    // SAFETY: `GetCurrentProcessId` / `GetCurrentThreadId` take no pointers and are always safe.
    let (pid, self_tid) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
    let mut out = SuspendedThreads::empty();

    for _ in 0..MAX_ENUM_PASSES {
        let before = out.len;
        let listed = match fns.next {
            Some(next_fn) => enumerate_pass_nt(&mut out, pid, self_tid, next_fn, fns),
            None => enumerate_pass_toolhelp(&mut out, pid, self_tid, fns),
        };
        if !listed {
            return None;
        }
        if out.len == before {
            return Some((mutex, out));
        }
    }
    None
}

/// Suspends all other threads in this process while holding VISE's cross-component patch mutex,
/// verifying via `GetThreadContext` that no suspended thread's `Rip` sits inside any range in
/// `guarded_sites`. Retries within a bounded window if threads churn or sit mid-instruction.
///
/// Callers MUST NOT perform user-mode heap allocations (`Vec`, `String`, `Box`) or acquire
/// locks that a suspended thread could hold while inside `f`.
pub fn with_other_threads_paused_guarding<R>(
    guarded_sites: &[(usize, usize)],
    f: impl FnOnce() -> R,
) -> Option<R> {
    let fns = NtdllThreadFns::resolve();
    let start = Instant::now();
    let mut f_opt = Some(f);

    loop {
        if let Some((mutex, guard)) = suspend_other_threads_once(fns) {
            if !guard.any_rip_in_ranges(guarded_sites, fns.query) {
                let result = f_opt.take().map(|func| func());
                drop(guard);
                drop(mutex);
                return result;
            }
            drop(guard);
            drop(mutex);
        }
        if start.elapsed() >= SUSPEND_RETRY_WINDOW {
            return None;
        }
        // SAFETY: yields briefly outside suspension so threads exit target sites or finish churn.
        unsafe { Sleep(SUSPEND_RETRY_SLEEP_MS) };
    }
}

#[cfg(test)]
mod tests {
    use super::{format_patch_mutex_name, rip_in_ranges, SuspendedThreads};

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

    #[test]
    fn patch_mutex_name_formats_pid_uppercase_hex_without_heap() {
        let buf = format_patch_mutex_name(0x00AB_C123);
        let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..nul]);
        assert_eq!(text, "Local\\VISE.HookPatch.00ABC123");
    }

    #[test]
    fn suspended_threads_tracks_skipped_tids() {
        let mut st = SuspendedThreads::empty();
        assert!(!st.contains_or_skipped(42));
        st.record_skipped(42);
        assert!(st.contains_or_skipped(42));
    }
}
