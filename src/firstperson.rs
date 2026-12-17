//! Port of larpcity larp first-person (`55d0a172`): `crates/larp-hle/src/firstperson.rs`
//! `install_view_state` + native 1P/3P camera prompt (`0x5596_A781`). Wired from
//! `apps/larp/src/hooks.rs` `first_person` → `larp_hle::firstperson::install_view_state`.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::hooks::NativeFirstPersonHooks;
use larp_loader::callhook::{self, Regs};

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

const SYNC_NONE: u8 = 0;
const SYNC_OFF: u8 = 1;
const SYNC_ON: u8 = 2;

struct ViewStateRuntime {
    layout: crate::hooks::ViewStateLayout,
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

static ON: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);
/// Pending native-prompt toggle (larp `NATIVE_SYNC`; menu sync not used in this ASI).
static NATIVE_SYNC: AtomicU8 = AtomicU8::new(SYNC_NONE);
static VS_RT: OnceLock<ViewStateRuntime> = OnceLock::new();

/// Same as `larp_hle::firstperson::set`.
pub fn set(on: bool) {
    NATIVE_SYNC.store(SYNC_NONE, Ordering::Release);
    ON.store(on, Ordering::Release);
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

thread_local! {
    static VS_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn ptr_ok(addr: u64) -> bool {
    addr >= 0x10000 && addr < 0x0000_7FFF_FFFF_0000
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
    unsafe {
        let mgr = (rt.prompt_mgr as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return false;
        }
        let count = (mgr as *const u8).add(PROMPT_FIRED_COUNT_AT).cast::<u32>().read_unaligned();
        let list = (mgr as *const u8).add(PROMPT_FIRED_LIST_AT).cast::<u64>().read_unaligned();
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
    unsafe {
        let dom = (rt.dominant_director as *const u64).read_unaligned();
        let gp = (rt.gameplay_director as *const u64).read_unaligned();
        gp != 0 && dom == gp
    }
}

fn should_suppress_cam_blink(
    layer: u32,
    fx_hash: u32,
    fp_blink_hash: u32,
    gameplay_dominant: bool,
    gp_fp_active: bool,
    gp_switched_to_tp: bool,
    gp_switched_to_fp: bool,
) -> bool {
    layer == FP_BLINK_LAYER
        && fp_blink_hash != 0
        && fx_hash == fp_blink_hash
        && gameplay_dominant
        && gp_fp_active
        && !gp_switched_to_tp
        && !gp_switched_to_fp
}

unsafe extern "C" fn cam_postfx_start_entered(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let layer = regs.rdx as u32;
    if layer != FP_BLINK_LAYER {
        return;
    }
    let Some(rt) = VS_RT.get() else {
        return;
    };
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
        let fp_blink_hash = (meta as *const u8).add(GP_META_FP_BLINK_AT).cast::<u32>().read_unaligned();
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
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8, u32)>(rt.set_view_mode)(vs, mode) };
    }
}

unsafe fn title_get_pref_dist(vs: *mut u8) -> u32 {
    if let Some(rt) = VS_RT.get() {
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8) -> u32>(rt.get_pref_dist)(vs) }
    } else {
        DEFAULT_TP_DIST
    }
}

unsafe fn title_apply_dist_mode(vs: *mut u8, dist: u32, fallback_ac: u32) {
    if let Some(rt) = VS_RT.get() {
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8, u32, u32)>(rt.apply_dist_mode)(vs, dist, fallback_ac) };
    }
}

unsafe fn title_update_presets(vs: *mut u8) {
    if let Some(rt) = VS_RT.get() {
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8)>(rt.update_presets)(vs) };
    }
}

unsafe fn step_view_state(vs: *mut u8, layout: &crate::hooks::ViewStateLayout, ops: &ViewStateOps) {
    unsafe {
        let mode_ptr = vs.add(layout.mode_at).cast::<u32>();
        let override_target = vs.add(layout.override_target_at).cast::<i32>().read_unaligned();
        let suppress_frame = vs.add(layout.suppress_frame_at).read();
        let suspended_fp_ptr = vs.add(layout.suspended_fp_at);
        let override_active = vs.add(layout.override_active_at).read();
        let pref_tp_ptr = vs.add(layout.pref_tp_at);
        let ped_forbids_fp = vs.add(layout.ped_forbids_fp_at).read();
        let user_toggled_ptr = vs.add(layout.user_toggled_at);
        let use_pref_dist = vs.add(layout.use_pref_dist_at).read();
        let director_override = vs.add(layout.director_override_at).read();

        let ext_suppress = {
            let owner = vs.add(layout.suppress_owner_at).cast::<u64>().read_unaligned();
            let flag_ptr = vs.add(layout.suppress_flag_ptr_at).cast::<u64>().read_unaligned();
            owner != 0 && ptr_ok(flag_ptr) && (flag_ptr as *const u8).read_unaligned() != 0
        };

        let mode = mode_ptr.read_unaligned();
        let suspended_fp = suspended_fp_ptr.read();
        let gameplay_dominant = (ops.is_gameplay_dominant)();

        let blocked_for_entry = suppress_frame != 0
            || ped_forbids_fp != 0
            || (override_active != 0 && override_target == THIRD_PERSON as i32);
        let suppressed = blocked_for_entry || suspended_fp != 0 || director_override != 0 || ext_suppress;

        // Mirror `view_state::Update`'s native prompt guards before syncing option state,
        // then let the title's own prompt handler apply the toggle right below.
        if (ops.native_fp_pressed)() {
            if director_override == 0 {
                if mode == THIRD_PERSON {
                    if !blocked_for_entry {
                        ON.store(true, Ordering::Release);
                        APPLIED.store(true, Ordering::Relaxed);
                        NATIVE_SYNC.store(SYNC_ON, Ordering::Release);
                    }
                } else {
                    ON.store(false, Ordering::Release);
                    APPLIED.store(false, Ordering::Relaxed);
                    NATIVE_SYNC.store(SYNC_OFF, Ordering::Release);
                }
            }
            return;
        }

        if on() {
            let applied = APPLIED.load(Ordering::Relaxed);
            if gameplay_dominant && !suppressed && (!applied || mode == THIRD_PERSON) {
                (ops.set_view_mode)(vs, FIRST_PERSON);
                user_toggled_ptr.write(1);
                pref_tp_ptr.write(0);
                (ops.update_presets)(vs);
                APPLIED.store(true, Ordering::Relaxed);
            }
            return;
        }

        if !APPLIED.load(Ordering::Relaxed) {
            return;
        }

        suspended_fp_ptr.write(0);
        if !gameplay_dominant || director_override != 0 {
            return;
        }

        APPLIED.store(false, Ordering::Relaxed);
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
    let regs = unsafe { &mut *regs };
    let Some(rt) = VS_RT.get() else {
        return;
    };
    if !ptr_ok(regs.rcx) {
        return;
    }
    VS_CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = rt.after_stub as u64;
}

unsafe extern "C" fn view_state_pre_toggle_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, vs)) = VS_CALLS.with(|c| c.borrow_mut().pop()) else {
        std::process::abort();
    };
    unsafe { *slot = ret };
    let Some(rt) = VS_RT.get() else {
        return;
    };
    const OPS: ViewStateOps = ViewStateOps {
        set_view_mode: title_set_view_mode,
        get_pref_dist: title_get_pref_dist,
        apply_dist_mode: title_apply_dist_mode,
        update_presets: title_update_presets,
        is_gameplay_dominant: title_is_gameplay_dominant,
        native_fp_pressed: title_native_fp_pressed,
    };
    unsafe { step_view_state(vs as *mut u8, &rt.layout, &OPS) };
}

fn should_inject_native_fp_prompt(mgr: u64, existing_hash: u32, ctx: u64) -> bool {
    ptr_ok(mgr) && ptr_ok(ctx) && existing_hash != NATIVE_FP_PROMPT_HASH
}

unsafe extern "C" fn register_prompt_entered(regs: *mut Regs) {
    let Some(rt) = VS_RT.get() else {
        return;
    };
    let r = unsafe { &*regs };
    if !should_inject_native_fp_prompt(r.rcx, r.rdx as u32, r.r8) {
        return;
    }
    unsafe {
        std::mem::transmute::<usize, extern "C" fn(u64, u32, u64) -> u64>(rt.register_prompt)(
            r.rcx,
            NATIVE_FP_PROMPT_HASH,
            r.r8,
        );
    }
}

/// # Safety
/// Mapped title at `base`, no title threads yet.
pub unsafe fn install_view_state(base: usize, p: &NativeFirstPersonHooks) -> bool {
    let after_stub = match callhook::after_stub(view_state_pre_toggle_returned) {
        Ok(stub) => stub,
        Err(_) => return false,
    };
    let _ = VS_RT.set(ViewStateRuntime {
        layout: p.view_state_layout,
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

    let site = base + p.view_state_pre_toggle_call;
    let target = base + p.view_state_pre_toggle_target;
    if unsafe { callhook::redirect_call(site, target, view_state_pre_toggle_entered) }.is_err() {
        return false;
    }

    const PATCH_AT: &[u8] = &[0xB8, 0x98, 0x01, 0x00, 0x00];
    const PATCH_TO: &[u8] = &[0xB8, 0x01, 0x00, 0x00, 0x00];
    let patch_site = base + p.native_prompt_allow_patch;
    let patch_ok = unsafe { callhook::patch_bytes(patch_site, PATCH_AT, PATCH_TO) }.is_ok()
        || unsafe { callhook::patch_bytes(patch_site, PATCH_TO, PATCH_TO) }.is_ok();
    if !patch_ok {
        return false;
    }

    if unsafe {
        callhook::redirect_call(
            base + p.register_prompt_call,
            base + p.register_prompt_target,
            register_prompt_entered,
        )
    }
    .is_err()
    {
        return false;
    }

    if unsafe {
        callhook::redirect_call(
            base + p.cam_postfx_start_call,
            base + p.cam_postfx_start_target,
            cam_postfx_start_entered,
        )
    }
    .is_err()
    {
        return false;
    }
    true
}