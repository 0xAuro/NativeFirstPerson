//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> HANDLE;
}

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
const VISE_TEXT_ALIGN_RIGHT: i32 = 2;

/// `VISE::_SHOW_HINT` built-in native hash (`"VISEHNT1"`), fallback if DX12 HUD is unavailable.
const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
/// `PLAYER::PLAYER_PED_ID() -> Ped`
const NATIVE_PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
/// `PED::IS_PED_IN_ANY_VEHICLE(Ped, bool, bool, bool) -> bool`
const NATIVE_IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const UPDATE_HINT_SECONDS: f32 = 16.0;
const UPDATE_HINT_INITIAL_DELAY_S: f64 = 4.0;
const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

const TOAST_TOTAL_S: f32 = 14.0;
const TOAST_FADE_IN_S: f32 = 0.35;
const TOAST_FADE_OUT_S: f32 = 0.60;
const PAUSE_FADE_IN_S: f32 = 0.18;
const PAUSE_FADE_OUT_S: f32 = 0.16;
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

#[repr(C)]
struct ViseDrawApi {
    size: u32,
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
        snapshot: PausePageState,
    },
}

static SESSION: std::sync::OnceLock<Mutex<Option<HostSession>>> = std::sync::OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());
static INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static PAUSE_PAGE_OPEN: AtomicBool = AtomicBool::new(false);
static PAUSE_PAGE_VISIBLE: AtomicBool = AtomicBool::new(false);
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

struct ToastActiveState {
    started: Instant,
    slot: u32,
    mutex: usize,
}

impl ToastActiveState {
    fn acquire() -> Self {
        let pid = unsafe { GetCurrentProcessId() };
        for slot in 0..4u32 {
            let name: Vec<u16> = format!("Local\\AuroViseToastSlot_{pid}_{slot}\0")
                .encode_utf16()
                .collect();
            let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if h.is_null() {
                continue;
            }
            if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                return Self {
                    started: Instant::now(),
                    slot,
                    mutex: h as usize,
                };
            }
            unsafe { CloseHandle(h) };
        }
        Self {
            started: Instant::now(),
            slot: 0,
            mutex: 0,
        }
    }
}

impl Drop for ToastActiveState {
    fn drop(&mut self) {
        if self.mutex != 0 {
            unsafe {
                CloseHandle(self.mutex as HANDLE);
            }
        }
    }
}

static TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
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

fn toast_alpha(elapsed_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= TOAST_TOTAL_S {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((TOAST_TOTAL_S - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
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
    if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        1
    } else {
        0
    }
}

unsafe extern "C" fn on_key(_user: *mut c_void, vk_code: u32, down: i32, modifiers: u32) {
    if down == 0 || !PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        return;
    }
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

fn close_pause_page_now() {
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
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

unsafe fn draw_and_update_pause_page(d: &ViseDrawApi) {
    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let card_w = (600.0 * s).min(d.viewport_width * 0.74);
    let pad_x = 24.0 * s;
    let pad_y = 20.0 * s;
    let row_h = 52.0 * s;
    let row_gap = 8.0 * s;
    let header_h = 46.0 * s;
    let footer_h = 28.0 * s;
    let card_h =
        pad_y * 2.0 + header_h + (row_h + row_gap) * (MenuRow::COUNT as f32) + 12.0 * s + footer_h;

    let x = (d.viewport_width - card_w) * 0.5;
    let base_y = (d.viewport_height - card_h) * 0.5;
    let rounding = 10.0 * s;
    let inner_w = card_w - pad_x * 2.0;
    let track_w = 150.0 * s;
    let track_x = x + card_w - pad_x - 14.0 * s - track_w;

    // Close button rect in top-right of card header.
    let back_w = 80.0 * s;
    let back_h = 28.0 * s;
    let back_x = x + card_w - pad_x - back_w;

    let mut back_hovered = false;
    let (st, alpha, y_offset) = if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        // Poll gamepad + keyboard fallback on the render thread because script ticks pause in Pause Menu.
        let pad_action = PAD_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let key_actions = KEY_POLLER.lock().unwrap_or_else(|e| e.into_inner()).poll();
        let rows_top = base_y + pad_y + header_h;
        let back_y = base_y + pad_y;
        let mouse = pause_menu::query_mouse(d.viewport_width, d.viewport_height);

        let (st, should_close) = {
            let mut st = PAUSE_PAGE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(action) = pad_action {
                st.apply(action);
            }
            for act in key_actions {
                st.apply(act);
            }

            if let Some((mx, my, raw_down)) = mouse {
                let mut mt = MOUSE_TRACKER.lock().unwrap_or_else(|e| e.into_inner());
                let (just_pressed, down, moved) = mt.update(mx, my, raw_down);

                let inside_card =
                    mx >= x && mx <= x + card_w && my >= base_y && my <= base_y + card_h;
                back_hovered =
                    mx >= back_x && mx <= back_x + back_w && my >= back_y && my <= back_y + back_h;

                if let Some(drag_row) = mt.dragging_row() {
                    if down {
                        let frac = ((mx - track_x) / track_w).clamp(0.0, 1.0);
                        let slot = pause_menu::slot_from_fraction(frac);
                        st.selected = drag_row;
                        if drag_row == 0 && st.foot_slot != slot {
                            st.foot_slot = slot;
                            st.dirty_fov = true;
                        } else if drag_row == 1 && st.vehicle_slot != slot {
                            st.vehicle_slot = slot;
                            st.dirty_fov = true;
                        }
                    }
                } else if just_pressed && (back_hovered || !inside_card) {
                    st.apply(MenuAction::Back);
                } else if inside_card && (moved || just_pressed) {
                    for idx in 0..MenuRow::COUNT {
                        let ry = rows_top + (idx as f32) * (row_h + row_gap);
                        let in_row = mx >= x + pad_x
                            && mx <= x + pad_x + inner_w
                            && my >= ry
                            && my <= ry + row_h;
                        if in_row {
                            st.selected = idx;
                            if just_pressed {
                                match MenuRow::from_index(idx) {
                                    MenuRow::OnFootFov | MenuRow::InVehicleFov => {
                                        if mx >= track_x - 16.0 * s
                                            && mx <= track_x + track_w + 16.0 * s
                                        {
                                            mt.set_dragging_row(Some(idx));
                                            let frac = ((mx - track_x) / track_w).clamp(0.0, 1.0);
                                            let slot = pause_menu::slot_from_fraction(frac);
                                            if idx == 0 && st.foot_slot != slot {
                                                st.foot_slot = slot;
                                                st.dirty_fov = true;
                                            } else if idx == 1 && st.vehicle_slot != slot {
                                                st.vehicle_slot = slot;
                                                st.dirty_fov = true;
                                            }
                                        }
                                    }
                                    MenuRow::UpdateAlerts | MenuRow::ResetDefaults => {
                                        st.apply(MenuAction::Accept);
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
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
            *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::FadingOut {
                started: Instant::now(),
                snapshot: st,
            };
            close_pause_page_now();
            (st, 1.0f32, 0.0f32)
        } else {
            let anim = *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner());
            let t = match anim {
                PauseAnim::FadingIn(t0) => {
                    ease_out_cubic(t0.elapsed().as_secs_f32() / PAUSE_FADE_IN_S)
                }
                _ => 1.0,
            };
            (st, t, (1.0 - t) * 12.0 * s)
        }
    } else {
        let anim = *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner());
        match anim {
            PauseAnim::FadingOut { started, snapshot } => {
                let p = started.elapsed().as_secs_f32() / PAUSE_FADE_OUT_S;
                if p >= 1.0 {
                    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
                    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
                    return;
                }
                let t = 1.0 - ease_out_cubic(p);
                (snapshot, t, (1.0 - t) * 8.0 * s)
            }
            _ => {
                PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
                return;
            }
        }
    };

    if alpha <= 0.001 {
        return;
    }

    let y = base_y + y_offset;
    let rows_top = y + pad_y + header_h;
    let back_y = y + pad_y;

    // Subtle full-screen dim behind the pause settings card.
    (d.draw_rect)(
        d.ctx,
        0.0,
        0.0,
        d.viewport_width,
        d.viewport_height,
        0.0,
        0.0,
        0.0,
        0.42 * alpha,
        0.0,
    );
    // Main panel
    (d.draw_rect)(
        d.ctx,
        x,
        y,
        card_w,
        card_h,
        0.06,
        0.07,
        0.10,
        0.94 * alpha,
        rounding,
    );
    (d.draw_rect_outline)(
        d.ctx,
        x,
        y,
        card_w,
        card_h,
        1.0,
        1.0,
        1.0,
        0.16 * alpha,
        rounding,
        1.2 * s,
    );
    // Top VISE-purple accent strip
    (d.draw_rect)(
        d.ctx,
        x,
        y,
        card_w,
        4.0 * s,
        0.55,
        0.36,
        0.96,
        0.95 * alpha,
        2.0 * s,
    );

    // Header
    (d.draw_text)(
        d.ctx,
        x + pad_x,
        y + pad_y,
        view_of("NATIVE FIRST PERSON"),
        1.24 * s,
        0.98,
        0.98,
        1.0,
        alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
    (d.draw_text)(
        d.ctx,
        back_x - 14.0 * s,
        y + pad_y + 6.0 * s,
        view_of(concat!("v", env!("CARGO_PKG_VERSION"))),
        0.86 * s,
        0.65,
        0.70,
        0.80,
        0.9 * alpha,
        VISE_TEXT_ALIGN_RIGHT,
    );
    // Clickable [ Back ] button
    (d.draw_rect)(
        d.ctx,
        back_x,
        back_y,
        back_w,
        back_h,
        if back_hovered { 0.55 } else { 1.0 },
        if back_hovered { 0.36 } else { 1.0 },
        if back_hovered { 0.96 } else { 1.0 },
        (if back_hovered { 0.38 } else { 0.10 }) * alpha,
        5.0 * s,
    );
    (d.draw_text)(
        d.ctx,
        back_x + back_w * 0.5,
        back_y + 6.0 * s,
        view_of("Back"),
        0.86 * s,
        0.96,
        0.97,
        1.0,
        alpha,
        1, // VISE_TEXT_ALIGN_CENTER
    );

    let labels = [
        "First-Person FOV (On Foot)",
        "First-Person FOV (Vehicle)",
        "Startup Update Alerts",
        "Reset FOV to Default",
    ];

    for (idx, label) in labels.iter().enumerate() {
        let ry = rows_top + (idx as f32) * (row_h + row_gap);
        let selected = st.selected == idx;
        let bg_a = (if selected { 0.22 } else { 0.06 }) * alpha;
        (d.draw_rect)(
            d.ctx,
            x + pad_x,
            ry,
            inner_w,
            row_h,
            if selected { 0.55 } else { 1.0 },
            if selected { 0.36 } else { 1.0 },
            if selected { 0.96 } else { 1.0 },
            bg_a,
            6.0 * s,
        );
        if selected {
            (d.draw_rect)(
                d.ctx,
                x + pad_x,
                ry,
                4.0 * s,
                row_h,
                0.55,
                0.36,
                0.96,
                alpha,
                2.0 * s,
            );
        }

        (d.draw_text)(
            d.ctx,
            x + pad_x + 14.0 * s,
            ry + 16.0 * s,
            view_of(label),
            0.98 * s,
            0.96,
            0.97,
            1.0,
            (if selected { 1.0 } else { 0.85 }) * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );

        match MenuRow::from_index(idx) {
            MenuRow::OnFootFov | MenuRow::InVehicleFov => {
                let (slot, val_text) = if idx == 0 {
                    (st.foot_slot, pause_menu::foot_label(st.foot_slot))
                } else {
                    (st.vehicle_slot, pause_menu::vehicle_label(st.vehicle_slot))
                };
                let frac = pause_menu::slot_fraction(slot);
                let track_h = 6.0 * s;
                let track_y = ry + row_h * 0.5 - track_h * 0.5;

                // Track background
                (d.draw_rect)(
                    d.ctx,
                    track_x,
                    track_y,
                    track_w,
                    track_h,
                    1.0,
                    1.0,
                    1.0,
                    0.18 * alpha,
                    3.0 * s,
                );
                // Filled track
                if frac > 0.0 {
                    (d.draw_rect)(
                        d.ctx,
                        track_x,
                        track_y,
                        track_w * frac,
                        track_h,
                        0.55,
                        0.36,
                        0.96,
                        0.95 * alpha,
                        3.0 * s,
                    );
                }
                // Knob
                let knob_s = 13.0 * s;
                let knob_x = track_x + track_w * frac - knob_s * 0.5;
                let knob_y = ry + row_h * 0.5 - knob_s * 0.5;
                (d.draw_rect)(
                    d.ctx,
                    knob_x,
                    knob_y,
                    knob_s,
                    knob_s,
                    0.98,
                    0.98,
                    1.0,
                    alpha,
                    knob_s * 0.5,
                );
                // Value text to the left of slider track
                (d.draw_text)(
                    d.ctx,
                    track_x - 12.0 * s,
                    ry + 16.0 * s,
                    view_of(&val_text),
                    0.94 * s,
                    0.88,
                    0.91,
                    0.98,
                    alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
            }
            MenuRow::UpdateAlerts => {
                let text = if st.check_updates { "ON" } else { "OFF" };
                let (r, g, b) = if st.check_updates {
                    (0.42, 0.88, 0.58)
                } else {
                    (0.75, 0.78, 0.84)
                };
                (d.draw_text)(
                    d.ctx,
                    x + card_w - pad_x - 14.0 * s,
                    ry + 16.0 * s,
                    view_of(text),
                    0.96 * s,
                    r,
                    g,
                    b,
                    alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
            }
            MenuRow::ResetDefaults => {
                (d.draw_text)(
                    d.ctx,
                    x + card_w - pad_x - 14.0 * s,
                    ry + 16.0 * s,
                    view_of("A / Click"),
                    0.88 * s,
                    0.68,
                    0.74,
                    0.84,
                    0.95 * alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
            }
        }
    }

    // Footer legend
    let fy = y + card_h - pad_y - 16.0 * s;
    (d.draw_text)(
        d.ctx,
        x + pad_x,
        fy,
        view_of("D-Pad / Arrows / Mouse: Adjust   LB/RB or Shift: +/-5   B / Esc / Back: Close"),
        0.78 * s,
        0.65,
        0.71,
        0.82,
        0.92 * alpha,
        VISE_TEXT_ALIGN_LEFT,
    );
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    if draw.is_null() {
        return;
    }
    let d = unsafe { &*draw };
    if (d.size as usize) < std::mem::size_of::<ViseDrawApi>()
        || d.viewport_width <= 0.0
        || d.viewport_height <= 0.0
    {
        return;
    }
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        unsafe { draw_and_update_pause_page(d) };
    }
    if !update_check::has_pending() {
        return;
    }
    let Some(notice) = update_check::peek_pending() else {
        return;
    };

    let (elapsed_s, slot) = {
        let mut guard = TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let st = guard.get_or_insert_with(ToastActiveState::acquire);
        (st.started.elapsed().as_secs_f32(), st.slot)
    };
    if elapsed_s >= TOAST_TOTAL_S {
        update_check::clear_pending();
        *TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let alpha = toast_alpha(elapsed_s);
    if alpha <= 0.001 {
        return;
    }

    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let title = notice.hint_title();
    let line1 = format!(
        "v{} available (installed: v{})",
        notice.latest, notice.current
    );
    let line2 = "Download the latest release on GitHub";

    let title_scale = 1.08 * s;
    let body_scale = 0.94 * s;
    let sub_scale = 0.84 * s;

    let measure = |text: &str, scale: f32| -> (f32, f32) {
        let (mut w, mut h) = (0.0f32, 0.0f32);
        unsafe { (d.measure_text)(d.ctx, view_of(text), scale, &mut w, &mut h) };
        (w.max(0.0), h.max(14.0 * scale))
    };

    let (tw, th) = measure(title, title_scale);
    let (l1w, l1h) = measure(&line1, body_scale);
    let (l2w, l2h) = measure(line2, sub_scale);

    let accent_w = 4.0 * s;
    let pad_x = 16.0 * s;
    let pad_y = 12.0 * s;
    let gap = 5.0 * s;
    let text_w = tw.max(l1w).max(l2w);
    let card_w = (accent_w + pad_x * 2.0 + text_w).min(d.viewport_width * 0.45);
    let card_h = pad_y * 2.0 + th + gap + l1h + gap * 0.7 + l2h;

    // Left-aligned, stacked cleanly by shared toast slot so multiple plugins never overlap.
    let x = 28.0 * s;
    let y = (d.viewport_height * 0.42 - card_h * 0.5 + (slot as f32) * (card_h + 12.0 * s))
        .max(24.0 * s);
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
        // Left VISE-purple accent bar
        (d.draw_rect)(
            d.ctx,
            x,
            y,
            accent_w,
            card_h,
            0.55,
            0.36,
            0.96,
            0.95 * alpha,
            2.0 * s,
        );

        let tx = x + accent_w + pad_x;
        let mut ty = y + pad_y;
        (d.draw_text)(
            d.ctx,
            tx,
            ty,
            view_of(title),
            title_scale,
            0.98,
            0.98,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        ty += th + gap;
        (d.draw_text)(
            d.ctx,
            tx,
            ty,
            view_of(&line1),
            body_scale,
            0.86,
            0.89,
            0.94,
            alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        ty += l1h + gap * 0.7;
        (d.draw_text)(
            d.ctx,
            tx,
            ty,
            view_of(line2),
            sub_scale,
            0.66,
            0.73,
            0.84,
            0.92 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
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
    if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
        PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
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
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    *TOAST_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(|e| e.into_inner()) = PauseAnim::Hidden;
    if let Some(pause_handle) = session.pause_entry {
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
