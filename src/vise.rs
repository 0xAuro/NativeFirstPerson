//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> HANDLE;
    fn WaitForSingleObject(handle: HANDLE, milliseconds: u32) -> u32;
    fn ReleaseMutex(handle: HANDLE) -> i32;
    fn CreateFileMappingW(
        file: HANDLE,
        attrs: *const c_void,
        protect: u32,
        max_size_high: u32,
        max_size_low: u32,
        name: *const u16,
    ) -> HANDLE;
    fn MapViewOfFile(
        mapping: HANDLE,
        desired_access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes_to_map: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(base_address: *const c_void) -> i32;
    fn GetTickCount64() -> u64;
}

use crate::button_icons::{self, IconId};
use crate::feature_alert;
use crate::fov_sync;
use crate::hooks;
use crate::log;
use crate::pause_menu::{
    self, GamepadPoller, KeyboardPoller, MenuAction, MenuRow, MouseTracker, PausePageState,
};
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
const VISE_TEXT_ALIGN_LEFT: i32 = 0;
const VISE_TEXT_ALIGN_CENTER: i32 = 1;
const VISE_TEXT_ALIGN_RIGHT: i32 = 2;
const VISE_FONT_REGULAR: i32 = 0;
const VISE_FONT_BOLD: i32 = 1;
const VISE_GRADIENT_HORIZONTAL: i32 = 0;
const VISE_GRADIENT_VERTICAL: i32 = 1;
const VISE_PAUSE_ICON_STOCK: u32 = 2;
/// Stock Pause Menu Photo Studio / Camera icon index (ABI 1.9).
const VISE_PAUSE_ICON_PHOTO_STUDIO: u32 = 4;

/// `VISE::_SHOW_HINT` built-in native hash (`"VISEHNT1"`), fallback if DX12 HUD is unavailable.
const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
/// `PLAYER::PLAYER_PED_ID() -> Ped`
const NATIVE_PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
/// `PED::IS_PED_IN_ANY_VEHICLE(Ped, bool, bool, bool) -> bool`
const NATIVE_IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const UPDATE_HINT_SECONDS: f32 = 15.0;
const UPDATE_HINT_INITIAL_DELAY_S: f64 = 4.0;
const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

const TOAST_TOTAL_S: f32 = 15.0;
const FEATURE_TOAST_TOTAL_S: f32 = 15.0;
const MAX_VISIBLE_TOASTS: usize = 4;
const TOAST_GAP_PX: f32 = 12.0;
const TOAST_STALE_MS: u64 = 2000;
const FEATURE_GRACE_S: f32 = 1.5;
const TOAST_MOD_ID: u64 = 2; // 1 = NativeQuit, 2 = NativeFirstPerson, 3 = NativeTransmission
const TOAST_PRIO_VISE: u32 = 0;
const TOAST_PRIO_MOD: u32 = 1;
const TOAST_PRIO_FEATURE: u32 = 2;
const TOAST_FADE_IN_S: f32 = 0.35;
const TOAST_FADE_OUT_S: f32 = 0.60;
const PAUSE_FADE_IN_S: f32 = 0.16;
const PAUSE_FADE_OUT_S: f32 = 0.16;
const BACK_RELEASE_SETTLE_S: f32 = 0.08;
const BACK_RELEASE_MAX_WAIT_S: f32 = 0.65;
/// Script `on_tick` pauses while the native Pause Menu is open, but keeps firing every frame
/// during live gameplay (including when the in-game phone is open). Require at least this much
/// silence from `on_tick` before accepting a pause-entry selection so non-pause UI lists (like
/// phone Messages) can never trigger our settings page.
const PAUSE_TICK_STALE_MS: u64 = 120;

#[repr(C)]
pub struct ViseStrView {
    data: *const u8,
    len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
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

type ViseDrawRectGradientFn = unsafe extern "C" fn(
    *mut c_void,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    i32,
);

#[repr(C)]
struct ViseDrawApi {
    size: u32,
    reserved: u32,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
    draw_rect: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_rect_outline:
        unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_line: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    draw_text:
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32),
    measure_text: unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32),
    draw_text_px: Option<
        unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32),
    >,
    measure_text_px:
        Option<unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32)>,
    // ABI 1.10: present when size >= offset_of!(ViseDrawApi, destroy_canvas) + 8.
    draw_rect_gradient: Option<ViseDrawRectGradientFn>,
    push_clip_rect: Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32)>,
    pop_clip_rect: Option<unsafe extern "C" fn(*mut c_void)>,
    create_canvas: Option<button_icons::CreateCanvasFn>,
    update_canvas: Option<button_icons::UpdateCanvasFn>,
    draw_canvas: Option<button_icons::DrawCanvasFn>,
    destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

fn has_abi_110_clip(draw: &ViseDrawApi) -> bool {
    let min_size = std::mem::offset_of!(ViseDrawApi, pop_clip_rect) + std::mem::size_of::<usize>();
    (draw.size as usize) >= min_size
}

unsafe fn with_clip_rect(draw: &ViseDrawApi, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce()) {
    if w > 0.0 && h > 0.0 && has_abi_110_clip(draw) {
        if let (Some(push), Some(pop)) = (draw.push_clip_rect, draw.pop_clip_rect) {
            unsafe { push(draw.ctx, x.round(), y.round(), w.round(), h.round()) };
            f();
            unsafe { pop(draw.ctx) };
            return;
        }
    }
    f();
}

fn has_abi_110_canvas(draw: &ViseDrawApi) -> bool {
    let min_size = std::mem::offset_of!(ViseDrawApi, destroy_canvas) + std::mem::size_of::<usize>();
    (draw.size as usize) >= min_size
}

#[allow(clippy::too_many_arguments)]
unsafe fn try_draw_icon(
    d: &ViseDrawApi,
    id: IconId,
    x: f32,
    y: f32,
    size: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> bool {
    if !has_abi_110_canvas(d) {
        return false;
    }
    unsafe {
        button_icons::draw_icon(
            d.ctx,
            d.create_canvas,
            d.update_canvas,
            d.draw_canvas,
            d.destroy_canvas,
            id,
            x,
            y,
            size,
            r,
            g,
            b,
            a,
        )
    }
}

fn icon_for_single(keycap: &str, is_pad: bool, kind: pause_menu::GamepadKind) -> Option<IconId> {
    if !is_pad {
        return match keycap {
            "Esc" => Some(IconId::KeyEsc),
            "Enter" => Some(IconId::KeyEnter),
            "Shift" => Some(IconId::KeyShift),
            "Arrows" => Some(IconId::KeyArrows),
            "DPAD_LR" => Some(IconId::KeyArrowsLr),
            _ => None,
        };
    }
    match kind {
        pause_menu::GamepadKind::PlayStation => match keycap {
            "X" => Some(IconId::PsCross),
            "O" => Some(IconId::PsCircle),
            "L1" => Some(IconId::PsL1),
            "R1" => Some(IconId::PsR1),
            "DPAD_LR" => Some(IconId::PsDpadLr),
            _ => None,
        },
        pause_menu::GamepadKind::Nintendo => match keycap {
            "A" => Some(IconId::SwitchA),
            "B" => Some(IconId::SwitchB),
            "L" => Some(IconId::SwitchL),
            "R" => Some(IconId::SwitchR),
            "DPAD_LR" => Some(IconId::SwitchDpadLr),
            _ => None,
        },
        pause_menu::GamepadKind::Xbox => match keycap {
            "A" => Some(IconId::XboxA),
            "B" => Some(IconId::XboxB),
            "LB" => Some(IconId::XboxLb),
            "RB" => Some(IconId::XboxRb),
            "DPAD_LR" => Some(IconId::XboxDpadLr),
            _ => None,
        },
    }
}

/// Draws a hardware linear gradient when the VISE host exposes ABI 1.10 `draw_rect_gradient`.
#[allow(clippy::too_many_arguments)]
unsafe fn try_draw_gradient(
    draw: &ViseDrawApi,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r0: f32,
    g0: f32,
    b0: f32,
    a0: f32,
    r1: f32,
    g1: f32,
    b1: f32,
    a1: f32,
    direction: i32,
) -> bool {
    let min_size =
        std::mem::offset_of!(ViseDrawApi, draw_rect_gradient) + std::mem::size_of::<usize>();
    if (draw.size as usize) >= min_size {
        if let Some(f) = draw.draw_rect_gradient {
            unsafe {
                f(
                    draw.ctx, x, y, w, h, r0, g0, b0, a0, r1, g1, b1, a1, direction,
                )
            };
            return true;
        }
    }
    false
}

/// Draws pixel-snapped crisp text using `draw_text_px` when the VISE host provides it,
/// falling back to scaled `draw_text` on older hosts.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_crisp_text(
    draw: &ViseDrawApi,
    x: f32,
    y: f32,
    text: ViseStrView,
    size_px: f32,
    weight: i32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    align: i32,
) {
    let sx = x.round();
    let sy = y.round();
    let min_size =
        std::mem::offset_of!(ViseDrawApi, measure_text_px) + std::mem::size_of::<usize>();
    if (draw.size as usize) >= min_size {
        if let Some(f) = draw.draw_text_px {
            unsafe {
                f(
                    draw.ctx,
                    sx,
                    sy,
                    text,
                    size_px.round(),
                    weight,
                    r,
                    g,
                    b,
                    a,
                    align,
                );
            }
            return;
        }
    }
    unsafe {
        (draw.draw_text)(draw.ctx, sx, sy, text, size_px / 18.0, r, g, b, a, align);
    }
}

#[repr(C)]
struct VisePauseCommand {
    size: u32,
    kind: u32,
    event_rva: u64,
    router: *mut c_void,
    event: *mut c_void,
}

type VisePauseSelectFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type VisePauseCommandFn =
    unsafe extern "C" fn(*mut c_void, ViseHandle, *const VisePauseCommand) -> i32;

#[repr(C)]
struct VisePauseEntryDesc {
    size: u32,
    flags: u32,
    label: ViseStrView,
    on_select: VisePauseSelectFn,
    on_command: Option<VisePauseCommandFn>,
    user: *mut c_void,
    // ABI 1.9 icon tail (ignored safely by ABI 1.5-1.8 hosts).
    icon_kind: u32,
    icon_index: u32,
    icon_key: u64,
}

type ViseHudFn = unsafe extern "C" fn(*mut c_void, *const ViseDrawApi);
type ViseKeyFn = unsafe extern "C" fn(*mut c_void, u32, i32, u32);
type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
type ViseRegisterTickFn =
    unsafe extern "C" fn(*mut c_void, ViseTickFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterTickFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseInvokeNativeFn = unsafe extern "C" fn(*mut c_void, u64, *mut ViseNativeCtx) -> i32;
type ViseTargetImageFn = unsafe extern "C" fn(*mut c_void, *mut ViseTargetImageInfo) -> i32;
type ViseRegisterHudFn =
    unsafe extern "C" fn(*mut c_void, ViseHudFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterHudFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseRegisterKeyFn =
    unsafe extern "C" fn(*mut c_void, ViseKeyFn, *mut c_void, *mut ViseHandle) -> i32;
type ViseUnregisterKeyFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseRegisterPauseEntryFn =
    unsafe extern "C" fn(*mut c_void, *const VisePauseEntryDesc, *mut ViseHandle) -> i32;
type ViseUnregisterPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
type ViseSetPausePageActiveFn = unsafe extern "C" fn(*mut c_void, ViseHandle, i32) -> i32;
type ViseReturnToPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;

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
    set_pause_page_active: Option<ViseSetPausePageActiveFn>,
    return_to_pause_entry: Option<ViseReturnToPauseEntryFn>,
    tick: ViseHandle,
    hud: Option<ViseHandle>,
    key: Option<ViseHandle>,
    pause_entry: Option<ViseHandle>,
}

struct UpdateHintState {
    elapsed_s: f64,
    next_try_s: f64,
    attempts: u32,
}

#[derive(Clone, Copy)]
enum PauseAnim {
    Hidden,
    FadingIn(Instant),
    FadingOut {
        started: Instant,
        back_released_at: Option<Instant>,
        snapshot: PausePageState,
    },
}

static SESSION: std::sync::OnceLock<Mutex<Option<HostSession>>> = std::sync::OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());
static INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static PAUSE_PAGE_OPEN: AtomicBool = AtomicBool::new(false);
static PAUSE_PAGE_VISIBLE: AtomicBool = AtomicBool::new(false);
static INPUT_IS_GAMEPAD: AtomicBool = AtomicBool::new(false);
static INPUT_DEVICE_INIT: AtomicBool = AtomicBool::new(false);
static TICK_EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);

fn monotonic_ms() -> u64 {
    let epoch = TICK_EPOCH.get_or_init(Instant::now);
    (epoch.elapsed().as_millis() as u64).saturating_add(1)
}

fn is_gameplay_paused() -> bool {
    let last = LAST_TICK_MS.load(Ordering::Relaxed);
    last != 0 && monotonic_ms().saturating_sub(last) >= PAUSE_TICK_STALE_MS
}
static PAUSE_ANIM: Mutex<PauseAnim> = Mutex::new(PauseAnim::Hidden);
static PAUSE_PAGE: Mutex<PausePageState> = Mutex::new(PausePageState::new());
static PAD_POLLER: Mutex<GamepadPoller> = Mutex::new(GamepadPoller::new());
static KEY_POLLER: Mutex<KeyboardPoller> = Mutex::new(KeyboardPoller::new());
static MOUSE_TRACKER: Mutex<MouseTracker> = Mutex::new(MouseTracker::new());

#[repr(C)]
#[derive(Clone, Copy)]
struct ToastBoardEntry {
    active: u32,
    priority: u32,
    owner_key: u64,
    started_ms: u64,
    heartbeat_ms: u64,
    height_px: f32,
    _pad: u32,
}

#[repr(C)]
struct ToastBoard {
    version: u32,
    _pad: u32,
    high_prio_wait_until_ms: u64,
    entries: [ToastBoardEntry; MAX_VISIBLE_TOASTS],
}

struct ToastBoardHandle {
    mutex: usize,
    mapping: usize,
    board: usize,
}

static TOAST_BOARD: Mutex<Option<ToastBoardHandle>> = Mutex::new(None);
static HUD_FIRST_SEEN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn open_toast_board() -> Option<ToastBoardHandle> {
    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    let pid = unsafe { GetCurrentProcessId() };
    let lock_name: Vec<u16> = format!("Local\\AuroViseToastBoardLock_{pid}\0")
        .encode_utf16()
        .collect();
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, lock_name.as_ptr()) };
    if mutex.is_null() {
        return None;
    }
    let map_name: Vec<u16> = format!("Local\\AuroViseToastBoard_{pid}\0")
        .encode_utf16()
        .collect();
    let size = std::mem::size_of::<ToastBoard>() as u32;
    let invalid = -1isize as HANDLE;
    let mapping = unsafe {
        CreateFileMappingW(
            invalid,
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            size,
            map_name.as_ptr(),
        )
    };
    if mapping.is_null() {
        unsafe { CloseHandle(mutex) };
        return None;
    }
    let ptr = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size as usize) };
    if ptr.is_null() {
        unsafe {
            CloseHandle(mapping);
            CloseHandle(mutex);
        }
        return None;
    }
    Some(ToastBoardHandle {
        mutex: mutex as usize,
        mapping: mapping as usize,
        board: ptr as usize,
    })
}

fn close_toast_board() {
    if let Some(h) = TOAST_BOARD.lock().unwrap_or_else(|e| e.into_inner()).take() {
        unsafe {
            if h.board != 0 {
                UnmapViewOfFile(h.board as *const c_void);
            }
            if h.mapping != 0 {
                CloseHandle(h.mapping as HANDLE);
            }
            if h.mutex != 0 {
                CloseHandle(h.mutex as HANDLE);
            }
        }
    }
}

fn board_expire_stale(board: &mut ToastBoard, now_ms: u64) {
    if board.version != 1 {
        board.version = 1;
    }
    for e in &mut board.entries {
        if e.active != 0 && now_ms.saturating_sub(e.heartbeat_ms) > TOAST_STALE_MS {
            e.active = 0;
        }
    }
}

fn board_try_acquire_in(
    board: &mut ToastBoard,
    now_ms: u64,
    owner_key: u64,
    priority: u32,
    initial_height: f32,
) -> bool {
    if let Some(existing) = board
        .entries
        .iter_mut()
        .find(|e| e.active != 0 && e.owner_key == owner_key)
    {
        existing.heartbeat_ms = now_ms;
        return true;
    }
    // Feature alerts yield open slots while a higher-priority update alert is waiting.
    if priority >= TOAST_PRIO_FEATURE && now_ms < board.high_prio_wait_until_ms {
        return false;
    }
    if let Some(free) = board.entries.iter_mut().find(|e| e.active == 0) {
        *free = ToastBoardEntry {
            active: 1,
            priority,
            owner_key,
            started_ms: now_ms,
            heartbeat_ms: now_ms,
            height_px: initial_height,
            _pad: 0,
        };
        return true;
    }
    if priority < TOAST_PRIO_FEATURE {
        board.high_prio_wait_until_ms = now_ms.saturating_add(500);
    }
    false
}

fn board_target_y_in(
    board: &mut ToastBoard,
    now_ms: u64,
    owner_key: u64,
    height_px: f32,
    base_y: f32,
    gap_px: f32,
) -> f32 {
    for e in &mut board.entries {
        if e.active != 0 && e.owner_key == owner_key {
            e.heartbeat_ms = now_ms;
            e.height_px = height_px;
        }
    }
    let mut active: Vec<ToastBoardEntry> = board
        .entries
        .iter()
        .copied()
        .filter(|e| e.active != 0)
        .collect();
    active.sort_by_key(|e| (e.priority, e.started_ms, e.owner_key));
    let mut y = base_y;
    for e in active {
        if e.owner_key == owner_key {
            break;
        }
        y += e.height_px.max(40.0) + gap_px;
    }
    y
}

fn board_release_in(board: &mut ToastBoard, owner_key: u64) {
    for e in &mut board.entries {
        if e.active != 0 && e.owner_key == owner_key {
            e.active = 0;
        }
    }
}

fn with_toast_board<R>(f: impl FnOnce(&mut ToastBoard, u64) -> R) -> Option<R> {
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x0000_0080;
    let mut guard = TOAST_BOARD.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = open_toast_board();
    }
    let h = guard.as_ref()?;
    let wait = unsafe { WaitForSingleObject(h.mutex as HANDLE, 50) };
    if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
        return None;
    }
    let now_ms = unsafe { GetTickCount64() };
    let board = unsafe { &mut *(h.board as *mut ToastBoard) };
    board_expire_stale(board, now_ms);
    let result = f(board, now_ms);
    unsafe { ReleaseMutex(h.mutex as HANDLE) };
    Some(result)
}

fn board_try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> bool {
    with_toast_board(|board, now_ms| {
        board_try_acquire_in(board, now_ms, owner_key, priority, initial_height)
    })
    .unwrap_or(false)
}

fn board_update_and_target_y(owner_key: u64, height_px: f32, base_y: f32, gap_px: f32) -> f32 {
    with_toast_board(|board, now_ms| {
        board_target_y_in(board, now_ms, owner_key, height_px, base_y, gap_px)
    })
    .unwrap_or(base_y)
}

fn board_release(owner_key: u64) {
    let _ = with_toast_board(|board, _now| board_release_in(board, owner_key));
}

struct ToastActiveState {
    started: Instant,
    last_frame: Instant,
    owner_key: u64,
    smooth_y: Option<f32>,
}

impl ToastActiveState {
    fn try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> Option<Self> {
        if !board_try_acquire(owner_key, priority, initial_height) {
            return None;
        }
        let now = Instant::now();
        Some(Self {
            started: now,
            last_frame: now,
            owner_key,
            smooth_y: None,
        })
    }

    fn advance_y(&mut self, card_h: f32, base_y: f32, gap_px: f32) -> f32 {
        let target_y = board_update_and_target_y(self.owner_key, card_h, base_y, gap_px);
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let y = match self.smooth_y {
            Some(cur) => {
                let k = 1.0 - (-14.0 * dt).exp();
                let next = cur + (target_y - cur) * k;
                if (target_y - next).abs() < 0.5 {
                    target_y
                } else {
                    next
                }
            }
            None => target_y,
        };
        self.smooth_y = Some(y);
        y
    }
}

impl Drop for ToastActiveState {
    fn drop(&mut self) {
        board_release(self.owner_key);
    }
}

static TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static VISE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static FEATURE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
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

fn toast_alpha(elapsed_s: f32, total_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= total_s {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((total_s - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

unsafe extern "C" fn on_pause_select(_user: *mut c_void, entry: ViseHandle) -> i32 {
    if !is_gameplay_paused() {
        return 0;
    }
    {
        let mut st = PAUSE_PAGE.lock().unwrap_or_else(|e| e.into_inner());
        st.open_with(
            fov_sync::on_foot_slot(),
            fov_sync::in_vehicle_slot(),
            fov_sync::third_person_slot(),
            fov_sync::third_person_vehicle_slot(),
            fov_sync::unlock_fov_cap_enabled(),
            fov_sync::check_updates_enabled(),
        );
    }
    PAD_POLLER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    KEY_POLLER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset_on_open();
    let already_init = INPUT_DEVICE_INIT.swap(true, Ordering::AcqRel);
    if let Some(is_pad) = pause_menu::detect_opening_device_is_gamepad(already_init) {
        INPUT_IS_GAMEPAD.store(is_pad, Ordering::Release);
    }
    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::FadingIn(Instant::now());
    PAUSE_PAGE_VISIBLE.store(true, Ordering::Release);
    PAUSE_PAGE_OPEN.store(true, Ordering::Release);

    let active_fn = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        guard
            .as_ref()
            .and_then(|g| g.as_ref())
            .and_then(|s| s.set_pause_page_active.map(|f| (s.host, f)))
    };
    if let Some((host, set_active)) = active_fn {
        let host_ptr = host as *const ViseHostHeader;
        let _ = unsafe { set_active((*host_ptr).ctx, entry, 1) };
    }
    1
}

unsafe extern "C" fn on_pause_command(
    _user: *mut c_void,
    _entry: ViseHandle,
    _cmd: *const VisePauseCommand,
) -> i32 {
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        1
    } else {
        0
    }
}

unsafe extern "C" fn on_key(_user: *mut c_void, vk_code: u32, down: i32, modifiers: u32) {
    if down == 0 || !PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        return;
    }
    if (modifiers & (pause_menu::KEY_MOD_CTRL | pause_menu::KEY_MOD_ALT)) != 0 {
        return;
    }
    INPUT_IS_GAMEPAD.store(false, Ordering::Release);
    let accepted = KEY_POLLER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .accept_from_vise_key(vk_code);
    if !accepted {
        return;
    }
    if let Some(action) = pause_menu::action_from_vk(vk_code, modifiers) {
        PAUSE_PAGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .apply(action);
    }
}

fn release_pause_page_to_host() {
    let close_fns = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        guard.as_ref().and_then(|g| g.as_ref()).and_then(|s| {
            Some((
                s.host,
                s.pause_entry?,
                s.set_pause_page_active,
                s.return_to_pause_entry,
            ))
        })
    };
    if let Some((host, entry, set_active, ret_fn)) = close_fns {
        let host_ptr = host as *const ViseHostHeader;
        if let Some(f) = set_active {
            let _ = unsafe { f((*host_ptr).ctx, entry, 0) };
        }
        if let Some(f) = ret_fn {
            let _ = unsafe { f((*host_ptr).ctx, entry) };
        }
    }
}

fn close_pause_page_now() {
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
    release_pause_page_to_host();
}

fn sync_pause_entry_registration() {
    fov_sync::poll_if_due();
    let want_entry = fov_sync::pause_menu_enabled();
    let Some(lock) = SESSION.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = guard.as_mut() else {
        return;
    };
    if !want_entry {
        if let Some(entry) = session.pause_entry.take() {
            let host = session.host as *const ViseHostHeader;
            if let Some(unreg) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) {
                let _ = unsafe { unreg((*host).ctx, entry) };
            }
        }
        return;
    }
    if session.pause_entry.is_some() || session.hud.is_none() {
        return;
    }
    let host = session.host as *const ViseHostHeader;
    let Some(register_pause) = host_ptr::<ViseRegisterPauseEntryFn>(host, 184) else {
        return;
    };
    let desc = VisePauseEntryDesc {
        size: std::mem::size_of::<VisePauseEntryDesc>() as u32,
        flags: 0,
        label: static_view("Native First Person"),
        on_select: on_pause_select,
        on_command: Some(on_pause_command),
        user: std::ptr::null_mut(),
        icon_kind: VISE_PAUSE_ICON_STOCK,
        icon_index: VISE_PAUSE_ICON_PHOTO_STUDIO,
        icon_key: 0,
    };
    let mut pause_handle = ViseHandle {
        id: 0,
        generation: 0,
    };
    if unsafe { register_pause((*host).ctx, &desc, &mut pause_handle) } == VISE_OK
        && pause_handle.id != 0
    {
        session.pause_entry = Some(pause_handle);
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Draws a smooth warm plum-magenta backdrop using VISE ABI 1.10 `draw_rect_gradient`
/// when available, with a banded fallback on older hosts.
unsafe fn draw_vice_backdrop(d: &ViseDrawApi, alpha: f32) {
    let vw = d.viewport_width;
    let vh = d.viewport_height;
    let (r0, g0, b0) = (0.486f32, 0.255f32, 0.467f32); // #7C4177
    let (r1, g1, b1) = (0.298f32, 0.149f32, 0.341f32); // #4C2657
    if try_draw_gradient(
        d,
        0.0,
        0.0,
        vw,
        vh,
        r0,
        g0,
        b0,
        alpha,
        r1,
        g1,
        b1,
        alpha,
        VISE_GRADIENT_VERTICAL,
    ) {
        return;
    }
    const BANDS: usize = 128;
    for i in 0..BANDS {
        let y0 = ((i as f32) * vh / (BANDS as f32)).round();
        let y1 = (((i + 1) as f32) * vh / (BANDS as f32)).round();
        let h = y1 - y0;
        if h <= 0.0 {
            continue;
        }
        let t = (i as f32 + 0.5) / (BANDS as f32);
        let r = r0 + (r1 - r0) * t;
        let g = g0 + (g1 - g0) * t;
        let b = b0 + (b1 - b0) * t;
        (d.draw_rect)(d.ctx, 0.0, y0, vw, h, r, g, b, alpha, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_pill(
    d: &ViseDrawApi,
    right_x: f32,
    ry: f32,
    row_h: f32,
    on: bool,
    selected: bool,
    s: f32,
    alpha: f32,
) {
    let pill_w = (48.0 * s).round();
    let pill_h = (24.0 * s).round();
    let pill_x = (right_x - pill_w).round();
    let pill_y = (ry + (row_h - pill_h) * 0.5).round();
    let pill_r = pill_h * 0.5;

    if on {
        (d.draw_rect)(
            d.ctx,
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            0.937,
            0.459,
            0.663,
            0.96 * alpha,
            pill_r,
        );
        let (or, og, ob) = if selected {
            (0.16, 0.11, 0.22)
        } else {
            (1.0, 0.94, 0.98)
        };
        (d.draw_rect_outline)(
            d.ctx,
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            or,
            og,
            ob,
            0.55 * alpha,
            pill_r,
            (1.2 * s).max(1.0),
        );
    } else {
        let (br, bg, bb) = if selected {
            (0.48, 0.42, 0.52)
        } else {
            (0.31, 0.22, 0.36)
        };
        (d.draw_rect)(
            d.ctx,
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            br,
            bg,
            bb,
            0.65 * alpha,
            pill_r,
        );
        let (or, og, ob, oa) = if selected {
            (0.18, 0.14, 0.24, 0.65)
        } else {
            (0.92, 0.88, 0.96, 0.52)
        };
        (d.draw_rect_outline)(
            d.ctx,
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            or,
            og,
            ob,
            oa * alpha,
            pill_r,
            (1.2 * s).max(1.0),
        );
    }

    let knob_d = (18.0 * s).round();
    let knob_pad = ((pill_h - knob_d) * 0.5).round();
    let knob_x = if on {
        pill_x + pill_w - knob_d - knob_pad
    } else {
        pill_x + knob_pad
    };
    let knob_y = pill_y + knob_pad;
    (d.draw_rect)(
        d.ctx,
        knob_x,
        knob_y,
        knob_d,
        knob_d,
        0.99,
        0.98,
        1.0,
        alpha,
        knob_d * 0.5,
    );
    (d.draw_rect_outline)(
        d.ctx,
        knob_x,
        knob_y,
        knob_d,
        knob_d,
        0.16,
        0.12,
        0.20,
        0.35 * alpha,
        knob_d * 0.5,
        1.0,
    );
}

/// Draws the signature bright-white-to-translucent-lavender selected row gradient bar
/// using VISE ABI 1.10 `draw_rect_gradient` when available, with a seamless slice fallback.
unsafe fn draw_selected_row_bar(d: &ViseDrawApi, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    let sy = y.round();
    let sh = h.round();
    let solid_w = (w * 0.32).round();
    let fade_x = x.round() + solid_w;
    let fade_w = (w - solid_w).max(0.0);
    if fade_w > 0.0
        && try_draw_gradient(
            d,
            fade_x,
            sy,
            fade_w,
            sh,
            0.99,
            0.98,
            1.0,
            0.98 * alpha,
            0.80,
            0.74,
            0.84,
            0.28 * alpha,
            VISE_GRADIENT_HORIZONTAL,
        )
    {
        (d.draw_rect)(
            d.ctx,
            x.round(),
            sy,
            solid_w,
            sh,
            0.99,
            0.98,
            1.0,
            0.98 * alpha,
            0.0,
        );
        return;
    }
    const SEGMENTS: usize = 128;
    for i in 0..SEGMENTS {
        let sx = (x + (i as f32) * w / (SEGMENTS as f32)).round();
        let nx = (x + ((i + 1) as f32) * w / (SEGMENTS as f32)).round();
        let sw = nx - sx;
        if sw <= 0.0 {
            continue;
        }
        let t = (i as f32 + 0.5) / (SEGMENTS as f32);
        let fade = ((t - 0.38) / 0.62).clamp(0.0, 1.0);
        let r = 0.98 - fade * 0.24;
        let g = 0.97 - fade * 0.27;
        let b = 0.99 - fade * 0.20;
        let a = (0.96 - fade * 0.54) * alpha;
        (d.draw_rect)(d.ctx, sx, sy, sw, sh, r, g, b, a, 0.0);
    }
}

/// Draws a fading pink horizontal rule using ABI 1.10 `draw_rect_gradient` when available.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_fading_rule(
    d: &ViseDrawApi,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    g: f32,
    b: f32,
    max_alpha: f32,
) {
    let sy = y.round();
    let sh = h.max(1.0).round();
    if try_draw_gradient(
        d,
        x.round(),
        sy,
        w.round(),
        sh,
        r,
        g,
        b,
        max_alpha,
        r,
        g,
        b,
        0.0,
        VISE_GRADIENT_HORIZONTAL,
    ) {
        return;
    }
    const SEGMENTS: usize = 24;
    let seg_w = w / (SEGMENTS as f32);
    for i in 0..SEGMENTS {
        let t = (i as f32 + 0.5) / (SEGMENTS as f32);
        let a = max_alpha * (1.0 - t) * (1.0 - t * 0.35);
        if a <= 0.002 {
            continue;
        }
        let sx = (x + (i as f32) * seg_w).round();
        let nx = (x + ((i + 1) as f32) * seg_w).round();
        (d.draw_rect)(d.ctx, sx, sy, (nx - sx).max(1.0), sh, r, g, b, a, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_badge_glyph(
    d: &ViseDrawApi,
    cx: f32,
    cy: f32,
    cap_h: f32,
    keycap: &str,
    is_circle_badge: bool,
    ps_symbols: bool,
    kr: f32,
    kg: f32,
    kb: f32,
    s: f32,
    alpha: f32,
) {
    if is_circle_badge && ps_symbols {
        if keycap == "O" {
            let rad = (cap_h * 0.28).round();
            (d.draw_rect_outline)(
                d.ctx,
                (cx - rad).round(),
                (cy - rad).round(),
                rad * 2.0,
                rad * 2.0,
                kr,
                kg,
                kb,
                alpha,
                rad,
                (2.0 * s).max(1.5),
            );
            return;
        }
        if keycap == "X" {
            let arm = (cap_h * 0.24).round();
            let lw = (2.0 * s).max(1.5);
            (d.draw_line)(
                d.ctx,
                cx - arm,
                cy - arm,
                cx + arm,
                cy + arm,
                kr,
                kg,
                kb,
                alpha,
                lw,
            );
            (d.draw_line)(
                d.ctx,
                cx + arm,
                cy - arm,
                cx - arm,
                cy + arm,
                kr,
                kg,
                kb,
                alpha,
                lw,
            );
            return;
        }
    }
    let display = if keycap == "DPAD_LR" { "L/R" } else { keycap };
    let cap_text_size = (if is_circle_badge { 13.5 } else { 12.5 }) * s;
    draw_crisp_text(
        d,
        cx,
        cy - cap_text_size * 0.5 - 0.5 * s,
        view_of(display),
        cap_text_size,
        VISE_FONT_BOLD,
        kr,
        kg,
        kb,
        alpha,
        VISE_TEXT_ALIGN_CENTER,
    );
}

unsafe fn measure_crisp_text_w(draw: &ViseDrawApi, text: &str, size_px: f32, weight: i32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let min_size =
        std::mem::offset_of!(ViseDrawApi, measure_text_px) + std::mem::size_of::<usize>();
    if (draw.size as usize) >= min_size {
        if let Some(f) = draw.measure_text_px {
            let mut w = 0.0f32;
            let mut h = 0.0f32;
            unsafe {
                f(
                    draw.ctx,
                    view_of(text),
                    size_px.round(),
                    weight,
                    &mut w,
                    &mut h,
                )
            };
            if w > 0.0 {
                return w;
            }
        }
    }
    (text.len() as f32) * size_px * 0.52
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_inline_badge(
    d: &ViseDrawApi,
    x: f32,
    line_y: f32,
    text_size: f32,
    keycap: &str,
    is_circle_badge: bool,
    ps_symbols: bool,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
    s: f32,
    alpha: f32,
) -> f32 {
    if is_pad && matches!(keycap, "LB / RB" | "L1 / R1" | "L / R") {
        let (left_ic, right_ic) = match kind {
            pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
            pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
            pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
        };
        let icon_sz = (24.0 * s).round();
        let gap = (3.0 * s).round();
        let icon_y = (line_y + (text_size - icon_sz) * 0.5 + 0.5 * s).round();
        if try_draw_icon(
            d,
            left_ic,
            x,
            icon_y,
            icon_sz,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
        ) && try_draw_icon(
            d,
            right_ic,
            x + icon_sz + gap,
            icon_y,
            icon_sz,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
        ) {
            return icon_sz * 2.0 + gap;
        }
    }
    if let Some(icon) = icon_for_single(keycap, is_pad, kind) {
        let icon_sz = (24.0 * s).round();
        let icon_y = (line_y + (text_size - icon_sz) * 0.5 + 0.5 * s).round();
        if try_draw_icon(d, icon, x, icon_y, icon_sz, 0.98, 0.97, 1.0, 0.96 * alpha) {
            return icon_sz;
        }
    }
    let cap_h = (21.0 * s).round();
    let pad_x = if is_circle_badge {
        0.0
    } else {
        (7.0 * s).round()
    };
    let text_w = measure_crisp_text_w(d, keycap, 12.5 * s, VISE_FONT_BOLD);
    let cap_w = if is_circle_badge {
        cap_h
    } else {
        (text_w + pad_x * 2.0).round().max(cap_h)
    };
    let cap_y = (line_y + (text_size - cap_h) * 0.5 + 0.5 * s).round();
    let radius = if is_circle_badge {
        cap_h * 0.5
    } else {
        4.0 * s
    };
    if is_circle_badge {
        (d.draw_rect)(
            d.ctx,
            x.round(),
            cap_y,
            cap_w,
            cap_h,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
            radius,
        );
    } else {
        (d.draw_rect_outline)(
            d.ctx,
            x.round(),
            cap_y,
            cap_w,
            cap_h,
            0.96,
            0.95,
            0.99,
            0.80 * alpha,
            radius,
            (1.2 * s).max(1.0),
        );
    }
    let (kr, kg, kb) = if is_circle_badge {
        (0.10, 0.08, 0.14)
    } else {
        (0.96, 0.96, 0.99)
    };
    draw_badge_glyph(
        d,
        x + cap_w * 0.5,
        cap_y + cap_h * 0.5,
        cap_h,
        keycap,
        is_circle_badge,
        ps_symbols,
        kr,
        kg,
        kb,
        s,
        alpha,
    );
    cap_w
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_rich_desc_line(
    d: &ViseDrawApi,
    start_x: f32,
    y: f32,
    text: &str,
    size_px: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
    s: f32,
) {
    let mut cx = start_x;
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            let chunk = &rest[..open];
            draw_crisp_text(
                d,
                cx,
                y,
                view_of(chunk),
                size_px,
                VISE_FONT_REGULAR,
                r,
                g,
                b,
                a,
                VISE_TEXT_ALIGN_LEFT,
            );
            cx += measure_crisp_text_w(d, chunk, size_px, VISE_FONT_REGULAR);
        }
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            rest = &rest[open..];
            break;
        };
        let tok = &after_open[..close];
        let (keycap, circle, ps) = if tok == "accept" {
            if !is_pad {
                ("Enter", false, false)
            } else {
                match kind {
                    pause_menu::GamepadKind::PlayStation => ("X", true, true),
                    pause_menu::GamepadKind::Nintendo => ("B", true, false),
                    pause_menu::GamepadKind::Xbox => ("A", true, false),
                }
            }
        } else if tok == "dpad_lr" {
            ("DPAD_LR", false, false)
        } else if tok == "fast_step" {
            if !is_pad {
                ("Shift", false, false)
            } else {
                match kind {
                    pause_menu::GamepadKind::PlayStation => ("L1 / R1", false, false),
                    pause_menu::GamepadKind::Nintendo => ("L / R", false, false),
                    pause_menu::GamepadKind::Xbox => ("LB / RB", false, false),
                }
            }
        } else {
            (tok, false, false)
        };
        cx += 2.0 * s;
        cx += draw_inline_badge(d, cx, y, size_px, keycap, circle, ps, is_pad, kind, s, a);
        cx += 2.0 * s;
        rest = &after_open[close + 1..];
    }
    if !rest.is_empty() {
        draw_crisp_text(
            d,
            cx,
            y,
            view_of(rest),
            size_px,
            VISE_FONT_REGULAR,
            r,
            g,
            b,
            a,
            VISE_TEXT_ALIGN_LEFT,
        );
    }
}

/// Draws a native bottom-right prompt (`LABEL [ICON]`) with real embedded button sprites
/// (falling back to crisp drawn badges on VISE < ABI 1.10).
#[allow(clippy::too_many_arguments)]
unsafe fn draw_footer_prompt(
    d: &ViseDrawApi,
    right_x: f32,
    y: f32,
    h: f32,
    label: &str,
    keycap: &str,
    keycap_w: f32,
    is_circle_badge: bool,
    ps_symbols: bool,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
    hovered: bool,
    s: f32,
    alpha: f32,
) -> (f32, f32) {
    let label_size = 15.0 * s;
    let label_y = y + (h - label_size) * 0.5 - 0.5 * s;

    if is_pad && matches!(keycap, "LB / RB" | "L1 / R1" | "L / R") {
        let (left_ic, right_ic) = match kind {
            pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
            pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
            pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
        };
        let icon_sz = (28.0 * s).round();
        let gap = (4.0 * s).round();
        let icon_y = (y + (h - icon_sz) * 0.5).round();
        let rx = (right_x - icon_sz).round();
        let lx = (rx - gap - icon_sz).round();
        if try_draw_icon(d, right_ic, rx, icon_y, icon_sz, 0.98, 0.97, 1.0, alpha)
            && try_draw_icon(d, left_ic, lx, icon_y, icon_sz, 0.98, 0.97, 1.0, alpha)
        {
            let label_x = lx - 8.0 * s;
            draw_crisp_text(
                d,
                label_x,
                label_y,
                view_of(label),
                label_size,
                VISE_FONT_BOLD,
                0.98,
                0.97,
                1.0,
                (if hovered { 1.0 } else { 0.92 }) * alpha,
                VISE_TEXT_ALIGN_RIGHT,
            );
            let lw = measure_crisp_text_w(d, label, label_size, VISE_FONT_BOLD);
            let left_x = label_x - lw;
            return (left_x, right_x - left_x);
        }
    }

    if let Some(icon) = icon_for_single(keycap, is_pad, kind) {
        let icon_sz = (28.0 * s).round();
        let icon_x = (right_x - icon_sz).round();
        let icon_y = (y + (h - icon_sz) * 0.5).round();
        if try_draw_icon(
            d,
            icon,
            icon_x,
            icon_y,
            icon_sz,
            0.98,
            0.97,
            1.0,
            (if hovered { 1.0 } else { 0.96 }) * alpha,
        ) {
            let label_x = icon_x - 8.0 * s;
            draw_crisp_text(
                d,
                label_x,
                label_y,
                view_of(label),
                label_size,
                VISE_FONT_BOLD,
                0.98,
                0.97,
                1.0,
                (if hovered { 1.0 } else { 0.92 }) * alpha,
                VISE_TEXT_ALIGN_RIGHT,
            );
            let lw = measure_crisp_text_w(d, label, label_size, VISE_FONT_BOLD);
            let left_x = label_x - lw;
            return (left_x, right_x - left_x);
        }
    }

    let cap_h = (24.0 * s).round();
    let cap_w = if is_circle_badge {
        cap_h
    } else {
        keycap_w.round()
    };
    let cap_x = (right_x - cap_w).round();
    let cap_y = (y + (h - cap_h) * 0.5).round();
    let radius = if is_circle_badge {
        cap_h * 0.5
    } else {
        4.0 * s
    };
    let label_size = 15.0 * s;
    let label_x = cap_x - 8.0 * s;
    let label_y = y + (h - label_size) * 0.5 - 0.5 * s;

    draw_crisp_text(
        d,
        label_x,
        label_y,
        view_of(label),
        label_size,
        VISE_FONT_BOLD,
        0.98,
        0.97,
        1.0,
        (if hovered { 1.0 } else { 0.92 }) * alpha,
        VISE_TEXT_ALIGN_RIGHT,
    );

    if is_circle_badge || hovered {
        (d.draw_rect)(
            d.ctx,
            cap_x,
            cap_y,
            cap_w,
            cap_h,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
            radius,
        );
    } else {
        (d.draw_rect_outline)(
            d.ctx,
            cap_x,
            cap_y,
            cap_w,
            cap_h,
            0.96,
            0.95,
            0.99,
            0.80 * alpha,
            radius,
            (1.3 * s).max(1.0),
        );
    }

    let dark_glyph = is_circle_badge || hovered;
    let (kr, kg, kb) = if dark_glyph {
        (0.10, 0.08, 0.14)
    } else {
        (0.96, 0.96, 0.99)
    };
    draw_badge_glyph(
        d,
        cap_x + cap_w * 0.5,
        cap_y + cap_h * 0.5,
        cap_h,
        keycap,
        is_circle_badge,
        ps_symbols,
        kr,
        kg,
        kb,
        s,
        alpha,
    );

    let est_label_w = (label.len() as f32) * label_size * 0.55;
    let left_x = label_x - est_label_w;
    (left_x, right_x - left_x)
}

unsafe fn draw_and_update_pause_page(d: &ViseDrawApi) {
    let vw = d.viewport_width;
    let vh = d.viewport_height;
    let s = (vh / 1080.0).clamp(0.75, 2.0);

    // Native full-screen two-column Settings geometry (matched to 1080p native layout)
    let margin_x = 34.0 * s;
    let left_x = margin_x;
    let left_w = (vw * 0.485).clamp(520.0 * s, 932.0 * s);
    let right_x = left_x + left_w + (vw * 0.105).clamp(84.0 * s, 210.0 * s);
    let right_w = (vw - right_x - margin_x).max(220.0 * s);

    let list_top = 152.0 * s;
    let header_h = 38.0 * s;
    let section_gap = 22.0 * s;
    let row_h = 54.0 * s;
    let row_right_x = left_x + left_w - 22.0 * s;

    // Row Y offsets for the two sections: FIELD OF VIEW (0..=3) and GENERAL (4..=5).
    let row_y_rel = |idx: usize| -> f32 {
        if idx < 4 {
            header_h + (idx as f32) * row_h
        } else {
            header_h + 4.0 * row_h + section_gap + header_h + ((idx - 4) as f32) * row_h
        }
    };

    // Slider geometry inside left column rows (track on the right, value centered to its right)
    let val_col_w = 112.0 * s;
    let track_w = (left_w * 0.21).clamp(155.0 * s, 200.0 * s);
    let track_x = left_x + left_w - val_col_w - track_w;

    // Bottom-right clickable BACK prompt rect (matched to actual drawn BACK label + icon width)
    let footer_h = 34.0 * s;
    let footer_y = vh - 52.0 * s;
    let back_right_x = vw - margin_x;
    let back_label_w = unsafe { measure_crisp_text_w(d, "BACK", 15.0 * s, VISE_FONT_BOLD) };
    let back_icon_w = if has_abi_110_canvas(d) {
        (28.0 * s).round()
    } else if INPUT_IS_GAMEPAD.load(Ordering::Acquire) {
        (24.0 * s).round()
    } else {
        (44.0 * s).round()
    };
    let back_hit_w = back_label_w + 8.0 * s + back_icon_w + 6.0 * s;
    let back_hit_x = back_right_x - back_hit_w;

    let mut back_hovered = false;
    let (st, alpha, y_offset) = if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        // Poll gamepad + keyboard fallback on the render thread because script ticks pause in Pause Menu.
        let pad_action = PAD_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let key_actions = KEY_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let mouse = pause_menu::query_mouse(vw, vh);

        let (st, should_close) = {
            let mut st = PAUSE_PAGE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(action) = pad_action {
                INPUT_IS_GAMEPAD.store(true, Ordering::Release);
                st.apply(action);
            }
            if !key_actions.is_empty() {
                INPUT_IS_GAMEPAD.store(false, Ordering::Release);
            }
            for act in key_actions {
                st.apply(act);
            }

            if let Some((mx, my, raw_down)) = mouse {
                let mut mt = MOUSE_TRACKER.lock().unwrap_or_else(|e| e.into_inner());
                let (just_pressed, down, moved) = mt.update(mx, my, raw_down);
                if moved || just_pressed {
                    INPUT_IS_GAMEPAD.store(false, Ordering::Release);
                }

                back_hovered = mx >= back_hit_x
                    && mx <= back_right_x
                    && my >= footer_y
                    && my <= footer_y + footer_h;

                if let Some(drag_row) = mt.dragging_row() {
                    if down {
                        let frac = ((mx - track_x) / track_w).clamp(0.0, 1.0);
                        let slot = pause_menu::slot_from_fraction(frac, st.max_fov());
                        st.selected = drag_row;
                        if drag_row == 0 && st.foot_slot != slot {
                            st.foot_slot = slot;
                            st.dirty_fov = true;
                        } else if drag_row == 1 && st.vehicle_slot != slot {
                            st.vehicle_slot = slot;
                            st.dirty_fov = true;
                        } else if drag_row == 2 && st.third_person_slot != slot {
                            st.third_person_slot = slot;
                            st.dirty_fov = true;
                        } else if drag_row == 3 && st.third_person_vehicle_slot != slot {
                            st.third_person_vehicle_slot = slot;
                            st.dirty_fov = true;
                        }
                    }
                } else if just_pressed && back_hovered {
                    st.apply(MenuAction::Back);
                } else if moved || just_pressed {
                    for idx in 0..MenuRow::COUNT {
                        let ry = list_top + row_y_rel(idx);
                        let in_row =
                            mx >= left_x && mx <= left_x + left_w && my >= ry && my <= ry + row_h;
                        if in_row {
                            st.selected = idx;
                            if just_pressed {
                                match MenuRow::from_index(idx) {
                                    MenuRow::OnFootFov
                                    | MenuRow::InVehicleFov
                                    | MenuRow::ThirdPersonFov
                                    | MenuRow::ThirdPersonVehicleFov => {
                                        if mx >= track_x - 16.0 * s
                                            && mx <= track_x + track_w + 16.0 * s
                                        {
                                            mt.set_dragging_row(Some(idx));
                                            let frac = ((mx - track_x) / track_w).clamp(0.0, 1.0);
                                            let slot =
                                                pause_menu::slot_from_fraction(frac, st.max_fov());
                                            if idx == 0 && st.foot_slot != slot {
                                                st.foot_slot = slot;
                                                st.dirty_fov = true;
                                            } else if idx == 1 && st.vehicle_slot != slot {
                                                st.vehicle_slot = slot;
                                                st.dirty_fov = true;
                                            } else if idx == 2 && st.third_person_slot != slot {
                                                st.third_person_slot = slot;
                                                st.dirty_fov = true;
                                            } else if idx == 3
                                                && st.third_person_vehicle_slot != slot
                                            {
                                                st.third_person_vehicle_slot = slot;
                                                st.dirty_fov = true;
                                            }
                                        }
                                    }
                                    MenuRow::UnlockFovCap
                                    | MenuRow::UpdateAlerts
                                    | MenuRow::ResetDefaults => {
                                        st.apply(MenuAction::Accept);
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
            } else {
                MOUSE_TRACKER
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .on_unfocused();
            }

            st.flush_to_config();
            let snapshot = *st;
            let should_close = st.close_requested;
            if should_close {
                st.close();
            }
            (snapshot, should_close)
        };

        if should_close {
            // Keep PAUSE_PAGE_VISIBLE true and hold pause-page ownership until fade-out finishes
            // and Back/Esc is released + settled so it never exits the Pause Menu.
            PAUSE_PAGE_OPEN.store(false, Ordering::Release);
            let now = Instant::now();
            let back_released_at = if pause_menu::is_back_input_held() {
                None
            } else {
                Some(now)
            };
            *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::FadingOut {
                started: now,
                back_released_at,
                snapshot: st,
            };
            (st, 1.0f32, 0.0f32)
        } else {
            let anim = *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner());
            let t = match anim {
                PauseAnim::FadingIn(t0) => {
                    ease_out_cubic(t0.elapsed().as_secs_f32() / PAUSE_FADE_IN_S)
                }
                _ => 1.0,
            };
            (st, t, (1.0 - t) * 8.0 * s)
        }
    } else {
        let mut anim_guard = PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner());
        match *anim_guard {
            PauseAnim::FadingOut {
                started,
                mut back_released_at,
                snapshot,
            } => {
                let now = Instant::now();
                let elapsed = started.elapsed().as_secs_f32();
                if pause_menu::is_back_input_held() {
                    back_released_at = None;
                } else if back_released_at.is_none() {
                    back_released_at = Some(now);
                }
                let input_settled = back_released_at
                    .is_some_and(|t| t.elapsed().as_secs_f32() >= BACK_RELEASE_SETTLE_S)
                    || elapsed >= BACK_RELEASE_MAX_WAIT_S;
                let p = elapsed / PAUSE_FADE_OUT_S;
                if p >= 1.0 && input_settled {
                    *anim_guard = PauseAnim::Hidden;
                    drop(anim_guard);
                    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
                    release_pause_page_to_host();
                    return;
                }
                *anim_guard = PauseAnim::FadingOut {
                    started,
                    back_released_at,
                    snapshot,
                };
                drop(anim_guard);
                if p >= 1.0 {
                    return;
                }
                let t = 1.0 - ease_out_cubic(p);
                (snapshot, t, (1.0 - t) * 6.0 * s)
            }
            _ => {
                drop(anim_guard);
                PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
                return;
            }
        }
    };

    if alpha <= 0.001 {
        return;
    }

    // 1. Full-screen native Settings backdrop
    draw_vice_backdrop(d, alpha);

    // 2. Top-left native header & crisp sharp-edged tab bar
    draw_crisp_text(
        d,
        left_x,
        24.0 * s + y_offset * 0.4,
        view_of("NATIVE FIRST PERSON"),
        25.0 * s,
        VISE_FONT_BOLD,
        0.98,
        0.97,
        1.0,
        alpha,
        VISE_TEXT_ALIGN_LEFT,
    );

    let tab_y = (66.0 * s + y_offset * 0.4).round();
    let tab_w = 100.0 * s;
    let tab_h = 28.0 * s;
    (d.draw_rect)(
        d.ctx,
        left_x.round(),
        tab_y,
        tab_w.round(),
        tab_h.round(),
        0.99,
        0.98,
        1.0,
        0.98 * alpha,
        0.0,
    );
    draw_crisp_text(
        d,
        left_x + tab_w * 0.5,
        tab_y + (tab_h - 14.5 * s) * 0.5 - 0.5 * s,
        view_of("SETTINGS"),
        14.5 * s,
        VISE_FONT_BOLD,
        0.10,
        0.07,
        0.14,
        alpha,
        VISE_TEXT_ALIGN_CENTER,
    );
    draw_crisp_text(
        d,
        left_x + tab_w + 16.0 * s,
        tab_y + (tab_h - 14.5 * s) * 0.5 - 0.5 * s,
        view_of(concat!("v", env!("CARGO_PKG_VERSION"))),
        14.5 * s,
        VISE_FONT_REGULAR,
        0.92,
        0.86,
        0.96,
        0.80 * alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
    draw_fading_rule(
        d,
        left_x,
        tab_y + tab_h + 1.0,
        left_w * 1.1,
        1.0,
        1.0,
        1.0,
        1.0,
        0.18 * alpha,
    );

    // 3. Left column: grouped section headers + native rows
    let fov_hdr_y = (list_top + y_offset + 6.0 * s).round();
    draw_crisp_text(
        d,
        left_x,
        fov_hdr_y,
        view_of("FIELD OF VIEW"),
        20.5 * s,
        VISE_FONT_BOLD,
        0.98,
        0.97,
        1.0,
        0.96 * alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
    let gen_hdr_y = (list_top + header_h + 4.0 * row_h + section_gap + y_offset + 6.0 * s).round();
    draw_crisp_text(
        d,
        left_x,
        gen_hdr_y,
        view_of("GENERAL"),
        20.5 * s,
        VISE_FONT_BOLD,
        0.98,
        0.97,
        1.0,
        0.96 * alpha,
        VISE_TEXT_ALIGN_LEFT,
    );

    let labels = [
        "On-Foot FOV",
        "In-Vehicle FOV",
        "Third-Person FOV",
        "Third-Person Vehicle FOV",
        "Unlock Upper FOV Cap",
        "Startup Update Alerts",
        "Reset FOV to Default",
    ];

    for (idx, label) in labels.iter().enumerate() {
        let ry = (list_top + row_y_rel(idx) + y_offset).round();
        let selected = st.selected == idx;

        if selected {
            draw_selected_row_bar(d, left_x, ry, left_w, row_h, alpha);
        }

        // Subtle horizontal divider under each row (matches native Settings list)
        (d.draw_rect)(
            d.ctx,
            left_x.round(),
            (ry + row_h - 1.0).round(),
            left_w.round(),
            1.0,
            1.0,
            1.0,
            1.0,
            0.13 * alpha,
            0.0,
        );

        let (lr, lg, lb, la) = if selected {
            (0.10, 0.07, 0.14, alpha)
        } else {
            (0.95, 0.93, 0.98, 0.90 * alpha)
        };
        let label_size = 18.0 * s;
        draw_crisp_text(
            d,
            left_x + 18.0 * s,
            ry + (row_h - label_size) * 0.5 - 1.0 * s,
            view_of(label),
            label_size,
            VISE_FONT_REGULAR,
            lr,
            lg,
            lb,
            la,
            VISE_TEXT_ALIGN_LEFT,
        );

        match MenuRow::from_index(idx) {
            MenuRow::OnFootFov
            | MenuRow::InVehicleFov
            | MenuRow::ThirdPersonFov
            | MenuRow::ThirdPersonVehicleFov => {
                let (slot, val_text) = if idx == 0 {
                    (st.foot_slot, pause_menu::foot_label(st.foot_slot))
                } else if idx == 1 {
                    (st.vehicle_slot, pause_menu::vehicle_label(st.vehicle_slot))
                } else if idx == 2 {
                    (
                        st.third_person_slot,
                        if st.third_person_slot == 0 {
                            "Default".to_string()
                        } else {
                            st.third_person_slot.to_string()
                        },
                    )
                } else {
                    (
                        st.third_person_vehicle_slot,
                        if st.third_person_vehicle_slot == 0 {
                            "Inherit".to_string()
                        } else {
                            st.third_person_vehicle_slot.to_string()
                        },
                    )
                };
                let frac = pause_menu::slot_fraction(slot, st.max_fov());
                let track_h = (8.0 * s).round();
                let track_y = (ry + (row_h - track_h) * 0.5).round();
                let tx = track_x.round();
                let tw = track_w.round();

                (d.draw_rect)(
                    d.ctx,
                    tx,
                    track_y,
                    tw,
                    track_h,
                    if selected { 0.52 } else { 0.42 },
                    if selected { 0.46 } else { 0.34 },
                    if selected { 0.56 } else { 0.48 },
                    0.72 * alpha,
                    0.0,
                );
                if frac > 0.0 {
                    (d.draw_rect)(
                        d.ctx,
                        tx,
                        track_y,
                        (tw * frac).round(),
                        track_h,
                        0.933,
                        0.467,
                        0.659,
                        0.96 * alpha,
                        0.0,
                    );
                }
                (d.draw_rect_outline)(
                    d.ctx,
                    tx,
                    track_y,
                    tw,
                    track_h,
                    0.14,
                    0.09,
                    0.18,
                    0.78 * alpha,
                    0.0,
                    1.0,
                );

                // Vertical thumb needle
                let thumb_w = (3.0 * s).round().max(2.0);
                let thumb_h = (16.0 * s).round();
                let thumb_x = (tx + tw * frac - thumb_w * 0.5).round();
                let thumb_y = (ry + (row_h - thumb_h) * 0.5).round();
                (d.draw_rect)(
                    d.ctx, thumb_x, thumb_y, thumb_w, thumb_h, 0.99, 0.98, 1.0, alpha, 0.0,
                );
                (d.draw_rect_outline)(
                    d.ctx,
                    thumb_x,
                    thumb_y,
                    thumb_w,
                    thumb_h,
                    0.14,
                    0.09,
                    0.18,
                    0.80 * alpha,
                    0.0,
                    1.0,
                );

                // Value centered in right value column
                let val_size = 17.5 * s;
                draw_crisp_text(
                    d,
                    left_x + left_w - val_col_w * 0.5,
                    ry + (row_h - val_size) * 0.5 - 1.0 * s,
                    view_of(&val_text),
                    val_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    la,
                    VISE_TEXT_ALIGN_CENTER,
                );
            }
            MenuRow::UnlockFovCap => {
                let text = if st.unlock_fov_cap { "On" } else { "Off" };
                draw_toggle_pill(
                    d,
                    row_right_x,
                    ry,
                    row_h,
                    st.unlock_fov_cap,
                    selected,
                    s,
                    alpha,
                );
                let val_size = 17.5 * s;
                draw_crisp_text(
                    d,
                    row_right_x - 62.0 * s,
                    ry + (row_h - val_size) * 0.5 - 1.0 * s,
                    view_of(text),
                    val_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    la,
                    VISE_TEXT_ALIGN_RIGHT,
                );
            }
            MenuRow::UpdateAlerts => {
                let text = if st.check_updates { "On" } else { "Off" };
                draw_toggle_pill(
                    d,
                    row_right_x,
                    ry,
                    row_h,
                    st.check_updates,
                    selected,
                    s,
                    alpha,
                );
                let val_size = 17.5 * s;
                draw_crisp_text(
                    d,
                    row_right_x - 62.0 * s,
                    ry + (row_h - val_size) * 0.5 - 1.0 * s,
                    view_of(text),
                    val_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    la,
                    VISE_TEXT_ALIGN_RIGHT,
                );
            }
            MenuRow::ResetDefaults => {
                let is_pad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
                let kind = pause_menu::last_gamepad_kind();
                let is_ps = is_pad && kind == pause_menu::GamepadKind::PlayStation;
                let keycap = if !is_pad {
                    "Enter"
                } else {
                    match kind {
                        pause_menu::GamepadKind::PlayStation => "X",
                        pause_menu::GamepadKind::Nintendo => "B",
                        pause_menu::GamepadKind::Xbox => "A",
                    }
                };
                let text_size = 16.0 * s;
                let icon_sz = (25.0 * s).round();
                let icon_x = (row_right_x - icon_sz).round();
                let icon_y = (ry + (row_h - icon_sz) * 0.5).round();
                if let Some(icon) = icon_for_single(keycap, is_pad, kind) {
                    if try_draw_icon(
                        d,
                        icon,
                        icon_x,
                        icon_y,
                        icon_sz,
                        lr,
                        lg,
                        lb,
                        (if selected { 0.92 } else { 0.88 }) * alpha,
                    ) {
                        draw_crisp_text(
                            d,
                            icon_x - 8.0 * s,
                            ry + (row_h - text_size) * 0.5 - 1.0 * s,
                            view_of(if is_pad { "Press" } else { "Click /" }),
                            text_size,
                            VISE_FONT_REGULAR,
                            lr,
                            lg,
                            lb,
                            (if selected { 0.85 } else { 0.70 }) * alpha,
                            VISE_TEXT_ALIGN_RIGHT,
                        );
                        continue;
                    }
                }
                let cap_h = (22.0 * s).round();
                let cap_w = if is_pad { cap_h } else { (48.0 * s).round() };
                let cap_x = (row_right_x - cap_w).round();
                let cap_y = (ry + (row_h - cap_h) * 0.5).round();
                let radius = if is_pad { cap_h * 0.5 } else { 4.0 * s };
                let text_size = 16.0 * s;
                draw_crisp_text(
                    d,
                    cap_x - 8.0 * s,
                    ry + (row_h - text_size) * 0.5 - 1.0 * s,
                    view_of(if is_pad { "Press" } else { "Click /" }),
                    text_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    (if selected { 0.85 } else { 0.70 }) * alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
                if is_pad {
                    let (br, bg, bb) = if selected {
                        (0.14, 0.10, 0.18)
                    } else {
                        (0.98, 0.97, 1.0)
                    };
                    (d.draw_rect)(
                        d.ctx,
                        cap_x,
                        cap_y,
                        cap_w,
                        cap_h,
                        br,
                        bg,
                        bb,
                        0.95 * alpha,
                        radius,
                    );
                    let (gr, gg, gb) = if selected {
                        (0.98, 0.97, 1.0)
                    } else {
                        (0.10, 0.08, 0.14)
                    };
                    draw_badge_glyph(
                        d,
                        cap_x + cap_w * 0.5,
                        cap_y + cap_h * 0.5,
                        cap_h,
                        keycap,
                        true,
                        is_ps,
                        gr,
                        gg,
                        gb,
                        s,
                        alpha,
                    );
                } else {
                    (d.draw_rect_outline)(
                        d.ctx,
                        cap_x,
                        cap_y,
                        cap_w,
                        cap_h,
                        lr,
                        lg,
                        lb,
                        0.72 * alpha,
                        radius,
                        (1.2 * s).max(1.0),
                    );
                    draw_badge_glyph(
                        d,
                        cap_x + cap_w * 0.5,
                        cap_y + cap_h * 0.5,
                        cap_h,
                        keycap,
                        false,
                        false,
                        lr,
                        lg,
                        lb,
                        s,
                        (if selected { 0.90 } else { 0.82 }) * alpha,
                    );
                }
            }
        }
    }

    // Bottom-left item index counter (e.g. "1  /  5")
    let counter_y = list_top + row_y_rel(MenuRow::COUNT - 1) + row_h + 36.0 * s + y_offset;
    let cur_str = format!("{}", st.selected + 1);
    let total_str = format!("/  {}", MenuRow::COUNT);
    draw_crisp_text(
        d,
        left_x,
        counter_y,
        view_of(&cur_str),
        17.5 * s,
        VISE_FONT_REGULAR,
        0.98,
        0.97,
        1.0,
        alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
    draw_crisp_text(
        d,
        left_x + 22.0 * s,
        counter_y,
        view_of(&total_str),
        17.5 * s,
        VISE_FONT_REGULAR,
        0.90,
        0.86,
        0.94,
        0.58 * alpha,
        VISE_TEXT_ALIGN_LEFT,
    );

    // 4. Right column: dynamic native description pane for the highlighted setting
    let is_pad = INPUT_IS_GAMEPAD.load(Ordering::Acquire);
    let pad_kind = pause_menu::last_gamepad_kind();
    let (desc_title, desc_line1, desc_line2) = match MenuRow::from_index(st.selected) {
        MenuRow::OnFootFov => (
            "ON-FOOT FOV",
            if st.unlock_fov_cap {
                "Horizontal first-person field of view while walking or running (70-150 or Default)."
            } else {
                "Horizontal first-person field of view while walking or running (70-120 or Default)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::InVehicleFov => (
            "IN-VEHICLE FOV",
            if st.unlock_fov_cap {
                "Independent first-person field of view while driving or riding (70-150 or Default)."
            } else {
                "Independent first-person field of view while driving or riding (70-120 or Default)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ThirdPersonFov => (
            "THIRD-PERSON FOV",
            if st.unlock_fov_cap {
                "Optional horizontal third-person field of view (70-150 or Default untouched)."
            } else {
                "Optional horizontal third-person field of view (70-120 or Default untouched)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ThirdPersonVehicleFov => (
            "THIRD-PERSON VEHICLE FOV",
            if st.unlock_fov_cap {
                "Independent third-person vehicle FOV (70-150, or Inherit Third-Person FOV)."
            } else {
                "Independent third-person vehicle FOV (70-120, or Inherit Third-Person FOV)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::UnlockFovCap => (
            "UNLOCK UPPER FOV CAP",
            "Experimental: extends horizontal FOV up to 150. Higher values may look distorted or unexpected.",
            "Off by default; turning Off clamps values back to 120. Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::UpdateAlerts => (
            "STARTUP UPDATE ALERTS",
            "Shows a brief notification on startup when a newer release is available.",
            "Toggle Off to silence update checks on launch. Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ResetDefaults => (
            "RESET FOV TO DEFAULT",
            "Restores all On-Foot, In-Vehicle, and Third-Person FOV settings to default.",
            if is_pad {
                "Press {accept} to reset immediately."
            } else {
                "Press {accept} or click to reset immediately."
            },
        ),
    };

    let desc_top = 176.0 * s + y_offset;
    draw_crisp_text(
        d,
        right_x,
        desc_top,
        view_of(desc_title),
        21.5 * s,
        VISE_FONT_BOLD,
        0.98,
        0.97,
        1.0,
        alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
    draw_fading_rule(
        d,
        right_x,
        desc_top + 34.0 * s,
        right_w.min(520.0 * s),
        1.5 * s,
        0.94,
        0.46,
        0.66,
        0.85 * alpha,
    );
    draw_rich_desc_line(
        d,
        right_x,
        desc_top + 56.0 * s,
        desc_line1,
        17.5 * s,
        0.96,
        0.94,
        0.98,
        0.94 * alpha,
        is_pad,
        pad_kind,
        s,
    );
    draw_rich_desc_line(
        d,
        right_x,
        desc_top + 98.0 * s,
        desc_line2,
        16.5 * s,
        0.90,
        0.86,
        0.94,
        0.88 * alpha,
        is_pad,
        pad_kind,
        s,
    );

    // 5. Bottom-right native prompt bar (auto-detects Xbox / PlayStation / Nintendo / Keyboard)
    let on_slider = matches!(
        MenuRow::from_index(st.selected),
        MenuRow::OnFootFov
            | MenuRow::InVehicleFov
            | MenuRow::ThirdPersonFov
            | MenuRow::ThirdPersonVehicleFov
    );
    let (back_key, back_w, fast_key, fast_w, adj_label, adj_key, adj_w, adj_circle) = if is_pad {
        match pad_kind {
            pause_menu::GamepadKind::PlayStation => (
                "O",
                24.0 * s,
                "L1 / R1",
                68.0 * s,
                if on_slider { "ADJUST" } else { "SELECT" },
                if on_slider { "DPAD_LR" } else { "X" },
                if on_slider { 46.0 * s } else { 24.0 * s },
                !on_slider,
            ),
            pause_menu::GamepadKind::Nintendo => (
                "A",
                24.0 * s,
                "L / R",
                56.0 * s,
                if on_slider { "ADJUST" } else { "SELECT" },
                if on_slider { "DPAD_LR" } else { "B" },
                if on_slider { 46.0 * s } else { 24.0 * s },
                !on_slider,
            ),
            pause_menu::GamepadKind::Xbox => (
                "B",
                24.0 * s,
                "LB / RB",
                68.0 * s,
                if on_slider { "ADJUST" } else { "SELECT" },
                if on_slider { "DPAD_LR" } else { "A" },
                if on_slider { 46.0 * s } else { 24.0 * s },
                !on_slider,
            ),
        }
    } else {
        (
            "Esc",
            44.0 * s,
            "Shift",
            52.0 * s,
            if on_slider { "ADJUST" } else { "SELECT" },
            if on_slider { "DPAD_LR" } else { "Enter" },
            if on_slider { 56.0 * s } else { 50.0 * s },
            false,
        )
    };
    let is_ps = is_pad && pad_kind == pause_menu::GamepadKind::PlayStation;
    let (back_left, _) = draw_footer_prompt(
        d,
        back_right_x,
        footer_y,
        footer_h,
        "BACK",
        back_key,
        back_w,
        is_pad,
        is_ps,
        is_pad,
        pad_kind,
        back_hovered,
        s,
        alpha,
    );
    let (adj_left, _) = draw_footer_prompt(
        d,
        back_left - 22.0 * s,
        footer_y,
        footer_h,
        adj_label,
        adj_key,
        adj_w,
        adj_circle,
        adj_circle && is_ps,
        is_pad,
        pad_kind,
        false,
        s,
        alpha,
    );
    let _ = draw_footer_prompt(
        d,
        adj_left - 22.0 * s,
        footer_y,
        footer_h,
        "STEP +/-5",
        fast_key,
        fast_w,
        false,
        false,
        is_pad,
        pad_kind,
        false,
        s,
        alpha,
    );
}

unsafe fn draw_toast_card(
    d: &ViseDrawApi,
    notice: &update_check::UpdateNotice,
    elapsed_s: f32,
    total_s: f32,
    state: &Mutex<Option<ToastActiveState>>,
    accent: (f32, f32, f32),
) {
    let alpha = toast_alpha(elapsed_s, total_s);
    if alpha <= 0.001 {
        return;
    }

    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let title = notice.hint_title();
    let (line1, line2) = notice.toast_lines();
    let line3 = matches!(notice, update_check::UpdateNotice::OutdatedVise { .. })
        .then(update_check::vise_requesters_line);
    let remaining_s = (total_s - elapsed_s).ceil().max(1.0) as u32;
    let timer_text = format!("(hiding alert in {remaining_s}s)");

    let title_px = 19.5 * s;
    let timer_px = 14.5 * s;
    let body_px = 17.0 * s;
    let sub_px = 15.0 * s;

    let measure_px = |text: &str, px: f32, font: i32, fallback_scale: f32| -> (f32, f32) {
        let (mut w, mut h) = (0.0f32, 0.0f32);
        let min_size =
            std::mem::offset_of!(ViseDrawApi, measure_text_px) + std::mem::size_of::<usize>();
        if (d.size as usize) >= min_size {
            if let Some(f) = d.measure_text_px {
                unsafe { f(d.ctx, view_of(text), px, font, &mut w, &mut h) };
                return (w.max(0.0), h.max(px));
            }
        }
        unsafe { (d.measure_text)(d.ctx, view_of(text), fallback_scale, &mut w, &mut h) };
        (w.max(0.0) * 1.18, h.max(14.0 * fallback_scale))
    };

    let (tw, th) = measure_px(title, title_px, VISE_FONT_BOLD, 1.08 * s);
    let (tmw, _) = measure_px(
        "(hiding alert in 30s)",
        timer_px,
        VISE_FONT_REGULAR,
        0.84 * s,
    );
    let (l1w, l1h) = measure_px(&line1, body_px, VISE_FONT_REGULAR, 0.94 * s);
    let (l2w, l2h) = measure_px(line2, sub_px, VISE_FONT_REGULAR, 0.84 * s);
    let (l3w, l3h) = match line3.as_deref() {
        Some(text) => measure_px(text, 13.5 * s, VISE_FONT_REGULAR, 0.78 * s),
        None => (0.0, 0.0),
    };

    let accent_w = 4.0 * s;
    let pad_x = 18.0 * s;
    let pad_y = 12.0 * s;
    let gap = 5.0 * s;
    let header_w = tw + 24.0 * s + tmw;
    let text_w = header_w.max(l1w).max(l2w).max(l3w);
    let card_w = (accent_w + pad_x * 2.0 + text_w).min(d.viewport_width * 0.62);
    let extra_h = if line3.is_some() {
        gap * 0.7 + l3h
    } else {
        0.0
    };
    let card_h = pad_y * 2.0 + th + gap + l1h + gap * 0.7 + l2h + extra_h;

    let base_y = (d.viewport_height * 0.34).max(24.0 * s);
    let x = 28.0 * s;
    let y = {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut() {
            Some(st) => st.advance_y(card_h, base_y, TOAST_GAP_PX * s),
            None => base_y,
        }
    };
    let rounding = 8.0 * s;

    unsafe {
        // Dark translucent backdrop
        (d.draw_rect)(
            d.ctx,
            x,
            y,
            card_w,
            card_h,
            0.07,
            0.08,
            0.11,
            0.88 * alpha,
            rounding,
        );
        // Subtle border
        (d.draw_rect_outline)(
            d.ctx,
            x,
            y,
            card_w,
            card_h,
            1.0,
            1.0,
            1.0,
            0.14 * alpha,
            rounding,
            1.0 * s,
        );
        // Left accent bar
        (d.draw_rect)(
            d.ctx,
            x,
            y,
            accent_w,
            card_h,
            accent.0,
            accent.1,
            accent.2,
            0.95 * alpha,
            2.0 * s,
        );

        let tx = x + accent_w + pad_x;
        let inner_w = (card_w - accent_w - pad_x * 2.0).max(0.0);
        let title_clip_w = (inner_w - tmw - 12.0 * s).max(0.0);
        let mut ty = y + pad_y;
        with_clip_rect(d, tx, ty, title_clip_w, th + 6.0 * s, || {
            draw_crisp_text(
                d,
                tx,
                ty,
                view_of(title),
                19.5 * s,
                VISE_FONT_BOLD,
                0.98,
                0.98,
                1.0,
                alpha,
                VISE_TEXT_ALIGN_LEFT,
            );
        });
        draw_crisp_text(
            d,
            x + card_w - pad_x,
            ty + 2.0 * s,
            view_of(&timer_text),
            14.5 * s,
            VISE_FONT_REGULAR,
            0.66,
            0.73,
            0.84,
            0.90 * alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        ty += th + gap;
        with_clip_rect(d, tx, ty, inner_w, (y + card_h - ty).max(0.0), || {
            let mut body_y = ty;
            draw_crisp_text(
                d,
                tx,
                body_y,
                view_of(&line1),
                17.0 * s,
                VISE_FONT_REGULAR,
                0.86,
                0.89,
                0.94,
                alpha,
                VISE_TEXT_ALIGN_LEFT,
            );
            body_y += l1h + gap * 0.7;
            draw_crisp_text(
                d,
                tx,
                body_y,
                view_of(line2),
                15.0 * s,
                VISE_FONT_REGULAR,
                0.66,
                0.73,
                0.84,
                0.92 * alpha,
                VISE_TEXT_ALIGN_LEFT,
            );
            if let Some(ref text) = line3 {
                body_y += l2h + gap * 0.7;
                draw_crisp_text(
                    d,
                    tx,
                    body_y,
                    view_of(text),
                    13.5 * s,
                    VISE_FONT_REGULAR,
                    0.88,
                    0.76,
                    0.52,
                    0.88 * alpha,
                    VISE_TEXT_ALIGN_LEFT,
                );
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn tick_and_draw_toast(
    d: &ViseDrawApi,
    notice: Option<update_check::UpdateNotice>,
    state: &Mutex<Option<ToastActiveState>>,
    clear: fn(),
    on_first_show: Option<fn()>,
    total_s: f32,
    owner_key: u64,
    priority: u32,
) {
    let Some(notice) = notice else {
        return;
    };
    if priority >= TOAST_PRIO_FEATURE {
        let hud_age = HUD_FIRST_SEEN
            .get_or_init(Instant::now)
            .elapsed()
            .as_secs_f32();
        if hud_age < FEATURE_GRACE_S {
            return;
        }
    }
    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let initial_h = if priority == TOAST_PRIO_VISE {
        102.0 * s
    } else {
        85.0 * s
    };
    let (elapsed_s, first_show) = {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        let first = guard.is_none();
        if first {
            let Some(acquired) = ToastActiveState::try_acquire(owner_key, priority, initial_h)
            else {
                // All 4 cross-mod toast slots are occupied (or reserved for waiting update alerts).
                return;
            };
            *guard = Some(acquired);
        }
        let st = guard.as_ref().unwrap();
        (st.started.elapsed().as_secs_f32(), first)
    };
    if first_show {
        if let Some(cb) = on_first_show {
            cb();
        }
    }
    if elapsed_s >= total_s {
        clear();
        *state.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let accent = notice.toast_accent();
    unsafe { draw_toast_card(d, &notice, elapsed_s, total_s, state, accent) };
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    if draw.is_null() {
        return;
    }
    let _ = HUD_FIRST_SEEN.get_or_init(Instant::now);
    let d = unsafe { &*draw };
    if (d.size as usize) < std::mem::offset_of!(ViseDrawApi, draw_text_px)
        || d.viewport_width <= 0.0
        || d.viewport_height <= 0.0
    {
        return;
    }
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        unsafe { draw_and_update_pause_page(d) };
    }
    if update_check::has_pending_vise() {
        unsafe {
            tick_and_draw_toast(
                d,
                update_check::peek_pending_vise(),
                &VISE_TOAST_STATE,
                update_check::clear_pending_vise,
                None,
                TOAST_TOTAL_S,
                TOAST_MOD_ID << 32,
                TOAST_PRIO_VISE,
            );
        }
    }
    if update_check::has_pending_mod() {
        unsafe {
            tick_and_draw_toast(
                d,
                update_check::peek_pending_mod(),
                &TOAST_STATE,
                update_check::clear_pending_mod,
                None,
                TOAST_TOTAL_S,
                (TOAST_MOD_ID << 32) | 1,
                TOAST_PRIO_MOD,
            );
        }
    }
    if feature_alert::has_pending() {
        unsafe {
            tick_and_draw_toast(
                d,
                feature_alert::peek_pending(),
                &FEATURE_TOAST_STATE,
                feature_alert::clear_pending,
                Some(feature_alert::mark_shown),
                FEATURE_TOAST_TOTAL_S,
                (TOAST_MOD_ID << 32) | 2,
                TOAST_PRIO_FEATURE,
            );
        }
    }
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
    if HUD_ACTIVE.load(Ordering::Acquire) || !update_check::has_pending() {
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
            &format!("NativeFirstPerson: showed in-game {}", notice.log_summary()),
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

fn update_vehicle_state() {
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
        return;
    };
    let mut ped_ctx = ViseNativeCtx {
        size: std::mem::size_of::<ViseNativeCtx>() as u32,
        arg_count: 0,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    let ped_status = unsafe { invoke((*host).ctx, NATIVE_PLAYER_PED_ID, &mut ped_ctx) };
    if ped_status != VISE_OK || ped_ctx.return_count < 2 {
        return;
    }
    let ped_lo = ped_ctx.returns[0];
    let ped_hi = ped_ctx.returns[1];
    if (ped_lo | ped_hi) == 0 {
        return;
    }
    let mut veh_ctx = ViseNativeCtx {
        size: std::mem::size_of::<ViseNativeCtx>() as u32,
        arg_count: 5,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    veh_ctx.args[0] = ped_lo;
    veh_ctx.args[1] = ped_hi;
    let veh_status = unsafe { invoke((*host).ctx, NATIVE_IS_PED_IN_ANY_VEHICLE, &mut veh_ctx) };
    if veh_status == VISE_OK && veh_ctx.return_count >= 1 {
        let in_vehicle = (veh_ctx.returns[0] as u32) != 0;
        crate::fov::set_player_in_vehicle(in_vehicle);
    }
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    LAST_TICK_MS.store(monotonic_ms(), Ordering::Relaxed);
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        close_pause_page_now();
    }
    if crate::INSTALLED.load(Ordering::Acquire) {
        sync_pause_entry_registration();
        update_vehicle_state();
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
    let set_pause_page_active = host_ptr::<ViseSetPausePageActiveFn>(host, 200);
    let return_to_pause_entry = host_ptr::<ViseReturnToPauseEntryFn>(host, 208);

    let mut hud = None;
    if let Some(register_hud) = host_ptr::<ViseRegisterHudFn>(host, 152) {
        let mut hud_handle = ViseHandle {
            id: 0,
            generation: 0,
        };
        if unsafe { register_hud((*host).ctx, on_hud, std::ptr::null_mut(), &mut hud_handle) }
            == VISE_OK
            && hud_handle.id != 0
        {
            HUD_ACTIVE.store(true, Ordering::Release);
            hud = Some(hud_handle);
        }
    }

    let mut key = None;
    if let Some(register_key) = host_ptr::<ViseRegisterKeyFn>(host, 168) {
        let mut key_handle = ViseHandle {
            id: 0,
            generation: 0,
        };
        if unsafe { register_key((*host).ctx, on_key, std::ptr::null_mut(), &mut key_handle) }
            == VISE_OK
            && key_handle.id != 0
        {
            key = Some(key_handle);
        }
    }

    let pause_entry = None;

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
        set_pause_page_active,
        return_to_pause_entry,
        tick,
        hud,
        key,
        pause_entry,
    });

    VISE_OK
}

/// Unregisters the VISE tick callback on host shutdown.
///
/// Note: installed `crate::callhook` thunks remain mapped in the process, so this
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
    let was_page_visible = PAUSE_PAGE_VISIBLE.swap(false, Ordering::AcqRel);
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    INPUT_DEVICE_INIT.store(false, Ordering::Release);
    LAST_TICK_MS.store(0, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
    crate::sony_hid::stop();
    crate::update_check::shutdown();
    *TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *VISE_TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *FEATURE_TOAST_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    close_toast_board();
    if let Some(pause_handle) = session.pause_entry {
        if was_page_visible {
            if let Some(set_active) = session.set_pause_page_active {
                let _ = set_active((*host).ctx, pause_handle, 0);
            }
        }
        if let Some(unreg_pause) = host_ptr::<ViseUnregisterPauseEntryFn>(host, 192) {
            let _ = unreg_pause((*host).ctx, pause_handle);
        }
    }
    if let Some(key_handle) = session.key {
        if let Some(unreg_key) = host_ptr::<ViseUnregisterKeyFn>(host, 176) {
            let _ = unreg_key((*host).ctx, key_handle);
        }
    }
    if let Some(hud_handle) = session.hud {
        HUD_ACTIVE.store(false, Ordering::Release);
        if let Some(unreg_hud) = host_ptr::<ViseUnregisterHudFn>(host, 160) {
            let _ = unreg_hud((*host).ctx, hud_handle);
        }
    }
    if let Some(unreg) = host_ptr::<ViseUnregisterTickFn>(host, 32) {
        let _ = unreg((*host).ctx, session.tick);
    }
    unsafe { vise_log(host, VISE_LOG_INFO, "NativeFirstPerson: shutdown") };
}

#[cfg(test)]
mod toast_board_tests {
    use super::*;

    fn empty_board() -> ToastBoard {
        ToastBoard {
            version: 1,
            _pad: 0,
            high_prio_wait_until_ms: 0,
            entries: [ToastBoardEntry {
                active: 0,
                priority: 0,
                owner_key: 0,
                started_ms: 0,
                heartbeat_ms: 0,
                height_px: 0.0,
                _pad: 0,
            }; MAX_VISIBLE_TOASTS],
        }
    }

    #[test]
    fn board_caps_at_four_and_yields_to_waiting_update_alerts() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(
            &mut b,
            100,
            1,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        assert!(board_try_acquire_in(&mut b, 101, 2, TOAST_PRIO_MOD, 80.0));
        assert!(board_try_acquire_in(&mut b, 102, 3, TOAST_PRIO_MOD, 80.0));
        assert!(board_try_acquire_in(&mut b, 103, 4, TOAST_PRIO_MOD, 80.0));
        assert!(!board_try_acquire_in(
            &mut b,
            110,
            5,
            TOAST_PRIO_VISE,
            100.0
        ));
        board_release_in(&mut b, 1);
        assert!(!board_try_acquire_in(
            &mut b,
            120,
            6,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        assert!(board_try_acquire_in(&mut b, 125, 5, TOAST_PRIO_VISE, 100.0));
    }

    #[test]
    fn board_sorts_by_priority_uses_even_gaps_and_compacts_upward() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(
            &mut b,
            10,
            10,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        assert!(board_try_acquire_in(&mut b, 20, 20, TOAST_PRIO_VISE, 100.0));
        assert!(board_try_acquire_in(&mut b, 30, 30, TOAST_PRIO_MOD, 85.0));

        let base = 300.0;
        let gap = 12.0;
        assert_eq!(board_target_y_in(&mut b, 31, 20, 100.0, base, gap), 300.0);
        assert_eq!(board_target_y_in(&mut b, 31, 30, 85.0, base, gap), 412.0);
        assert_eq!(board_target_y_in(&mut b, 31, 10, 80.0, base, gap), 509.0);

        board_release_in(&mut b, 20);
        assert_eq!(board_target_y_in(&mut b, 32, 30, 85.0, base, gap), 300.0);
        assert_eq!(board_target_y_in(&mut b, 32, 10, 80.0, base, gap), 397.0);
    }

    #[test]
    fn board_expires_stale_heartbeats() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(&mut b, 100, 1, TOAST_PRIO_MOD, 80.0));
        board_expire_stale(&mut b, 100 + TOAST_STALE_MS);
        assert_eq!(b.entries[0].active, 1);
        board_expire_stale(&mut b, 100 + TOAST_STALE_MS + 1);
        assert_eq!(b.entries[0].active, 0);
    }
}
