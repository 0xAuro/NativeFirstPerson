//! Non-blocking background reader for the title's host-bound `GameInput` bridge and fallback
//! `winmm` (`joyGetPosEx`) polling.
//!
//! Host runtimes bind the game image's `GameInput.dll` ordinal #1 (`GameInputCreate`) import
//! slot to their unified pad bridge (covering `XInput`, SDL, `PlayStation` HID, Nintendo, and
//! generic `DirectInput` controllers). Running both `GameInput` and `winmm` polling on a lazy
//! background thread avoids stalling the DX12 overlay thread and automatically respects VISE's
//! `game_input_fallback` setting as well as `native_input.dll` (virtual keyboard/mouse pad)
//! coexistence.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleA, GetModuleHandleExW, GetModuleHandleW, GetProcAddress,
    LoadLibraryA, LoadLibraryExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS,
};

const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;
const PAD_LB: u16 = 0x0100;
const PAD_RB: u16 = 0x0200;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;

// Official GameInputGamepadButtons bit layout.
const GI_BUTTON_A: u32 = 0x0000_0004;
const GI_BUTTON_B: u32 = 0x0000_0008;
const GI_BUTTON_DPAD_UP: u32 = 0x0000_0040;
const GI_BUTTON_DPAD_DOWN: u32 = 0x0000_0080;
const GI_BUTTON_DPAD_LEFT: u32 = 0x0000_0100;
const GI_BUTTON_DPAD_RIGHT: u32 = 0x0000_0200;
const GI_BUTTON_LB: u32 = 0x0000_0400;
const GI_BUTTON_RB: u32 = 0x0000_0800;
const GI_STICK_DEADZONE: f32 = 0.45;
const GI_KIND_GAMEPAD: u32 = 0x0004_0000;

const IDLE_TIMEOUT_MS: u64 = 1_000;
const WINMM_WANTED_TTL_MS: u64 = 500;
const CREATE_RETRY_BACKOFF: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(8);
const WINMM_EMPTY_RETRY_MS: i64 = 2_000;
const JOY_RETURNALL: u32 = 0x00FF;
const SONY_VENDOR_ID: u16 = 0x054C;
const COINIT_MULTITHREADED: u32 = 0x0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum FallbackMode {
    Automatic = 0,
    On = 1,
    Off = 2,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GameInputGamepadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_x: f32,
    left_y: f32,
    right_x: f32,
    right_y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(
    clippy::struct_field_names,
    reason = "matches Win32 JOYINFOEX C ABI field names"
)]
struct JoyInfoEx {
    dw_size: u32,
    dw_flags: u32,
    dw_xpos: u32,
    dw_ypos: u32,
    dw_zpos: u32,
    dw_rpos: u32,
    dw_upos: u32,
    dw_vpos: u32,
    dw_buttons: u32,
    dw_button_number: u32,
    dw_pov: u32,
    dw_reserved1: u32,
    dw_reserved2: u32,
}

type JoyGetPosExFn = unsafe extern "system" fn(u32, *mut JoyInfoEx) -> u32;
type JoyGetDevCapsWFn = unsafe extern "system" fn(usize, *mut u8, u32) -> u32;

const JOYCAPSW_SIZE: u32 = 728;

static TARGET_IMAGE_BASE: AtomicU64 = AtomicU64::new(0);
static GI_MASK: AtomicU16 = AtomicU16::new(0);
static GI_CONNECTED: AtomicBool = AtomicBool::new(false);
static WINMM_MASK: AtomicU16 = AtomicU16::new(0);
static WINMM_CONNECTED: AtomicBool = AtomicBool::new(false);
static WINMM_WANTED_AT_MS: AtomicU64 = AtomicU64::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static WORKER_IDLE: AtomicBool = AtomicBool::new(true);
static WANTED_AT_MS: AtomicU64 = AtomicU64::new(0);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static WINMM_EPOCH: OnceLock<Instant> = OnceLock::new();
static WINMM_NEXT_PROBE_MS: [AtomicI64; 4] = [
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
];
/// Cached vendor classification per `winmm` slot (`0 = unknown`, `1 = standard`, `2 = Sony`).
static WINMM_VENDOR_KIND: [AtomicU8; 4] = [
    AtomicU8::new(0),
    AtomicU8::new(0),
    AtomicU8::new(0),
    AtomicU8::new(0),
];
static LOGGED_NO_BASE: AtomicBool = AtomicBool::new(false);
static LOGGED_NO_IAT: AtomicBool = AtomicBool::new(false);
static LOGGED_CREATE_FAIL: AtomicBool = AtomicBool::new(false);
static LOGGED_SUPPRESSED: AtomicBool = AtomicBool::new(false);

fn mono_ms() -> u64 {
    (WINMM_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

/// Maps `winmm` `JOYINFOEX::dwButtons` to navigation bits using the device's HID vendor layout.
/// `PlayStation` HID descriptors expose Cross/Circle on buttons 2/3 (`0x0002`/`0x0004`), whereas
/// Xbox, Switch, and standard `DirectInput` pads expose A/B on buttons 1/2 (`0x0001`/`0x0002`).
pub(crate) const fn winmm_buttons_to_mask(dw_buttons: u32, is_sony: bool) -> u16 {
    let mut mask = 0u16;
    if is_sony {
        if (dw_buttons & 0x0002) != 0 {
            mask |= PAD_A;
        }
        if (dw_buttons & 0x0004) != 0 {
            mask |= PAD_B;
        }
    } else {
        if (dw_buttons & 0x0001) != 0 {
            mask |= PAD_A;
        }
        if (dw_buttons & 0x0002) != 0 {
            mask |= PAD_B;
        }
    }
    if (dw_buttons & 0x0010) != 0 {
        mask |= PAD_LB;
    }
    if (dw_buttons & 0x0020) != 0 {
        mask |= PAD_RB;
    }
    mask
}

/// Records the matched game image base from VISE's `target_image` API so the worker can locate
/// the title's host-bound `GameInput.dll` IAT entry without scanning unrelated modules.
pub fn set_target_image_base(base: u64) {
    if base != 0 {
        TARGET_IMAGE_BASE.store(base, Ordering::Release);
    }
}

/// Converts a `GameInputGamepadState` into the 16-bit `XInput`-compatible navigation mask.
pub(crate) fn gameinput_state_to_mask(buttons: u32, left_x: f32, left_y: f32) -> u16 {
    let mut mask = 0u16;
    if (buttons & GI_BUTTON_DPAD_UP) != 0 || (left_y.is_finite() && left_y > GI_STICK_DEADZONE) {
        mask |= PAD_UP;
    }
    if (buttons & GI_BUTTON_DPAD_DOWN) != 0 || (left_y.is_finite() && left_y < -GI_STICK_DEADZONE) {
        mask |= PAD_DOWN;
    }
    if (buttons & GI_BUTTON_DPAD_LEFT) != 0 || (left_x.is_finite() && left_x < -GI_STICK_DEADZONE) {
        mask |= PAD_LEFT;
    }
    if (buttons & GI_BUTTON_DPAD_RIGHT) != 0 || (left_x.is_finite() && left_x > GI_STICK_DEADZONE) {
        mask |= PAD_RIGHT;
    }
    if (buttons & GI_BUTTON_LB) != 0 {
        mask |= PAD_LB;
    }
    if (buttons & GI_BUTTON_RB) != 0 {
        mask |= PAD_RB;
    }
    if (buttons & GI_BUTTON_A) != 0 {
        mask |= PAD_A;
    }
    if (buttons & GI_BUTTON_B) != 0 {
        mask |= PAD_B;
    }
    mask
}

const fn should_query_gameinput(mode: FallbackMode, native_input_present: bool) -> bool {
    match mode {
        FallbackMode::Off => false,
        FallbackMode::On => true,
        FallbackMode::Automatic => !native_input_present,
    }
}

fn is_native_input_basename(path: &[u16]) -> bool {
    const TARGET: &[u8] = b"native_input.dll";
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    let slice = &path[..end];
    let start = slice
        .iter()
        .rposition(|&c| c == u16::from(b'\\') || c == u16::from(b'/'))
        .map_or(0, |idx| idx + 1);
    let base = &slice[start..];
    base.len() == TARGET.len()
        && base
            .iter()
            .zip(TARGET.iter())
            .all(|(&w, &b)| w <= 0x7F && (w as u8).eq_ignore_ascii_case(&b))
}

const fn rva_in_image(rva: u32, image_size: u64) -> bool {
    rva != 0 && (rva as u64) < image_size
}

fn ensure_worker_running() {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) || !WORKER_IDLE.load(Ordering::Acquire) {
        return;
    }
    let mut guard = WORKER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(handle) = guard.as_ref() {
        if WORKER_IDLE.swap(false, Ordering::AcqRel) {
            handle.thread().unpark();
        }
        return;
    }
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    STOP.store(false, Ordering::Release);
    WORKER_IDLE.store(false, Ordering::Release);
    *guard = std::thread::Builder::new()
        .name("nfp-gameinput".into())
        .spawn(worker_main)
        .ok();
    if guard.is_none() {
        WORKER_IDLE.store(true, Ordering::Release);
    }
}

fn touch_wanted() {
    WANTED_AT_MS.store(mono_ms(), Ordering::Release);
    ensure_worker_running();
}

/// Pre-resolves `winmm.dll` exports off the render thread during startup without touching
/// `GameInputCreate` prematurely.
pub fn prewarm() {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    let _ = resolve_joy_get_pos_ex();
    let _ = resolve_joy_get_dev_caps_w();
}

/// Returns the latest non-blocking `(mask, connected)` snapshot from the title's `GameInput`
/// bridge and wakes the lazy background reader while the pause page is active.
pub fn buttons() -> (u16, bool) {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return (0, false);
    }
    touch_wanted();
    (
        GI_MASK.load(Ordering::Acquire),
        GI_CONNECTED.load(Ordering::Acquire),
    )
}

/// Requests fallback `winmm` polling on the background worker and returns the latest atomic
/// `(mask, connected)` snapshot without ever blocking the DX12 Present thread.
pub fn winmm_buttons() -> (u16, bool) {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return (0, false);
    }
    WINMM_WANTED_AT_MS.store(mono_ms(), Ordering::Release);
    touch_wanted();
    (
        WINMM_MASK.load(Ordering::Acquire),
        WINMM_CONNECTED.load(Ordering::Acquire),
    )
}

/// Signals the background worker to exit and joins it cleanly on plugin shutdown.
pub fn stop(join: bool) {
    ACTIVE_SHUTDOWN.store(true, Ordering::Release);
    STOP.store(true, Ordering::Release);
    WINMM_WANTED_AT_MS.store(0, Ordering::Release);
    let handle = WORKER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(h) = handle {
        h.thread().unpark();
        if join {
            let _ = h.join();
        }
    }
    GI_MASK.store(0, Ordering::Release);
    GI_CONNECTED.store(false, Ordering::Release);
    WINMM_MASK.store(0, Ordering::Release);
    WINMM_CONNECTED.store(false, Ordering::Release);
    WANTED_AT_MS.store(0, Ordering::Release);
    WORKER_IDLE.store(true, Ordering::Release);
    LOGGED_NO_BASE.store(false, Ordering::Release);
    LOGGED_NO_IAT.store(false, Ordering::Release);
    LOGGED_CREATE_FAIL.store(false, Ordering::Release);
    LOGGED_SUPPRESSED.store(false, Ordering::Release);
    for slot in &WINMM_VENDOR_KIND {
        slot.store(0, Ordering::Release);
    }
    ACTIVE_SHUTDOWN.store(false, Ordering::Release);
}

fn is_wanted() -> bool {
    let at = WANTED_AT_MS.load(Ordering::Acquire);
    at != 0 && mono_ms().saturating_sub(at) <= IDLE_TIMEOUT_MS
}

const fn winmm_is_wanted_at(wanted_at_ms: u64, now_ms: u64) -> bool {
    wanted_at_ms != 0 && now_ms.saturating_sub(wanted_at_ms) < WINMM_WANTED_TTL_MS
}

fn readable_memory(address: *const u8, bytes: usize) -> bool {
    if address.is_null() || bytes == 0 {
        return false;
    }
    // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain C struct where all-zero is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `VirtualQuery` reads virtual memory metadata for `address` into `info`.
    let queried = unsafe {
        VirtualQuery(
            address.cast::<c_void>(),
            &raw mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if queried == 0
        || info.State != MEM_COMMIT
        || (info.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0
    {
        return false;
    }
    let start = info.BaseAddress as usize;
    let end = start.saturating_add(info.RegionSize);
    let at = address as usize;
    at >= start && at < end && (end - at) >= bytes
}

fn executable_memory(address: *const c_void) -> bool {
    const EXEC_MASK: u32 =
        PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    if address.is_null() {
        return false;
    }
    // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain C struct where all-zero is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `VirtualQuery` reads virtual memory metadata for `address` into `info`.
    let queried = unsafe {
        VirtualQuery(
            address,
            &raw mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if queried == 0
        || info.State != MEM_COMMIT
        || (info.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0
    {
        return false;
    }
    (info.Protect & EXEC_MASK) != 0
}

fn read_copy<T: Copy>(address: *const u8) -> Option<T> {
    if address.is_null() || !readable_memory(address, size_of::<T>()) {
        return None;
    }
    // SAFETY: `address` is non-null and `readable_memory` verified `size_of::<T>()` readable bytes.
    Some(unsafe { std::ptr::read_unaligned(address.cast::<T>()) })
}

fn read_vtable_slot(vtable: *const *const c_void, slot: usize) -> Option<*const c_void> {
    if vtable.is_null() || slot > 0x1000 {
        return None;
    }
    let addr = (vtable as usize).checked_add(slot.checked_mul(size_of::<*const c_void>())?)?;
    let ptr = read_copy::<*const c_void>(addr as *const u8)?;
    executable_memory(ptr).then_some(ptr)
}

fn ascii_name_equals(base: *const u8, image_size: u64, rva: u32, expected: &[u8]) -> bool {
    if !rva_in_image(rva, image_size) {
        return false;
    }
    let avail = (image_size - u64::from(rva)).min(128) as usize;
    if avail <= expected.len() {
        return false;
    }
    let ptr = base.wrapping_add(rva as usize);
    if !readable_memory(ptr, expected.len() + 1) {
        return false;
    }
    for (idx, &want) in expected.iter().enumerate() {
        // SAFETY: `readable_memory` verified `expected.len() + 1` readable bytes at `ptr`.
        if !unsafe { *ptr.add(idx) }.eq_ignore_ascii_case(&want) {
            return false;
        }
    }
    // SAFETY: `readable_memory` verified the NUL byte at `ptr.add(expected.len())`.
    unsafe { *ptr.add(expected.len()) == 0 }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PeImportDescriptor {
    original_first_thunk: u32,
    time_date_stamp: u32,
    forwarder_chain: u32,
    name: u32,
    first_thunk: u32,
}

fn region_readable(base: *const u8, image_size: u64, offset: u64, bytes: usize) -> bool {
    let bytes_u64 = bytes as u64;
    !base.is_null()
        && offset <= image_size
        && bytes_u64 <= image_size - offset
        && readable_memory(base.wrapping_add(offset as usize), bytes)
}

fn plausible_descriptor(base: *const u8, image_size: u64, desc: PeImportDescriptor) -> bool {
    rva_in_image(desc.name, image_size)
        && rva_in_image(desc.original_first_thunk, image_size)
        && rva_in_image(desc.first_thunk, image_size)
        && region_readable(
            base,
            image_size,
            u64::from(desc.original_first_thunk),
            size_of::<u64>(),
        )
        && region_readable(
            base,
            image_size,
            u64::from(desc.first_thunk),
            size_of::<u64>(),
        )
}

fn bound_gameinput_create(
    base: *const u8,
    image_size: u64,
    desc: PeImportDescriptor,
) -> Option<*const c_void> {
    const MAX_THUNKS: u64 = 4096;
    const ORDINAL_FLAG: u64 = 1u64 << 63;
    let names_rva = u64::from(desc.original_first_thunk);
    let iat_rva = u64::from(desc.first_thunk);
    for i in 0..MAX_THUNKS {
        let step = i * (size_of::<u64>() as u64);
        let names_off = names_rva + step;
        let iat_off = iat_rva + step;
        if !region_readable(base, image_size, names_off, size_of::<u64>())
            || !region_readable(base, image_size, iat_off, size_of::<u64>())
        {
            return None;
        }
        let thunk = read_copy::<u64>(base.wrapping_add(names_off as usize))?;
        let slot = read_copy::<u64>(base.wrapping_add(iat_off as usize))?;
        if thunk == 0 {
            return None;
        }
        let matches = if (thunk & ORDINAL_FLAG) != 0 {
            (thunk & 0xFFFF) == 1
        } else {
            let import_name_rva = thunk & 0x7FFF_FFFF_FFFF_FFFF;
            import_name_rva >= 2
                && import_name_rva + 2 < image_size
                && ascii_name_equals(
                    base,
                    image_size,
                    (import_name_rva + 2) as u32,
                    b"GameInputCreate",
                )
        };
        if !matches {
            continue;
        }
        let bound = slot as usize as *const c_void;
        return executable_memory(bound).then_some(bound);
    }
    None
}

fn scan_import_descriptors(
    base: *const u8,
    image_size: u64,
    dir_off: u64,
    reverse: bool,
) -> Option<*const c_void> {
    const MAX_DESCS: u64 = 1024;
    let desc_sz = size_of::<PeImportDescriptor>() as u64;
    let range = if reverse {
        1..=MAX_DESCS
    } else {
        0..=MAX_DESCS
    };
    for i in range {
        let step = i * desc_sz;
        let off = if reverse {
            if step > dir_off {
                break;
            }
            dir_off - step
        } else {
            dir_off + step
        };
        if !region_readable(base, image_size, off, size_of::<PeImportDescriptor>()) {
            break;
        }
        let desc = read_copy::<PeImportDescriptor>(base.wrapping_add(off as usize))?;
        if !reverse && desc.name == 0 && desc.first_thunk == 0 {
            break;
        }
        if !plausible_descriptor(base, image_size, desc) {
            if reverse {
                break;
            }
            continue;
        }
        if ascii_name_equals(base, image_size, desc.name, b"GameInput.dll") {
            return bound_gameinput_create(base, image_size, desc);
        }
    }
    None
}

fn find_gameinput_create(image_base: u64) -> Option<*const c_void> {
    if image_base == 0 {
        return None;
    }
    let base = image_base as usize as *const u8;
    if read_copy::<u16>(base)? != 0x5A4D {
        return None;
    }
    let lfanew = read_copy::<i32>(base.wrapping_add(0x3C))?;
    if !(0x40..=0x0100_0000).contains(&lfanew) {
        return None;
    }
    let pe_off = lfanew as u64;
    if !region_readable(base, pe_off + 0x108, pe_off, 0x108) {
        return None;
    }
    let sig = read_copy::<u32>(base.wrapping_add(pe_off as usize))?;
    let opt_magic = read_copy::<u16>(base.wrapping_add((pe_off + 0x18) as usize))?;
    if sig != 0x0000_4550 || opt_magic != 0x020B {
        return None;
    }
    let image_size = u64::from(read_copy::<u32>(
        base.wrapping_add((pe_off + 0x50) as usize),
    )?);
    if image_size < pe_off + 0x108 {
        return None;
    }
    let import_rva = read_copy::<u32>(base.wrapping_add((pe_off + 0x90) as usize))?;
    if !rva_in_image(import_rva, image_size) {
        return None;
    }
    let dir_off = u64::from(import_rva);
    if !region_readable(base, image_size, dir_off, size_of::<PeImportDescriptor>()) {
        return None;
    }
    let head = read_copy::<PeImportDescriptor>(base.wrapping_add(dir_off as usize))?;
    scan_import_descriptors(base, image_size, dir_off, head.name == 0)
}

fn core_fallback_mode() -> FallbackMode {
    type ModeFn = unsafe extern "C" fn() -> i32;
    static FN: OnceLock<Option<ModeFn>> = OnceLock::new();
    // SAFETY: queries the optional `vise_core_game_input_fallback_mode` export from `vise_core.dll`.
    let mode_fn = *FN.get_or_init(|| unsafe {
        let core = GetModuleHandleA(c"vise_core.dll".as_ptr().cast());
        if core.is_null() {
            return None;
        }
        let p = GetProcAddress(core, c"vise_core_game_input_fallback_mode".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            ModeFn,
        >(p))
    });
    let Some(f) = mode_fn else {
        return FallbackMode::Automatic;
    };
    // SAFETY: `f` is VISE core's `int __cdecl vise_core_game_input_fallback_mode()`.
    match unsafe { f() } {
        1 => FallbackMode::On,
        2 => FallbackMode::Off,
        _ => FallbackMode::Automatic,
    }
}

fn create_fn_owned_by_native_input(create_fn: *const c_void) -> bool {
    let mut owner: *mut c_void = std::ptr::null_mut();
    // SAFETY: queries module ownership of `create_fn` without incrementing refcount.
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            create_fn.cast::<u16>(),
            &raw mut owner,
        )
    };
    if ok == 0 || owner.is_null() {
        return false;
    }
    let mut buf = [0u16; 1024];
    // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
    let len = unsafe { GetModuleFileNameW(owner, buf.as_mut_ptr(), buf.len() as u32) };
    len > 0 && is_native_input_basename(&buf[..len as usize])
}

fn native_input_blocks(create_fn: Option<*const c_void>) -> bool {
    const NATIVE_INPUT_W: &[u16] = &[
        b'n' as u16,
        b'a' as u16,
        b't' as u16,
        b'i' as u16,
        b'v' as u16,
        b'e' as u16,
        b'_' as u16,
        b'i' as u16,
        b'n' as u16,
        b'p' as u16,
        b'u' as u16,
        b't' as u16,
        b'.' as u16,
        b'd' as u16,
        b'l' as u16,
        b'l' as u16,
        0,
    ];
    // SAFETY: `NATIVE_INPUT_W` is a static NUL-terminated UTF-16 string.
    if unsafe { !GetModuleHandleW(NATIVE_INPUT_W.as_ptr()).is_null() } {
        return true;
    }
    create_fn.is_some_and(create_fn_owned_by_native_input)
}

fn release_com(obj: NonNull<c_void>) {
    let raw = obj.as_ptr();
    let Some(vtbl) = read_copy::<*const *const c_void>(raw.cast::<u8>()) else {
        return;
    };
    let Some(slot) = read_vtable_slot(vtbl, 2) else {
        return;
    };
    // SAFETY: `raw` is a valid non-null COM object and slot 2 is `IUnknown::Release`.
    unsafe {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(slot);
        let _ = release(raw);
    }
}

struct GameInputSession {
    create_fn: Option<*const c_void>,
    input_obj: Option<NonNull<c_void>>,
    get_reading_slot: Option<*const c_void>,
    cached_reading_vtbl: usize,
    cached_get_pad_slot: Option<*const c_void>,
    native_input_checked_at: Option<Instant>,
    native_input_present: bool,
    iat_probed_base: u64,
    next_create_retry: Option<Instant>,
}

impl GameInputSession {
    const fn new() -> Self {
        Self {
            create_fn: None,
            input_obj: None,
            get_reading_slot: None,
            cached_reading_vtbl: 0,
            cached_get_pad_slot: None,
            native_input_checked_at: None,
            native_input_present: false,
            iat_probed_base: 0,
            next_create_retry: None,
        }
    }

    fn cleanup(&mut self) {
        self.get_reading_slot = None;
        self.cached_reading_vtbl = 0;
        self.cached_get_pad_slot = None;
        self.next_create_retry = None;
        if let Some(obj) = self.input_obj.take() {
            release_com(obj);
        }
    }

    fn resolve_create_fn(&mut self) -> bool {
        if self.create_fn.is_some() {
            return true;
        }
        let base = TARGET_IMAGE_BASE.load(Ordering::Acquire);
        if base == 0 {
            if !LOGGED_NO_BASE.swap(true, Ordering::AcqRel) {
                crate::log::line(
                    "NativeFirstPerson: GameInput IAT lookup waiting for VISE target_image base",
                );
            }
            return false;
        }
        if self.iat_probed_base != base {
            self.iat_probed_base = base;
            self.create_fn = find_gameinput_create(base);
            if self.create_fn.is_none() && !LOGGED_NO_IAT.swap(true, Ordering::AcqRel) {
                crate::log::line(
                    "NativeFirstPerson: GameInput.dll IAT entry not present on this host; skipping GameInput fallback",
                );
            }
        }
        self.create_fn.is_some()
    }

    fn ensure_input_obj(&mut self) -> Option<(NonNull<c_void>, *const c_void)> {
        if let (Some(obj), Some(slot)) = (self.input_obj, self.get_reading_slot) {
            return Some((obj, slot));
        }
        if self.next_create_retry.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        let create_ptr = self.create_fn?;
        let mut made: *mut c_void = std::ptr::null_mut();
        // SAFETY: `create_ptr` was validated executable from the title's `GameInputCreate` IAT slot.
        let hr = unsafe {
            let create: unsafe extern "system" fn(*mut *mut c_void) -> i32 =
                std::mem::transmute(create_ptr);
            create(&raw mut made)
        };
        let Some(made_nn) = NonNull::new(made) else {
            self.next_create_retry = Some(Instant::now() + CREATE_RETRY_BACKOFF);
            if !LOGGED_CREATE_FAIL.swap(true, Ordering::AcqRel) {
                crate::log::line(&format!(
                    "NativeFirstPerson: GameInputCreate returned null (hr=0x{:08X})",
                    hr as u32
                ));
            }
            return None;
        };
        if hr < 0 {
            self.next_create_retry = Some(Instant::now() + CREATE_RETRY_BACKOFF);
            if !LOGGED_CREATE_FAIL.swap(true, Ordering::AcqRel) {
                crate::log::line(&format!(
                    "NativeFirstPerson: GameInputCreate failed (hr=0x{:08X})",
                    hr as u32
                ));
            }
            release_com(made_nn);
            return None;
        }
        let Some(vtbl) = read_copy::<*const *const c_void>(made_nn.as_ptr().cast::<u8>()) else {
            self.next_create_retry = Some(Instant::now() + CREATE_RETRY_BACKOFF);
            release_com(made_nn);
            return None;
        };
        let Some(slot) = read_vtable_slot(vtbl, 4) else {
            self.next_create_retry = Some(Instant::now() + CREATE_RETRY_BACKOFF);
            release_com(made_nn);
            return None;
        };
        self.next_create_retry = None;
        self.input_obj = Some(made_nn);
        self.get_reading_slot = Some(slot);
        Some((made_nn, slot))
    }

    fn read_gamepad_from_reading(&mut self, reading_nn: NonNull<c_void>) -> (u16, bool) {
        let reading_raw = reading_nn.as_ptr();
        let get_pad_slot =
            read_copy::<*const *const c_void>(reading_raw.cast::<u8>()).and_then(|rv| {
                let rv_addr = rv as usize;
                if rv_addr == self.cached_reading_vtbl && self.cached_get_pad_slot.is_some() {
                    return self.cached_get_pad_slot;
                }
                let slot = read_vtable_slot(rv, 22)?;
                self.cached_reading_vtbl = rv_addr;
                self.cached_get_pad_slot = Some(slot);
                Some(slot)
            });
        let Some(slot) = get_pad_slot else {
            return (0, false);
        };
        let mut raw = GameInputGamepadState::default();
        // SAFETY: slot 22 of `IGameInputReading` is `GetGamepadState(out_state)` (28-byte ABI).
        let ok = unsafe {
            let get_pad: unsafe extern "system" fn(
                *mut c_void,
                *mut GameInputGamepadState,
            ) -> bool = std::mem::transmute(slot);
            get_pad(reading_raw, &raw mut raw)
        };
        if ok {
            (
                gameinput_state_to_mask(raw.buttons, raw.left_x, raw.left_y),
                true,
            )
        } else {
            (0, false)
        }
    }

    fn poll(&mut self) -> (u16, bool) {
        let mode = core_fallback_mode();
        if mode == FallbackMode::Off {
            if !LOGGED_SUPPRESSED.swap(true, Ordering::AcqRel) {
                crate::log::line("NativeFirstPerson: GameInput fallback disabled by VISE setting");
            }
            return (0, false);
        }
        if !self.resolve_create_fn() {
            return (0, false);
        }
        let recheck_due = self
            .native_input_checked_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
        if recheck_due && !self.native_input_present {
            self.native_input_present = native_input_blocks(self.create_fn);
            self.native_input_checked_at = Some(Instant::now());
        }
        if !should_query_gameinput(mode, self.native_input_present) {
            if !LOGGED_SUPPRESSED.swap(true, Ordering::AcqRel) {
                crate::log::line(
                    "NativeFirstPerson: GameInput fallback suppressed due to native_input.dll",
                );
            }
            return (0, false);
        }
        let Some((input_obj, get_reading_slot)) = self.ensure_input_obj() else {
            return (0, false);
        };
        let mut reading: *mut c_void = std::ptr::null_mut();
        // SAFETY: slot 4 of `IGameInput` is `GetCurrentReading(kind, device, out_reading)`.
        let hr = unsafe {
            let get_reading: unsafe extern "system" fn(
                *mut c_void,
                u32,
                *const c_void,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(get_reading_slot);
            get_reading(
                input_obj.as_ptr(),
                GI_KIND_GAMEPAD,
                std::ptr::null(),
                &raw mut reading,
            )
        };
        let Some(reading_nn) = NonNull::new(reading) else {
            return (0, false);
        };
        let out = if hr >= 0 {
            self.read_gamepad_from_reading(reading_nn)
        } else {
            (0, false)
        };
        release_com(reading_nn);
        out
    }
}

fn resolve_joy_get_dev_caps_w() -> Option<JoyGetDevCapsWFn> {
    static FN: OnceLock<Option<JoyGetDevCapsWFn>> = OnceLock::new();
    // SAFETY: resolves `joyGetDevCapsW` from `winmm.dll`; its ABI matches `JoyGetDevCapsWFn`.
    *FN.get_or_init(|| unsafe {
        let mut h = GetModuleHandleA(c"winmm.dll".as_ptr().cast());
        if h.is_null() {
            h = LoadLibraryA(c"winmm.dll".as_ptr().cast());
        }
        if h.is_null() {
            return None;
        }
        let p = GetProcAddress(h, c"joyGetDevCapsW".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            JoyGetDevCapsWFn,
        >(p))
    })
}

fn winmm_slot_is_sony(idx: u32) -> bool {
    let cached = WINMM_VENDOR_KIND[idx as usize].load(Ordering::Relaxed);
    if cached != 0 {
        return cached == 2;
    }
    let is_sony = resolve_joy_get_dev_caps_w().is_some_and(|get_caps| {
        let mut buf = [0u8; JOYCAPSW_SIZE as usize];
        // SAFETY: `buf` is sized to `sizeof(JOYCAPSW)` (728 bytes) and `wMid` is the first `u16`.
        let res = unsafe { get_caps(idx as usize, buf.as_mut_ptr(), JOYCAPSW_SIZE) };
        res == 0 && u16::from_le_bytes([buf[0], buf[1]]) == SONY_VENDOR_ID
    });
    WINMM_VENDOR_KIND[idx as usize].store(if is_sony { 2 } else { 1 }, Ordering::Relaxed);
    is_sony
}

fn resolve_joy_get_pos_ex() -> Option<JoyGetPosExFn> {
    static FN: OnceLock<Option<JoyGetPosExFn>> = OnceLock::new();
    // SAFETY: resolves `joyGetPosEx` from `winmm.dll`; its ABI matches `JoyGetPosExFn`.
    *FN.get_or_init(|| unsafe {
        let mut h = GetModuleHandleA(c"winmm.dll".as_ptr().cast());
        if h.is_null() {
            h = LoadLibraryA(c"winmm.dll".as_ptr().cast());
        }
        if h.is_null() {
            return None;
        }
        let p = GetProcAddress(h, c"joyGetPosEx".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            JoyGetPosExFn,
        >(p))
    })
}

fn winmm_axes_and_pov_mask(info: &JoyInfoEx) -> u16 {
    let mut mask = 0u16;
    if info.dw_ypos < 18_000 {
        mask |= PAD_UP;
    } else if info.dw_ypos > 47_500 {
        mask |= PAD_DOWN;
    }
    if info.dw_xpos < 18_000 {
        mask |= PAD_LEFT;
    } else if info.dw_xpos > 47_500 {
        mask |= PAD_RIGHT;
    }
    if info.dw_pov < 36_000 {
        if info.dw_pov <= 4_500 || info.dw_pov >= 31_500 {
            mask |= PAD_UP;
        } else if (13_500..=22_500).contains(&info.dw_pov) {
            mask |= PAD_DOWN;
        }
        if (22_500..=31_500).contains(&info.dw_pov) {
            mask |= PAD_LEFT;
        } else if (4_500..=13_500).contains(&info.dw_pov) {
            mask |= PAD_RIGHT;
        }
    }
    mask
}

fn poll_winmm_bg() -> (u16, bool) {
    let Some(joy_get_pos_ex) = resolve_joy_get_pos_ex() else {
        return (0, false);
    };
    let now_ms = WINMM_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as i64;
    let mut mask = 0u16;
    let mut any_connected = false;
    for idx in 0..4u32 {
        let next = WINMM_NEXT_PROBE_MS[idx as usize].load(Ordering::Relaxed);
        if next != 0 && now_ms < next {
            continue;
        }
        let mut info = JoyInfoEx {
            dw_size: size_of::<JoyInfoEx>() as u32,
            dw_flags: JOY_RETURNALL,
            ..Default::default()
        };
        // SAFETY: `info.dw_size` equals `size_of::<JoyInfoEx>()` as required by `joyGetPosEx`.
        if unsafe { joy_get_pos_ex(idx, &raw mut info) } != 0 {
            WINMM_NEXT_PROBE_MS[idx as usize].store(
                now_ms.saturating_add(WINMM_EMPTY_RETRY_MS),
                Ordering::Relaxed,
            );
            WINMM_VENDOR_KIND[idx as usize].store(0, Ordering::Relaxed);
            continue;
        }
        WINMM_NEXT_PROBE_MS[idx as usize].store(0, Ordering::Relaxed);
        any_connected = true;
        mask |= winmm_axes_and_pov_mask(&info);
        mask |= winmm_buttons_to_mask(info.dw_buttons, winmm_slot_is_sony(idx));
    }
    (mask, any_connected)
}

type CoInitializeExFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type CoUninitializeFn = unsafe extern "system" fn();

struct ComGuard {
    uninit: Option<CoUninitializeFn>,
}

impl ComGuard {
    fn enter_mta() -> Self {
        const OLE32_W: &[u16] = &[
            b'o' as u16,
            b'l' as u16,
            b'e' as u16,
            b'3' as u16,
            b'2' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        // SAFETY: loads `ole32.dll` strictly from System32 and resolves standard COM exports.
        let uninit = unsafe {
            let h = LoadLibraryExW(
                OLE32_W.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if h.is_null() {
                None
            } else {
                let init_p = GetProcAddress(h, c"CoInitializeEx".as_ptr().cast());
                let uninit_p = GetProcAddress(h, c"CoUninitialize".as_ptr().cast());
                match (init_p, uninit_p) {
                    (Some(ip), Some(up)) => {
                        let co_init: CoInitializeExFn = std::mem::transmute(ip);
                        let co_uninit: CoUninitializeFn = std::mem::transmute(up);
                        if co_init(std::ptr::null_mut(), COINIT_MULTITHREADED) >= 0 {
                            Some(co_uninit)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
        };
        Self { uninit }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if let Some(co_uninit) = self.uninit.take() {
            // SAFETY: pairs with the successful `CoInitializeEx` on this same worker thread.
            unsafe { co_uninit() };
        }
    }
}

fn worker_main() {
    let _com = ComGuard::enter_mta();
    let mut session = GameInputSession::new();
    while !STOP.load(Ordering::Acquire) {
        if !is_wanted() {
            GI_MASK.store(0, Ordering::Release);
            GI_CONNECTED.store(false, Ordering::Release);
            WINMM_MASK.store(0, Ordering::Release);
            WINMM_CONNECTED.store(false, Ordering::Release);
            WINMM_WANTED_AT_MS.store(0, Ordering::Release);
            WORKER_IDLE.store(true, Ordering::Release);
            if !is_wanted() && !STOP.load(Ordering::Acquire) {
                std::thread::park();
            }
            WORKER_IDLE.store(false, Ordering::Release);
            continue;
        }

        let (gi_mask, gi_conn) = session.poll();
        GI_MASK.store(gi_mask, Ordering::Release);
        GI_CONNECTED.store(gi_conn, Ordering::Release);

        if winmm_is_wanted_at(WINMM_WANTED_AT_MS.load(Ordering::Acquire), mono_ms()) {
            let (wm_mask, wm_conn) = poll_winmm_bg();
            WINMM_MASK.store(wm_mask, Ordering::Release);
            WINMM_CONNECTED.store(wm_conn, Ordering::Release);
        } else {
            WINMM_MASK.store(0, Ordering::Release);
            WINMM_CONNECTED.store(false, Ordering::Release);
        }

        std::thread::park_timeout(POLL_INTERVAL);
    }
    WORKER_IDLE.store(true, Ordering::Release);
    session.cleanup();
}

#[cfg(test)]
mod tests {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

    use super::{
        find_gameinput_create, gameinput_state_to_mask, is_native_input_basename, rva_in_image,
        set_target_image_base, should_query_gameinput, stop, winmm_buttons_to_mask, FallbackMode,
        GameInputGamepadState, GameInputSession, PeImportDescriptor, GI_BUTTON_A, GI_BUTTON_B,
        GI_BUTTON_DPAD_DOWN, GI_BUTTON_DPAD_LEFT, GI_BUTTON_DPAD_RIGHT, GI_BUTTON_DPAD_UP,
        GI_BUTTON_LB, GI_BUTTON_RB, PAD_A, PAD_B, PAD_DOWN, PAD_LB, PAD_LEFT, PAD_RB, PAD_RIGHT,
        PAD_UP,
    };

    unsafe extern "system" fn dummy_gameinput_create(_out: *mut *mut c_void) -> i32 {
        -1
    }

    fn build_fake_pe64(
        target_fn: *const c_void,
        by_ordinal: bool,
        repoint_to_terminator: bool,
    ) -> Vec<u8> {
        let mut img = vec![0u8; 0x2000];
        let write_u16 = |buf: &mut [u8], off: usize, v: u16| {
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        };
        let write_u32 = |buf: &mut [u8], off: usize, v: u32| {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        let write_u64 = |buf: &mut [u8], off: usize, v: u64| {
            buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
        };

        write_u16(&mut img, 0x00, 0x5A4D);
        write_u32(&mut img, 0x3C, 0x80);
        write_u32(&mut img, 0x80, 0x0000_4550);
        write_u16(&mut img, 0x80 + 0x18, 0x020B);
        let img_len = img.len() as u32;
        write_u32(&mut img, 0x80 + 0x50, img_len);

        let desc_rva = 0x400u32;
        let term_rva = desc_rva + size_of::<PeImportDescriptor>() as u32;
        write_u32(
            &mut img,
            0x80 + 0x90,
            if repoint_to_terminator {
                term_rva
            } else {
                desc_rva
            },
        );

        let dll_name_rva = 0x500u32;
        let lookup_rva = 0x600u32;
        let iat_rva = 0x700u32;
        let ibn_rva = 0x800u32;

        let desc = PeImportDescriptor {
            original_first_thunk: lookup_rva,
            time_date_stamp: 0,
            forwarder_chain: 0,
            name: dll_name_rva,
            first_thunk: iat_rva,
        };
        // SAFETY: `PeImportDescriptor` is a plain `#[repr(C)]` struct of `u32` fields.
        let desc_bytes = unsafe {
            std::slice::from_raw_parts(
                (&raw const desc).cast::<u8>(),
                size_of::<PeImportDescriptor>(),
            )
        };
        img[desc_rva as usize..desc_rva as usize + desc_bytes.len()].copy_from_slice(desc_bytes);

        let dll_name = b"GameInput.dll\0";
        img[dll_name_rva as usize..dll_name_rva as usize + dll_name.len()]
            .copy_from_slice(dll_name);

        let thunk_val = if by_ordinal {
            (1u64 << 63) | 1u64
        } else {
            let fn_name = b"GameInputCreate\0";
            write_u16(&mut img, ibn_rva as usize, 0);
            img[ibn_rva as usize + 2..ibn_rva as usize + 2 + fn_name.len()]
                .copy_from_slice(fn_name);
            u64::from(ibn_rva)
        };
        write_u64(&mut img, lookup_rva as usize, thunk_val);
        write_u64(&mut img, iat_rva as usize, target_fn as usize as u64);
        img
    }

    static FAKE_RELEASES: AtomicU32 = AtomicU32::new(0);
    static FAKE_HR: AtomicI32 = AtomicI32::new(0);

    unsafe extern "system" fn fake_release(_self: *mut c_void) -> u32 {
        FAKE_RELEASES.fetch_add(1, Ordering::Relaxed) + 1
    }

    #[repr(transparent)]
    struct SyncVtbl<const N: usize>([*const c_void; N]);
    // SAFETY: test vtable arrays hold only immutable function pointers and nulls.
    unsafe impl<const N: usize> Sync for SyncVtbl<N> {}

    #[repr(C)]
    struct FakeCom {
        vtbl: *const *const c_void,
    }

    unsafe extern "system" fn fake_get_gamepad_state(
        _reading: *mut c_void,
        out_state: *mut GameInputGamepadState,
    ) -> bool {
        // SAFETY: test-only writable output pointer supplied by `GameInputSession::poll`.
        unsafe {
            *out_state = GameInputGamepadState {
                buttons: GI_BUTTON_A | GI_BUTTON_RB,
                left_x: -0.8,
                left_y: 0.75,
                ..Default::default()
            };
        }
        true
    }

    static FAKE_READING_VTBL: SyncVtbl<23> = SyncVtbl([
        std::ptr::null(),
        std::ptr::null(),
        fake_release as *const c_void,
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        fake_get_gamepad_state as *const c_void,
    ]);
    static mut FAKE_READING: FakeCom = FakeCom {
        vtbl: (&raw const FAKE_READING_VTBL).cast::<*const c_void>(),
    };

    unsafe extern "system" fn fake_get_current_reading(
        _input: *mut c_void,
        _kind: u32,
        _device: *const c_void,
        out_reading: *mut *mut c_void,
    ) -> i32 {
        let hr = FAKE_HR.load(Ordering::Relaxed);
        if hr < 0 {
            return hr;
        }
        // SAFETY: test-only static COM object pointer.
        unsafe {
            *out_reading = (&raw mut FAKE_READING).cast::<c_void>();
        }
        0
    }

    static FAKE_INPUT_VTBL: SyncVtbl<5> = SyncVtbl([
        std::ptr::null(),
        std::ptr::null(),
        fake_release as *const c_void,
        std::ptr::null(),
        fake_get_current_reading as *const c_void,
    ]);
    static mut FAKE_INPUT: FakeCom = FakeCom {
        vtbl: (&raw const FAKE_INPUT_VTBL).cast::<*const c_void>(),
    };

    unsafe extern "system" fn fake_gameinput_create(out_input: *mut *mut c_void) -> i32 {
        // SAFETY: test-only static COM object pointer.
        unsafe {
            *out_input = (&raw mut FAKE_INPUT).cast::<c_void>();
        }
        0
    }

    #[test]
    fn gameinput_buttons_and_sticks_map_to_full_menu_navigation_mask() {
        assert_eq!(gameinput_state_to_mask(0, 0.0, 0.0), 0);
        assert_eq!(gameinput_state_to_mask(GI_BUTTON_A, 0.0, 0.0), PAD_A);
        assert_eq!(gameinput_state_to_mask(GI_BUTTON_B, 0.0, 0.0), PAD_B);
        assert_eq!(gameinput_state_to_mask(GI_BUTTON_LB, 0.0, 0.0), PAD_LB);
        assert_eq!(gameinput_state_to_mask(GI_BUTTON_RB, 0.0, 0.0), PAD_RB);
        assert_eq!(gameinput_state_to_mask(GI_BUTTON_DPAD_UP, 0.0, 0.0), PAD_UP);
        assert_eq!(
            gameinput_state_to_mask(GI_BUTTON_DPAD_DOWN, 0.0, 0.0),
            PAD_DOWN
        );
        assert_eq!(
            gameinput_state_to_mask(GI_BUTTON_DPAD_LEFT, 0.0, 0.0),
            PAD_LEFT
        );
        assert_eq!(
            gameinput_state_to_mask(GI_BUTTON_DPAD_RIGHT, 0.0, 0.0),
            PAD_RIGHT
        );
        assert_eq!(gameinput_state_to_mask(0, -0.7, 0.7), PAD_LEFT | PAD_UP);
        assert_eq!(gameinput_state_to_mask(0, 0.7, -0.7), PAD_RIGHT | PAD_DOWN);
        assert_eq!(gameinput_state_to_mask(0, 0.2, -0.2), 0);
        assert_eq!(gameinput_state_to_mask(0, f32::NAN, f32::INFINITY), 0);
    }

    #[test]
    fn fallback_mode_and_pe64_iat_walker_work_cleanly() {
        assert!(should_query_gameinput(FallbackMode::Automatic, false));
        assert!(!should_query_gameinput(FallbackMode::Automatic, true));
        assert!(should_query_gameinput(FallbackMode::On, true));
        assert!(!should_query_gameinput(FallbackMode::Off, false));

        let to_u16 = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert!(is_native_input_basename(&to_u16(
            r"D:\Games\plugins\native_input.dll"
        )));
        assert!(!is_native_input_basename(&to_u16(
            r"C:\Windows\xinput1_4.dll"
        )));
        assert!(rva_in_image(0x1000, 0x2000));
        assert!(!rva_in_image(0, 0x2000));

        let target = dummy_gameinput_create as *const c_void;
        for by_ordinal in [true, false] {
            for repoint in [false, true] {
                let img = build_fake_pe64(target, by_ordinal, repoint);
                assert_eq!(
                    find_gameinput_create(img.as_ptr() as usize as u64),
                    Some(target)
                );
            }
        }
        assert_eq!(find_gameinput_create(0), None);
    }

    #[test]
    fn gameinput_session_reads_com_vtable_and_winmm_vendor_mapping() {
        FAKE_RELEASES.store(0, Ordering::Relaxed);
        FAKE_HR.store(0, Ordering::Relaxed);

        let mut sess = GameInputSession::new();
        sess.create_fn = Some(fake_gameinput_create as *const c_void);
        let (mask, connected) = sess.poll();
        assert!(connected);
        assert_eq!(mask, PAD_A | PAD_RB | PAD_LEFT | PAD_UP);

        FAKE_HR.store(-1, Ordering::Relaxed);
        assert_eq!(sess.poll(), (0, false));
        sess.cleanup();
        assert!(FAKE_RELEASES.load(Ordering::Relaxed) >= 2);

        assert_eq!(winmm_buttons_to_mask(0x0002, true), PAD_A);
        assert_eq!(winmm_buttons_to_mask(0x0004, true), PAD_B);
        assert_eq!(winmm_buttons_to_mask(0x0001, false), PAD_A);
        assert_eq!(winmm_buttons_to_mask(0x0002, false), PAD_B);
        assert_eq!(winmm_buttons_to_mask(0x0030, false), PAD_LB | PAD_RB);

        set_target_image_base(0);
        stop(true);
    }

    #[test]
    fn winmm_wanted_timestamp_retains_state_across_125hz_worker_ticks() {
        use super::{winmm_is_wanted_at, WINMM_WANTED_TTL_MS};

        assert!(!winmm_is_wanted_at(0, 100));
        let requested_at = 1_000;
        // Remains active across multiple 8 ms worker polls inside 60 FPS (16.7 ms) and 30 FPS (33.3 ms) frames.
        for elapsed in [0u64, 8, 16, 24, 33, 48, WINMM_WANTED_TTL_MS - 1] {
            assert!(winmm_is_wanted_at(requested_at, requested_at + elapsed));
        }
        // Expires cleanly once the 500 ms TTL elapses.
        assert!(!winmm_is_wanted_at(
            requested_at,
            requested_at + WINMM_WANTED_TTL_MS
        ));
    }
}
