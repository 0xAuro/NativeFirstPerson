//! VISE C ABI structs, constants, size-checked draw view, and low-level drawing primitives.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::button_icons::{self, IconId};
use crate::log;
use crate::pause_menu;

static TICK_EPOCH: OnceLock<Instant> = OnceLock::new();

pub(crate) fn monotonic_ms() -> u64 {
    let epoch = TICK_EPOCH.get_or_init(Instant::now);
    (epoch.elapsed().as_millis() as u64).saturating_add(1)
}

#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Rgba(pub f32, pub f32, pub f32, pub f32);

pub(crate) const VISE_ABI_MAJOR: u16 = 1;
pub(crate) const VISE_OK: i32 = 0;
pub(crate) const VISE_ERR_ABI_MISMATCH: i32 = 2;
pub(crate) const VISE_ERR_INVALID_ARG: i32 = 1;
pub(crate) const VISE_ERR_ALREADY_REGISTERED: i32 = 4;
pub(crate) const VISE_ERR_NOT_SUPPORTED: i32 = 3;
pub(crate) const VISE_LOG_INFO: i32 = 2;
pub(crate) const VISE_LOG_WARN: i32 = 3;
pub(crate) const VISE_LOG_ERROR: i32 = 4;
pub(crate) const VISE_TEXT_ALIGN_LEFT: i32 = 0;
pub(crate) const VISE_TEXT_ALIGN_CENTER: i32 = 1;
pub(crate) const VISE_TEXT_ALIGN_RIGHT: i32 = 2;
pub(crate) const VISE_FONT_REGULAR: i32 = 0;
pub(crate) const VISE_FONT_BOLD: i32 = 2;
pub(crate) const VISE_GRADIENT_HORIZONTAL: i32 = 0;
pub(crate) const VISE_GRADIENT_VERTICAL: i32 = 1;
pub(crate) const VISE_PAUSE_ICON_STOCK: u32 = 2;
/// Stock Pause Menu Photo Studio / Camera icon index (ABI 1.9).
pub(crate) const VISE_PAUSE_ICON_PHOTO_STUDIO: u32 = 4;

/// `VISE::_SHOW_HINT` built-in native hash (`"VISEHNT1"`), fallback if DX12 HUD is unavailable.
pub(crate) const VISE_SHOW_HINT_HASH: u64 = 0x5649_5345_484E_5431;
/// `PLAYER::PLAYER_PED_ID() -> Ped`
pub(crate) const NATIVE_PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
/// `PED::IS_PED_IN_ANY_VEHICLE(Ped, bool, bool, bool) -> bool`
pub(crate) const NATIVE_IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
pub(crate) const UPDATE_HINT_SECONDS: f32 = 15.0;
pub(crate) const UPDATE_HINT_INITIAL_DELAY_S: f64 = 4.0;
pub(crate) const UPDATE_HINT_RETRY_INTERVAL_S: f64 = 2.0;
pub(crate) const UPDATE_HINT_MAX_ATTEMPTS: u32 = 10;

pub(crate) const TOAST_TOTAL_S: f32 = 15.0;
pub(crate) const FEATURE_TOAST_TOTAL_S: f32 = 15.0;
pub(crate) const MAX_VISIBLE_TOASTS: usize = 4;
pub(crate) const TOAST_GAP_PX: f32 = 12.0;
pub(crate) const TOAST_STALE_MS: u64 = 2000;
pub(crate) const FEATURE_GRACE_S: f32 = 1.5;
pub(crate) const TOAST_MOD_ID: u64 = 2; // 1 = NativeQuit, 2 = NativeFirstPerson, 3 = NativeTransmission
pub(crate) const TOAST_PRIO_VISE: u32 = 0;
pub(crate) const TOAST_PRIO_MOD: u32 = 1;
pub(crate) const TOAST_PRIO_FEATURE: u32 = 2;
pub(crate) const TOAST_FADE_IN_S: f32 = 0.35;
pub(crate) const TOAST_FADE_OUT_S: f32 = 0.60;
pub(crate) const PAUSE_FADE_IN_S: f32 = 0.16;
pub(crate) const PAUSE_FADE_OUT_S: f32 = 0.16;
pub(crate) const BACK_RELEASE_SETTLE_S: f32 = 0.08;
pub(crate) const BACK_RELEASE_MAX_WAIT_S: f32 = 0.65;
/// Script `on_tick` pauses while the native Pause Menu is open, but keeps firing every frame
/// during live gameplay (including when the in-game phone is open). Require at least this much
/// silence from `on_tick` before accepting a pause-entry selection so non-pause UI lists (like
/// phone Messages) can never trigger our settings page.
pub(crate) const PAUSE_TICK_STALE_MS: u64 = 120;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ViseStrView {
    pub(crate) data: *const u8,
    pub(crate) len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ViseHandle {
    pub(crate) id: u32,
    pub(crate) generation: u32,
}

#[repr(C)]
pub(crate) struct ViseTargetImageInfo {
    pub(crate) size: u32,
    pub(crate) coff_timestamp: u32,
    pub(crate) base_address: u64,
    pub(crate) image_size: u64,
    pub(crate) build: ViseStrView,
}

#[repr(C)]
pub(crate) struct ViseNativeCtx {
    pub(crate) size: u32,
    pub(crate) arg_count: u32,
    pub(crate) return_count: u32,
    pub(crate) flags: u32,
    pub(crate) args: [u64; 32],
    pub(crate) returns: [u64; 4],
}

pub(crate) type ViseDrawRectFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32);
pub(crate) type ViseDrawRectOutlineFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);
pub(crate) type ViseDrawLineFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32);
pub(crate) type ViseDrawTextFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32);
pub(crate) type ViseMeasureTextFn =
    unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32);
pub(crate) type ViseDrawTextPxFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32);
pub(crate) type ViseMeasureTextPxFn =
    unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32);
pub(crate) type ViseDrawRectGradientFn = unsafe extern "C" fn(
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
pub(crate) type VisePushClipRectFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32);
pub(crate) type VisePopClipRectFn = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub(crate) struct ViseDrawApi {
    pub(crate) size: u32,
    pub(crate) reserved: u32,
    pub(crate) ctx: *mut c_void,
    pub(crate) viewport_width: f32,
    pub(crate) viewport_height: f32,
    pub(crate) draw_rect: Option<ViseDrawRectFn>,
    pub(crate) draw_rect_outline: Option<ViseDrawRectOutlineFn>,
    pub(crate) draw_line: Option<ViseDrawLineFn>,
    pub(crate) draw_text: Option<ViseDrawTextFn>,
    pub(crate) measure_text: Option<ViseMeasureTextFn>,
    pub(crate) draw_text_px: Option<ViseDrawTextPxFn>,
    pub(crate) measure_text_px: Option<ViseMeasureTextPxFn>,
    // ABI 1.10: present when size >= offset_of!(ViseDrawApi, destroy_canvas) + 8.
    pub(crate) draw_rect_gradient: Option<ViseDrawRectGradientFn>,
    pub(crate) push_clip_rect: Option<VisePushClipRectFn>,
    pub(crate) pop_clip_rect: Option<VisePopClipRectFn>,
    pub(crate) create_canvas: Option<button_icons::CreateCanvasFn>,
    pub(crate) update_canvas: Option<button_icons::UpdateCanvasFn>,
    pub(crate) draw_canvas: Option<button_icons::DrawCanvasFn>,
    pub(crate) destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

/// Size-checked raw-pointer view over `ViseDrawApi`, avoiding `&ViseDrawApi` creation on ABI
/// 1.4-1.9 hosts whose struct is smaller than the ABI 1.10 definition.
#[derive(Clone, Copy)]
pub(crate) struct DrawView {
    raw: *const ViseDrawApi,
    pub(crate) size: usize,
    pub(crate) ctx: *mut c_void,
    pub(crate) viewport_width: f32,
    pub(crate) viewport_height: f32,
}

impl DrawView {
    pub(crate) unsafe fn from_raw(raw: *const ViseDrawApi) -> Option<Self> {
        if raw.is_null() {
            return None;
        }
        // SAFETY: `raw` is non-null and begins with `u32 size` across every ABI 1.x revision.
        let size = unsafe { raw.cast::<u32>().read_unaligned() } as usize;
        let min_base = std::mem::offset_of!(ViseDrawApi, measure_text) + size_of::<usize>();
        if size < min_base {
            return None;
        }
        // SAFETY: `size >= min_base` guarantees `ctx`, `viewport_width`, and `viewport_height`
        // lie within the host-allocated draw table.
        let (ctx, vw, vh) = unsafe {
            let base = raw.cast::<u8>();
            let ctx = base
                .add(std::mem::offset_of!(ViseDrawApi, ctx))
                .cast::<*mut c_void>()
                .read_unaligned();
            let vw = base
                .add(std::mem::offset_of!(ViseDrawApi, viewport_width))
                .cast::<f32>()
                .read_unaligned();
            let vh = base
                .add(std::mem::offset_of!(ViseDrawApi, viewport_height))
                .cast::<f32>()
                .read_unaligned();
            (ctx, vw, vh)
        };
        if !vw.is_finite() || !vh.is_finite() || vw <= 0.0 || vh <= 0.0 {
            return None;
        }
        Some(Self {
            raw,
            size,
            ctx,
            viewport_width: vw,
            viewport_height: vh,
        })
    }

    fn read_opt<T: Copy>(&self, offset: usize) -> Option<T> {
        if self.size < offset + size_of::<Option<T>>() {
            return None;
        }
        // SAFETY: `self.size` confirms `[offset, offset + size_of::<Option<T>>())` is valid.
        unsafe {
            self.raw
                .cast::<u8>()
                .add(offset)
                .cast::<Option<T>>()
                .read_unaligned()
        }
    }

    pub(crate) fn has_clip(&self) -> bool {
        let min_size = std::mem::offset_of!(ViseDrawApi, pop_clip_rect) + size_of::<usize>();
        self.size >= min_size
    }

    pub(crate) fn has_canvas(&self) -> bool {
        let min_size = std::mem::offset_of!(ViseDrawApi, destroy_canvas) + size_of::<usize>();
        self.size >= min_size
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to VISE draw_rect FFI signature"
    )]
    pub(crate) unsafe fn draw_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        rounding: f32,
    ) {
        if let Some(f) =
            self.read_opt::<ViseDrawRectFn>(std::mem::offset_of!(ViseDrawApi, draw_rect))
        {
            // SAFETY: `self` wraps the active VISE draw context for this frame.
            unsafe { f(self.ctx, x, y, w, h, r, g, b, a, rounding) };
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to VISE draw_rect_outline FFI signature"
    )]
    pub(crate) unsafe fn draw_rect_outline(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        rounding: f32,
        thickness: f32,
    ) {
        if let Some(f) = self
            .read_opt::<ViseDrawRectOutlineFn>(std::mem::offset_of!(ViseDrawApi, draw_rect_outline))
        {
            // SAFETY: `self` wraps the active VISE draw context for this frame.
            unsafe { f(self.ctx, x, y, w, h, r, g, b, a, rounding, thickness) };
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to VISE draw_line FFI signature"
    )]
    pub(crate) unsafe fn draw_line(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        thickness: f32,
    ) {
        if let Some(f) =
            self.read_opt::<ViseDrawLineFn>(std::mem::offset_of!(ViseDrawApi, draw_line))
        {
            // SAFETY: `self` wraps the active VISE draw context for this frame.
            unsafe { f(self.ctx, x0, y0, x1, y1, r, g, b, a, thickness) };
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to VISE draw_text FFI signature"
    )]
    pub(crate) unsafe fn draw_text(
        &self,
        x: f32,
        y: f32,
        text: ViseStrView,
        scale: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        align: i32,
    ) {
        if let Some(f) =
            self.read_opt::<ViseDrawTextFn>(std::mem::offset_of!(ViseDrawApi, draw_text))
        {
            // SAFETY: `self` wraps the active VISE draw context for this frame.
            unsafe { f(self.ctx, x, y, text, scale, r, g, b, a, align) };
        }
    }

    pub(crate) unsafe fn measure_text(
        &self,
        text: ViseStrView,
        scale: f32,
        w: *mut f32,
        h: *mut f32,
    ) {
        if let Some(f) =
            self.read_opt::<ViseMeasureTextFn>(std::mem::offset_of!(ViseDrawApi, measure_text))
        {
            // SAFETY: `self` wraps the active VISE draw context and `w`/`h` are valid outputs.
            unsafe { f(self.ctx, text, scale, w, h) };
        }
    }

    pub(crate) fn draw_text_px(&self) -> Option<ViseDrawTextPxFn> {
        self.read_opt::<ViseDrawTextPxFn>(std::mem::offset_of!(ViseDrawApi, draw_text_px))
    }

    pub(crate) fn measure_text_px(&self) -> Option<ViseMeasureTextPxFn> {
        self.read_opt::<ViseMeasureTextPxFn>(std::mem::offset_of!(ViseDrawApi, measure_text_px))
    }

    pub(crate) fn draw_rect_gradient(&self) -> Option<ViseDrawRectGradientFn> {
        self.read_opt::<ViseDrawRectGradientFn>(std::mem::offset_of!(
            ViseDrawApi,
            draw_rect_gradient
        ))
    }

    pub(crate) fn push_clip_rect(&self) -> Option<VisePushClipRectFn> {
        self.read_opt::<VisePushClipRectFn>(std::mem::offset_of!(ViseDrawApi, push_clip_rect))
    }

    pub(crate) fn pop_clip_rect(&self) -> Option<VisePopClipRectFn> {
        self.read_opt::<VisePopClipRectFn>(std::mem::offset_of!(ViseDrawApi, pop_clip_rect))
    }

    pub(crate) fn create_canvas(&self) -> Option<button_icons::CreateCanvasFn> {
        self.read_opt::<button_icons::CreateCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            create_canvas
        ))
    }

    pub(crate) fn update_canvas(&self) -> Option<button_icons::UpdateCanvasFn> {
        self.read_opt::<button_icons::UpdateCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            update_canvas
        ))
    }

    pub(crate) fn draw_canvas(&self) -> Option<button_icons::DrawCanvasFn> {
        self.read_opt::<button_icons::DrawCanvasFn>(std::mem::offset_of!(ViseDrawApi, draw_canvas))
    }

    pub(crate) fn destroy_canvas(&self) -> Option<button_icons::DestroyCanvasFn> {
        self.read_opt::<button_icons::DestroyCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            destroy_canvas
        ))
    }
}

pub(crate) unsafe fn with_clip_rect(
    draw: &DrawView,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    f: impl FnOnce(),
) {
    if w > 0.0 && h > 0.0 && draw.has_clip() {
        if let (Some(push), Some(pop)) = (draw.push_clip_rect(), draw.pop_clip_rect()) {
            // SAFETY: `draw` is the active VISE draw context with verified ABI 1.10 clip hooks.
            unsafe { push(draw.ctx, x.round(), y.round(), w.round(), h.round()) };
            f();
            // SAFETY: balances the `push` call above on the same frame and draw context.
            unsafe { pop(draw.ctx) };
            return;
        }
    }
    f();
}

pub(crate) unsafe fn try_draw_icon(d: &DrawView, id: IconId, rect: Rect, color: Rgba) -> bool {
    if !d.has_canvas() {
        return false;
    }
    // SAFETY: `d` is the active VISE draw API verified to expose ABI 1.10 canvas callbacks.
    unsafe {
        button_icons::draw_icon(
            d.ctx,
            d.create_canvas(),
            d.update_canvas(),
            d.draw_canvas(),
            d.destroy_canvas(),
            id,
            rect.x,
            rect.y,
            rect.w,
            color.0,
            color.1,
            color.2,
            color.3,
            monotonic_ms(),
        )
    }
}

pub(crate) fn icon_for_single(
    keycap: &str,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
) -> Option<IconId> {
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
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE ABI 1.10 draw_rect_gradient signature"
)]
pub(crate) unsafe fn try_draw_gradient(
    draw: &DrawView,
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
    if let Some(f) = draw.draw_rect_gradient() {
        // SAFETY: `draw.draw_rect_gradient()` verified struct size and non-null pointer.
        unsafe {
            f(
                draw.ctx, x, y, w, h, r0, g0, b0, a0, r1, g1, b1, a1, direction,
            );
        }
        return true;
    }
    false
}

/// Draws pixel-snapped crisp text using `draw_text_px` when the VISE host provides it,
/// falling back to scaled `draw_text` on older hosts.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE draw_text_px FFI callback parameters"
)]
pub(crate) unsafe fn draw_crisp_text(
    draw: &DrawView,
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
    if let Some(f) = draw.draw_text_px() {
        // SAFETY: `draw.draw_text_px()` verified struct size and non-null pointer.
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
    // SAFETY: `draw.draw_text` is part of the base VISE draw ABI and `text` is valid UTF-8.
    unsafe {
        draw.draw_text(sx, sy, text, size_px / 18.0, r, g, b, a, align);
    }
}

#[repr(C)]
pub(crate) struct VisePauseCommand {
    pub(crate) size: u32,
    pub(crate) kind: u32,
    pub(crate) event_rva: u64,
    pub(crate) router: *mut c_void,
    pub(crate) event: *mut c_void,
}

pub(crate) type VisePauseSelectFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
pub(crate) type VisePauseCommandFn =
    unsafe extern "C" fn(*mut c_void, ViseHandle, *const VisePauseCommand) -> i32;

#[repr(C)]
pub(crate) struct VisePauseEntryDesc {
    pub(crate) size: u32,
    pub(crate) flags: u32,
    pub(crate) label: ViseStrView,
    pub(crate) on_select: VisePauseSelectFn,
    pub(crate) on_command: Option<VisePauseCommandFn>,
    pub(crate) user: *mut c_void,
    // ABI 1.9 icon tail (ignored safely by ABI 1.5-1.8 hosts).
    pub(crate) icon_kind: u32,
    pub(crate) icon_index: u32,
    pub(crate) icon_key: u64,
}

pub(crate) type ViseHudFn = unsafe extern "C" fn(*mut c_void, *const ViseDrawApi);
pub(crate) type ViseKeyFn = unsafe extern "C" fn(*mut c_void, u32, i32, u32);
pub(crate) type ViseLogFn = unsafe extern "C" fn(*mut c_void, i32, ViseStrView);
pub(crate) type ViseRegisterTickFn =
    unsafe extern "C" fn(*mut c_void, ViseTickFn, *mut c_void, *mut ViseHandle) -> i32;
pub(crate) type ViseUnregisterTickFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
pub(crate) type ViseInvokeNativeFn =
    unsafe extern "C" fn(*mut c_void, u64, *mut ViseNativeCtx) -> i32;
pub(crate) type ViseTargetImageFn =
    unsafe extern "C" fn(*mut c_void, *mut ViseTargetImageInfo) -> i32;
pub(crate) type ViseRegisterHudFn =
    unsafe extern "C" fn(*mut c_void, ViseHudFn, *mut c_void, *mut ViseHandle) -> i32;
pub(crate) type ViseUnregisterHudFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
pub(crate) type ViseRegisterKeyFn =
    unsafe extern "C" fn(*mut c_void, ViseKeyFn, *mut c_void, *mut ViseHandle) -> i32;
pub(crate) type ViseUnregisterKeyFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
pub(crate) type ViseRegisterPauseEntryFn =
    unsafe extern "C" fn(*mut c_void, *const VisePauseEntryDesc, *mut ViseHandle) -> i32;
pub(crate) type ViseUnregisterPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;
pub(crate) type ViseSetPausePageActiveFn =
    unsafe extern "C" fn(*mut c_void, ViseHandle, i32) -> i32;
pub(crate) type ViseReturnToPauseEntryFn = unsafe extern "C" fn(*mut c_void, ViseHandle) -> i32;

pub(crate) type ViseTickFn = unsafe extern "C" fn(*mut c_void, f64);

pub(crate) const HOST_INFO_OFF: usize = 240;

#[repr(C)]
pub(crate) struct ViseHostInfoV1 {
    pub(crate) size: u32,
    pub(crate) reserved: u32,
    pub(crate) version: ViseStrView,
    pub(crate) runner_root: ViseStrView,
    pub(crate) game_dir: ViseStrView,
    pub(crate) config_file: ViseStrView,
    pub(crate) plugins_dir: ViseStrView,
    pub(crate) scripts_dir: ViseStrView,
    pub(crate) packages_dir: ViseStrView,
    pub(crate) mods_dir: ViseStrView,
    pub(crate) profiles_dir: ViseStrView,
    pub(crate) features: *const ViseStrView,
    pub(crate) feature_count: usize,
}

pub(crate) type ViseHostInfoFn = unsafe extern "C" fn(*mut c_void, *mut ViseHostInfoV1) -> i32;
type ViseCoreGetHostInfoFn = unsafe extern "C" fn(*mut ViseHostInfoV1) -> i32;

/// Owned snapshot of host paths and release version reported via VISE ABI 1.12 `host_info`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostInfoSnapshot {
    pub(crate) version: Option<String>,
    pub(crate) runner_root: Option<PathBuf>,
    pub(crate) game_dir: Option<PathBuf>,
    pub(crate) plugins_dir: Option<PathBuf>,
}

fn str_view_to_string(view: ViseStrView) -> Option<String> {
    if view.data.is_null() || view.len == 0 || view.len > 4096 {
        return None;
    }
    // SAFETY: `view` is a borrowed UTF-8 view filled by the VISE host for this session.
    let bytes = unsafe { std::slice::from_raw_parts(view.data, view.len) };
    let text = std::str::from_utf8(bytes).ok()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn snapshot_from_raw_host_info(raw: &ViseHostInfoV1) -> Option<HostInfoSnapshot> {
    let min_size = std::mem::offset_of!(ViseHostInfoV1, plugins_dir) + size_of::<ViseStrView>();
    if (raw.size as usize) < min_size {
        return None;
    }
    let snap = HostInfoSnapshot {
        version: str_view_to_string(raw.version),
        runner_root: str_view_to_string(raw.runner_root).map(PathBuf::from),
        game_dir: str_view_to_string(raw.game_dir).map(PathBuf::from),
        plugins_dir: str_view_to_string(raw.plugins_dir).map(PathBuf::from),
    };
    if snap.version.is_none()
        && snap.runner_root.is_none()
        && snap.game_dir.is_none()
        && snap.plugins_dir.is_none()
    {
        return None;
    }
    Some(snap)
}

/// Queries VISE ABI 1.12 `host->host_info()`, falling back to `vise_core_get_host_info_v1` when
/// available on an already-loaded `vise_core.dll`.
///
/// # Safety
/// If non-null, `host` must be a valid VISE host table pointer for the active session.
pub(crate) unsafe fn query_host_info(host: *const ViseHostHeader) -> Option<HostInfoSnapshot> {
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
    // SAFETY: `ViseHostInfoV1` is a plain C ABI POD struct; caller sets `size` and `reserved = 0`.
    let mut raw: ViseHostInfoV1 = unsafe { std::mem::zeroed() };
    raw.size = size_of::<ViseHostInfoV1>() as u32;
    if let Some(host_info_fn) = host_ptr::<Option<ViseHostInfoFn>>(host, HOST_INFO_OFF).flatten() {
        // SAFETY: `host` is non-null (`host_ptr` checked it) and `raw` is properly initialized.
        if unsafe { host_info_fn((*host).ctx, &raw mut raw) } == VISE_OK {
            if let Some(snap) = snapshot_from_raw_host_info(&raw) {
                return Some(snap);
            }
        }
    }

    // SAFETY: queries an already-loaded `vise_core.dll` module without loading new DLLs and
    // invokes the documented `vise_core_get_host_info_v1` ABI 1.12 export if present.
    unsafe {
        let h = GetModuleHandleW(VISE_CORE_W.as_ptr());
        if h.is_null() {
            return None;
        }
        let raw_fn = GetProcAddress(h, c"vise_core_get_host_info_v1".as_ptr().cast())?;
        let get_info: ViseCoreGetHostInfoFn = std::mem::transmute(raw_fn);
        raw = std::mem::zeroed();
        raw.size = size_of::<ViseHostInfoV1>() as u32;
        if get_info(&raw mut raw) == VISE_OK {
            return snapshot_from_raw_host_info(&raw);
        }
    }
    None
}

#[repr(C)]
pub struct ViseHostHeader {
    pub(crate) size: u32,
    pub(crate) abi_major: u16,
    pub(crate) abi_minor: u16,
    pub(crate) ctx: *mut c_void,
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

pub(crate) fn host_ptr<T>(host: *const ViseHostHeader, byte_off: usize) -> Option<T> {
    if host.is_null() {
        return None;
    }
    // SAFETY: `host` is a valid VISE host table header; we check `size` before reading `T`.
    unsafe {
        let size = (*host).size as usize;
        if size < byte_off + size_of::<T>() {
            return None;
        }
        Some(host.cast::<u8>().add(byte_off).cast::<T>().read_unaligned())
    }
}

pub(crate) fn static_view(s: &'static str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

pub(crate) fn view_of(s: &str) -> ViseStrView {
    ViseStrView {
        data: s.as_ptr(),
        len: s.len(),
    }
}

pub(crate) unsafe fn vise_log(host: *const ViseHostHeader, level: i32, msg: &str) {
    let Some(log_fn) = host_ptr::<Option<ViseLogFn>>(host, 16).flatten() else {
        log::line(msg);
        return;
    };
    // SAFETY: caller passes the active VISE host table pointer and `msg` outlives the call.
    unsafe {
        let ctx = (*host).ctx;
        log_fn(ctx, level, view_of(msg));
    }
    log::line(msg);
}

pub(crate) unsafe fn measure_crisp_text_w(
    draw: &DrawView,
    text: &str,
    size_px: f32,
    weight: i32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    if let Some(f) = draw.measure_text_px() {
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        // SAFETY: `draw` is the active VISE draw context and `w`/`h` are valid stack outputs.
        unsafe {
            f(
                draw.ctx,
                view_of(text),
                size_px.round(),
                weight,
                &raw mut w,
                &raw mut h,
            );
        }
        if w > 0.0 {
            return w;
        }
    }
    (text.len() as f32) * size_px * 0.52
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_view_safely_handles_abi_14_truncated_struct() {
        assert_eq!(size_of::<Option<ViseLogFn>>(), size_of::<usize>());
        assert_eq!(VISE_FONT_BOLD, 2);

        // Construct an 8-byte-aligned ABI 1.4-sized buffer ending right after `measure_text`.
        let abi14_size = std::mem::offset_of!(ViseDrawApi, measure_text) + size_of::<usize>();
        let mut storage = vec![0u64; abi14_size.div_ceil(8)];
        let width_off = std::mem::offset_of!(ViseDrawApi, viewport_width);
        let height_off = std::mem::offset_of!(ViseDrawApi, viewport_height);
        // SAFETY: `storage` has at least `abi14_size` bytes with 8-byte alignment.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(storage.as_mut_ptr().cast::<u8>(), abi14_size)
        };
        bytes[0..4].copy_from_slice(&(abi14_size as u32).to_le_bytes());
        bytes[width_off..width_off + 4].copy_from_slice(&1920.0f32.to_le_bytes());
        bytes[height_off..height_off + 4].copy_from_slice(&1080.0f32.to_le_bytes());

        // SAFETY: `storage` is 8-byte aligned and properly sized to `abi14_size`.
        let view = unsafe { DrawView::from_raw(storage.as_ptr().cast::<ViseDrawApi>()) }
            .expect("ABI 1.4 draw table must be accepted");
        assert_eq!(view.viewport_width, 1920.0);
        assert_eq!(view.viewport_height, 1080.0);
        assert!(!view.has_clip());
        assert!(!view.has_canvas());
        assert!(view.draw_text_px().is_none());
        assert!(view.draw_rect_gradient().is_none());
        assert!(view.create_canvas().is_none());
    }

    #[test]
    fn vise_host_info_v1_layout_matches_abi_112() {
        assert_eq!(HOST_INFO_OFF, 240);
        assert_eq!(size_of::<ViseHostInfoV1>(), 168);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, version), 8);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, runner_root), 24);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, game_dir), 40);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, plugins_dir), 72);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, scripts_dir), 88);
        assert_eq!(std::mem::offset_of!(ViseHostInfoV1, feature_count), 160);

        // SAFETY: POD struct initialized with valid static UTF-8 views.
        let mut raw: ViseHostInfoV1 = unsafe { std::mem::zeroed() };
        raw.size = size_of::<ViseHostInfoV1>() as u32;
        raw.version = static_view("1.3.0");
        raw.runner_root = static_view(r"D:\runner");
        raw.game_dir = static_view(r"D:\game");
        let snap = snapshot_from_raw_host_info(&raw).expect("valid ABI 1.12 snapshot");
        assert_eq!(snap.version.as_deref(), Some("1.3.0"));
        assert_eq!(
            snap.runner_root.as_deref(),
            Some(std::path::Path::new(r"D:\runner"))
        );
        assert_eq!(
            snap.game_dir.as_deref(),
            Some(std::path::Path::new(r"D:\game"))
        );
        assert_eq!(snap.plugins_dir, None);
    }
}
