//! First-person FOV at the title's final camera handoff (from `apps/larp/first_person_fov.rs`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use crate::callhook::{self, CommittedPatch, PreparedRedirect, Regs};
use crate::fov_sync;
use crate::hooks::{
    ptr_ok, rel32_call_target, rva_in_image, CLASS_IN_VEHICLE, CLASS_ON_FOOT, HOOKS,
};
use crate::log;

const PUBLISH_CALL: usize = 0x00c6_cb20;
/// Reference publish RVA (`first_person_fov.rs`); the call at [`PUBLISH_CALL`] may target another mapping.
const PUBLISH_REF: usize = 0x00f5_1cb0;
const STACK_FRAME: usize = 0x1d0;
const FOV: usize = 0x50;
const VIEW_STATE: usize = 0x0507_3c20;
const VIEW_VTABLE: usize = 0x065b_7d70;
const GAMEPLAY_VTABLE: usize = 0x065b_6020;
const DIRECTORS: usize = 0x098c_14f4;
const CAMERA: usize = 0x098c_1580;
const CAMERA_CLASS: usize = 0x098c_1590;
const CAMERAS: usize = 0x098c_15b4;
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Per-mode (`0 = foot`, `1 = vehicle`, `2 = third_person`, `3 = third_person_vehicle`) last logged
/// horizontal FOV bits, avoiding synchronous log-file disk I/O inside the camera thread.
static LAST_APPLY_LOG: [AtomicU32; 4] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];
/// Lock-free log mailbox drained on script `on_tick` so `before_publish` never touches disk or heap.
/// Bit 63 = pending, bits 0..32 = class, bits 32..40 = horizontal deg, bits 40..42 = `mode_idx`.
static PENDING_APPLY_LOG: AtomicU64 = AtomicU64::new(0);
static PENDING_SKIP_LOG: AtomicBool = AtomicBool::new(false);
static PENDING_SKIP_LENS: AtomicU32 = AtomicU32::new(0);
static PENDING_SKIP_NATIVE: AtomicU32 = AtomicU32::new(0);
static PENDING_SKIP_WANT: AtomicU8 = AtomicU8::new(0);
static LAST_SKIP_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Cached player vehicle state from VISE script natives: `0` = unknown, `1` = on foot, `2` = in vehicle.
static NATIVE_IN_VEHICLE: AtomicU8 = AtomicU8::new(0);

pub fn set_player_in_vehicle(in_vehicle: bool) {
    NATIVE_IN_VEHICLE.store(if in_vehicle { 2 } else { 1 }, Ordering::Relaxed);
}

pub fn clear_player_in_vehicle() {
    NATIVE_IN_VEHICLE.store(0, Ordering::Relaxed);
}

/// Drains any pending FOV transition log entries recorded on the camera publish hook.
pub fn drain_pending_logs() {
    let packed = PENDING_APPLY_LOG.swap(0, Ordering::AcqRel);
    if (packed & (1u64 << 63)) != 0 {
        let class = packed as u32;
        let deg = ((packed >> 32) & 0xFF) as u8;
        let mode_idx = ((packed >> 40) & 0x3) as usize;
        let (is_fp, in_veh) = match mode_idx {
            0 => (true, false),
            1 => (true, true),
            2 => (false, false),
            _ => (false, true),
        };
        log::line(&format!(
            "NativeFirstPerson: fov apply {}={deg} (class={class:#x})",
            apply_label(is_fp, in_veh)
        ));
    }
    if PENDING_SKIP_LOG.swap(false, Ordering::AcqRel) {
        let lens = f32::from_bits(PENDING_SKIP_LENS.load(Ordering::Relaxed));
        let native = f32::from_bits(PENDING_SKIP_NATIVE.load(Ordering::Relaxed));
        let want = PENDING_SKIP_WANT.load(Ordering::Relaxed);
        log::line(&format!(
            "NativeFirstPerson: fov skip stack={lens:.2} director_native={native:.2} (want horiz={want})"
        ));
    }
}

fn resolve_in_vehicle(native_state: u8, fallback: bool) -> bool {
    match native_state {
        1 => false,
        2 => true,
        _ => fallback,
    }
}

fn apply_label(is_first_person: bool, in_vehicle: bool) -> &'static str {
    if !is_first_person {
        if in_vehicle {
            "third_person_vehicle"
        } else {
            "third_person"
        }
    } else if in_vehicle {
        "vehicle"
    } else {
        "foot"
    }
}

fn adjusted_with_max(native: f32, horizontal: f32, max_fov: f32) -> Option<f32> {
    if !(f32::from(fov_sync::FOV_MIN)..=max_fov).contains(&horizontal)
        || !(1.0..=130.0).contains(&native)
    {
        return None;
    }
    let half_tan = |degrees: f32| (f64::from(degrees).to_radians() * 0.5).tan();
    let scale = half_tan(horizontal) * (9.0 / 16.0) / half_tan(54.0);
    let vertical = (2.0 * (half_tan(native) * scale).atan()).to_degrees() as f32;
    if !vertical.is_finite() || vertical < 1.0 {
        return None;
    }
    let max_vertical = if max_fov > f32::from(fov_sync::FOV_MAX) {
        145.0
    } else {
        130.0
    };
    Some(vertical.min(max_vertical))
}

fn adjusted(native: f32, horizontal: f32) -> Option<f32> {
    adjusted_with_max(native, horizontal, f32::from(fov_sync::max_fov()))
}

#[derive(Clone, Copy)]
struct Selection {
    gameplay: usize,
    director: usize,
    directors: u32,
    camera: usize,
    cameras: u32,
    class: u32,
}

impl Selection {
    fn gameplay_only(self) -> bool {
        self.directors == 1
            && self.gameplay != 0
            && self.director == self.gameplay
            && self.cameras == 1
            && ptr_ok(self.camera as u64)
            && matches!(self.class, CLASS_ON_FOOT | CLASS_IN_VEHICLE)
    }

    fn in_vehicle(self) -> bool {
        self.class == CLASS_IN_VEHICLE
    }

    unsafe fn lens(self, base: usize, view: usize) -> Option<(f32, bool)> {
        let director = self.director;
        if !ptr_ok(director as u64) || !ptr_ok(view as u64) {
            return None;
        }
        // SAFETY: `director` and `view` were validated via `ptr_ok`, and their vtables are
        // checked against `GAMEPLAY_VTABLE` and `VIEW_VTABLE` before reading engine fields.
        unsafe {
            if (director as *const usize).read_unaligned() != base + GAMEPLAY_VTABLE
                || ((director + 0x258) as *const u32).read_unaligned() != 1
                || ((director + 0x25e) as *const u8).read() != 0
                || ((director + 0x238) as *const usize).read_unaligned() != self.camera
                || ((director + 0x910) as *const usize).read_unaligned() != self.camera
                || (view as *const usize).read_unaligned() != base + VIEW_VTABLE
            {
                return None;
            }
            let mode = ((view + HOOKS.view_state_layout.mode_at) as *const u32).read_unaligned();
            let native = ((director + 0x180 + FOV) as *const f32).read_unaligned();
            Some((native, mode == 2))
        }
    }
}

unsafe fn gameplay_lens(base: usize) -> Option<(f32, bool, u32, bool)> {
    // SAFETY: `base` is the validated title image base; these global camera director pointers and
    // `VIEW_STATE` getter were prechecked before hooking.
    let selected = unsafe {
        Selection {
            gameplay: ((base + HOOKS.gameplay_director) as *const usize).read_unaligned(),
            director: ((base + HOOKS.dominant_director) as *const usize).read_unaligned(),
            directors: ((base + DIRECTORS) as *const u32).read_unaligned(),
            camera: ((base + CAMERA) as *const usize).read_unaligned(),
            cameras: ((base + CAMERAS) as *const u32).read_unaligned(),
            class: ((base + CAMERA_CLASS) as *const u32).read_unaligned(),
        }
    };
    if !selected.gameplay_only() {
        return None;
    }
    // SAFETY: `VIEW_STATE` byte signature was verified by `precheck` on the game thread.
    let view_state =
        unsafe { std::mem::transmute::<usize, extern "C" fn() -> usize>(base + VIEW_STATE) };
    let in_vehicle = resolve_in_vehicle(
        NATIVE_IN_VEHICLE.load(Ordering::Relaxed),
        selected.in_vehicle(),
    );
    // SAFETY: `view_state()` returns the title's live view-state singleton pointer.
    unsafe { selected.lens(base, view_state()) }
        .map(|(native, is_first_person)| (native, in_vehicle, selected.class, is_first_person))
}

fn apply(
    lens: &mut f32,
    native: f32,
    horizontal: f32,
    is_first_person: bool,
    in_vehicle: bool,
    class: u32,
) {
    let Some(value) = adjusted(native, horizontal) else {
        return;
    };
    if lens.to_bits() == value.to_bits() {
        LAST_SKIP_ACTIVE.store(false, Ordering::Relaxed);
        return;
    }
    if lens.to_bits() != native.to_bits() {
        if !LAST_SKIP_ACTIVE.swap(true, Ordering::Relaxed) {
            PENDING_SKIP_LENS.store(lens.to_bits(), Ordering::Relaxed);
            PENDING_SKIP_NATIVE.store(native.to_bits(), Ordering::Relaxed);
            PENDING_SKIP_WANT.store(horizontal as u8, Ordering::Relaxed);
            PENDING_SKIP_LOG.store(true, Ordering::Release);
        }
        return;
    }
    LAST_SKIP_ACTIVE.store(false, Ordering::Relaxed);
    *lens = value;
    let mode_idx = if is_first_person {
        usize::from(in_vehicle)
    } else if in_vehicle {
        3
    } else {
        2
    };
    let bits = horizontal.to_bits();
    if LAST_APPLY_LOG[mode_idx].swap(bits, Ordering::Relaxed) != bits {
        let packed = (1u64 << 63)
            | ((mode_idx as u64) << 40)
            | (u64::from(horizontal as u8) << 32)
            | u64::from(class);
        PENDING_APPLY_LOG.store(packed, Ordering::Release);
    }
}

unsafe extern "C" fn before_publish(regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: call-hook thunk passes a valid pointer to saved registers on the active stack.
    let regs = unsafe { &*regs };
    let caller_sp = (&raw const regs.ret) as usize + size_of::<u64>();
    if base == 0
        || regs.ret as usize != base + PUBLISH_CALL + 5
        || regs.rcx as usize != caller_sp + STACK_FRAME
    {
        return;
    }
    // SAFETY: `base` was verified by `precheck` and we are on the title's camera publish call.
    let Some((native, in_vehicle, class, is_first_person)) = (unsafe { gameplay_lens(base) })
    else {
        return;
    };
    let horizontal = if is_first_person {
        fov_sync::horizontal_fov(in_vehicle)
    } else if in_vehicle {
        let Some(tp_veh) = fov_sync::third_person_vehicle_horizontal_fov() else {
            return;
        };
        tp_veh
    } else {
        let Some(tp) = fov_sync::third_person_horizontal_fov() else {
            return;
        };
        tp
    };
    // SAFETY: `regs.rcx` matches the prechecked stack-frame lens struct whose FOV `f32` is at +FOV.
    let lens = unsafe { &mut *((regs.rcx as usize + FOV) as *mut f32) };
    apply(lens, native, horizontal, is_first_person, in_vehicle, class);
}

/// Validates FOV hook byte expectations and resolves the publish call target.
///
/// # Safety
/// Mapped title image at `base`.
pub unsafe fn precheck(base: usize, image_size: usize) -> Option<usize> {
    const CHECKS: &[(usize, &[u8])] = &[
        (PUBLISH_CALL - 8, &[0x48, 0x8d, 0x8c, 0x24, 0xd0, 1, 0, 0]),
        (0x00f5_202a, &[0xe8, 0x81, 0xd8, 0x45, 0x04]),
        (0x053a_fac5, &[0xc5, 0xfa, 0x11, 0x41, 0x50]),
        (VIEW_STATE, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xa7, 0, 0, 0]),
    ];
    for &(rva, expected) in CHECKS {
        if !rva_in_image(base, image_size, rva, expected.len()) {
            log::line(&format!(
                "NativeFirstPerson: FOV byte check out of bounds at title+{rva:#x}"
            ));
            return None;
        }
        // SAFETY: `rva_in_image` verified the range lies in committed readable pages.
        let got = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) };
        if got != expected {
            log::line(&format!(
                "NativeFirstPerson: FOV byte check failed at title+{rva:#x}"
            ));
            return None;
        }
    }
    if !rva_in_image(base, image_size, PUBLISH_CALL, 5)
        || !rva_in_image(base, image_size, HOOKS.gameplay_director, 8)
        || !rva_in_image(base, image_size, HOOKS.dominant_director, 8)
        || !rva_in_image(base, image_size, DIRECTORS, 4)
        || !rva_in_image(base, image_size, CAMERA, 8)
        || !rva_in_image(base, image_size, CAMERA_CLASS, 4)
        || !rva_in_image(base, image_size, CAMERAS, 4)
    {
        log::line("NativeFirstPerson: FOV globals/call site out of readable image bounds");
        return None;
    }

    let site = base + PUBLISH_CALL;
    // SAFETY: `rva_in_image` verified all 5 bytes at `site` are committed and readable.
    let call = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    let Some(publish) = rel32_call_target(call, site) else {
        log::line(&format!(
            "NativeFirstPerson: FOV hook failed: no call at title+{PUBLISH_CALL:#x} (bytes {call:02x?})"
        ));
        return None;
    };
    let expected = base + PUBLISH_REF;
    if publish != expected {
        log::line(&format!(
            "NativeFirstPerson: FOV publish call at title+{PUBLISH_CALL:#x} targets {publish:#x} (title+{:#x}), not reference title+{PUBLISH_REF:#x}",
            publish.saturating_sub(base)
        ));
    }
    Some(publish)
}

/// Prepares (allocates + protects) the FOV redirect thunk **before** pausing threads.
///
/// # Safety
/// Mapped title image at `base` verified via [`precheck`].
pub unsafe fn prepare_install(
    base: usize,
    publish: usize,
) -> Result<PreparedRedirect, callhook::HookError> {
    let site = base + PUBLISH_CALL;
    // SAFETY: caller verified `site` and `publish` via `precheck`.
    unsafe { callhook::prepare_redirect(site, publish, before_publish) }
}

/// Commits the prepared FOV redirect inside thread suspension with zero heap allocations.
///
/// # Safety
/// Must be called while all other threads are paused.
pub unsafe fn commit_install(
    base: usize,
    prepared: &mut PreparedRedirect,
) -> Result<CommittedPatch, callhook::HookError> {
    // SAFETY: caller paused other threads and guarded `prepared.site()`.
    let patch = unsafe { callhook::commit_redirect(prepared) }?;
    BASE.store(base, Ordering::Release);
    Ok(patch)
}

pub fn reset_base() {
    BASE.store(0, Ordering::Release);
}

pub fn publish_call_rva() -> usize {
    PUBLISH_CALL
}

#[cfg(test)]
mod tests {
    use super::{adjusted, apply, resolve_in_vehicle};

    #[test]
    fn adjusted_rejects_out_of_range_inputs() {
        assert_eq!(adjusted(54.0, 69.0), None);
        assert!(adjusted(54.0, 70.0).is_some());
        assert_eq!(adjusted(54.0, 121.0), None);
        assert_eq!(adjusted(0.5, 90.0), None);
        assert_eq!(adjusted(131.0, 90.0), None);
        assert_eq!(adjusted(f32::NAN, 90.0), None);
        assert_eq!(adjusted(54.0, f32::NAN), None);
    }

    #[test]
    fn adjusted_16_9_baseline_at_54_vertical() {
        // 90 deg horizontal at 16:9 corresponds to 2 * atan(tan(45) * 9/16) ~= 58.7155 deg vertical.
        let v = adjusted(54.0, 90.0).expect("valid FOV");
        assert!((v - 58.7155).abs() < 0.01, "got {v}");
    }

    #[test]
    fn apply_only_rewrites_when_lens_matches_director_native() {
        let mut lens = 54.0f32;
        apply(&mut lens, 54.0, 90.0, true, false, 0xa2e9_2989);
        assert!((lens - adjusted(54.0, 90.0).unwrap()).abs() < 1e-5);

        // If stack lens differs from director native (e.g. blend/override), leave untouched.
        let mut blended = 40.0f32;
        apply(&mut blended, 54.0, 90.0, true, true, 0x1f13_c983);
        assert_eq!(blended, 40.0);
    }

    #[test]
    fn resolve_in_vehicle_prefers_native_state() {
        assert!(!resolve_in_vehicle(1, true));
        assert!(resolve_in_vehicle(2, false));
        assert!(!resolve_in_vehicle(0, false));
        assert!(resolve_in_vehicle(0, true));
    }

    #[test]
    fn adjusted_is_strictly_monotonic_across_valid_horizontal_fov_range() {
        let low = adjusted(54.0, 70.0).expect("70 deg valid");
        let mid = adjusted(54.0, 90.0).expect("90 deg valid");
        let high = adjusted(54.0, 120.0).expect("120 deg valid");
        assert!(low < mid && mid < high, "expected {low} < {mid} < {high}");
        // Higher native vertical FOV (e.g. narrow/4:3 or wider lens) stays within valid bounds.
        let wide_lens = adjusted(75.0, 110.0).expect("75/110 valid");
        assert!(wide_lens.is_finite() && wide_lens > 0.0 && wide_lens < 130.0);
    }

    #[test]
    fn adjusted_with_max_allows_unlocked_horizontal_fov_up_to_150() {
        assert_eq!(super::adjusted_with_max(54.0, 135.0, 120.0), None);
        let v140 = super::adjusted_with_max(54.0, 140.0, 150.0).expect("140 deg valid unlocked");
        let v150 = super::adjusted_with_max(54.0, 150.0, 150.0).expect("150 deg valid unlocked");
        assert!(v140 < v150 && v150 < 130.0, "got v140={v140}, v150={v150}");
        // Wider native vertical FOV (e.g. sprint/vehicle camera) stays applied instead of snapping back.
        let v_wide =
            super::adjusted_with_max(65.0, 150.0, 150.0).expect("wide native stays applied");
        assert!(v_wide > 130.0 && v_wide <= 145.0, "got {v_wide}");
    }
}
