//! Lightweight background update check via GitHub Releases redirect (`HEAD /releases/latest`).

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attrs: *const c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn OpenEventW(desired_access: u32, inherit_handle: i32, name: *const u16) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
}

use crate::log;

const REPO_HOST: &str = "github.com";
const LATEST_RELEASE_PATH: &str = "/0xAuro/NativeFirstPerson/releases/latest";
const RAW_HOST: &str = "raw.githubusercontent.com";
const VISE_COMPAT_PATH: &str = "/0xAuro/NativeFirstPerson/main/vise-compat.json";
const TIMEOUT_MS: i32 = 1800;
const MAX_COMPAT_BYTES: usize = 4096;
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const SHUTDOWN_JOIN_CAP: Duration = Duration::from_millis(150);
const REQUESTERS_CACHE_TTL: Duration = Duration::from_secs(1);

/// Compiled-in fallback minimum VISE version (overridden live by `vise-compat.json` when online).
pub const MIN_VISE_VERSION: &str = "0.9.10";
/// Compiled-in fallback recommended VISE version (overridden live by `vise-compat.json` when online).
pub const RECOMMENDED_VISE_VERSION: &str = "1.3.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateNotice {
    ModUpdate {
        current: String,
        latest: String,
    },
    OutdatedVise {
        installed: String,
        target: String,
        required: bool,
    },
    FeatureAlert {
        title: String,
        line1: String,
        line2: String,
    },
}

impl UpdateNotice {
    pub fn hint_title(&self) -> &str {
        match self {
            UpdateNotice::ModUpdate { .. } => "NativeFirstPerson Update",
            UpdateNotice::OutdatedVise { required: true, .. } => "VISE Update Required",
            UpdateNotice::OutdatedVise {
                required: false, ..
            } => "VISE Update Recommended",
            UpdateNotice::FeatureAlert { title, .. } => title.as_str(),
        }
    }

    pub fn toast_accent(&self) -> (f32, f32, f32) {
        match self {
            UpdateNotice::ModUpdate { .. } => (0.55, 0.36, 0.96),
            UpdateNotice::OutdatedVise { required: true, .. } => (0.96, 0.42, 0.24),
            UpdateNotice::OutdatedVise {
                required: false, ..
            } => (0.96, 0.68, 0.22),
            UpdateNotice::FeatureAlert { .. } => (0.22, 0.78, 0.88),
        }
    }

    pub fn toast_lines(&self) -> (String, &str) {
        match self {
            UpdateNotice::ModUpdate { current, latest } => (
                format!("v{latest} available (installed: v{current})"),
                "Download the latest release on GitHub",
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: true,
            } => (
                format!("Installed VISE v{installed} is below minimum v{target}"),
                "Update VISE to avoid bugs (warn_outdated_vise = false hides)",
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: false,
            } => (
                format!("Installed VISE v{installed} (recommended: v{target})"),
                "Update VISE for new features & fixes (warn_outdated_vise = false hides)",
            ),
            UpdateNotice::FeatureAlert { line1, line2, .. } => (line1.clone(), line2.as_str()),
        }
    }

    pub fn log_summary(&self) -> String {
        match self {
            UpdateNotice::ModUpdate { latest, .. } => format!("update hint (v{latest})"),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: true,
            } => format!("required VISE warning (v{installed} < min v{target})"),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: false,
            } => format!("recommended VISE notice (v{installed} < rec v{target})"),
            UpdateNotice::FeatureAlert { title, .. } => format!("feature alert ({title})"),
        }
    }

    pub fn hint_body(&self) -> String {
        let raw = match self {
            UpdateNotice::ModUpdate { current, latest } => format!(
                "v{latest} is available (installed: v{current}). Download the latest release on GitHub."
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: true,
            } => format!(
                "Installed VISE v{installed} is below minimum v{target}. Update VISE to avoid bugs. Set warn_outdated_vise = false in NativeFirstPerson.ini to hide."
            ),
            UpdateNotice::OutdatedVise {
                installed,
                target,
                required: false,
            } => format!(
                "Installed VISE v{installed} is below recommended v{target}. Update VISE for new features and fixes. Set warn_outdated_vise = false in NativeFirstPerson.ini to hide."
            ),
            UpdateNotice::FeatureAlert { line1, line2, .. } => {
                let l1 = line1.trim().trim_end_matches('.');
                let l2 = line2.trim().trim_end_matches('.');
                if l2.is_empty() {
                    format!("{l1}.")
                } else {
                    format!("{l1}. {l2}.")
                }
            }
        };
        clamp_utf8_bytes(&raw, 255)
    }
}

fn clamp_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

static MOD_CHECK_STARTED: AtomicBool = AtomicBool::new(false);
static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static PENDING_MOD: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static HAS_PENDING_MOD: AtomicBool = AtomicBool::new(false);
static PENDING_VISE: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static HAS_PENDING_VISE: AtomicBool = AtomicBool::new(false);
static MOD_WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static VISE_WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static MOD_DONE: (Mutex<bool>, Condvar) = (Mutex::new(true), Condvar::new());
static VISE_DONE: (Mutex<bool>, Condvar) = (Mutex::new(true), Condvar::new());
static REQ_HANDLE: AtomicUsize = AtomicUsize::new(0);
static CLAIM_HANDLE: AtomicUsize = AtomicUsize::new(0);
static REQUESTERS_CACHE: Mutex<Option<(Instant, String)>> = Mutex::new(None);

struct DoneSignal(&'static (Mutex<bool>, Condvar));

impl Drop for DoneSignal {
    fn drop(&mut self) {
        let (lock, cv) = self.0;
        let mut done = lock.lock().unwrap_or_else(PoisonError::into_inner);
        *done = true;
        cv.notify_all();
    }
}

fn mark_worker_started(signal: &(Mutex<bool>, Condvar)) {
    let mut done = signal.0.lock().unwrap_or_else(PoisonError::into_inner);
    *done = false;
}

fn join_worker_bounded(
    slot: &Mutex<Option<JoinHandle<()>>>,
    signal: &(Mutex<bool>, Condvar),
    deadline: Instant,
) {
    let Some(handle) = slot.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return;
    };
    let (lock, cv) = signal;
    let mut done = lock.lock().unwrap_or_else(PoisonError::into_inner);
    while !*done {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            // Module is pinned and `SHUTDOWN` blocks publication; avoid blocking host exit.
            return;
        }
        let (next, _) = cv
            .wait_timeout(done, rem)
            .unwrap_or_else(PoisonError::into_inner);
        done = next;
    }
    drop(done);
    let _ = handle.join();
}

struct HttpCancelToken {
    aborted: AtomicBool,
}

impl HttpCancelToken {
    const fn new() -> Self {
        Self {
            aborted: AtomicBool::new(false),
        }
    }

    fn reset(&self) {
        self.aborted.store(false, Ordering::Release);
    }

    fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        self.aborted.store(true, Ordering::Release);
    }
}

static MOD_CANCEL: HttpCancelToken = HttpCancelToken::new();
static VISE_CANCEL: HttpCancelToken = HttpCancelToken::new();

pub fn has_pending_mod() -> bool {
    HAS_PENDING_MOD.load(Ordering::Acquire)
}

pub fn peek_pending_mod() -> Option<UpdateNotice> {
    if !has_pending_mod() {
        return None;
    }
    PENDING_MOD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn clear_pending_mod() {
    *PENDING_MOD.lock().unwrap_or_else(PoisonError::into_inner) = None;
    HAS_PENDING_MOD.store(false, Ordering::Release);
}

fn set_pending_mod(notice: UpdateNotice) {
    if SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    *PENDING_MOD.lock().unwrap_or_else(PoisonError::into_inner) = Some(notice);
    HAS_PENDING_MOD.store(true, Ordering::Release);
}

pub fn has_pending_vise() -> bool {
    HAS_PENDING_VISE.load(Ordering::Acquire)
}

pub fn peek_pending_vise() -> Option<UpdateNotice> {
    if !has_pending_vise() {
        return None;
    }
    PENDING_VISE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn clear_pending_vise() {
    *PENDING_VISE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    HAS_PENDING_VISE.store(false, Ordering::Release);
}

fn set_pending_vise(notice: UpdateNotice) {
    if SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    *PENDING_VISE.lock().unwrap_or_else(PoisonError::into_inner) = Some(notice);
    HAS_PENDING_VISE.store(true, Ordering::Release);
}

pub fn has_pending() -> bool {
    has_pending_vise() || has_pending_mod()
}

pub fn peek_pending() -> Option<UpdateNotice> {
    peek_pending_vise().or_else(peek_pending_mod)
}

pub fn clear_pending() {
    if has_pending_vise() {
        clear_pending_vise();
    } else {
        clear_pending_mod();
    }
}

/// Extracts a top-level (brace depth 1) string field from a JSON object without external dependencies.
pub(crate) fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;

    let skip_ws = |idx: &mut usize| {
        while *idx < bytes.len() && bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    let read_str = |idx: &mut usize| -> Option<String> {
        if *idx >= bytes.len() || bytes[*idx] != b'"' {
            return None;
        }
        *idx += 1;
        let mut out = Vec::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            *idx += 1;
            if b == b'\\' {
                if *idx < bytes.len() {
                    let esc = bytes[*idx];
                    *idx += 1;
                    let mapped = match esc {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'b' => 0x08,
                        b'f' => 0x0C,
                        other => other,
                    };
                    out.push(mapped);
                }
            } else if b == b'"' {
                return String::from_utf8(out).ok();
            } else {
                out.push(b);
            }
        }
        None
    };

    while i < bytes.len() {
        skip_ws(&mut i);
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
            }
            b'"' => {
                let s = read_str(&mut i)?;
                skip_ws(&mut i);
                if depth == 1 && i < bytes.len() && bytes[i] == b':' {
                    i += 1;
                    skip_ws(&mut i);
                    if s == key && i < bytes.len() && bytes[i] == b'"' {
                        return read_str(&mut i);
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    None
}

fn loaded_vise_core_dir() -> Option<PathBuf> {
    let name = wide_nul("vise_core.dll");
    // SAFETY: `name` is NUL-terminated UTF-16 and `GetModuleHandleW` does not alter refcounts.
    let h = unsafe { GetModuleHandleW(name.as_ptr()) };
    if h.is_null() {
        return None;
    }
    crate::module_file_path(h as usize).and_then(|p| p.parent().map(Path::to_path_buf))
}

fn vise_manifest_candidates(
    plugin_dir: Option<&Path>,
    runner_root: Option<&Path>,
    vise_core_dir: Option<&Path>,
    exe_path: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(root) = runner_root {
        if !root.as_os_str().is_empty() {
            push_unique(root.join("vise-bundle.json"));
        }
    }
    if let Some(dir) = plugin_dir {
        for ancestor in dir.ancestors().take(4) {
            if !ancestor.as_os_str().is_empty() {
                push_unique(ancestor.join("vise-bundle.json"));
            }
        }
    }
    if let Some(core_dir) = vise_core_dir {
        if !core_dir.as_os_str().is_empty() {
            push_unique(core_dir.join("vise-bundle.json"));
        }
    }
    if let Some(parent) = exe_path.and_then(Path::parent) {
        if !parent.as_os_str().is_empty() {
            push_unique(parent.join("vise-bundle.json"));
        }
    }
    out
}

fn resolve_installed_vise_version(
    plugin_dir: Option<&Path>,
    host_info: Option<&crate::vise_abi::HostInfoSnapshot>,
) -> Option<String> {
    if let Some(ver) = host_info
        .and_then(|info| info.version.as_deref())
        .filter(|v| parse_semver(v).is_some())
    {
        return Some(ver.to_string());
    }
    let runner_root = host_info.and_then(|info| info.runner_root.as_deref());
    let core_dir = loaded_vise_core_dir();
    let exe = std::env::current_exe().ok();
    let Some((path, json)) =
        vise_manifest_candidates(plugin_dir, runner_root, core_dir.as_deref(), exe.as_deref())
            .into_iter()
            .find_map(|p| crate::read_bounded_utf8(&p, MAX_MANIFEST_BYTES).map(|text| (p, text)))
    else {
        log::line("NativeFirstPerson: vise-bundle.json not found; skipping VISE version check");
        return None;
    };
    let installed = extract_json_string(&json, "version");
    if installed.is_none() {
        log::line(&format!(
            "NativeFirstPerson: could not read version from {}",
            path.display()
        ));
    }
    installed
}

const VISE_REQ_EVENTS: &[(&str, &str)] = &[
    ("NFP", "NativeFirstPerson"),
    ("NQ", "NativeQuit"),
    ("NT", "NativeTransmission"),
];

fn register_vise_requester(short_id: &str) {
    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let name = wide_nul(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
    // SAFETY: valid NUL-terminated UTF-16 name; closed cleanly on `shutdown()`.
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    if !handle.is_null() {
        let prev = REQ_HANDLE.swap(handle as usize, Ordering::AcqRel);
        if prev != 0 {
            // SAFETY: `prev` was previously stored by this function and replaced atomically.
            unsafe {
                CloseHandle(prev as *mut c_void);
            }
        }
    }
}

pub fn vise_requesters_line() -> String {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    {
        let guard = REQUESTERS_CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((at, line)) = guard.as_ref() {
            if at.elapsed() < REQUESTERS_CACHE_TTL {
                return line.clone();
            }
        }
    }
    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let mut names = Vec::new();
    for &(short_id, label) in VISE_REQ_EVENTS {
        let name = wide_nul(&format!("Local\\0xAuro_VISE_Req_{short_id}_{pid}"));
        // SAFETY: `name` is NUL-terminated UTF-16 and any non-null handle is closed immediately.
        let found = unsafe {
            let h = OpenEventW(SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                false
            } else {
                CloseHandle(h);
                true
            }
        };
        if found {
            names.push(label);
        }
    }
    if names.is_empty() {
        names.push("NativeFirstPerson");
    }
    let line = format!("Requested by: {}", names.join(", "));
    *REQUESTERS_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), line.clone()));
    line
}

fn claim_vise_warning_once() -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;

    // SAFETY: `GetCurrentProcessId` takes no pointers and is always safe to call.
    let pid = unsafe { GetCurrentProcessId() };
    let name = wide_nul(&format!("Local\\0xAuro_VISE_Outdated_Warned_{pid}"));
    // SAFETY: valid NUL-terminated UTF-16 name; `GetLastError` immediately inspects the result.
    let (handle, already) = unsafe {
        let h = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
        let already = !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
        (h, already)
    };
    if handle.is_null() {
        return true;
    }
    if already {
        // SAFETY: `handle` is a duplicate event handle owned by this call.
        unsafe { CloseHandle(handle) };
        return false;
    }
    let prev = CLAIM_HANDLE.swap(handle as usize, Ordering::AcqRel);
    if prev != 0 {
        // SAFETY: `prev` was previously stored by this function and replaced atomically.
        unsafe {
            CloseHandle(prev as *mut c_void);
        }
    }
    true
}

pub(crate) fn parse_vise_compat_json(json: &str) -> (String, String) {
    let min_ver = extract_json_string(json, "min_vise_version")
        .filter(|v| parse_semver(v).is_some())
        .unwrap_or_else(|| MIN_VISE_VERSION.to_string());
    let rec_ver = extract_json_string(json, "recommended_vise_version")
        .filter(|v| parse_semver(v).is_some())
        .unwrap_or_else(|| RECOMMENDED_VISE_VERSION.to_string());
    (min_ver, rec_ver)
}

pub(crate) fn evaluate_vise_compat(
    installed: &str,
    min_ver: &str,
    rec_ver: &str,
) -> Option<UpdateNotice> {
    if is_newer(min_ver, installed) {
        Some(UpdateNotice::OutdatedVise {
            installed: installed.to_string(),
            target: min_ver.to_string(),
            required: true,
        })
    } else if is_newer(rec_ver, installed) {
        Some(UpdateNotice::OutdatedVise {
            installed: installed.to_string(),
            target: rec_ver.to_string(),
            required: false,
        })
    } else {
        None
    }
}

fn open_https_connection(host_str: &str) -> Option<(WinHttpHandle, WinHttpHandle)> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpConnect, WinHttpOpen, WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    };

    let agent = wide_nul(concat!("NativeFirstPerson/", env!("CARGO_PKG_VERSION")));
    // SAFETY: `agent` is NUL-terminated UTF-16 and returned handle is owned by `WinHttpHandle`.
    let session = unsafe {
        let mut s = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if s.is_null() {
            s = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            );
        }
        s
    };
    if session.is_null() {
        return None;
    }
    let session_guard = WinHttpHandle(session);
    let host = wide_nul(host_str);
    // SAFETY: `session` is valid and `host` is NUL-terminated UTF-16.
    let conn = unsafe {
        WinHttpSetTimeouts(session, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        WinHttpConnect(session, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0)
    };
    if conn.is_null() {
        return None;
    }
    Some((session_guard, WinHttpHandle(conn)))
}

fn fetch_remote_vise_compat() -> Option<(String, String)> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    if VISE_CANCEL.is_aborted() {
        return None;
    }
    let (_session, conn_guard) = open_https_connection(RAW_HOST)?;
    if VISE_CANCEL.is_aborted() {
        return None;
    }
    let verb = wide_nul("GET");
    let path = wide_nul(VISE_COMPAT_PATH);
    // SAFETY: `conn_guard.0` is valid and `verb`/`path` are NUL-terminated UTF-16 strings; handle
    // stays exclusively owned by this worker thread via `WinHttpHandle`.
    let req = unsafe {
        WinHttpOpenRequest(
            conn_guard.0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        return None;
    }
    let _req = WinHttpHandle(req);
    if VISE_CANCEL.is_aborted() {
        return None;
    }

    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    let mut status_code: u32 = 0;
    let mut status_len = size_of::<u32>() as u32;
    // SAFETY: `req` is exclusively owned by this worker thread and `status_code` is stack-local.
    let ok_200 = unsafe {
        WinHttpSetOption(
            req,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable_redirects).cast::<c_void>(),
            size_of::<u32>() as u32,
        ) != 0
            && WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0
            && WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut status_code).cast::<c_void>(),
                &raw mut status_len,
                std::ptr::null_mut(),
            ) != 0
            && status_code == 200
    };
    if !ok_200 || VISE_CANCEL.is_aborted() {
        return None;
    }

    let mut body = Vec::new();
    let mut chunk = [0u8; 1024];
    while body.len() < MAX_COMPAT_BYTES && !VISE_CANCEL.is_aborted() {
        let to_read = chunk.len().min(MAX_COMPAT_BYTES - body.len()) as u32;
        let mut read = 0u32;
        // SAFETY: `chunk` has capacity `>= to_read` bytes and `req` is open for reading.
        let ok = unsafe {
            WinHttpReadData(
                req,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read,
                &raw mut read,
            )
        };
        if ok == 0 || read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    let text = std::str::from_utf8(&body).ok()?;
    Some(parse_vise_compat_json(text))
}

/// Checks the installed VISE version (preferring ABI 1.12 `host_info`, falling back to
/// `vise-bundle.json`) against remote `vise-compat.json` (with compiled-in fallback when offline)
/// and queues a warning if outdated.
pub fn check_vise_version(plugin_dir: Option<&Path>) {
    if !crate::fov_sync::warn_outdated_vise_enabled() {
        log::line("NativeFirstPerson: VISE version warning disabled (warn_outdated_vise = false)");
        return;
    }
    let host_info = crate::host_info_snapshot();
    let Some(installed) = resolve_installed_vise_version(plugin_dir, host_info.as_ref()) else {
        return;
    };

    SHUTDOWN.store(false, Ordering::Release);
    VISE_CANCEL.reset();
    mark_worker_started(&VISE_DONE);
    let handle = std::thread::Builder::new()
        .name("NativeFirstPerson-ViseCompat".into())
        .spawn(move || {
            let _done_signal = DoneSignal(&VISE_DONE);
            let (min_ver, rec_ver, source) = if let Some((min_v, rec_v)) = fetch_remote_vise_compat()
            {
                (min_v, rec_v, "remote")
            } else {
                if VISE_CANCEL.aborted.load(Ordering::Acquire) {
                    return;
                }
                (
                    MIN_VISE_VERSION.to_string(),
                    RECOMMENDED_VISE_VERSION.to_string(),
                    "fallback",
                )
            };
            if VISE_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
            if let Some(notice) = evaluate_vise_compat(&installed, &min_ver, &rec_ver) {
                register_vise_requester("NFP");
                if claim_vise_warning_once() {
                    log::line(&format!(
                        "NativeFirstPerson: {} ({source}: min v{min_ver}, rec v{rec_ver})",
                        notice.log_summary()
                    ));
                    set_pending_vise(notice);
                } else {
                    log::line(&format!(
                        "NativeFirstPerson: {} (warning already claimed by another 0xAuro plugin)",
                        notice.log_summary()
                    ));
                }
            } else {
                log::line(&format!(
                    "NativeFirstPerson: installed VISE v{installed} meets {source} pins (min v{min_ver}, rec v{rec_ver})"
                ));
            }
        })
        .ok();
    *VISE_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = handle;
}

/// Parses `vX.Y.Z` or `X.Y.Z` (ignoring optional `-prerelease`/`+build` suffixes).
pub(crate) fn parse_semver(version: &str) -> Option<(u32, u32, u32)> {
    let trimmed = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Extracts the release tag (without leading `v`) from an authoritative GitHub release redirect URL.
pub(crate) fn version_from_redirect_location(location: &str) -> Option<String> {
    const EXPECTED_PREFIX: &str = "https://github.com/0xAuro/NativeFirstPerson/releases/tag/";
    let rest = location.trim().strip_prefix(EXPECTED_PREFIX)?;
    let raw_tag = rest.split(['?', '#', '/']).next()?.trim();
    let (maj, min, pat) = parse_semver(raw_tag)?;
    Some(format!("{maj}.{min}.{pat}"))
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned WinHTTP handle.
            unsafe {
                windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_latest_redirect_location() -> Option<String> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetOption, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
        WINHTTP_QUERY_STATUS_CODE,
    };

    if MOD_CANCEL.is_aborted() {
        return None;
    }
    let (_session, conn_guard) = open_https_connection(REPO_HOST)?;
    if MOD_CANCEL.is_aborted() {
        return None;
    }
    let verb = wide_nul("HEAD");
    let path = wide_nul(LATEST_RELEASE_PATH);
    // SAFETY: `conn_guard.0` is valid and `verb`/`path` are NUL-terminated UTF-16 strings; handle
    // stays exclusively owned by this worker thread via `WinHttpHandle`.
    let req = unsafe {
        WinHttpOpenRequest(
            conn_guard.0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        return None;
    }
    let _req = WinHttpHandle(req);
    if MOD_CANCEL.is_aborted() {
        return None;
    }

    // Disable redirects so we read the 3xx Location header directly (no JSON / API rate limit).
    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    let mut status_code: u32 = 0;
    let mut status_len = size_of::<u32>() as u32;
    let mut buf = [0u16; 512];
    let mut bytes = size_of_val(&buf) as u32;
    // SAFETY: `req` is exclusively owned by this worker thread and output buffers match lengths.
    let ok = unsafe {
        WinHttpSetOption(
            req,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable_redirects).cast::<c_void>(),
            size_of::<u32>() as u32,
        ) != 0
            && WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0
            && WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut status_code).cast::<c_void>(),
                &raw mut status_len,
                std::ptr::null_mut(),
            ) != 0
            && (301..=308).contains(&status_code)
            && WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_LOCATION,
                std::ptr::null(),
                buf.as_mut_ptr().cast::<c_void>(),
                &raw mut bytes,
                std::ptr::null_mut(),
            ) != 0
    };
    if !ok || MOD_CANCEL.is_aborted() {
        return None;
    }
    let chars = (bytes as usize) / size_of::<u16>();
    Some(String::from_utf16_lossy(&buf[..chars.min(buf.len())]))
}

/// Spawns a single non-blocking background update check if enabled in `NativeFirstPerson.ini`.
pub fn start_async_if_enabled() {
    if MOD_CHECK_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    if !crate::fov_sync::check_updates_enabled() {
        log::line("NativeFirstPerson: update check disabled in NativeFirstPerson.ini");
        return;
    }
    SHUTDOWN.store(false, Ordering::Release);
    MOD_CANCEL.reset();
    mark_worker_started(&MOD_DONE);
    let handle = std::thread::Builder::new()
        .name("NativeFirstPerson-Update".into())
        .spawn(|| {
            let _done_signal = DoneSignal(&MOD_DONE);
            let current = env!("CARGO_PKG_VERSION");
            let Some(location) = fetch_latest_redirect_location() else {
                if !MOD_CANCEL.aborted.load(Ordering::Acquire) {
                    log::line("NativeFirstPerson: update check skipped (offline or unavailable)");
                }
                return;
            };
            if MOD_CANCEL.aborted.load(Ordering::Acquire) {
                return;
            }
            let Some(latest) = version_from_redirect_location(&location) else {
                log::line("NativeFirstPerson: update check returned no release tag");
                return;
            };
            if is_newer(&latest, current) {
                log::line(&format!(
                    "NativeFirstPerson: update available: v{latest} (installed: v{current})"
                ));
                set_pending_mod(UpdateNotice::ModUpdate {
                    current: current.to_string(),
                    latest,
                });
            } else {
                log::line(&format!(
                    "NativeFirstPerson: up to date (v{current}, latest v{latest})"
                ));
            }
        })
        .ok();
    *MOD_WORKER.lock().unwrap_or_else(PoisonError::into_inner) = handle;
}

/// Aborts any in-flight `WinHTTP` requests, waits briefly (up to 150 ms) for worker threads,
/// and releases Win32 Event handles without stalling host shutdown.
pub fn shutdown() {
    SHUTDOWN.store(true, Ordering::Release);
    MOD_CANCEL.cancel();
    VISE_CANCEL.cancel();

    let deadline = Instant::now() + SHUTDOWN_JOIN_CAP;
    join_worker_bounded(&MOD_WORKER, &MOD_DONE, deadline);
    join_worker_bounded(&VISE_WORKER, &VISE_DONE, deadline);

    let req = REQ_HANDLE.swap(0, Ordering::AcqRel);
    if req != 0 {
        // SAFETY: `req` is an event handle created by `register_vise_requester` and taken via swap.
        unsafe {
            CloseHandle(req as *mut c_void);
        }
    }
    let claim = CLAIM_HANDLE.swap(0, Ordering::AcqRel);
    if claim != 0 {
        // SAFETY: `claim` is an event handle created by `claim_vise_warning_once` and taken via swap.
        unsafe {
            CloseHandle(claim as *mut c_void);
        }
    }
    *REQUESTERS_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    MOD_CHECK_STARTED.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("0.1.1"), Some((0, 1, 1)));
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_semver("1.2"), None);
        assert_eq!(parse_semver("1.2.3.4"), None);
        assert_eq!(parse_semver("abc"), None);

        assert!(is_newer("0.1.2", "0.1.1"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
    }

    #[test]
    fn extracts_version_from_github_release_redirect() {
        assert_eq!(
            version_from_redirect_location(
                "https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.2.0"
            ),
            Some("0.2.0".to_string())
        );
        assert_eq!(
            version_from_redirect_location(
                "https://github.com/0xAuro/NativeFirstPerson/releases/tag/v1.0.0?foo=bar"
            ),
            Some("1.0.0".to_string())
        );
        assert_eq!(
            version_from_redirect_location("https://github.com/0xAuro/NativeFirstPerson/releases"),
            None
        );
        assert_eq!(
            version_from_redirect_location(
                "https://evil.example/0xAuro/NativeFirstPerson/releases/tag/v9.9.9"
            ),
            None
        );
    }

    #[test]
    fn manifest_candidates_prioritize_runner_root_and_core_dir() {
        let nested = Path::new(r"C:\game\plugins\NativeFirstPerson");
        let runner = Path::new(r"D:\runner");
        let core = Path::new(r"E:\vise_core");
        let exe = Path::new(r"F:\bin\host.exe");
        let cands = vise_manifest_candidates(Some(nested), Some(runner), Some(core), Some(exe));
        assert_eq!(cands[0], PathBuf::from(r"D:\runner\vise-bundle.json"));
        assert!(cands.contains(&PathBuf::from(
            r"C:\game\plugins\NativeFirstPerson\vise-bundle.json"
        )));
        assert!(cands.contains(&PathBuf::from(r"C:\game\plugins\vise-bundle.json")));
        assert!(cands.contains(&PathBuf::from(r"C:\game\vise-bundle.json")));
        assert!(cands.contains(&PathBuf::from(r"E:\vise_core\vise-bundle.json")));
        assert!(cands.contains(&PathBuf::from(r"F:\bin\vise-bundle.json")));
    }

    #[test]
    fn resolve_installed_vise_version_prefers_host_info_semver() {
        let snap = crate::vise_abi::HostInfoSnapshot {
            version: Some("1.3.0".to_string()),
            runner_root: None,
            game_dir: None,
            plugins_dir: None,
        };
        assert_eq!(
            resolve_installed_vise_version(None, Some(&snap)).as_deref(),
            Some("1.3.0")
        );
    }

    #[test]
    fn notice_hint_text_fits_vise_255_byte_limit() {
        let notice = UpdateNotice::ModUpdate {
            current: "0.1.1".to_string(),
            latest: "0.2.0".to_string(),
        };
        assert!(notice.hint_title().len() <= 255);
        assert!(notice.hint_body().len() <= 255);
        assert!(notice.hint_body().contains("v0.2.0"));
        assert!(notice.hint_body().contains("v0.1.1"));
    }

    #[test]
    fn extracts_version_from_vise_bundle_json() {
        let json = r#"{ "bundled_kerosene": { "version": "v0.12.1-alpha" }, "schema": "vise.bundle_manifest.v1", "version": "0.8.0", "abi": "1.1" }"#;
        assert_eq!(
            extract_json_string(json, "version").as_deref(),
            Some("0.8.0")
        );
        assert!(is_newer("0.9.1", "0.8.0"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.8.0", "0.9.0"));
        let warn = UpdateNotice::OutdatedVise {
            installed: "0.7.1".to_string(),
            target: "0.8.0".to_string(),
            required: true,
        };
        assert_eq!(warn.hint_title(), "VISE Update Required");
        assert!(warn.hint_body().contains("warn_outdated_vise = false"));
        assert!(warn.hint_body().len() <= 255);

        let rec = UpdateNotice::OutdatedVise {
            installed: "0.9.1".to_string(),
            target: "0.9.2".to_string(),
            required: false,
        };
        assert_eq!(rec.hint_title(), "VISE Update Recommended");
        assert!(rec.hint_body().len() <= 255);
    }

    #[test]
    fn parses_and_evaluates_remote_vise_compat_pins() {
        let (min_v, rec_v) = parse_vise_compat_json(
            r#"{ "min_vise_version": "0.9.1", "recommended_vise_version": "0.9.2" }"#,
        );
        assert_eq!(min_v, "0.9.1");
        assert_eq!(rec_v, "0.9.2");

        // Partial/invalid JSON falls back to compiled-in constants.
        let (min_f, rec_f) = parse_vise_compat_json(r#"{ "min_vise_version": "not-semver" }"#);
        assert_eq!(min_f, MIN_VISE_VERSION);
        assert_eq!(rec_f, RECOMMENDED_VISE_VERSION);

        // Two-tier evaluation: below min -> required, between min and rec -> recommended, >= rec -> None.
        assert_eq!(
            evaluate_vise_compat("0.9.0", "0.9.1", "0.9.2"),
            Some(UpdateNotice::OutdatedVise {
                installed: "0.9.0".to_string(),
                target: "0.9.1".to_string(),
                required: true,
            })
        );
        assert_eq!(
            evaluate_vise_compat("0.9.1", "0.9.1", "0.9.2"),
            Some(UpdateNotice::OutdatedVise {
                installed: "0.9.1".to_string(),
                target: "0.9.2".to_string(),
                required: false,
            })
        );
        assert_eq!(evaluate_vise_compat("0.9.2", "0.9.1", "0.9.2"), None);
    }

    #[test]
    fn extract_json_string_preserves_multibyte_utf8_and_clamps_hint_body() {
        let json = r#"{ "author": "0xAuro / カメラ", "version": "0.9.8", "note": "line1\nline2" }"#;
        assert_eq!(
            extract_json_string(json, "author").as_deref(),
            Some("0xAuro / カメラ")
        );
        assert_eq!(
            extract_json_string(json, "note").as_deref(),
            Some("line1\nline2")
        );

        let feat = UpdateNotice::FeatureAlert {
            title: "New".to_string(),
            line1: "Third-person FOV override is ready.".to_string(),
            line2: String::new(),
        };
        assert_eq!(feat.hint_body(), "Third-person FOV override is ready.");

        let long_feat = UpdateNotice::FeatureAlert {
            title: "New".to_string(),
            line1: "あ".repeat(120),
            line2: "い".repeat(120),
        };
        assert!(long_feat.hint_body().len() <= 255);
    }

    #[test]
    fn cancel_token_notice_presentation_and_idle_shutdown() {
        let tok = HttpCancelToken::new();
        assert!(!tok.is_aborted());
        tok.cancel();
        assert!(tok.is_aborted());
        tok.reset();
        assert!(!tok.is_aborted());

        for notice in [
            UpdateNotice::ModUpdate {
                current: "0.5.0".to_string(),
                latest: "0.5.1".to_string(),
            },
            UpdateNotice::OutdatedVise {
                installed: "0.9.6".to_string(),
                target: "0.9.8".to_string(),
                required: true,
            },
            UpdateNotice::OutdatedVise {
                installed: "0.9.7".to_string(),
                target: "0.9.8".to_string(),
                required: false,
            },
            UpdateNotice::FeatureAlert {
                title: "Camera Update".to_string(),
                line1: "Line one".to_string(),
                line2: "Line two".to_string(),
            },
        ] {
            let (l1, l2) = notice.toast_lines();
            assert!(!l1.is_empty());
            assert!(!l2.is_empty());
            let (r, g, b) = notice.toast_accent();
            assert!(r > 0.0 && g > 0.0 && b > 0.0);
            assert!(!notice.log_summary().is_empty());
        }

        shutdown();
        clear_pending_mod();
        clear_pending_vise();
        assert!(!has_pending());
    }
}
