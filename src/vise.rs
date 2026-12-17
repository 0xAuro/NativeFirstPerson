//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::c_void;
use std::sync::atomic::Ordering;

use crate::hooks;
use crate::log;
use crate::thread_pause;

const VISE_ABI_MAJOR: u16 = 1;
const VISE_OK: i32 = 0;
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_ERR_ALREADY_REGISTERED: i32 = 4;
const VISE_ERR_NOT_SUPPORTED: i32 = 3;
const VISE_LOG_INFO: i32 = 2;
const VISE_LOG_WARN: i32 = 3;
const VISE_LOG_ERROR: i32 = 4;
const VISE_ERR_UNAVAILABLE: i32 = 7;

#[repr(C)]
struct ViseStrView {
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

type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
type ViseRegisterTickFn =
    unsafe extern "C" fn(*mut c_void, ViseTickFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterTickFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseTargetImageFn = unsafe extern "C" fn(*mut c_void, *mut ViseTargetImageInfo) -> i32;

type ViseTickFn = unsafe extern "C" fn(*mut c_void, f64);

#[repr(C)]
struct ViseHostHeader {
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
    target_image: Option<ViseTargetImageFn>,
    tick: ViseHandle,
}

static SESSION: std::sync::OnceLock<std::sync::Mutex<Option<HostSession>>> = std::sync::OnceLock::new();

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

pub fn try_install_with_base(base: usize, host: Option<usize>) {
    if base == 0 {
        return;
    }
    if crate::INSTALLED.load(Ordering::Acquire) {
        return;
    }
    if !hooks::title_base_matches_public(base) {
        return;
    }
    let installing = format!("NativeFirstPerson: installing view_state hooks at base={base:#x}");
    if let Some(h) = host {
        unsafe { vise_log(h as *const ViseHostHeader, VISE_LOG_INFO, &installing) };
    } else {
        log::line(&installing);
    }
    let ok = thread_pause::with_other_threads_paused(|| unsafe {
        crate::firstperson::install_view_state(base, &hooks::HOOKS)
    });
    if ok {
        if !unsafe { crate::fov::install(base) } {
            log::line("NativeFirstPerson: FOV install returned false (byte check or redirect)");
        }
        crate::INSTALLED.store(true, Ordering::Release);
        let ok_msg = "NativeFirstPerson: install_view_state OK (camera menu on gamepad; Y on first-person prompt)";
        if let Some(h) = host {
            unsafe { vise_log(h as *const ViseHostHeader, VISE_LOG_INFO, ok_msg) };
        } else {
            log::line(ok_msg);
        }
    } else {
        let warn = "NativeFirstPerson: install_view_state failed (will retry on next tick)";
        if let Some(h) = host {
            unsafe { vise_log(h as *const ViseHostHeader, VISE_LOG_WARN, warn) };
        } else {
            log::line(warn);
        }
    }
}

unsafe extern "C" fn on_tick(_user: *mut c_void, _dt: f64) {
    if crate::INSTALLED.load(Ordering::Acquire) {
        return;
    }
    let (host, base_from_vise) = {
        let guard = SESSION.get().and_then(|m| m.lock().ok());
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
    let Some(unregister_tick) = host_ptr::<ViseUnregisterTickFn>(host, 32) else {
        return VISE_ERR_INVALID_ARG;
    };
    let _unregister_tick = unregister_tick;

    let lock = SESSION.get_or_init(|| std::sync::Mutex::new(None));
    if lock.lock().unwrap().is_some() {
        return VISE_ERR_ALREADY_REGISTERED;
    }

    let mut tick = ViseHandle {
        id: 0,
        generation: 0,
    };
    if unsafe { register_tick((*host).ctx, on_tick, std::ptr::null_mut(), &mut tick) } != VISE_OK {
        return VISE_ERR_NOT_SUPPORTED;
    }

    let target_image = host_ptr::<ViseTargetImageFn>(host, 96);

    unsafe {
        (*info).size = std::mem::size_of::<VisePluginInfo>() as u32;
        (*info).abi_major = 1;
        (*info).abi_minor = 0;
        (*info).name = static_view("NativeFirstPerson");
        (*info).version = static_view("0.1.1");
        (*info).author = static_view("0xAuro");
        vise_log(host, VISE_LOG_INFO, "NativeFirstPerson: vise_plugin_init OK");
    }

    *lock.lock().unwrap() = Some(HostSession {
        host: host as usize,
        target_image,
        tick,
    });

    VISE_OK
}

#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(host: *const ViseHostHeader) {
    let Some(lock) = SESSION.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap();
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