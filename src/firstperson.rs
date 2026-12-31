//! View-state camera toggle hooks for supported title build 1.0.2.1.
//! Integrates native 1P/3P camera prompts (`0x5596_A781`) and suppresses camera blink post-FX
//! while coexisting cleanly with external camera-selector detours.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::callhook::{self, CommittedPatch, HookError, PreparedRedirect, Regs};
use crate::hooks::{ptr_ok, rel32_call_target, rva_in_image, NativeFirstPersonHooks};

const THIRD_PERSON: u32 = 0;
const FIRST_PERSON: u32 = 2;
const DEFAULT_TP_DIST: u32 = 2;
const NATIVE_FP_PROMPT_HASH: u32 = 0x5596_A781;
const FP_BLINK_LAYER: u32 = 0x11;
const PROMPT_FIRED_COUNT_AT: usize = 0xE94;
const PROMPT_FIRED_LIST_AT: usize = 0xE98;
const GP_META_AT: usize = 0x270;
const GP_META_FP_BLINK_AT: usize = 0x190;
const GP_FP_ACTIVE_AT: usize = 0xBEC;
const GP_SWITCHED_TO_TP_AT: usize = 0xBF1;
const GP_SWITCHED_TO_FP_AT: usize = 0xBF2;

const PATCH_AT: [u8; 5] = [0xB8, 0x98, 0x01, 0x00, 0x00];
const PATCH_TO: [u8; 5] = [0xB8, 0x01, 0x00, 0x00, 0x00];
const VS_CALL_SLOTS: usize = 8;
const EXT_CAM_SELECTOR_RVA: usize = 0x0083_17A0;

struct ViewStateRuntime {
    layout: crate::hooks::ViewStateLayout,
    expected_ret: u64,
    after_stub: usize,
    set_view_mode: usize,
    get_pref_dist: usize,
    apply_dist_mode: usize,
    update_presets: usize,
    register_prompt: usize,
    prompt_fired: usize,
    prompt_mgr: usize,
    dominant_director: usize,
    gameplay_director: usize,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static ON: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);
static EXT_FP_TICKS: AtomicU8 = AtomicU8::new(0);
static EXT_FP_ACTIVE: AtomicBool = AtomicBool::new(false);
static LOGGED_EXT_CAM_DETOUR: AtomicBool = AtomicBool::new(false);
static VS_RT: OnceLock<ViewStateRuntime> = OnceLock::new();

thread_local! {
    /// Fixed-capacity stack of `(caller_rsp, orig_ret, view_state_ptr)` matched by `caller_rsp`
    /// on return so camera-thread hooks perform zero heap allocations and tolerate stack unwinds.
    static VS_CALLS: Cell<[(u64, u64, u64); VS_CALL_SLOTS]> =
        const { Cell::new([(0, 0, 0); VS_CALL_SLOTS]) };
    static VS_DEPTH: Cell<usize> = const { Cell::new(0) };
}

fn push_call_frame(
    slots: &mut [(u64, u64, u64); VS_CALL_SLOTS],
    depth: &mut usize,
    caller_rsp: u64,
    ret: u64,
    vs: u64,
) -> bool {
    if *depth >= VS_CALL_SLOTS {
        return false;
    }
    slots[*depth] = (caller_rsp, ret, vs);
    *depth += 1;
    true
}

fn pop_matching_call(
    slots: &mut [(u64, u64, u64); VS_CALL_SLOTS],
    depth: &mut usize,
    slot_rsp: u64,
) -> Option<(u64, u64)> {
    let mut i = *depth;
    while i > 0 {
        i -= 1;
        if slots[i].0 == slot_rsp {
            let (_, ret, vs) = slots[i];
            *depth = i;
            return Some((ret, vs));
        }
    }
    None
}

struct ViewStateOps {
    set_view_mode: unsafe fn(*mut u8, u32),
    get_pref_dist: unsafe fn(*mut u8) -> u32,
    apply_dist_mode: unsafe fn(*mut u8, u32, u32),
    update_presets: unsafe fn(*mut u8),
    is_gameplay_dominant: fn() -> bool,
    native_fp_pressed: fn() -> bool,
}

fn title_native_fp_pressed() -> bool {
    let Some(rt) = VS_RT.get() else {
        return false;
    };
    // SAFETY: `VS_RT` addresses were verified against the mapped title image before hooks were
    // installed, and every dereferenced engine pointer is bounds-checked with `ptr_ok`.
    unsafe {
        let mgr = (rt.prompt_mgr as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return false;
        }
        let count = (mgr as *const u8)
            .add(PROMPT_FIRED_COUNT_AT)
            .cast::<u32>()
            .read_unaligned();
        let list = (mgr as *const u8)
            .add(PROMPT_FIRED_LIST_AT)
            .cast::<u64>()
            .read_unaligned();
        if count == 0 || !ptr_ok(list) {
            return false;
        }
        let f = std::mem::transmute::<usize, extern "C" fn(u32, u64, u32) -> u8>(rt.prompt_fired);
        f(count, list, NATIVE_FP_PROMPT_HASH) != 0
    }
}

fn title_is_gameplay_dominant() -> bool {
    let Some(rt) = VS_RT.get() else {
        return false;
    };
    // SAFETY: `dominant_director` and `gameplay_director` are global pointers in the validated
    // title image.
    unsafe {
        let dom = (rt.dominant_director as *const u64).read_unaligned();
        let gp = (rt.gameplay_director as *const u64).read_unaligned();
        ptr_ok(gp) && dom == gp
    }
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "pure truth-table predicate over independent gameplay camera transition flags"
)]
fn should_suppress_cam_blink(
    layer: u32,
    fx_hash: u32,
    fp_blink_hash: u32,
    gameplay_dominant: bool,
    gp_fp_active: bool,
    entering_third_person: bool,
    entering_first_person: bool,
) -> bool {
    layer == FP_BLINK_LAYER
        && fp_blink_hash != 0
        && fx_hash == fp_blink_hash
        && gameplay_dominant
        && gp_fp_active
        && !entering_third_person
        && !entering_first_person
}

unsafe extern "C" fn cam_postfx_start_entered(regs: *mut Regs) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: call-hook thunk passes a valid pointer to saved registers on the active stack.
    let regs = unsafe { &mut *regs };
    let layer = regs.rdx as u32;
    if layer != FP_BLINK_LAYER {
        return;
    }
    let Some(rt) = VS_RT.get() else {
        return;
    };
    // SAFETY: reads camera director metadata from the prechecked title globals after `ptr_ok`.
    let suppress = unsafe {
        let gp = (rt.gameplay_director as *const u64).read_unaligned();
        if !ptr_ok(gp) {
            return;
        }
        let p = gp as *const u8;
        let meta = p.add(GP_META_AT).cast::<u64>().read_unaligned();
        if !ptr_ok(meta) {
            return;
        }
        let fp_blink_hash = (meta as *const u8)
            .add(GP_META_FP_BLINK_AT)
            .cast::<u32>()
            .read_unaligned();
        should_suppress_cam_blink(
            layer,
            regs.rcx as u32,
            fp_blink_hash,
            title_is_gameplay_dominant(),
            p.add(GP_FP_ACTIVE_AT).read() != 0,
            p.add(GP_SWITCHED_TO_TP_AT).read() != 0,
            p.add(GP_SWITCHED_TO_FP_AT).read() != 0,
        )
    };
    if suppress {
        regs.rcx = 0;
    }
}

unsafe fn title_set_view_mode(vs: *mut u8, mode: u32) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.set_view_mode` is the prechecked title method and `vs` is a live view_state.
        unsafe {
            std::mem::transmute::<usize, extern "C" fn(*mut u8, u32)>(rt.set_view_mode)(vs, mode);
        }
    }
}

unsafe fn title_get_pref_dist(vs: *mut u8) -> u32 {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.get_pref_dist` is the prechecked title method and `vs` is a live view_state.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8) -> u32>(rt.get_pref_dist)(vs) }
    } else {
        DEFAULT_TP_DIST
    }
}

unsafe fn title_apply_dist_mode(vs: *mut u8, dist: u32, fallback_ac: u32) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.apply_dist_mode` is the prechecked title method and `vs` is a live view_state.
        unsafe {
            std::mem::transmute::<usize, extern "C" fn(*mut u8, u32, u32)>(rt.apply_dist_mode)(
                vs,
                dist,
                fallback_ac,
            );
        }
    }
}

unsafe fn title_update_presets(vs: *mut u8) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.update_presets` is the prechecked title method and `vs` is a live view_state.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8)>(rt.update_presets)(vs) };
    }
}

const TITLE_VIEW_STATE_OPS: ViewStateOps = ViewStateOps {
    set_view_mode: title_set_view_mode,
    get_pref_dist: title_get_pref_dist,
    apply_dist_mode: title_apply_dist_mode,
    update_presets: title_update_presets,
    is_gameplay_dominant: title_is_gameplay_dominant,
    native_fp_pressed: title_native_fp_pressed,
};

struct ViewStateFlags<'a> {
    on: &'a AtomicBool,
    applied: &'a AtomicBool,
    ext_fp_ticks: &'a AtomicU8,
    ext_fp_active: &'a AtomicBool,
}

fn update_external_fp_override(
    gameplay_dominant: bool,
    director_override: u8,
    mode: u32,
    flags: &ViewStateFlags<'_>,
) {
    let user_enabled = flags.on.load(Ordering::Acquire);
    let applied = flags.applied.load(Ordering::Relaxed);
    if gameplay_dominant
        && director_override == 0
        && !user_enabled
        && !applied
        && mode == FIRST_PERSON
    {
        let ticks = flags
            .ext_fp_ticks
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        if ticks >= 2 {
            flags.ext_fp_active.store(true, Ordering::Release);
        }
    } else {
        flags.ext_fp_ticks.store(0, Ordering::Relaxed);
        if mode != FIRST_PERSON {
            flags.ext_fp_active.store(false, Ordering::Release);
        }
    }
}

unsafe fn step_view_state(
    vs: *mut u8,
    layout: &crate::hooks::ViewStateLayout,
    ops: &ViewStateOps,
    flags: &ViewStateFlags<'_>,
) {
    // SAFETY: caller passes a valid `view_state` object pointer matching `layout` on the game
    // camera thread (or a mock buffer of size >= 0x100 in unit tests).
    unsafe {
        let mode = vs.add(layout.mode_at).cast::<u32>().read_unaligned();
        let override_target = vs
            .add(layout.override_target_at)
            .cast::<i32>()
            .read_unaligned();
        let suppress_frame = vs.add(layout.suppress_frame_at).read();
        let suspended_fp_ptr = vs.add(layout.suspended_fp_at);
        let override_active = vs.add(layout.override_active_at).read();
        let pref_tp_ptr = vs.add(layout.pref_tp_at);
        let ped_forbids_fp = vs.add(layout.ped_forbids_fp_at).read();
        let user_toggled_ptr = vs.add(layout.user_toggled_at);
        let use_pref_dist = vs.add(layout.use_pref_dist_at).read();
        let director_override = vs.add(layout.director_override_at).read();

        let ext_suppress = {
            let owner = vs
                .add(layout.suppress_owner_at)
                .cast::<u64>()
                .read_unaligned();
            let flag_ptr = vs
                .add(layout.suppress_flag_ptr_at)
                .cast::<u64>()
                .read_unaligned();
            owner != 0 && ptr_ok(flag_ptr) && (flag_ptr as *const u8).read_unaligned() != 0
        };

        let suspended_fp = suspended_fp_ptr.read();
        let gameplay_dominant = (ops.is_gameplay_dominant)();
        update_external_fp_override(gameplay_dominant, director_override, mode, flags);

        let blocked_for_entry = suppress_frame != 0
            || ped_forbids_fp != 0
            || (override_active != 0 && override_target == THIRD_PERSON as i32);
        let suppressed =
            blocked_for_entry || suspended_fp != 0 || director_override != 0 || ext_suppress;

        // Mirror `view_state::Update`'s native prompt guards before syncing option state,
        // then let the title's own prompt handler apply the toggle right below.
        if (ops.native_fp_pressed)() {
            if gameplay_dominant && director_override == 0 {
                if flags.ext_fp_active.load(Ordering::Acquire) {
                    flags.on.store(mode == FIRST_PERSON, Ordering::Release);
                    flags.applied.store(mode == FIRST_PERSON, Ordering::Relaxed);
                    flags.ext_fp_active.store(false, Ordering::Release);
                    flags.ext_fp_ticks.store(0, Ordering::Relaxed);
                } else if mode == FIRST_PERSON {
                    flags.on.store(false, Ordering::Release);
                    flags.applied.store(false, Ordering::Relaxed);
                } else if !suppressed {
                    flags.on.store(true, Ordering::Release);
                    flags.applied.store(true, Ordering::Relaxed);
                }
            }
            return;
        }

        if flags.on.load(Ordering::Acquire) {
            let applied = flags.applied.load(Ordering::Relaxed);
            if gameplay_dominant && !suppressed && (!applied || mode == THIRD_PERSON) {
                (ops.set_view_mode)(vs, FIRST_PERSON);
                user_toggled_ptr.write(1);
                pref_tp_ptr.write(0);
                (ops.update_presets)(vs);
                flags.applied.store(true, Ordering::Relaxed);
            }
            return;
        }

        if !flags.applied.load(Ordering::Relaxed) {
            return;
        }
        if flags.ext_fp_active.load(Ordering::Acquire) {
            flags.applied.store(false, Ordering::Relaxed);
            return;
        }

        suspended_fp_ptr.write(0);
        if !gameplay_dominant || director_override != 0 {
            return;
        }

        flags.applied.store(false, Ordering::Relaxed);
        (ops.set_view_mode)(vs, THIRD_PERSON);
        if use_pref_dist != 0 {
            let dist = (ops.get_pref_dist)(vs);
            (ops.apply_dist_mode)(vs, if dist == 0 { DEFAULT_TP_DIST } else { dist }, 1);
        }
        user_toggled_ptr.write(1);
        pref_tp_ptr.write(1);
        (ops.update_presets)(vs);
    }
}

unsafe extern "C" fn view_state_pre_toggle_entered(regs: *mut Regs) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: call-hook thunk passes a valid pointer to saved registers on the active stack.
    let regs = unsafe { &mut *regs };
    let Some(rt) = VS_RT.get() else {
        return;
    };
    if regs.ret != rt.expected_ret || !ptr_ok(regs.rcx) {
        return;
    }
    let caller_rsp = (&raw const regs.ret) as u64;
    let pushed = VS_DEPTH.with(|depth_cell| {
        VS_CALLS.with(|slots_cell| {
            let mut slots = slots_cell.get();
            let mut depth = depth_cell.get();
            let ok = push_call_frame(&mut slots, &mut depth, caller_rsp, regs.ret, regs.rcx);
            if ok {
                slots_cell.set(slots);
                depth_cell.set(depth);
            }
            ok
        })
    });
    if pushed {
        regs.ret = rt.after_stub as u64;
    }
}

/// Resolves the saved return address from `matched` or falls back to `expected_ret` without
/// aborting the host process if the call stack experienced an unexpected unwind.
fn resolve_return_slot(matched: Option<(u64, u64)>, expected_ret: u64) -> (u64, Option<u64>) {
    match matched {
        Some((ret, vs)) => (ret, Some(vs)),
        None => (expected_ret, None),
    }
}

unsafe extern "C" fn view_state_pre_toggle_returned(_rax: u64, slot: *mut u64) {
    let slot_rsp = slot as u64;
    let matched = VS_DEPTH.with(|depth_cell| {
        VS_CALLS.with(|slots_cell| {
            let mut slots = slots_cell.get();
            let mut depth = depth_cell.get();
            let res = pop_matching_call(&mut slots, &mut depth, slot_rsp);
            depth_cell.set(depth);
            res
        })
    });
    let Some(rt) = VS_RT.get() else {
        if let Some((ret, _)) = matched {
            // SAFETY: `after_stub` passes a valid stack slot pointer for the saved return address.
            unsafe { *slot = ret };
        }
        return;
    };
    let (ret, maybe_vs) = resolve_return_slot(matched, rt.expected_ret);
    // SAFETY: `after_stub` passes a valid stack slot pointer for the saved return address.
    unsafe { *slot = ret };
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let Some(vs) = maybe_vs else {
        return;
    };
    let flags = ViewStateFlags {
        on: &ON,
        applied: &APPLIED,
        ext_fp_ticks: &EXT_FP_TICKS,
        ext_fp_active: &EXT_FP_ACTIVE,
    };
    // SAFETY: `vs` was captured from `rcx` on entry to the prechecked `view_state` method.
    unsafe {
        step_view_state(vs as *mut u8, &rt.layout, &TITLE_VIEW_STATE_OPS, &flags);
    }
}

fn should_inject_native_fp_prompt(mgr: u64, existing_hash: u32, ctx: u64) -> bool {
    ptr_ok(mgr) && ptr_ok(ctx) && existing_hash != NATIVE_FP_PROMPT_HASH
}

unsafe extern "C" fn register_prompt_entered(regs: *mut Regs) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let Some(rt) = VS_RT.get() else {
        return;
    };
    // SAFETY: call-hook thunk passes a valid pointer to saved registers on the active stack.
    let r = unsafe { &*regs };
    if !should_inject_native_fp_prompt(r.rcx, r.rdx as u32, r.r8) {
        return;
    }
    // SAFETY: `rt.register_prompt` is the prechecked prompt registration function and `rcx`/`r8`
    // are the caller's live prompt manager and context pointers.
    unsafe {
        std::mem::transmute::<usize, extern "C" fn(u64, u32, u64) -> u64>(rt.register_prompt)(
            r.rcx,
            NATIVE_FP_PROMPT_HASH,
            r.r8,
        );
    }
}

fn log_external_camera_selector_if_present(base: usize, image_size: usize) {
    if !rva_in_image(base, image_size, EXT_CAM_SELECTOR_RVA, 6) {
        return;
    }
    // SAFETY: `rva_in_image` verified 6 committed readable bytes at `base + EXT_CAM_SELECTOR_RVA`.
    let head = unsafe { std::slice::from_raw_parts((base + EXT_CAM_SELECTOR_RVA) as *const u8, 2) };
    if (head[0] == 0xE9 || head == [0xFF, 0x25])
        && !LOGGED_EXT_CAM_DETOUR.swap(true, Ordering::AcqRel)
    {
        crate::log::line(
            "NativeFirstPerson: external camera-selector detour detected at +0x8317a0",
        );
    }
}

/// Live call targets resolved by [`precheck_view_state`] so view-state hooks can chain cleanly
/// over external `call rel32` detours already installed at those sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedViewStateTargets {
    pub pre_toggle: usize,
    pub register_prompt: usize,
    pub cam_postfx: usize,
}

/// Decodes a 5-byte `call rel32` instruction and notes whether it was already redirected away
/// from `expected_target` by an external hook.
fn resolve_call_bytes(
    code: &[u8],
    site: usize,
    site_rva: usize,
    expected_target: usize,
    name: &str,
) -> Result<(usize, bool), String> {
    let Some(target) = rel32_call_target(code, site) else {
        return Err(format!(
            "{name} mismatch at title+{site_rva:#x} (bytes {code:02x?})"
        ));
    };
    Ok((target, target != expected_target))
}

/// Reads and resolves a pre-validated 5-byte `call rel32` site, logging when chaining over an
/// external hook whose target differs from `expected_target_rva`.
///
/// # Safety
/// Caller verified `[base + site_rva, base + site_rva + 5)` is committed and readable.
unsafe fn resolve_view_state_call(
    base: usize,
    site_rva: usize,
    expected_target_rva: usize,
    name: &str,
) -> Result<usize, String> {
    let site = base + site_rva;
    // SAFETY: caller verified `rva_in_image(base, image_size, site_rva, 5)`.
    let code = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    let (target, chained) =
        resolve_call_bytes(code, site, site_rva, base + expected_target_rva, name)?;
    if chained {
        crate::log::line(&format!(
            "NativeFirstPerson: {name} at title+{site_rva:#x} targets {target:#x} (title+{:#x}), chaining over external hook (ref title+{expected_target_rva:#x})",
            target.saturating_sub(base)
        ));
    }
    Ok(target)
}

/// Validates every hook/patch site and global pointer before any title bytes are modified.
///
/// # Safety
/// Mapped title image at `base`.
pub unsafe fn precheck_view_state(
    base: usize,
    image_size: usize,
    p: &NativeFirstPersonHooks,
) -> Result<ResolvedViewStateTargets, String> {
    log_external_camera_selector_if_present(base, image_size);
    let required_ranges = [
        (p.view_state_pre_toggle_call, 5usize),
        (p.native_prompt_allow_patch, PATCH_AT.len()),
        (p.register_prompt_call, 5),
        (p.cam_postfx_start_call, 5),
        (p.prompt_mgr, 8),
        (p.dominant_director, 8),
        (p.gameplay_director, 8),
        (p.prompt_fired, 1),
        (p.set_view_mode, 1),
        (p.get_pref_dist, 1),
        (p.apply_dist_mode, 1),
        (p.update_presets, 1),
    ];
    for (rva, len) in required_ranges {
        if !rva_in_image(base, image_size, rva, len) {
            return Err(format!("title+{rva:#x} ({len}B) outside readable image"));
        }
    }
    // SAFETY: `required_ranges` verified 5 readable bytes at `view_state_pre_toggle_call`.
    let pre_toggle = unsafe {
        resolve_view_state_call(
            base,
            p.view_state_pre_toggle_call,
            p.view_state_pre_toggle_target,
            "view_state_pre_toggle_call",
        )?
    };
    let patch_site = base + p.native_prompt_allow_patch;
    // SAFETY: `rva_in_image` verified `patch_site` is committed and readable.
    let found = unsafe { std::slice::from_raw_parts(patch_site as *const u8, PATCH_AT.len()) };
    if found != PATCH_AT && found != PATCH_TO {
        return Err(format!(
            "native_prompt_allow_patch mismatch at title+{:#x}: {found:02x?}",
            p.native_prompt_allow_patch
        ));
    }
    // SAFETY: `required_ranges` verified 5 readable bytes at `register_prompt_call`.
    let register_prompt = unsafe {
        resolve_view_state_call(
            base,
            p.register_prompt_call,
            p.register_prompt_target,
            "register_prompt_call",
        )?
    };
    // SAFETY: `required_ranges` verified 5 readable bytes at `cam_postfx_start_call`.
    let cam_postfx = unsafe {
        resolve_view_state_call(
            base,
            p.cam_postfx_start_call,
            p.cam_postfx_start_target,
            "cam_postfx_start_call",
        )?
    };
    Ok(ResolvedViewStateTargets {
        pre_toggle,
        register_prompt,
        cam_postfx,
    })
}

/// Pre-allocated view-state hook thunks ready to commit atomically inside thread suspension.
pub struct PreparedViewState {
    pre_toggle: PreparedRedirect,
    register_prompt: PreparedRedirect,
    cam_postfx: PreparedRedirect,
    patch_site: usize,
    need_byte_patch: bool,
}

impl PreparedViewState {
    pub fn guarded_sites(&self) -> [(usize, usize); 4] {
        [
            (self.pre_toggle.site(), 5),
            (self.patch_site, PATCH_AT.len()),
            (self.register_prompt.site(), 5),
            (self.cam_postfx.site(), 5),
        ]
    }
}

/// Allocates the return stub and all redirect thunks before pausing other threads.
///
/// # Safety
/// Mapped title image at `base` previously validated by [`precheck_view_state`].
pub unsafe fn prepare_view_state_patches(
    base: usize,
    p: &NativeFirstPersonHooks,
    targets: ResolvedViewStateTargets,
) -> Result<PreparedViewState, String> {
    let after_stub = callhook::after_stub(view_state_pre_toggle_returned)
        .map_err(|e| format!("after_stub failed: {e}"))?;
    let _ = VS_RT.set(ViewStateRuntime {
        layout: p.view_state_layout,
        expected_ret: (base + p.view_state_pre_toggle_call + 5) as u64,
        after_stub,
        set_view_mode: base + p.set_view_mode,
        get_pref_dist: base + p.get_pref_dist,
        apply_dist_mode: base + p.apply_dist_mode,
        update_presets: base + p.update_presets,
        register_prompt: base + p.register_prompt_target,
        prompt_fired: base + p.prompt_fired,
        prompt_mgr: base + p.prompt_mgr,
        dominant_director: base + p.dominant_director,
        gameplay_director: base + p.gameplay_director,
    });
    // SAFETY: caller validated all three call sites via `precheck_view_state`.
    let pre_toggle = unsafe {
        callhook::prepare_redirect(
            base + p.view_state_pre_toggle_call,
            targets.pre_toggle,
            view_state_pre_toggle_entered,
        )
    }
    .map_err(|e| format!("prepare pre_toggle failed: {e}"))?;
    // SAFETY: caller validated `register_prompt_call` via `precheck_view_state`.
    let register_prompt = unsafe {
        callhook::prepare_redirect(
            base + p.register_prompt_call,
            targets.register_prompt,
            register_prompt_entered,
        )
    }
    .map_err(|e| format!("prepare register_prompt failed: {e}"))?;
    // SAFETY: caller validated `cam_postfx_start_call` via `precheck_view_state`.
    let cam_postfx = unsafe {
        callhook::prepare_redirect(
            base + p.cam_postfx_start_call,
            targets.cam_postfx,
            cam_postfx_start_entered,
        )
    }
    .map_err(|e| format!("prepare cam_postfx failed: {e}"))?;
    let patch_site = base + p.native_prompt_allow_patch;
    // SAFETY: `precheck_view_state` verified `patch_site` is committed and readable.
    let found = unsafe { std::slice::from_raw_parts(patch_site as *const u8, PATCH_AT.len()) };
    Ok(PreparedViewState {
        pre_toggle,
        register_prompt,
        cam_postfx,
        patch_site,
        need_byte_patch: found != PATCH_TO,
    })
}

/// Commits all prepared view-state hooks inside thread suspension with rollback on partial failure.
///
/// # Safety
/// Must be called while all other threads are paused and outside `prepared.guarded_sites()`.
pub unsafe fn commit_view_state_patches(
    prepared: &mut PreparedViewState,
) -> Result<([CommittedPatch; 4], usize), HookError> {
    let empty = CommittedPatch {
        site: 0,
        original: [0; 5],
        patched: [0; 5],
    };
    let mut committed = [empty; 4];
    let mut count = 0usize;

    let rollback = |items: &[CommittedPatch], n: usize| {
        for &p in items[..n].iter().rev() {
            // SAFETY: caller holds thread suspension over all committed patch sites.
            unsafe { callhook::rollback_patch(p) };
        }
    };

    // SAFETY: caller holds thread suspension over all guarded sites.
    let pre = unsafe { callhook::commit_redirect(&mut prepared.pre_toggle) }?;
    committed[count] = pre;
    count += 1;
    if prepared.need_byte_patch {
        // SAFETY: caller holds thread suspension over `prepared.patch_site`.
        match unsafe { callhook::commit_byte_patch(prepared.patch_site, &PATCH_AT, &PATCH_TO) } {
            Ok(p) => {
                committed[count] = p;
                count += 1;
            }
            Err(e) => {
                rollback(&committed, count);
                return Err(e);
            }
        }
    }
    // SAFETY: caller holds thread suspension over `prepared.register_prompt`.
    match unsafe { callhook::commit_redirect(&mut prepared.register_prompt) } {
        Ok(p) => {
            committed[count] = p;
            count += 1;
        }
        Err(e) => {
            rollback(&committed, count);
            return Err(e);
        }
    }
    // SAFETY: caller holds thread suspension over `prepared.cam_postfx`.
    match unsafe { callhook::commit_redirect(&mut prepared.cam_postfx) } {
        Ok(p) => {
            committed[count] = p;
            count += 1;
        }
        Err(e) => {
            rollback(&committed, count);
            return Err(e);
        }
    }
    ACTIVE.store(true, Ordering::Release);
    Ok((committed, count))
}

pub fn reset_runtime_flags() {
    ACTIVE.store(false, Ordering::Release);
    ON.store(false, Ordering::Release);
    APPLIED.store(false, Ordering::Release);
    EXT_FP_TICKS.store(0, Ordering::Release);
    EXT_FP_ACTIVE.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::HOOKS;
    use std::cell::{Cell, RefCell};

    thread_local! {
        static MOCK_DOMINANT: Cell<bool> = const { Cell::new(true) };
        static MOCK_PRESSED: Cell<bool> = const { Cell::new(false) };
        static MOCK_PREF_DIST: Cell<u32> = const { Cell::new(2) };
        static MOCK_SET_CALLS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        static MOCK_DIST_CALLS: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
        static MOCK_PRESET_CALLS: Cell<u32> = const { Cell::new(0) };
    }

    unsafe fn mock_set_view_mode(vs: *mut u8, mode: u32) {
        MOCK_SET_CALLS.with(|c| c.borrow_mut().push(mode));
        // SAFETY: tests allocate a 0x100-byte `vs` buffer covering `mode_at`.
        unsafe {
            vs.add(HOOKS.view_state_layout.mode_at)
                .cast::<u32>()
                .write_unaligned(mode);
        }
    }

    unsafe fn mock_get_pref_dist(_vs: *mut u8) -> u32 {
        MOCK_PREF_DIST.with(Cell::get)
    }

    unsafe fn mock_apply_dist_mode(_vs: *mut u8, dist: u32, fallback_ac: u32) {
        MOCK_DIST_CALLS.with(|c| c.borrow_mut().push((dist, fallback_ac)));
    }

    unsafe fn mock_update_presets(_vs: *mut u8) {
        MOCK_PRESET_CALLS.with(|c| c.set(c.get() + 1));
    }

    fn mock_is_dominant() -> bool {
        MOCK_DOMINANT.with(Cell::get)
    }

    fn mock_native_pressed() -> bool {
        MOCK_PRESSED.with(Cell::get)
    }

    const MOCK_OPS: ViewStateOps = ViewStateOps {
        set_view_mode: mock_set_view_mode,
        get_pref_dist: mock_get_pref_dist,
        apply_dist_mode: mock_apply_dist_mode,
        update_presets: mock_update_presets,
        is_gameplay_dominant: mock_is_dominant,
        native_fp_pressed: mock_native_pressed,
    };

    fn reset_mocks() {
        MOCK_DOMINANT.with(|c| c.set(true));
        MOCK_PRESSED.with(|c| c.set(false));
        MOCK_PREF_DIST.with(|c| c.set(2));
        MOCK_SET_CALLS.with(|c| c.borrow_mut().clear());
        MOCK_DIST_CALLS.with(|c| c.borrow_mut().clear());
        MOCK_PRESET_CALLS.with(|c| c.set(0));
    }

    fn run_mock_step_full(
        vs: &mut [u8; 0x100],
        on_flag: &AtomicBool,
        applied_flag: &AtomicBool,
        ext_fp_ticks: &AtomicU8,
        ext_fp_active: &AtomicBool,
    ) {
        let flags = ViewStateFlags {
            on: on_flag,
            applied: applied_flag,
            ext_fp_ticks,
            ext_fp_active,
        };
        // SAFETY: `vs` is a valid 0x100-byte mock view-state buffer matching `HOOKS.view_state_layout`.
        unsafe {
            step_view_state(vs.as_mut_ptr(), &HOOKS.view_state_layout, &MOCK_OPS, &flags);
        }
    }

    fn run_mock_step(vs: &mut [u8; 0x100], on_flag: &AtomicBool, applied_flag: &AtomicBool) {
        let ext_ticks = AtomicU8::new(0);
        let ext_active = AtomicBool::new(false);
        run_mock_step_full(vs, on_flag, applied_flag, &ext_ticks, &ext_active);
    }

    #[test]
    fn native_prompt_toggle_and_restore_cycle() {
        reset_mocks();
        let mut vs = [0u8; 0x100];
        let on_flag = AtomicBool::new(false);
        let applied_flag = AtomicBool::new(false);

        // User presses native FP prompt in third-person -> marks ON & APPLIED.
        MOCK_PRESSED.with(|c| c.set(true));
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(on_flag.load(Ordering::Acquire));
        assert!(applied_flag.load(Ordering::Acquire));
        assert!(MOCK_SET_CALLS.with(|c| c.borrow().is_empty()));

        // Next tick with prompt no longer pressed and game still in 3P -> forces 1P.
        MOCK_PRESSED.with(|c| c.set(false));
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert_eq!(
            MOCK_SET_CALLS.with(|c| c.borrow().clone()),
            vec![FIRST_PERSON]
        );
        assert_eq!(vs[HOOKS.view_state_layout.user_toggled_at], 1);
        assert_eq!(vs[HOOKS.view_state_layout.pref_tp_at], 0);
        assert_eq!(MOCK_PRESET_CALLS.with(Cell::get), 1);

        // Turn OFF via flag -> restores 3P and applies preferred distance when enabled.
        on_flag.store(false, Ordering::Release);
        vs[HOOKS.view_state_layout.use_pref_dist_at] = 1;
        MOCK_PREF_DIST.with(|c| c.set(0));
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(!applied_flag.load(Ordering::Acquire));
        assert_eq!(
            MOCK_SET_CALLS.with(|c| c.borrow().clone()),
            vec![FIRST_PERSON, THIRD_PERSON]
        );
        assert_eq!(
            MOCK_DIST_CALLS.with(|c| c.borrow().clone()),
            vec![(DEFAULT_TP_DIST, 1)]
        );
        assert_eq!(vs[HOOKS.view_state_layout.pref_tp_at], 1);
    }

    #[test]
    fn suppress_cam_blink_only_when_active_in_gameplay() {
        assert!(should_suppress_cam_blink(
            FP_BLINK_LAYER,
            42,
            42,
            true,
            true,
            false,
            false
        ));
        assert!(!should_suppress_cam_blink(
            FP_BLINK_LAYER,
            42,
            42,
            false,
            true,
            false,
            false
        ));
        assert!(!should_suppress_cam_blink(
            FP_BLINK_LAYER,
            42,
            42,
            true,
            true,
            true,
            false
        ));
        assert!(!should_suppress_cam_blink(
            FP_BLINK_LAYER,
            42,
            42,
            true,
            true,
            false,
            true
        ));
        assert!(!should_suppress_cam_blink(
            0x10, 42, 42, true, true, false, false
        ));
    }

    #[test]
    fn inject_prompt_checks_ptrs_and_skips_duplicate() {
        assert!(should_inject_native_fp_prompt(0x20000, 0x1234, 0x30000));
        assert!(!should_inject_native_fp_prompt(
            0x20000,
            NATIVE_FP_PROMPT_HASH,
            0x30000
        ));
        assert!(!should_inject_native_fp_prompt(0, 0x1234, 0x30000));
    }

    #[test]
    fn step_view_state_respects_director_override_and_suppression() {
        reset_mocks();
        let mut vs = [0u8; 0x100];
        let on_flag = AtomicBool::new(false);
        let applied_flag = AtomicBool::new(false);

        // Prompt pressed while director_override != 0 is ignored.
        vs[HOOKS.view_state_layout.director_override_at] = 1;
        MOCK_PRESSED.with(|c| c.set(true));
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(!on_flag.load(Ordering::Acquire));

        // Prompt pressed while ped_forbids_fp != 0 in 3P is blocked for entry.
        vs[HOOKS.view_state_layout.director_override_at] = 0;
        vs[HOOKS.view_state_layout.ped_forbids_fp_at] = 1;
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(!on_flag.load(Ordering::Acquire));

        // When ON=true but suppressed (e.g. suspended_fp != 0), 1P is not forced mid-suppression.
        MOCK_PRESSED.with(|c| c.set(false));
        vs[HOOKS.view_state_layout.ped_forbids_fp_at] = 0;
        vs[HOOKS.view_state_layout.suspended_fp_at] = 1;
        on_flag.store(true, Ordering::Release);
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(MOCK_SET_CALLS.with(|c| c.borrow().is_empty()));

        // Prompt pressed while not gameplay dominant is ignored (even in 3P).
        on_flag.store(false, Ordering::Release);
        applied_flag.store(false, Ordering::Release);
        vs[HOOKS.view_state_layout.suspended_fp_at] = 0;
        MOCK_DOMINANT.with(|c| c.set(false));
        MOCK_PRESSED.with(|c| c.set(true));
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(!on_flag.load(Ordering::Acquire));

        // Prompt pressed while in FIRST_PERSON toggles OFF cleanly.
        MOCK_DOMINANT.with(|c| c.set(true));
        on_flag.store(true, Ordering::Release);
        applied_flag.store(true, Ordering::Release);
        // SAFETY: `vs` is 0x100 bytes covering `mode_at`.
        unsafe {
            vs.as_mut_ptr()
                .add(HOOKS.view_state_layout.mode_at)
                .cast::<u32>()
                .write_unaligned(FIRST_PERSON);
        }
        run_mock_step(&mut vs, &on_flag, &applied_flag);
        assert!(!on_flag.load(Ordering::Acquire));
        assert!(!applied_flag.load(Ordering::Acquire));
    }

    #[test]
    fn call_frame_stack_recovers_from_unwound_inner_frames() {
        let mut slots = [(0u64, 0u64, 0u64); VS_CALL_SLOTS];
        let mut depth = 0usize;
        assert!(push_call_frame(&mut slots, &mut depth, 0x1000, 0xA, 0x11));
        assert!(push_call_frame(&mut slots, &mut depth, 0x0F00, 0xB, 0x22));
        // Inner frame 0x0F00 unwound via SEH; outer frame 0x1000 still matches and clears stale depth.
        assert_eq!(
            pop_matching_call(&mut slots, &mut depth, 0x1000),
            Some((0xA, 0x11))
        );
        assert_eq!(depth, 0);
        assert_eq!(pop_matching_call(&mut slots, &mut depth, 0x1000), None);
    }

    #[test]
    fn return_slot_falls_back_to_expected_ret_without_aborting() {
        let expected = 0x0001_4422_42BF_u64;
        assert_eq!(
            resolve_return_slot(Some((0x1111, 0x2222)), expected),
            (0x1111, Some(0x2222))
        );
        assert_eq!(resolve_return_slot(None, expected), (expected, None));
    }

    #[test]
    fn external_fp_override_coexists_without_forcing_third_person() {
        reset_mocks();
        let mut vs = [0u8; 0x100];
        let on_flag = AtomicBool::new(false);
        let applied_flag = AtomicBool::new(false);
        let ext_ticks = AtomicU8::new(0);
        let ext_active = AtomicBool::new(false);

        // SAFETY: `vs` is 0x100 bytes covering `mode_at`.
        unsafe {
            vs.as_mut_ptr()
                .add(HOOKS.view_state_layout.mode_at)
                .cast::<u32>()
                .write_unaligned(FIRST_PERSON);
        }

        // Two consecutive ticks in FIRST_PERSON without user_enabled/applied activates EXT_FP_ACTIVE.
        run_mock_step_full(&mut vs, &on_flag, &applied_flag, &ext_ticks, &ext_active);
        assert!(!ext_active.load(Ordering::Acquire));
        run_mock_step_full(&mut vs, &on_flag, &applied_flag, &ext_ticks, &ext_active);
        assert!(ext_active.load(Ordering::Acquire));
        assert!(MOCK_SET_CALLS.with(|c| c.borrow().is_empty()));

        // Even if `applied` is set while `on_flag` is false, external FP is not overwritten with 3P.
        applied_flag.store(true, Ordering::Relaxed);
        run_mock_step_full(&mut vs, &on_flag, &applied_flag, &ext_ticks, &ext_active);
        assert!(MOCK_SET_CALLS.with(|c| c.borrow().is_empty()));
        assert!(!applied_flag.load(Ordering::Acquire));
    }

    #[test]
    fn resolve_call_bytes_accepts_direct_and_chained_calls_and_rejects_non_call() {
        let site = 0x1000_4000usize;
        let expected = 0x1000_5005usize;
        let mut direct = [0xE8, 0, 0, 0, 0];
        direct[1..5].copy_from_slice(&0x1000i32.to_le_bytes());
        assert_eq!(
            resolve_call_bytes(&direct, site, 0x4000, expected, "pre_toggle"),
            Ok((expected, false))
        );

        let mut chained = [0xE8, 0, 0, 0, 0];
        chained[1..5].copy_from_slice(&(-0x2000i32).to_le_bytes());
        assert_eq!(
            resolve_call_bytes(&chained, site, 0x4000, expected, "pre_toggle"),
            Ok((site + 5 - 0x2000, true))
        );

        let jmp = [0xE9, 0x10, 0x20, 0x30, 0x40];
        let err = resolve_call_bytes(&jmp, site, 0x4000, expected, "pre_toggle")
            .err()
            .unwrap_or_default();
        assert!(err.contains("pre_toggle mismatch at title+0x4000"));
        assert!(err.contains("e9, 10, 20, 30, 40"));
    }
}
