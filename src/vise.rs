//! VISE plugin entry (ABI 1.x). Hooks install on script tick once `target_image` is ready.

use std::ffi::{c_void, CString};
use std::fmt::Write as _;
use std::sync::atomic::{
    AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering,
};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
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

#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Rgba(pub f32, pub f32, pub f32, pub f32);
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
const VISE_FONT_BOLD: i32 = 2;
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

type ViseDrawRectFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32);
type ViseDrawRectOutlineFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);
type ViseDrawLineFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32);
type ViseDrawTextFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, f32, f32, f32, f32, i32);
type ViseMeasureTextFn = unsafe extern "C" fn(*mut c_void, ViseStrView, f32, *mut f32, *mut f32);
type ViseDrawTextPxFn =
    unsafe extern "C" fn(*mut c_void, f32, f32, ViseStrView, f32, i32, f32, f32, f32, f32, i32);
type ViseMeasureTextPxFn =
    unsafe extern "C" fn(*mut c_void, ViseStrView, f32, i32, *mut f32, *mut f32);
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
type VisePushClipRectFn = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32);
type VisePopClipRectFn = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct ViseDrawApi {
    size: u32,
    reserved: u32,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
    draw_rect: Option<ViseDrawRectFn>,
    draw_rect_outline: Option<ViseDrawRectOutlineFn>,
    draw_line: Option<ViseDrawLineFn>,
    draw_text: Option<ViseDrawTextFn>,
    measure_text: Option<ViseMeasureTextFn>,
    draw_text_px: Option<ViseDrawTextPxFn>,
    measure_text_px: Option<ViseMeasureTextPxFn>,
    // ABI 1.10: present when size >= offset_of!(ViseDrawApi, destroy_canvas) + 8.
    draw_rect_gradient: Option<ViseDrawRectGradientFn>,
    push_clip_rect: Option<VisePushClipRectFn>,
    pop_clip_rect: Option<VisePopClipRectFn>,
    create_canvas: Option<button_icons::CreateCanvasFn>,
    update_canvas: Option<button_icons::UpdateCanvasFn>,
    draw_canvas: Option<button_icons::DrawCanvasFn>,
    destroy_canvas: Option<button_icons::DestroyCanvasFn>,
}

/// Size-checked raw-pointer view over `ViseDrawApi`, avoiding `&ViseDrawApi` creation on ABI
/// 1.4-1.9 hosts whose struct is smaller than the ABI 1.10 definition.
#[derive(Clone, Copy)]
struct DrawView {
    raw: *const ViseDrawApi,
    size: usize,
    ctx: *mut c_void,
    viewport_width: f32,
    viewport_height: f32,
}

impl DrawView {
    unsafe fn from_raw(raw: *const ViseDrawApi) -> Option<Self> {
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

    fn has_clip(&self) -> bool {
        let min_size = std::mem::offset_of!(ViseDrawApi, pop_clip_rect) + size_of::<usize>();
        self.size >= min_size
    }

    fn has_canvas(&self) -> bool {
        let min_size = std::mem::offset_of!(ViseDrawApi, destroy_canvas) + size_of::<usize>();
        self.size >= min_size
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to VISE draw_rect FFI signature"
    )]
    unsafe fn draw_rect(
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
    unsafe fn draw_rect_outline(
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
    unsafe fn draw_line(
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
    unsafe fn draw_text(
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

    unsafe fn measure_text(&self, text: ViseStrView, scale: f32, w: *mut f32, h: *mut f32) {
        if let Some(f) =
            self.read_opt::<ViseMeasureTextFn>(std::mem::offset_of!(ViseDrawApi, measure_text))
        {
            // SAFETY: `self` wraps the active VISE draw context and `w`/`h` are valid outputs.
            unsafe { f(self.ctx, text, scale, w, h) };
        }
    }

    fn draw_text_px(&self) -> Option<ViseDrawTextPxFn> {
        self.read_opt::<ViseDrawTextPxFn>(std::mem::offset_of!(ViseDrawApi, draw_text_px))
    }

    fn measure_text_px(&self) -> Option<ViseMeasureTextPxFn> {
        self.read_opt::<ViseMeasureTextPxFn>(std::mem::offset_of!(ViseDrawApi, measure_text_px))
    }

    fn draw_rect_gradient(&self) -> Option<ViseDrawRectGradientFn> {
        self.read_opt::<ViseDrawRectGradientFn>(std::mem::offset_of!(
            ViseDrawApi,
            draw_rect_gradient
        ))
    }

    fn push_clip_rect(&self) -> Option<VisePushClipRectFn> {
        self.read_opt::<VisePushClipRectFn>(std::mem::offset_of!(ViseDrawApi, push_clip_rect))
    }

    fn pop_clip_rect(&self) -> Option<VisePopClipRectFn> {
        self.read_opt::<VisePopClipRectFn>(std::mem::offset_of!(ViseDrawApi, pop_clip_rect))
    }

    fn create_canvas(&self) -> Option<button_icons::CreateCanvasFn> {
        self.read_opt::<button_icons::CreateCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            create_canvas
        ))
    }

    fn update_canvas(&self) -> Option<button_icons::UpdateCanvasFn> {
        self.read_opt::<button_icons::UpdateCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            update_canvas
        ))
    }

    fn draw_canvas(&self) -> Option<button_icons::DrawCanvasFn> {
        self.read_opt::<button_icons::DrawCanvasFn>(std::mem::offset_of!(ViseDrawApi, draw_canvas))
    }

    fn destroy_canvas(&self) -> Option<button_icons::DestroyCanvasFn> {
        self.read_opt::<button_icons::DestroyCanvasFn>(std::mem::offset_of!(
            ViseDrawApi,
            destroy_canvas
        ))
    }
}

unsafe fn with_clip_rect(draw: &DrawView, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce()) {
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

unsafe fn try_draw_icon(d: &DrawView, id: IconId, rect: Rect, color: Rgba) -> bool {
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
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE ABI 1.10 draw_rect_gradient signature"
)]
unsafe fn try_draw_gradient(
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
unsafe fn draw_crisp_text(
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

static SESSION: OnceLock<Mutex<Option<HostSession>>> = OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());
static INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static INSTALL_RETRIES: AtomicU8 = AtomicU8::new(0);
static LAST_BASE_SCAN_MS: AtomicU64 = AtomicU64::new(0);
static HOST_ABI_MINOR: AtomicU16 = AtomicU16::new(0);
static HUD_ACTIVE: AtomicBool = AtomicBool::new(false);
static HUD_SEEN_FOR_INSTALL: AtomicBool = AtomicBool::new(false);
static TICKS_AFTER_HUD_FOR_INSTALL: AtomicU32 = AtomicU32::new(0);
static PAUSE_PAGE_OPEN: AtomicBool = AtomicBool::new(false);
static PAUSE_PAGE_VISIBLE: AtomicBool = AtomicBool::new(false);
static NEED_ICON_RELEASE: AtomicBool = AtomicBool::new(false);
static INPUT_IS_GAMEPAD: AtomicBool = AtomicBool::new(false);
static INPUT_DEVICE_INIT: AtomicBool = AtomicBool::new(false);
static TICK_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static PAUSE_ENTRY_UNSUPPORTED: AtomicBool = AtomicBool::new(false);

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
static CACHED_HOST: AtomicUsize = AtomicUsize::new(0);
static CACHED_INVOKE_NATIVE: AtomicUsize = AtomicUsize::new(0);
static PAUSE_ENTRY_REGISTERED: AtomicBool = AtomicBool::new(false);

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
#[derive(Clone, Copy)]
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
static TOAST_BOARD_OPEN_TRIED: AtomicBool = AtomicBool::new(false);
static HUD_FIRST_SEEN: OnceLock<Instant> = OnceLock::new();

/// Pre-opens the cross-plugin shared-memory toast board during runtime init so DX12 Present
/// never issues `CreateMutexW`/`CreateFileMappingW` syscalls or retries failed opens per frame.
pub(crate) fn preopen_toast_board() {
    let mut guard = TOAST_BOARD.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.is_none() && !TOAST_BOARD_OPEN_TRIED.swap(true, Ordering::AcqRel) {
        *guard = open_toast_board();
    }
}

fn open_toast_board() -> Option<ToastBoardHandle> {
    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    let size = size_of::<ToastBoard>() as u32;
    let invalid = -1isize as HANDLE;
    // SAFETY: creates a process-scoped named mutex + pagefile mapping sized to `ToastBoard`,
    // cleaning up partial handles on any failure path.
    unsafe {
        let pid = GetCurrentProcessId();
        let lock_name: Vec<u16> = format!("Local\\AuroViseToastBoardLock_{pid}\0")
            .encode_utf16()
            .collect();
        let mutex = CreateMutexW(std::ptr::null(), 0, lock_name.as_ptr());
        if mutex.is_null() {
            return None;
        }
        let map_name: Vec<u16> = format!("Local\\AuroViseToastBoard_{pid}\0")
            .encode_utf16()
            .collect();
        let mapping = CreateFileMappingW(
            invalid,
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            size,
            map_name.as_ptr(),
        );
        if mapping.is_null() {
            CloseHandle(mutex);
            return None;
        }
        let ptr = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size as usize);
        if ptr.is_null() {
            CloseHandle(mapping);
            CloseHandle(mutex);
            return None;
        }
        Some(ToastBoardHandle {
            mutex: mutex as usize,
            mapping: mapping as usize,
            board: ptr as usize,
        })
    }
}

fn close_toast_board() {
    TOAST_BOARD_OPEN_TRIED.store(false, Ordering::Release);
    if let Some(h) = TOAST_BOARD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        // SAFETY: `h` owns the mapped view, mapping handle, and mutex handle created above.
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

fn sanitize_toast_height(height_px: f32) -> f32 {
    if height_px.is_finite() {
        height_px.clamp(40.0, 600.0)
    } else {
        85.0
    }
}

fn board_expire_stale(board: &mut ToastBoard, now_ms: u64) -> bool {
    if board.version == 0 {
        board.version = 1;
    } else if board.version != 1 {
        return false;
    }
    if board.high_prio_wait_until_ms > now_ms.saturating_add(2_000) {
        board.high_prio_wait_until_ms = 0;
    }
    let max_future_hb = now_ms.saturating_add(1_000);
    for e in &mut board.entries {
        if e.active != 0
            && (e.heartbeat_ms > max_future_hb
                || now_ms.saturating_sub(e.heartbeat_ms) > TOAST_STALE_MS)
        {
            e.active = 0;
        }
    }
    true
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
            height_px: sanitize_toast_height(initial_height),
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
    let clamped_h = sanitize_toast_height(height_px);
    for e in &mut board.entries {
        if e.active != 0 && e.owner_key == owner_key {
            e.heartbeat_ms = now_ms;
            e.height_px = clamped_h;
        }
    }
    let mut active = [ToastBoardEntry {
        active: 0,
        priority: 0,
        owner_key: 0,
        started_ms: 0,
        heartbeat_ms: 0,
        height_px: 0.0,
        _pad: 0,
    }; MAX_VISIBLE_TOASTS];
    let mut count = 0usize;
    for &e in &board.entries {
        if e.active != 0 && count < MAX_VISIBLE_TOASTS {
            active[count] = e;
            count += 1;
        }
    }
    active[..count].sort_by_key(|e| (e.priority, e.started_ms, e.owner_key));
    let mut y = base_y;
    for e in &active[..count] {
        if e.owner_key == owner_key {
            break;
        }
        y += sanitize_toast_height(e.height_px) + gap_px;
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

fn with_toast_board<R>(timeout_ms: u32, f: impl FnOnce(&mut ToastBoard, u64) -> R) -> Option<R> {
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x0000_0080;
    let mut guard = TOAST_BOARD.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.is_none() && !TOAST_BOARD_OPEN_TRIED.swap(true, Ordering::AcqRel) {
        *guard = open_toast_board();
    }
    let h = guard.as_ref()?;
    // SAFETY: `h.mutex` serializes access to the `ToastBoard` shared view `h.board`. Access uses
    // volatile read/write of a local copy instead of forming `&mut ToastBoard` over shared memory,
    // and the mutex is always released before returning.
    unsafe {
        let wait = WaitForSingleObject(h.mutex as HANDLE, timeout_ms);
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            return None;
        }
        let now_ms = GetTickCount64();
        let board_ptr = h.board as *mut ToastBoard;
        let mut local = std::ptr::read_volatile(board_ptr);
        let result = board_expire_stale(&mut local, now_ms).then(|| {
            let out = f(&mut local, now_ms);
            std::ptr::write_volatile(board_ptr, local);
            out
        });
        ReleaseMutex(h.mutex as HANDLE);
        result
    }
}

fn board_try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> bool {
    with_toast_board(0, |board, now_ms| {
        board_try_acquire_in(board, now_ms, owner_key, priority, initial_height)
    })
    .unwrap_or(false)
}

fn board_update_and_target_y(owner_key: u64, height_px: f32, base_y: f32, gap_px: f32) -> f32 {
    with_toast_board(0, |board, now_ms| {
        board_target_y_in(board, now_ms, owner_key, height_px, base_y, gap_px)
    })
    .unwrap_or(base_y)
}

fn board_release(owner_key: u64, wait_ms: u32) {
    let _ = with_toast_board(wait_ms, |board, _now| board_release_in(board, owner_key));
}

struct ToastActiveState {
    started: Instant,
    last_frame: Instant,
    owner_key: u64,
    smooth_y: Option<f32>,
    released: bool,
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
            released: false,
        })
    }

    fn release_on_shutdown(&mut self) {
        if !self.released {
            self.released = true;
            board_release(self.owner_key, 10);
        }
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
        if !self.released {
            self.released = true;
            board_release(self.owner_key, 0);
        }
    }
}

fn clear_toast_state_on_shutdown(slot: &Mutex<Option<ToastActiveState>>) {
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(st) = guard.as_mut() {
        st.release_on_shutdown();
    }
    *guard = None;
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
    // SAFETY: `host` is a valid VISE host table header; we check `size` before reading `T`.
    unsafe {
        let size = (*host).size as usize;
        if size < byte_off + size_of::<T>() {
            return None;
        }
        Some(host.cast::<u8>().add(byte_off).cast::<T>().read_unaligned())
    }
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
        Ok(()) => match unsafe {
            // SAFETY: all view-state sites were just validated by `precheck_view_state`.
            crate::firstperson::prepare_view_state_patches(base, &hooks::HOOKS)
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
    if !from_vise && !hooks::title_base_matches_public(base, image_size) {
        return;
    }
    crate::game_input::set_target_image_base(base as u64);

    emit_log(
        host,
        VISE_LOG_INFO,
        &format!("NativeFirstPerson: probing camera hooks at base={base:#x}"),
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

fn toast_alpha(elapsed_s: f32, total_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= total_s {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((total_s - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

unsafe extern "C" fn on_pause_select(_user: *mut c_void, entry: ViseHandle) -> i32 {
    if HOST_ABI_MINOR.load(Ordering::Relaxed) < 9 && !is_gameplay_paused() {
        return 0;
    }
    {
        let mut st = PAUSE_PAGE.lock().unwrap_or_else(PoisonError::into_inner);
        st.open_with(
            fov_sync::on_foot_slot(),
            fov_sync::in_vehicle_slot(),
            fov_sync::third_person_slot(),
            fov_sync::third_person_vehicle_slot(),
            fov_sync::unlock_fov_cap_enabled(),
            fov_sync::check_updates_enabled(),
        );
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

fn release_pause_page_to_host(restore_focus: bool) {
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

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Draws a smooth warm plum-magenta backdrop using VISE ABI 1.10 `draw_rect_gradient`
/// when available, with a banded fallback on older hosts.
unsafe fn draw_vice_backdrop(d: &DrawView, alpha: f32) {
    const BANDS: usize = 128;
    let vw = d.viewport_width;
    let vh = d.viewport_height;
    let (r0, g0, b0) = (0.486f32, 0.255f32, 0.467f32); // #7C4177
    let (r1, g1, b1) = (0.298f32, 0.149f32, 0.341f32); // #4C2657
                                                       // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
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
            d.draw_rect(0.0, y0, vw, h, r, g, b, alpha, 0.0);
        }
    }
}

unsafe fn draw_toggle_pill(d: &DrawView, rect: Rect, on: bool, selected: bool, s: f32, alpha: f32) {
    let pill_w = (48.0 * s).round();
    let pill_h = (24.0 * s).round();
    let pill_x = (rect.x + rect.w - pill_w).round();
    let pill_y = (rect.y + (rect.h - pill_h) * 0.5).round();
    let pill_r = pill_h * 0.5;
    let (br, bg, bb, ba) = if on {
        (0.937, 0.459, 0.663, 0.96)
    } else if selected {
        (0.48, 0.42, 0.52, 0.65)
    } else {
        (0.31, 0.22, 0.36, 0.65)
    };
    let (or, og, ob, oa) = if on {
        if selected {
            (0.16, 0.11, 0.22, 0.55)
        } else {
            (1.0, 0.94, 0.98, 0.55)
        }
    } else if selected {
        (0.18, 0.14, 0.24, 0.65)
    } else {
        (0.92, 0.88, 0.96, 0.52)
    };
    let knob_d = (18.0 * s).round();
    let knob_pad = ((pill_h - knob_d) * 0.5).round();
    let knob_x = if on {
        pill_x + pill_w - knob_d - knob_pad
    } else {
        pill_x + knob_pad
    };
    let knob_y = pill_y + knob_pad;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            br,
            bg,
            bb,
            ba * alpha,
            pill_r,
        );
        d.draw_rect_outline(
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
        d.draw_rect(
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
        d.draw_rect_outline(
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
}

/// Draws the signature bright-white-to-translucent-lavender selected row gradient bar
/// using VISE ABI 1.10 `draw_rect_gradient` when available, with a seamless slice fallback.
unsafe fn draw_selected_row_bar(d: &DrawView, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    const SEGMENTS: usize = 128;
    let sy = y.round();
    let sh = h.round();
    let solid_w = (w * 0.32).round();
    let fade_x = x.round() + solid_w;
    let fade_w = (w - solid_w).max(0.0);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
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
            d.draw_rect(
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
            d.draw_rect(sx, sy, sw, sh, r, g, b, a, 0.0);
        }
    }
}

/// Draws a fading pink horizontal rule using ABI 1.10 `draw_rect_gradient` when available.
unsafe fn draw_fading_rule(d: &DrawView, rect: Rect, color: Rgba) {
    const SEGMENTS: usize = 24;
    let sy = rect.y.round();
    let sh = rect.h.max(1.0).round();
    let Rgba(r, g, b, max_alpha) = color;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if try_draw_gradient(
            d,
            rect.x.round(),
            sy,
            rect.w.round(),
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
        let seg_w = rect.w / (SEGMENTS as f32);
        for i in 0..SEGMENTS {
            let t = (i as f32 + 0.5) / (SEGMENTS as f32);
            let a = max_alpha * (1.0 - t) * (1.0 - t * 0.35);
            if a <= 0.002 {
                continue;
            }
            let sx = (rect.x + (i as f32) * seg_w).round();
            let nx = (rect.x + ((i + 1) as f32) * seg_w).round();
            d.draw_rect(sx, sy, (nx - sx).max(1.0), sh, r, g, b, a, 0.0);
        }
    }
}

struct BadgeGlyphSpec<'a> {
    cx: f32,
    cy: f32,
    cap_h: f32,
    keycap: &'a str,
    is_circle_badge: bool,
    ps_symbols: bool,
    color: Rgba,
    s: f32,
}

unsafe fn draw_badge_glyph(d: &DrawView, spec: &BadgeGlyphSpec<'_>) {
    let Rgba(kr, kg, kb, alpha) = spec.color;
    let (cx, cy, cap_h, s) = (spec.cx, spec.cy, spec.cap_h, spec.s);
    let keycap = spec.keycap;
    let is_circle_badge = spec.is_circle_badge;
    let ps_symbols = spec.ps_symbols;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if is_circle_badge && ps_symbols {
            if keycap == "O" {
                let rad = (cap_h * 0.28).round();
                d.draw_rect_outline(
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
                d.draw_line(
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
                d.draw_line(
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
}

unsafe fn measure_crisp_text_w(draw: &DrawView, text: &str, size_px: f32, weight: i32) -> f32 {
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

unsafe fn try_draw_inline_badge_icon(
    d: &DrawView,
    line_rect: Rect,
    keycap: &str,
    input: InputStyle,
    s: f32,
    alpha: f32,
) -> Option<f32> {
    let icon_sz = (24.0 * s).round();
    let icon_y = (line_rect.y + (line_rect.h - icon_sz) * 0.5 + 0.5 * s).round();
    let tint = Rgba(0.98, 0.97, 1.0, 0.96 * alpha);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if input.is_pad && matches!(keycap, "LB / RB" | "L1 / R1" | "L / R") {
            let (left_ic, right_ic) = match input.pad_kind {
                pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
                pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
                pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
            };
            let gap = (3.0 * s).round();
            if try_draw_icon(
                d,
                left_ic,
                Rect {
                    x: line_rect.x,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                tint,
            ) && try_draw_icon(
                d,
                right_ic,
                Rect {
                    x: line_rect.x + icon_sz + gap,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                tint,
            ) {
                return Some(icon_sz * 2.0 + gap);
            }
        }
        let icon = icon_for_single(keycap, input.is_pad, input.pad_kind)?;
        try_draw_icon(
            d,
            icon,
            Rect {
                x: line_rect.x,
                y: icon_y,
                w: icon_sz,
                h: icon_sz,
            },
            tint,
        )
        .then_some(icon_sz)
    }
}

struct InlineBadgeSpec<'a> {
    x: f32,
    line_y: f32,
    text_size: f32,
    keycap: &'a str,
    is_circle_badge: bool,
    ps_symbols: bool,
    input: InputStyle,
    s: f32,
    alpha: f32,
}

unsafe fn draw_inline_badge(d: &DrawView, spec: &InlineBadgeSpec<'_>) -> f32 {
    let (x, line_y, text_size, s, alpha) =
        (spec.x, spec.line_y, spec.text_size, spec.s, spec.alpha);
    let keycap = spec.keycap;
    let is_circle_badge = spec.is_circle_badge;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(w) = try_draw_inline_badge_icon(
            d,
            Rect {
                x,
                y: line_y,
                w: 0.0,
                h: text_size,
            },
            keycap,
            spec.input,
            s,
            alpha,
        ) {
            return w;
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
            d.draw_rect(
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
            d.draw_rect_outline(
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
            &BadgeGlyphSpec {
                cx: x + cap_w * 0.5,
                cy: cap_y + cap_h * 0.5,
                cap_h,
                keycap,
                is_circle_badge,
                ps_symbols: spec.ps_symbols,
                color: Rgba(kr, kg, kb, alpha),
                s,
            },
        );
        cap_w
    }
}

unsafe fn draw_rich_desc_line(
    d: &DrawView,
    pos: (f32, f32),
    text: &str,
    size_px: f32,
    color: Rgba,
    input: InputStyle,
    s: f32,
) {
    let (start_x, y) = pos;
    let Rgba(r, g, b, a) = color;
    let is_pad = input.is_pad;
    let kind = input.pad_kind;
    let mut cx = start_x;
    let mut rest = text;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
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
                if is_pad {
                    match kind {
                        pause_menu::GamepadKind::PlayStation => ("X", true, true),
                        pause_menu::GamepadKind::Nintendo => ("B", true, false),
                        pause_menu::GamepadKind::Xbox => ("A", true, false),
                    }
                } else {
                    ("Enter", false, false)
                }
            } else if tok == "dpad_lr" {
                ("DPAD_LR", false, false)
            } else if tok == "fast_step" {
                if is_pad {
                    match kind {
                        pause_menu::GamepadKind::PlayStation => ("L1 / R1", false, false),
                        pause_menu::GamepadKind::Nintendo => ("L / R", false, false),
                        pause_menu::GamepadKind::Xbox => ("LB / RB", false, false),
                    }
                } else {
                    ("Shift", false, false)
                }
            } else {
                (tok, false, false)
            };
            cx += 2.0 * s;
            cx += draw_inline_badge(
                d,
                &InlineBadgeSpec {
                    x: cx,
                    line_y: y,
                    text_size: size_px,
                    keycap,
                    is_circle_badge: circle,
                    ps_symbols: ps,
                    input,
                    s,
                    alpha: a,
                },
            );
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
}

#[derive(Clone, Copy)]
enum FooterBadgeStyle {
    Keycap,
    Circle { ps_symbols: bool },
}

struct FooterPromptSpec<'a> {
    right_x: f32,
    y: f32,
    h: f32,
    label: &'a str,
    keycap: &'a str,
    keycap_w: f32,
    badge: FooterBadgeStyle,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
    hovered: bool,
    s: f32,
    alpha: f32,
}

unsafe fn try_draw_footer_prompt_icon(
    d: &DrawView,
    p: &FooterPromptSpec<'_>,
    label_size: f32,
    label_y: f32,
) -> Option<(f32, f32)> {
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if p.is_pad && matches!(p.keycap, "LB / RB" | "L1 / R1" | "L / R") {
            let (left_ic, right_ic) = match p.kind {
                pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
                pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
                pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
            };
            let icon_sz = (28.0 * p.s).round();
            let gap = (4.0 * p.s).round();
            let icon_y = (p.y + (p.h - icon_sz) * 0.5).round();
            let rx = (p.right_x - icon_sz).round();
            let lx = (rx - gap - icon_sz).round();
            if try_draw_icon(
                d,
                right_ic,
                Rect {
                    x: rx,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(0.98, 0.97, 1.0, p.alpha),
            ) && try_draw_icon(
                d,
                left_ic,
                Rect {
                    x: lx,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(0.98, 0.97, 1.0, p.alpha),
            ) {
                let label_x = lx - 8.0 * p.s;
                draw_crisp_text(
                    d,
                    label_x,
                    label_y,
                    view_of(p.label),
                    label_size,
                    VISE_FONT_BOLD,
                    0.98,
                    0.97,
                    1.0,
                    (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
                let lw = measure_crisp_text_w(d, p.label, label_size, VISE_FONT_BOLD);
                let left_x = label_x - lw;
                return Some((left_x, p.right_x - left_x));
            }
        }
        let icon = icon_for_single(p.keycap, p.is_pad, p.kind)?;
        let icon_sz = (28.0 * p.s).round();
        let icon_x = (p.right_x - icon_sz).round();
        let icon_y = (p.y + (p.h - icon_sz) * 0.5).round();
        if !try_draw_icon(
            d,
            icon,
            Rect {
                x: icon_x,
                y: icon_y,
                w: icon_sz,
                h: icon_sz,
            },
            Rgba(
                0.98,
                0.97,
                1.0,
                (if p.hovered { 1.0 } else { 0.96 }) * p.alpha,
            ),
        ) {
            return None;
        }
        let label_x = icon_x - 8.0 * p.s;
        draw_crisp_text(
            d,
            label_x,
            label_y,
            view_of(p.label),
            label_size,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        let lw = measure_crisp_text_w(d, p.label, label_size, VISE_FONT_BOLD);
        let left_x = label_x - lw;
        Some((left_x, p.right_x - left_x))
    }
}

/// Draws a native bottom-right prompt (`LABEL [ICON]`) with real embedded button sprites
/// (falling back to crisp drawn badges on VISE < ABI 1.10).
unsafe fn draw_footer_prompt(d: &DrawView, p: &FooterPromptSpec<'_>) -> (f32, f32) {
    let label_size = 15.0 * p.s;
    let label_y = p.y + (p.h - label_size) * 0.5 - 0.5 * p.s;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(bounds) = try_draw_footer_prompt_icon(d, p, label_size, label_y) {
            return bounds;
        }
        let (is_circle_badge, ps_symbols) = match p.badge {
            FooterBadgeStyle::Keycap => (false, false),
            FooterBadgeStyle::Circle { ps_symbols } => (true, ps_symbols),
        };
        let cap_h = (24.0 * p.s).round();
        let cap_w = if is_circle_badge {
            cap_h
        } else {
            p.keycap_w.round()
        };
        let cap_x = (p.right_x - cap_w).round();
        let cap_y = (p.y + (p.h - cap_h) * 0.5).round();
        let radius = if is_circle_badge {
            cap_h * 0.5
        } else {
            4.0 * p.s
        };
        let label_x = cap_x - 8.0 * p.s;
        draw_crisp_text(
            d,
            label_x,
            label_y,
            view_of(p.label),
            label_size,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        if is_circle_badge || p.hovered {
            d.draw_rect(
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.98,
                0.97,
                1.0,
                0.96 * p.alpha,
                radius,
            );
        } else {
            d.draw_rect_outline(
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.96,
                0.95,
                0.99,
                0.80 * p.alpha,
                radius,
                (1.3 * p.s).max(1.0),
            );
        }
        let dark_glyph = is_circle_badge || p.hovered;
        let (kr, kg, kb) = if dark_glyph {
            (0.10, 0.08, 0.14)
        } else {
            (0.96, 0.96, 0.99)
        };
        draw_badge_glyph(
            d,
            &BadgeGlyphSpec {
                cx: cap_x + cap_w * 0.5,
                cy: cap_y + cap_h * 0.5,
                cap_h,
                keycap: p.keycap,
                is_circle_badge,
                ps_symbols,
                color: Rgba(kr, kg, kb, p.alpha),
                s: p.s,
            },
        );
        let est_label_w = (p.label.len() as f32) * label_size * 0.55;
        let left_x = label_x - est_label_w;
        (left_x, p.right_x - left_x)
    }
}

struct PausePageLayout {
    vw: f32,
    vh: f32,
    s: f32,
    left_x: f32,
    left_w: f32,
    right_x: f32,
    right_w: f32,
    list_top: f32,
    header_h: f32,
    section_gap: f32,
    row_h: f32,
    row_right_x: f32,
    val_col_w: f32,
    track_w: f32,
    track_x: f32,
    footer_h: f32,
    footer_y: f32,
    back_right_x: f32,
    back_hit_x: f32,
}

#[derive(Clone, Copy)]
struct InputStyle {
    is_pad: bool,
    pad_kind: pause_menu::GamepadKind,
}

struct StackBuf {
    buf: [u8; 32],
    len: usize,
}

impl StackBuf {
    const fn new() -> Self {
        Self {
            buf: [0; 32],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl std::fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let rem = self.buf.len().saturating_sub(self.len);
        let mut take = s.len().min(rem);
        while take > 0 && !s.is_char_boundary(take) {
            take -= 1;
        }
        self.buf[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

impl PausePageLayout {
    unsafe fn new(d: &DrawView, is_pad: bool) -> Self {
        let vw = d.viewport_width;
        let vh = d.viewport_height;
        let s = (vh / 1080.0).clamp(0.75, 2.0);
        let margin_x = 34.0 * s;
        let left_x = margin_x;
        let left_w = (vw * 0.485).clamp(520.0 * s, 932.0 * s);
        let right_x = left_x + left_w + (vw * 0.105).clamp(84.0 * s, 210.0 * s);
        let right_w = (vw - right_x - margin_x).max(220.0 * s);
        let val_col_w = 112.0 * s;
        let track_w = (left_w * 0.21).clamp(155.0 * s, 200.0 * s);
        let track_x = left_x + left_w - val_col_w - track_w;
        let footer_h = 34.0 * s;
        let footer_y = vh - 52.0 * s;
        let back_right_x = vw - margin_x;
        // SAFETY: `d` is the active VISE draw context for this frame.
        let back_label_w = unsafe { measure_crisp_text_w(d, "BACK", 15.0 * s, VISE_FONT_BOLD) };
        let back_icon_w = if button_icons::canvases_usable(d.has_canvas(), monotonic_ms()) {
            (28.0 * s).round()
        } else if is_pad {
            (24.0 * s).round()
        } else {
            (44.0 * s).round()
        };
        let back_hit_w = back_label_w + 8.0 * s + back_icon_w + 6.0 * s;
        Self {
            vw,
            vh,
            s,
            left_x,
            left_w,
            right_x,
            right_w,
            list_top: 152.0 * s,
            header_h: 38.0 * s,
            section_gap: 22.0 * s,
            row_h: 54.0 * s,
            row_right_x: left_x + left_w - 22.0 * s,
            val_col_w,
            track_w,
            track_x,
            footer_h,
            footer_y,
            back_right_x,
            back_hit_x: back_right_x - back_hit_w,
        }
    }

    /// Row Y offset relative to `list_top` for the two sections:
    /// FIELD OF VIEW (`0..=3`) and GENERAL (`4..=6`).
    fn row_y_rel(&self, idx: usize) -> f32 {
        if idx < 4 {
            self.header_h + (idx as f32) * self.row_h
        } else {
            self.header_h
                + 4.0 * self.row_h
                + self.section_gap
                + self.header_h
                + ((idx - 4) as f32) * self.row_h
        }
    }
}

fn apply_fov_slider_drag(st: &mut PausePageState, row: usize, mx: f32, layout: &PausePageLayout) {
    let frac = ((mx - layout.track_x) / layout.track_w).clamp(0.0, 1.0);
    let slot = pause_menu::slot_from_fraction(frac, st.max_fov());
    let target = match row {
        0 => &mut st.foot_slot,
        1 => &mut st.vehicle_slot,
        2 => &mut st.third_person_slot,
        3 => &mut st.third_person_vehicle_slot,
        _ => return,
    };
    if *target != slot {
        *target = slot;
        st.dirty_fov = true;
    }
}

fn handle_pause_mouse_input(
    st: &mut PausePageState,
    layout: &PausePageLayout,
    mouse: Option<(f32, f32, bool)>,
) -> bool {
    let Some((mx, my, raw_down)) = mouse else {
        MOUSE_TRACKER
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .on_unfocused();
        return false;
    };
    let mut mt = MOUSE_TRACKER.lock().unwrap_or_else(PoisonError::into_inner);
    let (just_pressed, down, moved) = mt.update(mx, my, raw_down);
    if moved || just_pressed {
        INPUT_IS_GAMEPAD.store(false, Ordering::Release);
    }
    let back_hovered = mx >= layout.back_hit_x
        && mx <= layout.back_right_x
        && my >= layout.footer_y
        && my <= layout.footer_y + layout.footer_h;

    if let Some(drag_row) = mt.dragging_row() {
        if down {
            st.selected = drag_row;
            apply_fov_slider_drag(st, drag_row, mx, layout);
        }
        return back_hovered;
    }
    if just_pressed && back_hovered {
        st.apply(MenuAction::Back);
        return back_hovered;
    }
    if !moved && !just_pressed {
        return back_hovered;
    }
    for idx in 0..MenuRow::COUNT {
        let ry = layout.list_top + layout.row_y_rel(idx);
        let in_row = mx >= layout.left_x
            && mx <= layout.left_x + layout.left_w
            && my >= ry
            && my <= ry + layout.row_h;
        if !in_row {
            continue;
        }
        st.selected = idx;
        if just_pressed {
            match MenuRow::from_index(idx) {
                MenuRow::OnFootFov
                | MenuRow::InVehicleFov
                | MenuRow::ThirdPersonFov
                | MenuRow::ThirdPersonVehicleFov => {
                    if mx >= layout.track_x - 16.0 * layout.s
                        && mx <= layout.track_x + layout.track_w + 16.0 * layout.s
                    {
                        mt.set_dragging_row(Some(idx));
                        apply_fov_slider_drag(st, idx, mx, layout);
                    }
                }
                MenuRow::UnlockFovCap | MenuRow::UpdateAlerts | MenuRow::ResetDefaults => {
                    st.apply(MenuAction::Accept);
                }
            }
        }
        break;
    }
    back_hovered
}

fn advance_open_pause_page(layout: &PausePageLayout) -> (PausePageState, f32, f32, bool) {
    // Poll gamepad + keyboard fallback on the render thread because script ticks pause in Pause Menu.
    let pad_action = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let (key_actions, key_count) = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let mouse = pause_menu::query_mouse(layout.vw, layout.vh);

    let (st, should_close, back_hovered) = {
        let mut st = PAUSE_PAGE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(action) = pad_action {
            INPUT_IS_GAMEPAD.store(true, Ordering::Release);
            st.apply(action);
        }
        if key_count > 0 {
            INPUT_IS_GAMEPAD.store(false, Ordering::Release);
        }
        for &act in &key_actions[..key_count] {
            st.apply(act);
        }
        let back_hovered = handle_pause_mouse_input(&mut st, layout, mouse);
        st.flush_to_config();
        let snapshot = *st;
        let should_close = st.close_requested;
        if should_close {
            st.close();
        }
        (snapshot, should_close, back_hovered)
    };

    if should_close {
        fov_sync::request_ini_flush_now();
        // Keep PAUSE_PAGE_VISIBLE true and hold pause-page ownership until fade-out finishes
        // and Back/Esc is released + settled so it never exits the Pause Menu.
        PAUSE_PAGE_OPEN.store(false, Ordering::Release);
        let now = Instant::now();
        let back_released_at = (!pause_menu::is_back_input_held()).then_some(now);
        *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = PauseAnim::FadingOut {
            started: now,
            back_released_at,
            snapshot: st,
        };
        return (st, 1.0, 0.0, back_hovered);
    }
    let anim = *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner);
    let t = match anim {
        PauseAnim::FadingIn(t0) => ease_out_cubic(t0.elapsed().as_secs_f32() / PAUSE_FADE_IN_S),
        _ => 1.0,
    };
    (st, t, (1.0 - t) * 8.0 * layout.s, back_hovered)
}

fn advance_fading_out_pause_page(
    layout: &PausePageLayout,
) -> Option<(PausePageState, f32, f32, bool)> {
    let mut anim_guard = PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner);
    let PauseAnim::FadingOut {
        started,
        mut back_released_at,
        snapshot,
    } = *anim_guard
    else {
        drop(anim_guard);
        PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
        return None;
    };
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
        NEED_ICON_RELEASE.store(true, Ordering::Release);
        release_pause_page_to_host(true);
        return None;
    }
    *anim_guard = PauseAnim::FadingOut {
        started,
        back_released_at,
        snapshot,
    };
    drop(anim_guard);
    if p >= 1.0 {
        return None;
    }
    let t = 1.0 - ease_out_cubic(p);
    Some((snapshot, t, (1.0 - t) * 6.0 * layout.s, false))
}

unsafe fn draw_pause_page_header(
    d: &DrawView,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
) {
    let s = layout.s;
    let tab_y = (66.0 * s + y_offset * 0.4).round();
    let tab_w = 100.0 * s;
    let tab_h = 28.0 * s;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            layout.left_x,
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
        d.draw_rect(
            layout.left_x.round(),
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
            layout.left_x + tab_w * 0.5,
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
            layout.left_x + tab_w + 16.0 * s,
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
            Rect {
                x: layout.left_x,
                y: tab_y + tab_h + 1.0,
                w: layout.left_w * 1.1,
                h: 1.0,
            },
            Rgba(1.0, 1.0, 1.0, 0.18 * alpha),
        );
    }
}

fn slider_slot_and_label(st: &PausePageState, idx: usize) -> (u8, StackBuf) {
    let mut buf = StackBuf::new();
    match idx {
        0 => {
            pause_menu::write_foot_label(&mut buf, st.foot_slot);
            (st.foot_slot, buf)
        }
        1 => {
            pause_menu::write_vehicle_label(&mut buf, st.vehicle_slot);
            (st.vehicle_slot, buf)
        }
        2 => {
            if st.third_person_slot == 0 {
                let _ = buf.write_str("Default");
            } else {
                let _ = write!(&mut buf, "{}", st.third_person_slot);
            }
            (st.third_person_slot, buf)
        }
        _ => {
            if st.third_person_vehicle_slot == 0 {
                let _ = buf.write_str("Inherit");
            } else {
                let _ = write!(&mut buf, "{}", st.third_person_vehicle_slot);
            }
            (st.third_person_vehicle_slot, buf)
        }
    }
}

unsafe fn draw_pause_slider_row(
    d: &DrawView,
    st: &PausePageState,
    idx: usize,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_color: Rgba,
) {
    let s = layout.s;
    let alpha = label_color.3;
    let (slot, val_text) = slider_slot_and_label(st, idx);
    let frac = pause_menu::slot_fraction(slot, st.max_fov());
    let track_h = (8.0 * s).round();
    let track_y = (ry + (layout.row_h - track_h) * 0.5).round();
    let tx = layout.track_x.round();
    let tw = layout.track_w.round();
    let thumb_w = (3.0 * s).round().max(2.0);
    let thumb_h = (16.0 * s).round();
    let thumb_x = (tx + tw * frac - thumb_w * 0.5).round();
    let thumb_y = (ry + (layout.row_h - thumb_h) * 0.5).round();
    let val_size = 17.5 * s;
    let Rgba(lr, lg, lb, la) = label_color;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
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
            d.draw_rect(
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
        d.draw_rect_outline(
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
        d.draw_rect(
            thumb_x, thumb_y, thumb_w, thumb_h, 0.99, 0.98, 1.0, alpha, 0.0,
        );
        d.draw_rect_outline(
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
        draw_crisp_text(
            d,
            layout.left_x + layout.left_w - layout.val_col_w * 0.5,
            ry + (layout.row_h - val_size) * 0.5 - 1.0 * s,
            view_of(val_text.as_str()),
            val_size,
            VISE_FONT_REGULAR,
            lr,
            lg,
            lb,
            la,
            VISE_TEXT_ALIGN_CENTER,
        );
    }
}

unsafe fn draw_pause_toggle_row(
    d: &DrawView,
    on: bool,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_color: Rgba,
) {
    let s = layout.s;
    let text = if on { "On" } else { "Off" };
    let val_size = 17.5 * s;
    let Rgba(lr, lg, lb, la) = label_color;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_toggle_pill(
            d,
            Rect {
                x: layout.left_x,
                y: ry,
                w: layout.row_right_x - layout.left_x,
                h: layout.row_h,
            },
            on,
            selected,
            s,
            la,
        );
        draw_crisp_text(
            d,
            layout.row_right_x - 62.0 * s,
            ry + (layout.row_h - val_size) * 0.5 - 1.0 * s,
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
}

struct ResetBadgeSpec<'a> {
    ry: f32,
    selected: bool,
    input: InputStyle,
    keycap: &'a str,
    prompt: &'a str,
    label_color: Rgba,
    alpha: f32,
}

unsafe fn draw_pause_reset_fallback_badge(
    d: &DrawView,
    layout: &PausePageLayout,
    spec: &ResetBadgeSpec<'_>,
) {
    let s = layout.s;
    let (ry, selected, keycap, prompt, alpha) =
        (spec.ry, spec.selected, spec.keycap, spec.prompt, spec.alpha);
    let is_pad = spec.input.is_pad;
    let is_ps = is_pad && spec.input.pad_kind == pause_menu::GamepadKind::PlayStation;
    let Rgba(lr, lg, lb, _) = spec.label_color;
    let text_size = 16.0 * s;
    let cap_h = (22.0 * s).round();
    let cap_w = if is_pad { cap_h } else { (48.0 * s).round() };
    let cap_x = (layout.row_right_x - cap_w).round();
    let cap_y = (ry + (layout.row_h - cap_h) * 0.5).round();
    let radius = if is_pad { cap_h * 0.5 } else { 4.0 * s };
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            cap_x - 8.0 * s,
            ry + (layout.row_h - text_size) * 0.5 - 1.0 * s,
            view_of(prompt),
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
            d.draw_rect(cap_x, cap_y, cap_w, cap_h, br, bg, bb, 0.95 * alpha, radius);
            let (gr, gg, gb) = if selected {
                (0.98, 0.97, 1.0)
            } else {
                (0.10, 0.08, 0.14)
            };
            draw_badge_glyph(
                d,
                &BadgeGlyphSpec {
                    cx: cap_x + cap_w * 0.5,
                    cy: cap_y + cap_h * 0.5,
                    cap_h,
                    keycap,
                    is_circle_badge: true,
                    ps_symbols: is_ps,
                    color: Rgba(gr, gg, gb, alpha),
                    s,
                },
            );
        } else {
            d.draw_rect_outline(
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
                &BadgeGlyphSpec {
                    cx: cap_x + cap_w * 0.5,
                    cy: cap_y + cap_h * 0.5,
                    cap_h,
                    keycap,
                    is_circle_badge: false,
                    ps_symbols: false,
                    color: Rgba(lr, lg, lb, (if selected { 0.90 } else { 0.82 }) * alpha),
                    s,
                },
            );
        }
    }
}

unsafe fn draw_pause_reset_row(
    d: &DrawView,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_rgba: (f32, f32, f32, f32),
    alpha: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let (lr, lg, lb, _) = label_rgba;
    let is_pad = input.is_pad;
    let kind = input.pad_kind;
    let keycap = if is_pad {
        match kind {
            pause_menu::GamepadKind::PlayStation => "X",
            pause_menu::GamepadKind::Nintendo => "B",
            pause_menu::GamepadKind::Xbox => "A",
        }
    } else {
        "Enter"
    };
    let text_size = 16.0 * s;
    let prompt = if is_pad { "Press" } else { "Click /" };
    let icon_sz = (25.0 * s).round();
    let icon_x = (layout.row_right_x - icon_sz).round();
    let icon_y = (ry + (layout.row_h - icon_sz) * 0.5).round();

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(icon) = icon_for_single(keycap, is_pad, kind) {
            if try_draw_icon(
                d,
                icon,
                Rect {
                    x: icon_x,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(lr, lg, lb, (if selected { 0.92 } else { 0.88 }) * alpha),
            ) {
                draw_crisp_text(
                    d,
                    icon_x - 8.0 * s,
                    ry + (layout.row_h - text_size) * 0.5 - 1.0 * s,
                    view_of(prompt),
                    text_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    (if selected { 0.85 } else { 0.70 }) * alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
                return;
            }
        }
        draw_pause_reset_fallback_badge(
            d,
            layout,
            &ResetBadgeSpec {
                ry,
                selected,
                input,
                keycap,
                prompt,
                label_color: Rgba(lr, lg, lb, label_rgba.3),
                alpha,
            },
        );
    }
}

unsafe fn draw_pause_section_headers_and_counter(
    d: &DrawView,
    selected_idx: usize,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
) {
    let s = layout.s;
    let fov_hdr_y = (layout.list_top + y_offset + 6.0 * s).round();
    let gen_hdr_y = (layout.list_top
        + layout.header_h
        + 4.0 * layout.row_h
        + layout.section_gap
        + y_offset
        + 6.0 * s)
        .round();
    let counter_y =
        layout.list_top + layout.row_y_rel(MenuRow::COUNT - 1) + layout.row_h + 36.0 * s + y_offset;
    let mut cur_str = StackBuf::new();
    let _ = write!(&mut cur_str, "{}", selected_idx + 1);
    let mut total_str = StackBuf::new();
    let _ = write!(&mut total_str, "/  {}", MenuRow::COUNT);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            layout.left_x,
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
        draw_crisp_text(
            d,
            layout.left_x,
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
        draw_crisp_text(
            d,
            layout.left_x,
            counter_y,
            view_of(cur_str.as_str()),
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
            layout.left_x + 22.0 * s,
            counter_y,
            view_of(total_str.as_str()),
            17.5 * s,
            VISE_FONT_REGULAR,
            0.90,
            0.86,
            0.94,
            0.58 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
    }
}

unsafe fn draw_pause_rows(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
    input: InputStyle,
) {
    const LABELS: [&str; MenuRow::COUNT] = [
        "On-Foot FOV",
        "In-Vehicle FOV",
        "Third-Person FOV",
        "Third-Person Vehicle FOV",
        "Unlock Upper FOV Cap",
        "Startup Update Alerts",
        "Reset FOV to Default",
    ];
    let s = layout.s;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_pause_section_headers_and_counter(d, st.selected, layout, alpha, y_offset);

        for (idx, label) in LABELS.iter().enumerate() {
            let ry = (layout.list_top + layout.row_y_rel(idx) + y_offset).round();
            let selected = st.selected == idx;
            if selected {
                draw_selected_row_bar(d, layout.left_x, ry, layout.left_w, layout.row_h, alpha);
            }
            d.draw_rect(
                layout.left_x.round(),
                (ry + layout.row_h - 1.0).round(),
                layout.left_w.round(),
                1.0,
                1.0,
                1.0,
                1.0,
                0.13 * alpha,
                0.0,
            );
            let label_rgba = if selected {
                (0.10, 0.07, 0.14, alpha)
            } else {
                (0.95, 0.93, 0.98, 0.90 * alpha)
            };
            let label_size = 18.0 * s;
            draw_crisp_text(
                d,
                layout.left_x + 18.0 * s,
                ry + (layout.row_h - label_size) * 0.5 - 1.0 * s,
                view_of(label),
                label_size,
                VISE_FONT_REGULAR,
                label_rgba.0,
                label_rgba.1,
                label_rgba.2,
                label_rgba.3,
                VISE_TEXT_ALIGN_LEFT,
            );
            match MenuRow::from_index(idx) {
                MenuRow::OnFootFov
                | MenuRow::InVehicleFov
                | MenuRow::ThirdPersonFov
                | MenuRow::ThirdPersonVehicleFov => {
                    draw_pause_slider_row(
                        d,
                        st,
                        idx,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::UnlockFovCap => {
                    draw_pause_toggle_row(
                        d,
                        st.unlock_fov_cap,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::UpdateAlerts => {
                    draw_pause_toggle_row(
                        d,
                        st.check_updates,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::ResetDefaults => {
                    draw_pause_reset_row(d, ry, layout, selected, label_rgba, alpha, input);
                }
            }
        }
    }
}

fn pause_row_description(
    st: &PausePageState,
    is_pad: bool,
) -> (&'static str, &'static str, &'static str) {
    match MenuRow::from_index(st.selected) {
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
    }
}

unsafe fn draw_pause_description(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let is_pad = input.is_pad;
    let (desc_title, desc_line1, desc_line2) = pause_row_description(st, is_pad);
    let desc_top = 176.0 * s + y_offset;
    let clip_h = (layout.footer_y - desc_top).max(160.0 * s);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        with_clip_rect(d, layout.right_x, desc_top, layout.right_w, clip_h, || {
            draw_crisp_text(
                d,
                layout.right_x,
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
                Rect {
                    x: layout.right_x,
                    y: desc_top + 34.0 * s,
                    w: layout.right_w.min(520.0 * s),
                    h: 1.5 * s,
                },
                Rgba(0.94, 0.46, 0.66, 0.85 * alpha),
            );
            draw_rich_desc_line(
                d,
                (layout.right_x, desc_top + 56.0 * s),
                desc_line1,
                17.5 * s,
                Rgba(0.96, 0.94, 0.98, 0.94 * alpha),
                input,
                s,
            );
            draw_rich_desc_line(
                d,
                (layout.right_x, desc_top + 98.0 * s),
                desc_line2,
                16.5 * s,
                Rgba(0.90, 0.86, 0.94, 0.88 * alpha),
                input,
                s,
            );
        });
    }
}

struct FooterKeys {
    back_key: &'static str,
    back_w: f32,
    fast_key: &'static str,
    fast_w: f32,
    adj_label: &'static str,
    adj_key: &'static str,
    adj_w: f32,
    adj_badge: FooterBadgeStyle,
    back_badge: FooterBadgeStyle,
}

fn footer_prompt_keys(
    is_pad: bool,
    pad_kind: pause_menu::GamepadKind,
    on_slider: bool,
    s: f32,
) -> FooterKeys {
    let adj_label = if on_slider { "ADJUST" } else { "SELECT" };
    if !is_pad {
        return FooterKeys {
            back_key: "Esc",
            back_w: 44.0 * s,
            fast_key: "Shift",
            fast_w: 52.0 * s,
            adj_label,
            adj_key: if on_slider { "DPAD_LR" } else { "Enter" },
            adj_w: if on_slider { 56.0 * s } else { 50.0 * s },
            adj_badge: FooterBadgeStyle::Keycap,
            back_badge: FooterBadgeStyle::Keycap,
        };
    }
    let is_ps = pad_kind == pause_menu::GamepadKind::PlayStation;
    let (back_key, fast_key, fast_w, select_key) = match pad_kind {
        pause_menu::GamepadKind::PlayStation => ("O", "L1 / R1", 68.0 * s, "X"),
        pause_menu::GamepadKind::Nintendo => ("A", "L / R", 56.0 * s, "B"),
        pause_menu::GamepadKind::Xbox => ("B", "LB / RB", 68.0 * s, "A"),
    };
    FooterKeys {
        back_key,
        back_w: 24.0 * s,
        fast_key,
        fast_w,
        adj_label,
        adj_key: if on_slider { "DPAD_LR" } else { select_key },
        adj_w: if on_slider { 46.0 * s } else { 24.0 * s },
        adj_badge: if on_slider {
            FooterBadgeStyle::Keycap
        } else {
            FooterBadgeStyle::Circle { ps_symbols: is_ps }
        },
        back_badge: FooterBadgeStyle::Circle { ps_symbols: is_ps },
    }
}

unsafe fn draw_pause_footer(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    back_hovered: bool,
    alpha: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let is_pad = input.is_pad;
    let pad_kind = input.pad_kind;
    let on_slider = matches!(
        MenuRow::from_index(st.selected),
        MenuRow::OnFootFov
            | MenuRow::InVehicleFov
            | MenuRow::ThirdPersonFov
            | MenuRow::ThirdPersonVehicleFov
    );
    let keys = footer_prompt_keys(is_pad, pad_kind, on_slider, s);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        let (back_left, _) = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: layout.back_right_x,
                y: layout.footer_y,
                h: layout.footer_h,
                label: "BACK",
                keycap: keys.back_key,
                keycap_w: keys.back_w,
                badge: keys.back_badge,
                is_pad,
                kind: pad_kind,
                hovered: back_hovered,
                s,
                alpha,
            },
        );
        let (adj_left, _) = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: back_left - 22.0 * s,
                y: layout.footer_y,
                h: layout.footer_h,
                label: keys.adj_label,
                keycap: keys.adj_key,
                keycap_w: keys.adj_w,
                badge: keys.adj_badge,
                is_pad,
                kind: pad_kind,
                hovered: false,
                s,
                alpha,
            },
        );
        let _ = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: adj_left - 22.0 * s,
                y: layout.footer_y,
                h: layout.footer_h,
                label: "STEP +/-5",
                keycap: keys.fast_key,
                keycap_w: keys.fast_w,
                badge: FooterBadgeStyle::Keycap,
                is_pad,
                kind: pad_kind,
                hovered: false,
                s,
                alpha,
            },
        );
    }
}

unsafe fn draw_and_update_pause_page(d: &DrawView) {
    let input = InputStyle {
        is_pad: INPUT_IS_GAMEPAD.load(Ordering::Acquire),
        pad_kind: pause_menu::last_gamepad_kind(),
    };
    // SAFETY: `d` is the active VISE draw context for this frame.
    let layout = unsafe { PausePageLayout::new(d, input.is_pad) };
    let (st, alpha, y_offset, back_hovered) = if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        advance_open_pause_page(&layout)
    } else if let Some(frame) = advance_fading_out_pause_page(&layout) {
        frame
    } else {
        return;
    };

    if alpha <= 0.001 {
        return;
    }

    button_icons::begin_frame();
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_vice_backdrop(d, alpha);
        draw_pause_page_header(d, &layout, alpha, y_offset);
        draw_pause_rows(d, &st, &layout, alpha, y_offset, input);
        draw_pause_description(d, &st, &layout, alpha, y_offset, input);
        draw_pause_footer(d, &st, &layout, back_hovered, alpha, input);
    }
}

unsafe fn measure_toast_text(
    d: &DrawView,
    text: &str,
    px: f32,
    font: i32,
    fallback_scale: f32,
) -> (f32, f32) {
    let (mut w, mut h) = (0.0f32, 0.0f32);
    if let Some(f) = d.measure_text_px() {
        // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
        unsafe { f(d.ctx, view_of(text), px, font, &raw mut w, &raw mut h) };
        return (w.max(0.0), h.max(px));
    }
    // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
    unsafe { d.measure_text(view_of(text), fallback_scale, &raw mut w, &raw mut h) };
    (w.max(0.0) * 1.18, h.max(14.0 * fallback_scale))
}

struct ToastCardGeometry {
    x: f32,
    y: f32,
    card_w: f32,
    card_h: f32,
    accent_w: f32,
    pad_x: f32,
    pad_y: f32,
    gap: f32,
    th: f32,
    tmw: f32,
    l1h: f32,
    l2h: f32,
}

struct ToastTextSpec<'a> {
    title: &'a str,
    timer_text: &'a str,
    line1: &'a str,
    line2: &'a str,
    line3: Option<&'a str>,
    s: f32,
    alpha: f32,
}

unsafe fn draw_toast_card_text(d: &DrawView, geom: &ToastCardGeometry, text: &ToastTextSpec<'_>) {
    let (title, timer_text, line1, line2, line3, s, alpha) = (
        text.title,
        text.timer_text,
        text.line1,
        text.line2,
        text.line3,
        text.s,
        text.alpha,
    );
    let tx = geom.x + geom.accent_w + geom.pad_x;
    let inner_w = (geom.card_w - geom.accent_w - geom.pad_x * 2.0).max(0.0);
    let title_clip_w = (inner_w - geom.tmw - 12.0 * s).max(0.0);
    let mut ty = geom.y + geom.pad_y;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        with_clip_rect(d, tx, ty, title_clip_w, geom.th + 6.0 * s, || {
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
            geom.x + geom.card_w - geom.pad_x,
            ty + 2.0 * s,
            view_of(timer_text),
            14.5 * s,
            VISE_FONT_REGULAR,
            0.66,
            0.73,
            0.84,
            0.90 * alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        ty += geom.th + geom.gap;
        with_clip_rect(
            d,
            tx,
            ty,
            inner_w,
            (geom.y + geom.card_h - ty).max(0.0),
            || {
                let mut body_y = ty;
                draw_crisp_text(
                    d,
                    tx,
                    body_y,
                    view_of(line1),
                    17.0 * s,
                    VISE_FONT_REGULAR,
                    0.86,
                    0.89,
                    0.94,
                    alpha,
                    VISE_TEXT_ALIGN_LEFT,
                );
                body_y += geom.l1h + geom.gap * 0.7;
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
                if let Some(text) = line3 {
                    body_y += geom.l2h + geom.gap * 0.7;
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
            },
        );
    }
}

unsafe fn compute_toast_card_geometry(
    d: &DrawView,
    title: &str,
    line1: &str,
    line2: &str,
    line3: Option<&str>,
    state: &Mutex<Option<ToastActiveState>>,
    s: f32,
) -> ToastCardGeometry {
    // SAFETY: `d` is the active VISE draw context for this frame.
    let (tw, th, tmw, l1w, l1h, l2w, l2h, l3w, l3h) = unsafe {
        let (tw, th) = measure_toast_text(d, title, 19.5 * s, VISE_FONT_BOLD, 1.08 * s);
        let (tmw, _) = measure_toast_text(
            d,
            "(hiding alert in 30s)",
            14.5 * s,
            VISE_FONT_REGULAR,
            0.84 * s,
        );
        let (l1w, l1h) = measure_toast_text(d, line1, 17.0 * s, VISE_FONT_REGULAR, 0.94 * s);
        let (l2w, l2h) = measure_toast_text(d, line2, 15.0 * s, VISE_FONT_REGULAR, 0.84 * s);
        let (l3w, l3h) = match line3 {
            Some(text) => measure_toast_text(d, text, 13.5 * s, VISE_FONT_REGULAR, 0.78 * s),
            None => (0.0, 0.0),
        };
        (tw, th, tmw, l1w, l1h, l2w, l2h, l3w, l3h)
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
    let y = {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut() {
            Some(st) => st.advance_y(card_h, base_y, TOAST_GAP_PX * s),
            None => base_y,
        }
    };
    ToastCardGeometry {
        x: 28.0 * s,
        y,
        card_w,
        card_h,
        accent_w,
        pad_x,
        pad_y,
        gap,
        th,
        tmw,
        l1h,
        l2h,
    }
}

unsafe fn draw_toast_card(
    d: &DrawView,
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
    let mut timer_text = StackBuf::new();
    let _ = write!(&mut timer_text, "(hiding alert in {remaining_s}s)");
    // SAFETY: `d` is the active VISE draw context for this frame.
    let geom =
        unsafe { compute_toast_card_geometry(d, title, &line1, line2, line3.as_deref(), state, s) };
    let rounding = 8.0 * s;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
            geom.x,
            geom.y,
            geom.card_w,
            geom.card_h,
            0.07,
            0.08,
            0.11,
            0.88 * alpha,
            rounding,
        );
        d.draw_rect_outline(
            geom.x,
            geom.y,
            geom.card_w,
            geom.card_h,
            1.0,
            1.0,
            1.0,
            0.14 * alpha,
            rounding,
            1.0 * s,
        );
        d.draw_rect(
            geom.x,
            geom.y,
            geom.accent_w,
            geom.card_h,
            accent.0,
            accent.1,
            accent.2,
            0.95 * alpha,
            2.0 * s,
        );
        draw_toast_card_text(
            d,
            &geom,
            &ToastTextSpec {
                title,
                timer_text: timer_text.as_str(),
                line1: &line1,
                line2,
                line3: line3.as_deref(),
                s,
                alpha,
            },
        );
    }
}

struct ToastChannel<'a> {
    state: &'a Mutex<Option<ToastActiveState>>,
    clear: fn(),
    on_first_show: Option<fn()>,
    total_s: f32,
    owner_key: u64,
    priority: u32,
}

unsafe fn tick_and_draw_toast(
    d: &DrawView,
    notice: Option<update_check::UpdateNotice>,
    ch: &ToastChannel<'_>,
) {
    let (state, clear, on_first_show, total_s, owner_key, priority) = (
        ch.state,
        ch.clear,
        ch.on_first_show,
        ch.total_s,
        ch.owner_key,
        ch.priority,
    );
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
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(st) = guard.as_ref() {
            (st.started.elapsed().as_secs_f32(), false)
        } else {
            let Some(acquired) = ToastActiveState::try_acquire(owner_key, priority, initial_h)
            else {
                // All 4 cross-mod toast slots are occupied (or reserved for waiting update alerts).
                return;
            };
            let st = guard.insert(acquired);
            (st.started.elapsed().as_secs_f32(), true)
        }
    };
    if first_show {
        if let Some(cb) = on_first_show {
            cb();
        }
    }
    if elapsed_s >= total_s {
        clear();
        *state.lock().unwrap_or_else(PoisonError::into_inner) = None;
        return;
    }
    let accent = notice.toast_accent();
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe { draw_toast_card(d, &notice, elapsed_s, total_s, state, accent) };
}

unsafe extern "C" fn on_hud(_user: *mut c_void, draw: *const ViseDrawApi) {
    let _ = HUD_FIRST_SEEN.get_or_init(Instant::now);
    HUD_SEEN_FOR_INSTALL.store(true, Ordering::Release);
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
    if PAUSE_PAGE_VISIBLE.load(Ordering::Acquire) {
        close_pause_page_now();
    }
    crate::fov::drain_pending_logs();
    feature_alert::flush_pending_seen();
    sync_pause_entry_registration();
    maybe_show_update_hint(dt);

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
    clear_toast_state_on_shutdown(&TOAST_STATE);
    clear_toast_state_on_shutdown(&VISE_TOAST_STATE);
    clear_toast_state_on_shutdown(&FEATURE_TOAST_STATE);
    close_toast_board();
    // SAFETY: `host` is still valid for logging during `vise_plugin_shutdown`.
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
    fn board_expires_stale_heartbeats_and_refuses_future_versions() {
        let mut b = empty_board();
        assert!(board_try_acquire_in(&mut b, 100, 1, TOAST_PRIO_MOD, 80.0));
        assert!(board_expire_stale(&mut b, 100 + TOAST_STALE_MS));
        assert_eq!(b.entries[0].active, 1);
        assert!(board_expire_stale(&mut b, 100 + TOAST_STALE_MS + 1));
        assert_eq!(b.entries[0].active, 0);

        b.version = 2;
        assert!(!board_expire_stale(&mut b, 5000));
    }

    #[test]
    fn board_sanitizes_untrusted_heights_future_heartbeats_and_wait_deadlines() {
        let mut b = empty_board();
        // Peer wrote NaN and +Inf heights into shared memory.
        b.entries[0] = ToastBoardEntry {
            active: 1,
            priority: TOAST_PRIO_VISE,
            owner_key: 1,
            started_ms: 10,
            heartbeat_ms: 100,
            height_px: f32::NAN,
            _pad: 0,
        };
        b.entries[1] = ToastBoardEntry {
            active: 1,
            priority: TOAST_PRIO_MOD,
            owner_key: 2,
            started_ms: 20,
            heartbeat_ms: 100,
            height_px: f32::INFINITY,
            _pad: 0,
        };
        b.entries[2] = ToastBoardEntry {
            active: 1,
            priority: TOAST_PRIO_FEATURE,
            owner_key: 3,
            started_ms: 30,
            heartbeat_ms: 100,
            height_px: 10_000.0,
            _pad: 0,
        };
        assert!(board_try_acquire_in(
            &mut b,
            100,
            4,
            TOAST_PRIO_FEATURE,
            80.0
        ));
        let y = board_target_y_in(&mut b, 105, 4, 80.0, 200.0, 10.0);
        // NaN -> 85.0, +Inf -> 85.0, 10_000.0 -> clamped to 600.0.
        assert!(y.is_finite());
        assert_eq!(y, 200.0 + (85.0 + 10.0) + (85.0 + 10.0) + (600.0 + 10.0));

        // Corrupt future heartbeat (`u64::MAX`) expires immediately.
        b.entries[0].heartbeat_ms = u64::MAX;
        assert!(board_expire_stale(&mut b, 500));
        assert_eq!(b.entries[0].active, 0);

        // Corrupt `high_prio_wait_until_ms = u64::MAX` resets to 0 so feature toasts recover.
        b.high_prio_wait_until_ms = u64::MAX;
        assert!(board_expire_stale(&mut b, 500));
        assert_eq!(b.high_prio_wait_until_ms, 0);
        assert!(board_try_acquire_in(
            &mut b,
            500,
            99,
            TOAST_PRIO_FEATURE,
            80.0
        ));
    }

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
}
