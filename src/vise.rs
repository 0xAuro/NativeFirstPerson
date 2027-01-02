//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::{c_void, CString};
use std::sync::atomic::{
    AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering,
};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::button_icons;
use crate::feature_alert;
use crate::fov_sync;
use crate::hooks;
use crate::log;
use crate::native_settings;
use crate::pause_menu::{self, GamepadPoller, KeyboardPoller, MouseTracker, PausePageState};
use crate::thread_pause;
pub(crate) use crate::toast_board::preopen_toast_board;
use crate::toast_board::{clear_toast_state_on_shutdown, close_toast_board, ToastActiveState};
use crate::ui_pause::{draw_and_update_pause_page, PauseAnim};
use crate::ui_toast::{note_hud_seen, tick_and_draw_toast, ToastChannel};
use crate::update_check;
use crate::vise_abi::{
    host_ptr, monotonic_ms, static_view, vise_log, DrawView, ViseDrawApi, ViseHandle,
    ViseHostHeader, ViseInvokeNativeFn, ViseLogFn, ViseNativeCtx, VisePauseCommand,
    VisePauseEntryDesc, VisePluginInfo, ViseRegisterHudFn, ViseRegisterKeyFn,
    ViseRegisterPauseEntryFn, ViseRegisterTickFn, ViseReturnToPauseEntryFn,
    ViseSetPausePageActiveFn, ViseTargetImageFn, ViseTargetImageInfo, ViseUnregisterHudFn,
    ViseUnregisterKeyFn, ViseUnregisterPauseEntryFn, ViseUnregisterTickFn, FEATURE_TOAST_TOTAL_S,
    NATIVE_IS_PED_IN_ANY_VEHICLE, NATIVE_PLAYER_PED_ID, PAUSE_TICK_STALE_MS, TOAST_MOD_ID,
    TOAST_PRIO_FEATURE, TOAST_PRIO_MOD, TOAST_PRIO_VISE, TOAST_TOTAL_S,
    UPDATE_HINT_INITIAL_DELAY_S, UPDATE_HINT_MAX_ATTEMPTS, UPDATE_HINT_RETRY_INTERVAL_S,
    UPDATE_HINT_SECONDS, VISE_ABI_MAJOR, VISE_ERR_ABI_MISMATCH, VISE_ERR_ALREADY_REGISTERED,
    VISE_ERR_INVALID_ARG, VISE_ERR_NOT_SUPPORTED, VISE_LOG_ERROR, VISE_LOG_INFO, VISE_LOG_WARN,
    VISE_OK, VISE_PAUSE_ICON_PHOTO_STUDIO, VISE_PAUSE_ICON_STOCK, VISE_SHOW_HINT_HASH,
};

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

static SESSION: OnceLock<Mutex<Option<HostSession>>> = OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());
static INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static INSTALL_RETRIES: AtomicU8 = AtomicU8::new(0);
static LAST_BASE_SCAN_MS: AtomicU64 = AtomicU64::new(0);
static HOST_ABI_MINOR: AtomicU16 = AtomicU16::new(0);
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static HUD_SEEN_FOR_INSTALL: AtomicBool = AtomicBool::new(false);
static TICKS_AFTER_HUD_FOR_INSTALL: AtomicU32 = AtomicU32::new(0);
pub(crate) static PAUSE_PAGE_OPEN: AtomicBool = AtomicBool::new(false);
pub(crate) static PAUSE_PAGE_VISIBLE: AtomicBool = AtomicBool::new(false);
pub(crate) static NEED_ICON_RELEASE: AtomicBool = AtomicBool::new(false);
pub(crate) static INPUT_IS_GAMEPAD: AtomicBool = AtomicBool::new(false);
static INPUT_DEVICE_INIT: AtomicBool = AtomicBool::new(false);
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static PAUSE_ENTRY_UNSUPPORTED: AtomicBool = AtomicBool::new(false);

fn is_gameplay_paused() -> bool {
    let last = LAST_TICK_MS.load(Ordering::Relaxed);
    last != 0 && monotonic_ms().saturating_sub(last) >= PAUSE_TICK_STALE_MS
}
pub(crate) static PAUSE_ANIM: Mutex<PauseAnim> = Mutex::new(PauseAnim::Hidden);
pub(crate) static PAUSE_PAGE: Mutex<PausePageState> = Mutex::new(PausePageState::new());
pub(crate) static PAD_POLLER: Mutex<GamepadPoller> = Mutex::new(GamepadPoller::new());
pub(crate) static KEY_POLLER: Mutex<KeyboardPoller> = Mutex::new(KeyboardPoller::new());
pub(crate) static MOUSE_TRACKER: Mutex<MouseTracker> = Mutex::new(MouseTracker::new());
static CACHED_HOST: AtomicUsize = AtomicUsize::new(0);
static CACHED_INVOKE_NATIVE: AtomicUsize = AtomicUsize::new(0);
static LAST_LANG_POLL_MS: AtomicU64 = AtomicU64::new(0);
static LAST_RAW_LANG_ID: AtomicU32 = AtomicU32::new(0);
static PAUSE_ENTRY_REGISTERED: AtomicBool = AtomicBool::new(false);

const LANG_POLL_INTERVAL_MS: u64 = 10_000;
const LANG_RETRY_INTERVAL_MS: u64 = 1_000;

static TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static VISE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static FEATURE_TOAST_STATE: Mutex<Option<ToastActiveState>> = Mutex::new(None);
static HINT_STATE: Mutex<UpdateHintState> = Mutex::new(UpdateHintState {
    elapsed_s: 0.0,
    next_try_s: UPDATE_HINT_INITIAL_DELAY_S,
    attempts: 0,
});

fn emit_log(host: Option<usize>, level: i32, msg: &str) {
    if let Some(h) = host {
        // SAFETY: `h` is the active VISE host table pointer stored during `vise_plugin_init`.
        unsafe { vise_log(h as *const ViseHostHeader, level, msg) };
    } else {
        log::line(msg);
    }
}

fn prepare_hook_bundles(
    base: usize,
    image_size: usize,
    host: Option<usize>,
) -> (
    Option<crate::firstperson::PreparedViewState>,
    Option<crate::callhook::PreparedRedirect>,
) {
    // SAFETY: `base` was verified against the mapped title image before entering here.
    let prepared_vp = match unsafe {
        crate::firstperson::precheck_view_state(base, image_size, &hooks::HOOKS)
    } {
        Ok(targets) => match unsafe {
            // SAFETY: all view-state sites were just validated by `precheck_view_state`.
            crate::firstperson::prepare_view_state_patches(base, &hooks::HOOKS, targets)
        } {
            Ok(p) => Some(p),
            Err(reason) => {
                emit_log(
                    host,
                    VISE_LOG_WARN,
                    &format!("NativeFirstPerson: view_state hook setup skipped ({reason})"),
                );
                None
            }
        },
        Err(reason) => {
            emit_log(
                host,
                VISE_LOG_WARN,
                &format!(
                    "NativeFirstPerson: view_state hooks skipped ({reason}); keeping FOV & Pause Menu active"
                ),
            );
            None
        }
    };
    // SAFETY: `base` is the validated mapped title image.
    let prepared_fov = unsafe { crate::fov::precheck(base, image_size) }.and_then(|publish| {
        // SAFETY: `publish` was validated by `fov::precheck`.
        match unsafe { crate::fov::prepare_install(base, publish) } {
            Ok(p) => Some(p),
            Err(err) => {
                emit_log(
                    host,
                    VISE_LOG_WARN,
                    &format!("NativeFirstPerson: FOV hook setup failed ({err})"),
                );
                None
            }
        }
    });
    (prepared_vp, prepared_fov)
}

fn log_install_outcomes(
    host: Option<usize>,
    vp_res: Option<Result<(), crate::callhook::HookError>>,
    fov_res: Option<Result<(), crate::callhook::HookError>>,
) {
    match vp_res {
        Some(Ok(())) => emit_log(
            host,
            VISE_LOG_INFO,
            "NativeFirstPerson: install_view_state OK (camera menu on gamepad; Y on first-person prompt)",
        ),
        Some(Err(e)) => emit_log(
            host,
            VISE_LOG_WARN,
            &format!("NativeFirstPerson: view_state commit failed: {e}"),
        ),
        None => {}
    }
    match fov_res {
        Some(Ok(())) => emit_log(
            host,
            VISE_LOG_INFO,
            &format!(
                "NativeFirstPerson: first-person FOV hook installed (call title+{:#x})",
                crate::fov::publish_call_rva()
            ),
        ),
        Some(Err(e)) => emit_log(
            host,
            VISE_LOG_WARN,
            &format!("NativeFirstPerson: first-person FOV hook failed: {e}"),
        ),
        None => {}
    }
}

pub fn try_install_with_base(base: usize, image_size: usize, from_vise: bool, host: Option<usize>) {
    crate::ensure_runtime_init();
    if base == 0
        || crate::INSTALLED.load(Ordering::Acquire)
        || INSTALL_FAILED.load(Ordering::Acquire)
    {
        return;
    }

    let _guard = INSTALL_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if crate::INSTALLED.load(Ordering::Acquire) || INSTALL_FAILED.load(Ordering::Acquire) {
        return;
    }
    let matched_profile = hooks::find_matching_profile(base, image_size);
    if !from_vise && matched_profile.is_none() {
        return;
    }
    crate::game_input::set_target_image_base(base as u64);

    let build_label = matched_profile.map_or("unknown", |p| p.build);
    emit_log(
        host,
        VISE_LOG_INFO,
        &format!(
            "NativeFirstPerson: probing camera hooks at base={base:#x} (profile={build_label})"
        ),
    );

    let (mut prepared_vp, mut prepared_fov) = prepare_hook_bundles(base, image_size, host);
    if prepared_vp.is_none() && prepared_fov.is_none() {
        INSTALL_FAILED.store(true, Ordering::Release);
        emit_log(
            host,
            VISE_LOG_ERROR,
            "NativeFirstPerson: incompatible build (neither view_state nor FOV sites matched); hooks disabled",
        );
        return;
    }

    let mut guarded = [(0usize, 0usize); 5];
    let mut g_len = 0usize;
    if let Some(vp) = prepared_vp.as_ref() {
        for site in vp.guarded_sites() {
            guarded[g_len] = site;
            g_len += 1;
        }
    }
    if let Some(fov) = prepared_fov.as_ref() {
        guarded[g_len] = (fov.site(), 5);
        g_len += 1;
    }

    // Pin this DLL before committing any live code patch so hot-reload cannot unmap active thunks.
    crate::callhook::pin_self_module();

    let commit_out = thread_pause::with_other_threads_paused_guarding(&guarded[..g_len], || {
        let empty = crate::callhook::CommittedPatch {
            site: 0,
            original: [0; 5],
            patched: [0; 5],
        };
        let mut patches = [empty; 5];
        let mut p_len = 0usize;
        let vp_res = prepared_vp.as_mut().map(|vp| {
            // SAFETY: all sites were prepared before pause and threads are suspended outside them.
            let r = unsafe { crate::firstperson::commit_view_state_patches(vp) };
            if let Ok((arr, n)) = r {
                for &p in &arr[..n] {
                    patches[p_len] = p;
                    p_len += 1;
                }
            }
            r.map(|_| ())
        });
        let fov_res = prepared_fov.as_mut().map(|fov| {
            // SAFETY: `fov` was prepared before pause and threads are suspended outside its site.
            let r = unsafe { crate::fov::commit_install(base, fov) };
            if let Ok(p) = r {
                patches[p_len] = p;
                p_len += 1;
            }
            r.map(|_| ())
        });
        (vp_res, fov_res, patches, p_len)
    });

    let Some((vp_res, fov_res, patches, p_len)) = commit_out else {
        let tries = INSTALL_RETRIES.fetch_add(1, Ordering::AcqRel) + 1;
        if tries >= 5 {
            INSTALL_FAILED.store(true, Ordering::Release);
            emit_log(
                host,
                VISE_LOG_ERROR,
                "NativeFirstPerson: could not acquire safe patch pause after 5 attempts; disabling hooks",
            );
        }
        return;
    };

    if p_len > 0 {
        crate::callhook::record_committed_patches(&patches[..p_len]);
    }
    log_install_outcomes(host, vp_res, fov_res);
    if p_len == 0 {
        INSTALL_FAILED.store(true, Ordering::Release);
        return;
    }
    crate::INSTALLED.store(true, Ordering::Release);
}

unsafe extern "C" fn on_pause_select(_user: *mut c_void, entry: ViseHandle) -> i32 {
    if HOST_ABI_MINOR.load(Ordering::Relaxed) < 9 && !is_gameplay_paused() {
        return 0;
    }
    if native_settings::try_open_from_live_config() {
        return 1;
    }
    {
        let mut st = PAUSE_PAGE.lock().unwrap_or_else(PoisonError::into_inner);
        st.open_with(pause_menu::PauseOpenValues {
            foot_slot: fov_sync::on_foot_slot(),
            vehicle_slot: fov_sync::in_vehicle_slot(),
            third_person_slot: fov_sync::third_person_slot(),
            third_person_vehicle_slot: fov_sync::third_person_vehicle_slot(),
            unlock_fov_cap: fov_sync::unlock_fov_cap_enabled(),
            check_updates: fov_sync::check_updates_enabled(),
            warn_outdated_vise: fov_sync::warn_outdated_vise_enabled(),
        });
    }
    pause_menu::capture_open_focus();
    PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    MOUSE_TRACKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset_on_open();
    let already_init = INPUT_DEVICE_INIT.swap(true, Ordering::AcqRel);
    if let Some(is_pad) = pause_menu::detect_opening_device_is_gamepad(already_init) {
        INPUT_IS_GAMEPAD.store(is_pad, Ordering::Release);
    }
    *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner) =
        PauseAnim::FadingIn(Instant::now());
    PAUSE_PAGE_VISIBLE.store(true, Ordering::Release);
    PAUSE_PAGE_OPEN.store(true, Ordering::Release);

    let active_fn = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        guard
            .as_ref()
            .and_then(|g| g.as_ref())
            .and_then(|s| s.set_pause_page_active.map(|f| (s.host, f)))
    };
    if let Some((host, set_active)) = active_fn {
        let host_ptr = host as *const ViseHostHeader;
        // SAFETY: `host_ptr` and `entry` belong to the active VISE session.
        let _ = unsafe { set_active((*host_ptr).ctx, entry, 1) };
    }
    1
}

unsafe extern "C" fn on_pause_command(
    _user: *mut c_void,
    _entry: ViseHandle,
    _cmd: *const VisePauseCommand,
) -> i32 {
    i32::from(PAUSE_PAGE_VISIBLE.load(Ordering::Acquire))
}

unsafe extern "C" fn on_key(_user: *mut c_void, vk_code: u32, down: i32, modifiers: u32) {
    if !PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        return;
    }
    pause_menu::note_kb_or_mouse_activity();
    if down == 0 {
        return;
    }
    if (modifiers & (pause_menu::KEY_MOD_CTRL | pause_menu::KEY_MOD_ALT)) != 0 {
        return;
    }
    INPUT_IS_GAMEPAD.store(false, Ordering::Release);
    let accepted = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .accept_from_vise_key(vk_code);
    if !accepted {
        return;
    }
    if let Some(action) = pause_menu::action_from_vk(vk_code, modifiers) {
        PAUSE_PAGE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(action);
    }
}

pub(crate) fn release_pause_page_to_host(restore_focus: bool) {
    let close_fns = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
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
        // SAFETY: `host_ptr` and `entry` belong to the active VISE session.
        unsafe {
            if restore_focus {
                let returned = ret_fn.is_some_and(|f| f((*host_ptr).ctx, entry) == VISE_OK);
                if !returned {
                    if let Some(f) = set_active {
                        let _ = f((*host_ptr).ctx, entry, 0);
                    }
                }
            } else if let Some(f) = set_active {
                let _ = f((*host_ptr).ctx, entry, 0);
            }
        }
    }
}

fn close_pause_page_now() {
    fov_sync::request_ini_flush_now();
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
    NEED_ICON_RELEASE.store(true, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = PauseAnim::Hidden;
    release_pause_page_to_host(false);
}

fn sync_pause_entry_registration() {
    let want_entry = fov_sync::pause_menu_enabled();
    let is_registered = PAUSE_ENTRY_REGISTERED.load(Ordering::Acquire);
    if want_entry == is_registered
        || (want_entry
            && (!HUD_ACTIVE.load(Ordering::Acquire)
                || PAUSE_ENTRY_UNSUPPORTED.load(Ordering::Acquire)))
    {
        return;
    }
    let Some(lock) = SESSION.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(session) = guard.as_mut() else {
        return;
    };
    if !want_entry {
        if let Some(entry) = session.pause_entry.take() {
            let host = session.host as *const ViseHostHeader;
            if let Some(unreg) = host_ptr::<Option<ViseUnregisterPauseEntryFn>>(host, 192).flatten()
            {
                // SAFETY: `host` and `entry` belong to the active VISE session.
                let _ = unsafe { unreg((*host).ctx, entry) };
            }
        }
        PAUSE_ENTRY_REGISTERED.store(false, Ordering::Release);
        return;
    }
    if session.pause_entry.is_some() || session.hud.is_none() {
        PAUSE_ENTRY_REGISTERED.store(session.pause_entry.is_some(), Ordering::Release);
        return;
    }
    let host = session.host as *const ViseHostHeader;
    let Some(register_pause) = host_ptr::<Option<ViseRegisterPauseEntryFn>>(host, 184).flatten()
    else {
        PAUSE_ENTRY_UNSUPPORTED.store(true, Ordering::Release);
        return;
    };
    let desc = VisePauseEntryDesc {
        size: size_of::<VisePauseEntryDesc>() as u32,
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
    // SAFETY: `host` is the active VISE host table and `desc`/`pause_handle` are valid structs.
    let status = unsafe { register_pause((*host).ctx, &raw const desc, &raw mut pause_handle) };
    if status == VISE_OK && pause_handle.id != 0 {
        session.pause_entry = Some(pause_handle);
        PAUSE_ENTRY_REGISTERED.store(true, Ordering::Release);
    } else if status == VISE_ERR_NOT_SUPPORTED {
        PAUSE_ENTRY_UNSUPPORTED.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    note_hud_seen();
    HUD_SEEN_FOR_INSTALL.store(true, Ordering::Release);
    native_settings::poll_if_active();
    // SAFETY: `draw` is provided by the VISE host for this frame; `DrawView::from_raw` checks
    // `size` before reading any field so ABI 1.4-1.9 hosts never read past their struct.
    let Some(d) = (unsafe { DrawView::from_raw(draw) }) else {
        return;
    };
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        // SAFETY: `d` is a validated VISE draw context for this frame.
        unsafe { draw_and_update_pause_page(&d) };
    }
    if !PAUSE_PAGE_VISIBLE.load(Ordering::Acquire)
        && NEED_ICON_RELEASE.swap(false, Ordering::AcqRel)
        && d.has_canvas()
    {
        // SAFETY: `d` is the active VISE draw context with verified ABI 1.10 canvas callbacks.
        unsafe { button_icons::release_all(d.ctx, d.destroy_canvas()) };
    }
    if update_check::has_pending_vise() {
        // SAFETY: `d` is a valid VISE draw context checked above.
        unsafe {
            tick_and_draw_toast(
                &d,
                update_check::peek_pending_vise(),
                &ToastChannel {
                    state: &VISE_TOAST_STATE,
                    clear: update_check::clear_pending_vise,
                    on_first_show: None,
                    total_s: TOAST_TOTAL_S,
                    owner_key: TOAST_MOD_ID << 32,
                    priority: TOAST_PRIO_VISE,
                },
            );
        }
    }
    if update_check::has_pending_mod() {
        // SAFETY: `d` is a valid VISE draw context checked above.
        unsafe {
            tick_and_draw_toast(
                &d,
                update_check::peek_pending_mod(),
                &ToastChannel {
                    state: &TOAST_STATE,
                    clear: update_check::clear_pending_mod,
                    on_first_show: None,
                    total_s: TOAST_TOTAL_S,
                    owner_key: (TOAST_MOD_ID << 32) | 1,
                    priority: TOAST_PRIO_MOD,
                },
            );
        }
    }
    if feature_alert::has_pending() {
        // SAFETY: `d` is a valid VISE draw context checked above.
        unsafe {
            tick_and_draw_toast(
                &d,
                feature_alert::peek_pending(),
                &ToastChannel {
                    state: &FEATURE_TOAST_STATE,
                    clear: feature_alert::clear_pending,
                    on_first_show: Some(feature_alert::mark_shown),
                    total_s: FEATURE_TOAST_TOTAL_S,
                    owner_key: (TOAST_MOD_ID << 32) | 2,
                    priority: TOAST_PRIO_FEATURE,
                },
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
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 7,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    ctx.args[0] = title_c.as_ptr() as u64;
    ctx.args[1] = body_c.as_ptr() as u64;
    ctx.args[2] = u64::from(seconds.to_bits());
    // SAFETY: `host` is the active VISE host table and `title_c`/`body_c` stay alive across `invoke`.
    let status = unsafe { invoke((*host).ctx, VISE_SHOW_HINT_HASH, &raw mut ctx) };
    status == VISE_OK && ctx.return_count >= 1 && (ctx.returns[0] as u32) != 0
}

fn maybe_show_update_hint(dt: f64) {
    if HUD_ACTIVE.load(Ordering::Acquire) || !update_check::has_pending() {
        return;
    }
    let should_try = {
        let mut st = HINT_STATE.lock().unwrap_or_else(PoisonError::into_inner);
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
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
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
    // SAFETY: `host` and `invoke` come from the active VISE session.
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
        .unwrap_or_else(PoisonError::into_inner)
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

fn poll_game_language(now_ms: u64) {
    let interval = if crate::lang::detected().is_some() {
        LANG_POLL_INTERVAL_MS
    } else {
        LANG_RETRY_INTERVAL_MS
    };
    let last = LAST_LANG_POLL_MS.load(Ordering::Relaxed);
    if last != 0 && now_ms.saturating_sub(last) < interval {
        return;
    }
    LAST_LANG_POLL_MS.store(now_ms, Ordering::Relaxed);
    let host_addr = CACHED_HOST.load(Ordering::Acquire);
    let invoke_addr = CACHED_INVOKE_NATIVE.load(Ordering::Acquire);
    if host_addr == 0 || invoke_addr == 0 {
        return;
    }
    let host = host_addr as *const ViseHostHeader;
    // SAFETY: `invoke_addr` was stored directly from a valid `ViseInvokeNativeFn` in `vise_plugin_init`.
    let invoke = unsafe { std::mem::transmute::<usize, ViseInvokeNativeFn>(invoke_addr) };
    let mut call = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 0,
        return_count: 1,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    // SAFETY: `host` and `invoke` belong to the active VISE session on the script tick thread.
    let status = unsafe {
        invoke(
            (*host).ctx,
            crate::lang::GET_CURRENT_LANGUAGE_HASH,
            &raw mut call,
        )
    };
    if status != VISE_OK || call.return_count < 1 {
        return;
    }
    let raw = call.returns[0] as u32;
    let prev_raw = LAST_RAW_LANG_ID.swap(raw, Ordering::Relaxed);
    if let Some(detected) = crate::lang::from_native_id(raw) {
        let prev_lang = crate::lang::detected();
        crate::lang::set_detected(detected);
        if prev_lang != Some(detected) {
            emit_log(
                Some(host_addr),
                VISE_LOG_INFO,
                &format!("NativeFirstPerson: game language is {}", detected.code()),
            );
        }
    } else if prev_raw != raw {
        emit_log(
            Some(host_addr),
            VISE_LOG_WARN,
            &format!("NativeFirstPerson: unrecognized game language id {raw:#x}"),
        );
    }
}

fn update_vehicle_state() {
    let host_addr = CACHED_HOST.load(Ordering::Acquire);
    let invoke_addr = CACHED_INVOKE_NATIVE.load(Ordering::Acquire);
    if host_addr == 0 || invoke_addr == 0 {
        return;
    }
    let host = host_addr as *const ViseHostHeader;
    // SAFETY: `invoke_addr` was stored directly from a valid `ViseInvokeNativeFn` in `vise_plugin_init`.
    let invoke = unsafe { std::mem::transmute::<usize, ViseInvokeNativeFn>(invoke_addr) };
    let mut ped_ctx = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 0,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    // SAFETY: `host` and `invoke` come from the active VISE session.
    let ped_status = unsafe { invoke((*host).ctx, NATIVE_PLAYER_PED_ID, &raw mut ped_ctx) };
    if ped_status != VISE_OK || ped_ctx.return_count < 2 {
        return;
    }
    let ped_lo = ped_ctx.returns[0];
    let ped_hi = ped_ctx.returns[1];
    if (ped_lo | ped_hi) == 0 {
        crate::fov::clear_player_in_vehicle();
        return;
    }
    let mut veh_ctx = ViseNativeCtx {
        size: size_of::<ViseNativeCtx>() as u32,
        arg_count: 5,
        return_count: 0,
        flags: 0,
        args: [0; 32],
        returns: [0; 4],
    };
    veh_ctx.args[0] = ped_lo;
    veh_ctx.args[1] = ped_hi;
    // SAFETY: `host` and `invoke` come from the active VISE session.
    let veh_status = unsafe { invoke((*host).ctx, NATIVE_IS_PED_IN_ANY_VEHICLE, &raw mut veh_ctx) };
    if veh_status == VISE_OK && veh_ctx.return_count >= 1 {
        let in_vehicle = (veh_ctx.returns[0] & 0xFF) != 0;
        crate::fov::set_player_in_vehicle(in_vehicle);
    }
}

/// Ensures the RAGE script VM has initialized before patching camera call sites so a fallback
/// watchdog tick during early DX12 startup cannot race host pre-`main` byte assertions.
fn script_vm_ready_for_install(
    host: *const ViseHostHeader,
    invoke_native: Option<ViseInvokeNativeFn>,
) -> bool {
    const FALLBACK_TICKS_AFTER_HUD: u32 = 30;
    if let Some(invoke_fn) = invoke_native {
        let mut ped_ctx = ViseNativeCtx {
            size: size_of::<ViseNativeCtx>() as u32,
            arg_count: 0,
            return_count: 2,
            flags: 0,
            args: [0; 32],
            returns: [0; 4],
        };
        // SAFETY: `host` and `invoke_fn` belong to the active VISE session.
        let status = unsafe { invoke_fn((*host).ctx, NATIVE_PLAYER_PED_ID, &raw mut ped_ctx) };
        return status == VISE_OK;
    }
    if !HUD_SEEN_FOR_INSTALL.load(Ordering::Acquire) {
        return false;
    }
    let ticks = TICKS_AFTER_HUD_FOR_INSTALL
        .fetch_add(1, Ordering::Relaxed)
        .saturating_add(1);
    ticks >= FALLBACK_TICKS_AFTER_HUD
}

unsafe extern "C" fn on_tick(_user: *mut c_void, dt: f64) {
    let now_ms = monotonic_ms();
    LAST_TICK_MS.store(now_ms, Ordering::Relaxed);
    native_settings::on_tick_resumed();
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        close_pause_page_now();
    }
    crate::fov::drain_pending_logs();
    feature_alert::flush_pending_seen();
    sync_pause_entry_registration();
    maybe_show_update_hint(dt);
    poll_game_language(now_ms);

    if crate::INSTALLED.load(Ordering::Acquire) {
        if fov_sync::fov_varies_by_vehicle() {
            update_vehicle_state();
        } else {
            crate::fov::clear_player_in_vehicle();
        }
        return;
    }
    if INSTALL_FAILED.load(Ordering::Acquire) {
        return;
    }
    let (host, invoke_native, base_from_vise, image_size) = {
        let guard = SESSION
            .get()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
        let Some(session) = guard.as_ref().and_then(|g| g.as_ref()) else {
            return;
        };
        let host_ptr = session.host as *const ViseHostHeader;
        let mut base = 0usize;
        let mut img_size = 0usize;
        if let Some(ti) = session.target_image {
            // SAFETY: `ViseTargetImageInfo` is a plain C ABI POD struct; `host_ptr` is active.
            unsafe {
                let mut info: ViseTargetImageInfo = std::mem::zeroed();
                info.size = size_of::<ViseTargetImageInfo>() as u32;
                if ti((*host_ptr).ctx, &raw mut info) == VISE_OK && info.base_address != 0 {
                    base = info.base_address as usize;
                    img_size = info.image_size as usize;
                }
            }
        }
        (host_ptr, session.invoke_native, base, img_size)
    };
    if !script_vm_ready_for_install(host, invoke_native) {
        return;
    }
    let (base, from_vise) = if base_from_vise != 0 {
        (base_from_vise, true)
    } else {
        let last_scan = LAST_BASE_SCAN_MS.load(Ordering::Relaxed);
        if last_scan != 0 && now_ms.saturating_sub(last_scan) < 1_000 {
            return;
        }
        LAST_BASE_SCAN_MS.store(now_ms, Ordering::Relaxed);
        // SAFETY: `find_title_base` scans mapped memory regions in the current process.
        let Some(b) = (unsafe { hooks::find_title_base() }) else {
            return;
        };
        (b, false)
    };
    try_install_with_base(base, image_size, from_vise, Some(host as usize));
}

unsafe fn register_optional_callbacks(
    host: *const ViseHostHeader,
) -> (Option<ViseHandle>, Option<ViseHandle>) {
    let mut hud = None;
    if let Some(register_hud) = host_ptr::<Option<ViseRegisterHudFn>>(host, 152).flatten() {
        let mut hud_handle = ViseHandle {
            id: 0,
            generation: 0,
        };
        // SAFETY: `host` is valid for ABI 1.x and `hud_handle` is a valid stack output.
        if unsafe {
            register_hud(
                (*host).ctx,
                on_hud,
                std::ptr::null_mut(),
                &raw mut hud_handle,
            )
        } == VISE_OK
            && hud_handle.id != 0
        {
            HUD_ACTIVE.store(true, Ordering::Release);
            hud = Some(hud_handle);
        }
    }

    let mut key = None;
    if let Some(register_key) = host_ptr::<Option<ViseRegisterKeyFn>>(host, 168).flatten() {
        let mut key_handle = ViseHandle {
            id: 0,
            generation: 0,
        };
        // SAFETY: `host` is valid for ABI 1.x and `key_handle` is a valid stack output.
        if unsafe {
            register_key(
                (*host).ctx,
                on_key,
                std::ptr::null_mut(),
                &raw mut key_handle,
            )
        } == VISE_OK
            && key_handle.id != 0
        {
            key = Some(key_handle);
        }
    }

    (hud, key)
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
    // SAFETY: `host` is non-null and validated by the caller contract.
    let (abi_major, abi_minor) = unsafe { ((*host).abi_major, (*host).abi_minor) };
    if abi_major != VISE_ABI_MAJOR {
        return VISE_ERR_ABI_MISMATCH;
    }
    let Some(_log_fn) = host_ptr::<Option<ViseLogFn>>(host, 16).flatten() else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(register_tick) = host_ptr::<Option<ViseRegisterTickFn>>(host, 24).flatten() else {
        return VISE_ERR_INVALID_ARG;
    };
    let Some(_unregister_tick) = host_ptr::<Option<ViseUnregisterTickFn>>(host, 32).flatten()
    else {
        return VISE_ERR_INVALID_ARG;
    };

    // SAFETY: `host` is a valid VISE host table pointer for this init call.
    crate::set_host_info(unsafe { crate::vise_abi::query_host_info(host) });
    crate::ensure_runtime_init();

    let lock = SESSION.get_or_init(|| Mutex::new(None));
    if lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
    {
        return VISE_ERR_ALREADY_REGISTERED;
    }

    let mut tick = ViseHandle {
        id: 0,
        generation: 0,
    };
    // SAFETY: `host` is valid for ABI 1.x and `tick` is a valid stack output.
    if unsafe { register_tick((*host).ctx, on_tick, std::ptr::null_mut(), &raw mut tick) }
        != VISE_OK
    {
        return VISE_ERR_NOT_SUPPORTED;
    }

    let invoke_native = host_ptr::<Option<ViseInvokeNativeFn>>(host, 64).flatten();
    let target_image = host_ptr::<Option<ViseTargetImageFn>>(host, 96).flatten();
    let set_pause_page_active = host_ptr::<Option<ViseSetPausePageActiveFn>>(host, 200).flatten();
    let return_to_pause_entry = host_ptr::<Option<ViseReturnToPauseEntryFn>>(host, 208).flatten();
    HOST_ABI_MINOR.store(abi_minor, Ordering::Relaxed);
    CACHED_HOST.store(host as usize, Ordering::Release);
    CACHED_INVOKE_NATIVE.store(invoke_native.map_or(0, |f| f as usize), Ordering::Release);
    PAUSE_ENTRY_REGISTERED.store(false, Ordering::Release);
    PAUSE_ENTRY_UNSUPPORTED.store(false, Ordering::Release);
    INSTALL_FAILED.store(false, Ordering::Release);
    INSTALL_RETRIES.store(0, Ordering::Release);
    LAST_BASE_SCAN_MS.store(0, Ordering::Release);
    HUD_SEEN_FOR_INSTALL.store(false, Ordering::Release);
    TICKS_AFTER_HUD_FOR_INSTALL.store(0, Ordering::Release);
    // SAFETY: `host` is a valid VISE host table pointer for ABI 1.x.
    let (hud, key) = unsafe { register_optional_callbacks(host) };
    let pause_entry = None;

    // SAFETY: `info` and `host` are valid pointers supplied by the VISE host.
    unsafe {
        (*info).size = size_of::<VisePluginInfo>() as u32;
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

    *lock.lock().unwrap_or_else(PoisonError::into_inner) = Some(HostSession {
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

/// Prefix of `vise::core::ViseUiDrawBridge` (`vise_core_get_ui_bridge`) up through `destroy_canvas`.
#[repr(C)]
struct ViseUiDrawBridgePrefix {
    size: u32,
    ctx: *mut c_void,
    _fns_before_canvas: [*const c_void; 20],
    create_canvas: *const c_void,
    update_canvas: *const c_void,
    draw_canvas: *const c_void,
    destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

type ViseCoreGetUiBridgeFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;

/// Releases any live VISE canvas slots during `vise_plugin_shutdown` before unregistering `on_hud`
/// so `.vise-hot` reloads never leak global overlay canvas slots.
fn release_cached_icons_via_ui_bridge() {
    const VISE_CORE_W: &[u16] = &[
        b'v' as u16,
        b'i' as u16,
        b's' as u16,
        b'e' as u16,
        b'_' as u16,
        b'c' as u16,
        b'o' as u16,
        b'r' as u16,
        b'e' as u16,
        b'.' as u16,
        b'd' as u16,
        b'l' as u16,
        b'l' as u16,
        0,
    ];
    // SAFETY: queries an already-loaded `vise_core.dll` module without loading new DLLs,
    // resolves `vise_core_get_ui_bridge`, and validates the returned struct size before calling
    // `destroy_canvas`.
    unsafe {
        let h = GetModuleHandleW(VISE_CORE_W.as_ptr());
        if h.is_null() {
            return;
        }
        let Some(raw_fn) = GetProcAddress(h, c"vise_core_get_ui_bridge".as_ptr().cast()) else {
            return;
        };
        let get_bridge: ViseCoreGetUiBridgeFn = std::mem::transmute(raw_fn);
        let mut bridge: ViseUiDrawBridgePrefix = std::mem::zeroed();
        let req_size = size_of::<ViseUiDrawBridgePrefix>() as u32;
        if get_bridge((&raw mut bridge).cast::<c_void>(), req_size) == 0 {
            return;
        }
        let need_size = std::mem::offset_of!(ViseUiDrawBridgePrefix, destroy_canvas)
            + size_of::<Option<button_icons::DestroyCanvasFn>>();
        if (bridge.size as usize) >= need_size && bridge.destroy_canvas.is_some() {
            button_icons::release_all(bridge.ctx, bridge.destroy_canvas);
        }
    }
}

/// Unregisters all VISE callbacks first, restores committed code patches, and tears down
/// background workers cleanly.
///
/// # Safety
/// `host` must be the valid VISE host header pointer passed to [`vise_plugin_init`].
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(host: *const ViseHostHeader) {
    let Some(lock) = SESSION.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(session) = guard.take() else {
        return;
    };
    if session.host != host as usize {
        *guard = Some(session);
        return;
    }
    drop(guard);

    let was_page_visible = PAUSE_PAGE_VISIBLE.swap(false, Ordering::AcqRel);
    PAUSE_PAGE_OPEN.store(false, Ordering::Release);
    NEED_ICON_RELEASE.store(false, Ordering::Release);
    native_settings::shutdown();
    release_cached_icons_via_ui_bridge();

    // 1. Unregister all host callbacks before tearing down internal state or restoring hooks.
    // SAFETY: `host` matches the active session pointer recorded during `vise_plugin_init`.
    unsafe {
        if let Some(pause_handle) = session.pause_entry {
            if was_page_visible {
                if let Some(set_active) = session.set_pause_page_active {
                    let _ = set_active((*host).ctx, pause_handle, 0);
                }
            }
            if let Some(unreg_pause) =
                host_ptr::<Option<ViseUnregisterPauseEntryFn>>(host, 192).flatten()
            {
                let _ = unreg_pause((*host).ctx, pause_handle);
            }
        }
        if let Some(key_handle) = session.key {
            if let Some(unreg_key) = host_ptr::<Option<ViseUnregisterKeyFn>>(host, 176).flatten() {
                let _ = unreg_key((*host).ctx, key_handle);
            }
        }
        if let Some(hud_handle) = session.hud {
            HUD_ACTIVE.store(false, Ordering::Release);
            if let Some(unreg_hud) = host_ptr::<Option<ViseUnregisterHudFn>>(host, 160).flatten() {
                let _ = unreg_hud((*host).ctx, hud_handle);
            }
        }
        if let Some(unreg) = host_ptr::<Option<ViseUnregisterTickFn>>(host, 32).flatten() {
            let _ = unreg((*host).ctx, session.tick);
        }
    }

    // 2. Restore patched game bytes so hot-reload can cleanly re-install hooks (module stays pinned).
    crate::callhook::restore_all_committed_patches();
    crate::fov::reset_base();
    crate::fov::clear_player_in_vehicle();
    crate::firstperson::reset_runtime_flags();
    crate::INSTALLED.store(false, Ordering::Release);
    INSTALL_FAILED.store(false, Ordering::Release);
    INSTALL_RETRIES.store(0, Ordering::Release);

    // 3. Flush and stop background threads and shared handles.
    CACHED_HOST.store(0, Ordering::Release);
    CACHED_INVOKE_NATIVE.store(0, Ordering::Release);
    LAST_LANG_POLL_MS.store(0, Ordering::Release);
    LAST_RAW_LANG_ID.store(0, Ordering::Release);
    PAUSE_ENTRY_REGISTERED.store(false, Ordering::Release);
    PAUSE_ENTRY_UNSUPPORTED.store(false, Ordering::Release);
    INPUT_DEVICE_INIT.store(false, Ordering::Release);
    LAST_TICK_MS.store(0, Ordering::Release);
    HUD_SEEN_FOR_INSTALL.store(false, Ordering::Release);
    TICKS_AFTER_HUD_FOR_INSTALL.store(0, Ordering::Release);
    *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = PauseAnim::Hidden;
    fov_sync::stop_ini_writer();
    feature_alert::flush_pending_seen();
    crate::sony_hid::stop();
    crate::game_input::stop(true);
    update_check::shutdown();
    crate::set_host_info(None);
    clear_toast_state_on_shutdown(&TOAST_STATE);
    clear_toast_state_on_shutdown(&VISE_TOAST_STATE);
    clear_toast_state_on_shutdown(&FEATURE_TOAST_STATE);
    close_toast_board();
    // SAFETY: `host` is still valid for logging during `vise_plugin_shutdown`.
    unsafe { vise_log(host, VISE_LOG_INFO, "NativeFirstPerson: shutdown") };
}
