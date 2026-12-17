//! First-person FOV at the title's final camera handoff (from `apps/larp/first_person_fov.rs`).

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::hooks::{rel32_call_target, CLASS_IN_VEHICLE, CLASS_ON_FOOT};
use crate::fov_sync;
use crate::log;
use larp_loader::callhook::{self, Regs};

const PUBLISH_CALL: usize = 0x00c6_cb20;
/// Reference publish RVA (`first_person_fov.rs`); the call at [`PUBLISH_CALL`] may target another mapping.
const PUBLISH_REF: usize = 0x00f5_1cb0;
const STACK_FRAME: usize = 0x1d0;
const FOV: usize = 0x50;
const VIEW_STATE: usize = 0x0507_3c20;
const VIEW_VTABLE: usize = 0x065b_7d70;
const VIEW_MODE: usize = 0x98;
const GAMEPLAY_VTABLE: usize = 0x065b_6020;
const GAMEPLAY: usize = 0x099f_ece8;
const DIRECTOR: usize = 0x098c_14e8;
const DIRECTORS: usize = 0x098c_14f4;
const CAMERA: usize = 0x098c_1580;
const CAMERA_CLASS: usize = 0x098c_1590;
const CAMERAS: usize = 0x098c_15b4;
static BASE: AtomicUsize = AtomicUsize::new(0);
static LAST_APPLY_LOG: AtomicUsize = AtomicUsize::new(0);
static LAST_SKIP_LOG: AtomicUsize = AtomicUsize::new(0);

fn apply_label(in_vehicle: bool) -> &'static str {
    if in_vehicle {
        "vehicle"
    } else {
        "foot"
    }
}

fn adjusted(native: f32, horizontal: f32) -> Option<f32> {
    if !(80.0..=120.0).contains(&horizontal) || !(1.0..=130.0).contains(&native) {
        return None;
    }
    let half_tan = |degrees: f32| (f64::from(degrees).to_radians() * 0.5).tan();
    let scale = half_tan(horizontal) * (9.0 / 16.0) / half_tan(54.0);
    let vertical = (2.0 * (half_tan(native) * scale).atan()).to_degrees() as f32;
    (1.0..=130.0).contains(&vertical).then_some(vertical)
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
            && self.camera != 0
            && matches!(self.class, CLASS_ON_FOOT | CLASS_IN_VEHICLE)
    }

    fn in_vehicle(self) -> bool {
        self.class == CLASS_IN_VEHICLE
    }

    unsafe fn lens(self, base: usize, view: usize) -> Option<f32> {
        let director = self.director;
        unsafe {
            if (director as *const usize).read() != base + GAMEPLAY_VTABLE
                || ((director + 0x258) as *const u32).read() != 1
                || ((director + 0x25e) as *const u8).read() != 0
                || ((director + 0x238) as *const usize).read() != self.camera
                || ((director + 0x910) as *const usize).read() != self.camera
            {
                return None;
            }
        }
        unsafe {
            if view == 0
                || (view as *const usize).read() != base + VIEW_VTABLE
                || ((view + VIEW_MODE) as *const u32).read() != 2
            {
                return None;
            }
            Some(((director + 0x180 + FOV) as *const f32).read())
        }
    }
}

unsafe fn gameplay_lens(base: usize) -> Option<(f32, bool)> {
    let selected = unsafe {
        Selection {
            gameplay: ((base + GAMEPLAY) as *const usize).read(),
            director: ((base + DIRECTOR) as *const usize).read(),
            directors: ((base + DIRECTORS) as *const u32).read(),
            camera: ((base + CAMERA) as *const usize).read(),
            cameras: ((base + CAMERAS) as *const u32).read(),
            class: ((base + CAMERA_CLASS) as *const u32).read(),
        }
    };
    if !selected.gameplay_only() {
        return None;
    }
    let view_state = unsafe { std::mem::transmute::<usize, extern "C" fn() -> usize>(base + VIEW_STATE) };
    unsafe { selected.lens(base, view_state()) }.map(|native| (native, selected.in_vehicle()))
}

fn apply(lens: &mut f32, native: f32, horizontal: f32, in_vehicle: bool) {
    let Some(value) = adjusted(native, horizontal) else {
        return;
    };
    if lens.to_bits() == value.to_bits() {
        return;
    }
    if lens.to_bits() != native.to_bits() {
        let key = lens.to_bits() as usize;
        if LAST_SKIP_LOG.swap(key, Ordering::Relaxed) != key {
            log::line(&format!(
                "NativeFirstPerson: fov skip stack={:.2} director_native={:.2} (want horiz={})",
                *lens,
                native,
                horizontal as u8
            ));
        }
        return;
    }
    *lens = value;
    let key = (if in_vehicle { 0x1_0000 } else { 0 }) | (horizontal.to_bits() as usize);
    if LAST_APPLY_LOG.swap(key, Ordering::Relaxed) != key {
        log::line(&format!(
            "NativeFirstPerson: fov apply {}={}",
            apply_label(in_vehicle),
            horizontal as u8
        ));
    }
}

unsafe extern "C" fn before_publish(regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    let regs = unsafe { &*regs };
    let caller_sp = std::ptr::addr_of!(regs.ret) as usize + size_of::<u64>();
    if base == 0
        || regs.ret as usize != base + PUBLISH_CALL + 5
        || regs.rcx as usize != caller_sp + STACK_FRAME
    {
        return;
    }
    let Some((native, in_vehicle)) = (unsafe { gameplay_lens(base) }) else {
        return;
    };
    let horizontal = fov_sync::horizontal_fov(in_vehicle);
    let lens = unsafe { &mut *((regs.rcx as usize + FOV) as *mut f32) };
    apply(lens, native, horizontal, in_vehicle);
}

/// # Safety
/// Mapped title image at `base`, idle.
pub unsafe fn install(base: usize) -> bool {
    const CHECKS: &[(usize, &[u8])] = &[
        (PUBLISH_CALL - 8, &[0x48, 0x8d, 0x8c, 0x24, 0xd0, 1, 0, 0]),
        (0x00f5_202a, &[0xe8, 0x81, 0xd8, 0x45, 0x04]),
        (0x053a_fac5, &[0xc5, 0xfa, 0x11, 0x41, 0x50]),
        (VIEW_STATE, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xa7, 0, 0, 0]),
    ];
    for &(rva, expected) in CHECKS {
        let got = unsafe {
            std::slice::from_raw_parts((base + rva) as *const u8, expected.len())
        };
        if got != expected {
            log::line(&format!(
                "NativeFirstPerson: FOV byte check failed at title+{rva:#x}"
            ));
            return false;
        }
    }

    let site = base + PUBLISH_CALL;
    let call = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    let Some(publish) = rel32_call_target(call, site) else {
        log::line(&format!(
            "NativeFirstPerson: FOV hook failed: no call at title+{PUBLISH_CALL:#x} (bytes {call:02x?})"
        ));
        return false;
    };
    let expected = base + PUBLISH_REF;
    if publish != expected {
        log::line(&format!(
            "NativeFirstPerson: FOV publish call at title+{PUBLISH_CALL:#x} targets {publish:#x} (title+{:#x}), not reference title+{PUBLISH_REF:#x}",
            publish.saturating_sub(base)
        ));
    }

    match unsafe { callhook::redirect_call(site, publish, before_publish) } {
        Ok(()) => {
            BASE.store(base, Ordering::Release);
            log::line(&format!(
                "NativeFirstPerson: first-person FOV hook installed (call title+{PUBLISH_CALL:#x} -> publish {publish:#x})"
            ));
            true
        }
        Err(e) => {
            log::line(&format!(
                "NativeFirstPerson: first-person FOV hook failed: {e}"
            ));
            false
        }
    }
}