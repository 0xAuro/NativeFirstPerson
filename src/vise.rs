//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::hooks;
use crate::log;
use crate::thread_pause;
use crate::update_check;

const VISE_ABI_MAJOR: u16 = 1;
const VISE_OK: i32 = 0;
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_ERR_ALREADY_REGISTERED: i32 = 4;
const VISE_ERR_NOT_SUPPORTED: i32 = 3;
const VISE_LOG_INFO: i32 = 2;
const VISE_LOG_WARN: i32 = 3;
const VISE_LOG_ERROR: i32 = 4;

/// `VISE::_SHOW_HINT` built-in native hash (`"VISEHNT1"`).
const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
const UPDATE_HINT_SECONDS: f32 = 12.0;
const UPDATE_HINT_INITIAL_DELAY_S: f64 = 3.0;
const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

#[repr(C)]
pub struct ViseStrView {
    data: *const u8,
    len: usize,
}

#[repr(C)]
pub struct ViseHandle {
    id: u32,
    generation: u32,
}

#[repr(C)]
struct ViseTargetImageInfo {
    size: u32,
    coff_timestamp: u32,
    base_address: u64,
    image_size: u64,
    build: ViseStrView,
}

#[repr(C)]
struct ViseNativeCtx {
    size: u32,
    arg_count: u32,
    return_count: u32,
    flags: u32,
    args: [u64; 32],
    returns: [u64; 4],
}

type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
type ViseRegisterTickFn =
    unsafe extern "C" fn(*mut c_void, ViseTickFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterTickFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseInvokeNativeFn = unsafe extern "C" fn(*mut c_void, u64, *mut ViseNativeCtx) -> i32;
type ViseTargetImageFn = unsafe extern "C" fn(*mut c_void, *mut ViseTargetImageInfo) -> i32;

type ViseTickFn = unsafe extern "C" fn(*mut c_void, f64);

#[repr(C)]
pub struct ViseHostHeader {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
}

#[repr(C)]
pub struct VisePluginInfo {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub name: ViseStrView,
    pub version: ViseStrView,
    pub author: ViseStrView,
}

struct HostSession {
    host: usize,
    invoke_native: Option<ViseInvokeNativeFn>,
    target_image: Option<ViseTargetImageFn>,
    tick: ViseHandle,
}

struct UpdateHintState {
    elapsed_s: f64,
    next_try_s: f64,
    attempts: u32,
}

static SESSION: std::sync::OnceLock<Mutex<Option<HostSession>>> = std::sync::OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());
static INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static HINT_STATE: Mutex<UpdateHintState> = Mutex::new(UpdateHintState {
    elapsed_s: 0.0,
    next_try_s: UPDATE_HINT_INITIAL_DELAY_S,
    attempts: 0,
});

fn host_ptr<T>(host: *const ViseHostHeader, byte_off: usize) -> Option<T> {
    if host.is_null() {
        return None;
    }
    let size = unsafe { (*host).size } as usize;
    if size < byte_off + std::mem::size_of::<T>() {
        return None;
    }
    Some(unsafe { ((host as *const u8).add(byte_off) as *const T).read_unaligned() })
}

fn static_view(s: &'static str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

fn view_of(s: &str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

unsafe fn vise_log(host: *const ViseHostHeader, level: i32, msg: &str) {
    let Some(log_fn) = host_ptr::<ViseLogFn>(host, 16) else {
        log::line(msg);
        return;
    };
    let ctx = unsafe { (*host).ctx };
    log_fn(ctx, level, view_of(msg));
    log::line(msg);
}

fn emit_log(host: Option<usize>, level: i32, msg: &str) {
    if let Some(h) = host {
        unsafe { vise_log(h as *const ViseHostHeader, level, msg) };
    } else {
        log::line(msg);
    }
}

pub fn try_install_with_base(base: usize, host: Option<usize>) {
    crate::ensure_runtime_init();
    if base == 0
        || crate::INSTALLED.load(Ordering::Acquire)
        || INSTALL_FAILED.load(Ordering::Acquire)
    {
        return;
    }

    let _guard = INSTALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if crate::INSTALLED.load(Ordering::Acquire) || INSTALL_FAILED.load(Ordering::Acquire) {
        return;
    }
    if !hooks::title_base_matches_public(base) {
        return;
    }

    emit_log(
        host,
        VISE_LOG_INFO,
        &format!("NativeFirstPerson: installing view_state hooks at base={base:#x}"),
    );

    // Pre-validate all sites and allocate stubs before pausing other threads.
    if let Err(reason) = unsafe { crate::firstperson::precheck_view_state(base, &hooks::HOOKS) } {
        INSTALL_FAILED.store(true, Ordering::Release);
        emit_log(
            host,
            VISE_LOG_ERROR,
            &format!("NativeFirstPerson: incompatible build ({reason}); disabling hooks"),
        );
        return;
    }
    if let Err(reason) = crate::firstperson::prepare_view_state(base, &hooks::HOOKS) {
        INSTALL_FAILED.store(true, Ordering::Release);
        emit_log(
            host,
            VISE_LOG_ERROR,
            &format!("NativeFirstPerson: hook setup failed ({reason}); disabling hooks"),
        );
        return;
    }
    let fov_publish = unsafe { crate::fov::precheck(base) };

    let (vp_ok, fov_res) = thread_pause::with_other_threads_paused(|| unsafe {
        let vp_ok = crate::firstperson::install_view_state_hooks(base, &hooks::HOOKS);
        let fov_res = if vp_ok {
            fov_publish.map(|publish| crate::fov::install_checked(base, publish))
        } else {
            None
        };
        (vp_ok, fov_res)
    });

    if !vp_ok {
        INSTALL_FAILED.store(true, Ordering::Release);
        emit_log(
            host,
            VISE_LOG_ERROR,
            "NativeFirstPerson: install_view_state_hooks failed; disabling hooks",
        );
        return;
    }

    match fov_res {
        Some(Ok(())) => {
            emit_log(
                host,
                VISE_LOG_INFO,
                &format!(
                    "NativeFirstPerson: first-person FOV hook installed (call title+{:#x})",
                    crate::fov::publish_call_rva()
                ),
            );
        }
        Some(Err(e)) => {
            emit_log(
                host,
                VISE_LOG_WARN,
                &format!("NativeFirstPerson: first-person FOV hook failed: {e}"),
            );
        }
        None => {
            emit_log(
                host,
                VISE_LOG_WARN,
                "NativeFirstPerson: FOV hook skipped (precheck failed)",
            );
        }
    }

    crate::INSTALLED.store(true, Ordering::Release);
    emit_log(
        host,
        VISE_LOG_INFO,
        "NativeFirstPerson: install_view_state OK (camera menu on gamepad; Y on first-person prompt)",
    );
}

unsafe fn show_hud_hint(
    host: *const ViseHostHeader,
    invoke: ViseInvokeNativeFn,
    title: &str,
    body: &str,
    seconds: f32,
) -> bool {
    let Ok(title_c) = CString::new(title) else {
        return false;
    };
    let Ok(body_c) = CString::new(body) else {
        return false;
    };
    let mut ctx = ViseNativeCtx {
        size: std::mem::size_of::<ViseNativeCtx>() as u32,
        arg_count: 7,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    ctx.args[0] = title_c.as_ptr() as u64;
    ctx.args[1] = body_c.as_ptr() as u64;
    ctx.args[2] = u64::from(seconds.to_bits());
    let status = unsafe { invoke((*host).ctx, VISE_SHOW_HINT_HASH, &mut ctx) };
    status == VISE_OK && ctx.return_count >= 1 && (ctx.returns[0] as u32) != 0
}

fn maybe_show_update_hint(dt: f64) {
    if !update_check::has_pending() {
        return;
    }
    let should_try = {
        let mut st = HINT_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if dt.is_finite() && dt > 0.0 {
            st.elapsed_s += dt.min(0.25);
        }
        if st.elapsed_s < st.next_try_s {
            false
        } else {
            st.attempts += 1;
            st.next_try_s = st.elapsed_s + UPDATE_HINT_RETRY_INTERVAL_S;
            true
        }
    };
    if !should_try {
        return;
    }
    let Some(notice) = update_check::peek_pending() else {
        return;
    };
    let (host, invoke_native) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        (session.host as *const ViseHostHeader, session.invoke_native)
    };
    let Some(invoke) = invoke_native else {
        update_check::clear_pending();
        return;
    };
    let body = notice.hint_body();
    if unsafe {
        show_hud_hint(
            host,
            invoke,
            notice.hint_title(),
            &body,
            UPDATE_HINT_SECONDS,
        )
    } {
        update_check::clear_pending();
        emit_log(
            Some(host as usize),
            VISE_LOG_INFO,
            &format!(
                "NativeFirstPerson: showed in-game update hint (v{})",
                notice.latest
            ),
        );
        return;
    }
    let attempts = HINT_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .attempts;
    if attempts >= UPDATE_HINT_MAX_ATTEMPTS {
        update_check::clear_pending();
        emit_log(
            Some(host as usize),
            VISE_LOG_WARN,
            "NativeFirstPerson: could not display in-game update hint (HUD unavailable)",
        );
    }
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    if crate::INSTALLED.load(Ordering::Acquire) {
        maybe_show_update_hint(dt);
        return;
    }
    if INSTALL_FAILED.load(Ordering::Acquire) {
        return;
    }
    let (host, base_from_vise) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        let host_ptr = session.host as *const ViseHostHeader;
        let mut base = 0usize;
        if let Some(ti) = session.target_image {
            let mut info: ViseTargetImageInfo = std::mem::zeroed();
            info.size = std::mem::size_of::<ViseTargetImageInfo>() as u32;
            if ti(unsafe { (*host_ptr).ctx }, &mut info) == VISE_OK && info.base_address != 0 {
                base = info.base_address as usize;
            }
        }
        (host_ptr, base)
    };
    let base = if base_from_vise != 0 {
        base_from_vise
    } else if let Some(b) = unsafe { hooks::find_title_base() } {
        b
    } else {
        return;
    };
    try_install_with_base(base, Some(host as usize));
}

/// VISE plugin initialization entrypoint.
///
/// # Safety
/// `host` and `info` must be valid, aligned pointers provided by the VISE host for ABI 1.x.
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_init(
    host: *const ViseHostHeader,
    info: *mut VisePluginInfo,
) -> i32 {
    if host.is_null() || info.is_null() {
        return VISE_ERR_INVALID_ARG;
    }
    if unsafe { (*host).abi_major } != VISE_ABI_MAJOR {
        return VISE_ERR_ABI_MISMATCH;
    }
    let Some(_log_fn) = host_ptr::<ViseLogFn>(host, 16) else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(register_tick) = host_ptr::<ViseRegisterTickFn>(host, 24) else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(_unregister_tick) = host_ptr::<ViseUnregisterTickFn>(host, 32) else {
        return VISE_ERR_INVALID_ARG;
    };

    crate::ensure_runtime_init();

    let lock = SESSION.get_or_init(|| Mutex::new(None));
    if lock.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return VISE_ERR_ALREADY_REGISTERED;
    }

    let mut tick = ViseHandle {
        id: 0,
        generation: 0,
    };
    if unsafe { register_tick((*host).ctx, on_tick, std::ptr::null_mut(), &mut tick) } != VISE_OK {
        return VISE_ERR_NOT_SUPPORTED;
    }

    let invoke_native = host_ptr::<ViseInvokeNativeFn>(host, 64);
    let target_image = host_ptr::<ViseTargetImageFn>(host, 96);

    unsafe {
        (*info).size = std::mem::size_of::<VisePluginInfo>() as u32;
        (*info).abi_major = 1;
        (*info).abi_minor = 0;
        (*info).name = static_view("NativeFirstPerson");
        (*info).version = static_view(env!("CARGO_PKG_VERSION"));
        (*info).author = static_view("0xAuro");
        vise_log(
            host,
            VISE_LOG_INFO,
            "NativeFirstPerson: vise_plugin_init OK",
        );
    }

    *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(HostSession {
        host: host as usize,
        invoke_native,
        target_image,
        tick,
    });

    VISE_OK
}

/// Unregisters the VISE tick callback on host shutdown.
///
/// Note: installed `larp-loader::callhook` thunks remain mapped in the process, so this
/// plugin assumes the host keeps it loaded until process exit.
///
/// # Safety
/// `host` must be the valid VISE host header pointer passed to [`vise_plugin_init`].
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(host: *const ViseHostHeader) {
    let Some(lock) = SESSION.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = guard.take() else {
        return;
    };
    if session.host != host as usize {
        *guard = Some(session);
        return;
    }
    if let Some(unreg) = host_ptr::<ViseUnregisterTickFn>(host, 32) {
        let _ = unreg((*host).ctx, session.tick);
    }
    unsafe { vise_log(host, VISE_LOG_INFO, "NativeFirstPerson: shutdown") };
}
