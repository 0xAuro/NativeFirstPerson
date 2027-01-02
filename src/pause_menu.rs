//! Native Pause Menu settings page state and gamepad/keyboard navigation.

use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use crate::fov_sync::{
    self, DEFAULT_IN_VEHICLE, DEFAULT_ON_FOOT, FOV_MAX, FOV_MAX_UNLOCKED, FOV_MIN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRow {
    OnFootFov = 0,
    InVehicleFov = 1,
    ThirdPersonFov = 2,
    ThirdPersonVehicleFov = 3,
    UnlockFovCap = 4,
    UpdateAlerts = 5,
    WarnOutdatedVise = 6,
    ResetDefaults = 7,
}

impl MenuRow {
    pub const COUNT: usize = 8;

    pub fn from_index(idx: usize) -> Self {
        match idx % Self::COUNT {
            0 => Self::OnFootFov,
            1 => Self::InVehicleFov,
            2 => Self::ThirdPersonFov,
            3 => Self::ThirdPersonVehicleFov,
            4 => Self::UnlockFovCap,
            5 => Self::UpdateAlerts,
            6 => Self::WarnOutdatedVise,
            _ => Self::ResetDefaults,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Up,
    Down,
    Left(u8),
    Right(u8),
    Accept,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "holds pause-page UI open/dirty/toggle flags"
)]
pub struct PausePageState {
    pub open: bool,
    pub selected: usize,
    pub foot_slot: u8,
    pub vehicle_slot: u8,
    pub third_person_slot: u8,
    pub third_person_vehicle_slot: u8,
    pub unlock_fov_cap: bool,
    pub check_updates: bool,
    pub warn_outdated_vise: bool,
    pub dirty_fov: bool,
    pub dirty_unlock_cap: bool,
    pub dirty_updates: bool,
    pub dirty_warn_vise: bool,
    pub close_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseOpenValues {
    pub foot_slot: u8,
    pub vehicle_slot: u8,
    pub third_person_slot: u8,
    pub third_person_vehicle_slot: u8,
    pub unlock_fov_cap: bool,
    pub check_updates: bool,
    pub warn_outdated_vise: bool,
}

impl PausePageState {
    pub const fn new() -> Self {
        Self {
            open: false,
            selected: 0,
            foot_slot: 0,
            vehicle_slot: 0,
            third_person_slot: 0,
            third_person_vehicle_slot: 0,
            unlock_fov_cap: false,
            check_updates: true,
            warn_outdated_vise: true,
            dirty_fov: false,
            dirty_unlock_cap: false,
            dirty_updates: false,
            dirty_warn_vise: false,
            close_requested: false,
        }
    }

    pub fn open_with(&mut self, values: PauseOpenValues) {
        self.open = true;
        self.selected = 0;
        self.foot_slot = values.foot_slot;
        self.vehicle_slot = values.vehicle_slot;
        self.third_person_slot = values.third_person_slot;
        self.third_person_vehicle_slot = values.third_person_vehicle_slot;
        self.unlock_fov_cap = values.unlock_fov_cap;
        self.check_updates = values.check_updates;
        self.warn_outdated_vise = values.warn_outdated_vise;
        self.dirty_fov = false;
        self.dirty_unlock_cap = false;
        self.dirty_updates = false;
        self.dirty_warn_vise = false;
        self.close_requested = false;
    }

    pub fn max_fov(&self) -> u8 {
        if self.unlock_fov_cap {
            FOV_MAX_UNLOCKED
        } else {
            FOV_MAX
        }
    }

    fn toggle_unlock_cap(&mut self) {
        self.unlock_fov_cap = !self.unlock_fov_cap;
        self.dirty_unlock_cap = true;
        if !self.unlock_fov_cap {
            let mut clamped = false;
            if self.foot_slot > FOV_MAX {
                self.foot_slot = FOV_MAX;
                clamped = true;
            }
            if self.vehicle_slot > FOV_MAX {
                self.vehicle_slot = FOV_MAX;
                clamped = true;
            }
            if self.third_person_slot > FOV_MAX {
                self.third_person_slot = FOV_MAX;
                clamped = true;
            }
            if self.third_person_vehicle_slot > FOV_MAX {
                self.third_person_vehicle_slot = FOV_MAX;
                clamped = true;
            }
            if clamped {
                self.dirty_fov = true;
            }
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.close_requested = false;
    }

    pub fn selected_row(&self) -> MenuRow {
        MenuRow::from_index(self.selected)
    }

    fn adjust_selected_fov(&mut self, dir: i8, step: u8, max_fov: u8) {
        let slot = match self.selected_row() {
            MenuRow::OnFootFov => &mut self.foot_slot,
            MenuRow::InVehicleFov => &mut self.vehicle_slot,
            MenuRow::ThirdPersonFov => &mut self.third_person_slot,
            MenuRow::ThirdPersonVehicleFov => &mut self.third_person_vehicle_slot,
            _ => return,
        };
        let next = if dir < 0 {
            step_slot_down(*slot, step)
        } else {
            step_slot_up(*slot, step, max_fov)
        };
        if next != *slot {
            *slot = next;
            self.dirty_fov = true;
        }
    }

    pub fn apply(&mut self, action: MenuAction) {
        if !self.open {
            return;
        }
        let max_fov = self.max_fov();
        match action {
            MenuAction::Up => {
                self.selected = (self.selected + MenuRow::COUNT - 1) % MenuRow::COUNT;
            }
            MenuAction::Down => {
                self.selected = (self.selected + 1) % MenuRow::COUNT;
            }
            MenuAction::Left(step) | MenuAction::Right(step) => {
                let dir = if matches!(action, MenuAction::Left(_)) {
                    -1
                } else {
                    1
                };
                match self.selected_row() {
                    MenuRow::OnFootFov
                    | MenuRow::InVehicleFov
                    | MenuRow::ThirdPersonFov
                    | MenuRow::ThirdPersonVehicleFov => {
                        self.adjust_selected_fov(dir, step, max_fov);
                    }
                    MenuRow::UnlockFovCap => self.toggle_unlock_cap(),
                    MenuRow::UpdateAlerts => {
                        self.check_updates = !self.check_updates;
                        self.dirty_updates = true;
                    }
                    MenuRow::WarnOutdatedVise => {
                        self.warn_outdated_vise = !self.warn_outdated_vise;
                        self.dirty_warn_vise = true;
                    }
                    MenuRow::ResetDefaults => {}
                }
            }
            MenuAction::Accept => match self.selected_row() {
                MenuRow::UnlockFovCap => self.toggle_unlock_cap(),
                MenuRow::UpdateAlerts => {
                    self.check_updates = !self.check_updates;
                    self.dirty_updates = true;
                }
                MenuRow::WarnOutdatedVise => {
                    self.warn_outdated_vise = !self.warn_outdated_vise;
                    self.dirty_warn_vise = true;
                }
                MenuRow::ResetDefaults => {
                    if self.foot_slot != 0
                        || self.vehicle_slot != 0
                        || self.third_person_slot != 0
                        || self.third_person_vehicle_slot != 0
                    {
                        self.foot_slot = 0;
                        self.vehicle_slot = 0;
                        self.third_person_slot = 0;
                        self.third_person_vehicle_slot = 0;
                        self.dirty_fov = true;
                    }
                }
                MenuRow::OnFootFov
                | MenuRow::InVehicleFov
                | MenuRow::ThirdPersonFov
                | MenuRow::ThirdPersonVehicleFov => {}
            },
            MenuAction::Back => {
                self.close_requested = true;
            }
        }
    }

    pub fn flush_to_config(&mut self) {
        if self.dirty_unlock_cap {
            fov_sync::set_unlock_fov_cap_live(self.unlock_fov_cap);
            self.dirty_unlock_cap = false;
        }
        if self.dirty_fov {
            fov_sync::set_fov_slots_live(
                self.foot_slot,
                self.vehicle_slot,
                self.third_person_slot,
                self.third_person_vehicle_slot,
            );
            self.dirty_fov = false;
        }
        if self.dirty_updates {
            fov_sync::set_check_updates_live(self.check_updates);
            self.dirty_updates = false;
        }
        if self.dirty_warn_vise {
            fov_sync::set_warn_outdated_vise_live(self.warn_outdated_vise);
            self.dirty_warn_vise = false;
        }
    }
}

/// Steps a slider slot down: `70 -> 0 (Default)`, `71..=max -> max(70, slot - step)`, `0 -> 0`.
pub fn step_slot_down(slot: u8, step: u8) -> u8 {
    let step = step.max(1);
    if slot == 0 {
        return 0;
    }
    if slot <= FOV_MIN {
        return 0;
    }
    let next = slot.saturating_sub(step);
    if next < FOV_MIN {
        FOV_MIN
    } else {
        next
    }
}

/// Steps a slider slot up: `0 (Default) -> 70`, `70..=max -> min(max, slot + step)`.
pub fn step_slot_up(slot: u8, step: u8, max_fov: u8) -> u8 {
    let step = step.max(1);
    if slot == 0 {
        return FOV_MIN;
    }
    slot.saturating_add(step).min(max_fov)
}

/// Normalized slider fill `0.0..=1.0` (`0.0` at Default, `0.0..=1.0` across `70..=max_fov`).
pub fn slot_fraction(slot: u8, max_fov: u8) -> f32 {
    if slot == 0 {
        return 0.0;
    }
    let clamped = slot.clamp(FOV_MIN, max_fov);
    f32::from(clamped - FOV_MIN + 1) / f32::from(max_fov - FOV_MIN + 1)
}

/// Inverse of [`slot_fraction`]: maps `0.0..=1.0` back to `0 (Default)` or `70..=max_fov`.
pub fn slot_from_fraction(frac: f32, max_fov: u8) -> u8 {
    let f = frac.clamp(0.0, 1.0);
    let steps = u32::from(max_fov - FOV_MIN + 1);
    let idx = (f * steps as f32).round() as u32;
    if idx == 0 {
        0
    } else {
        (u32::from(FOV_MIN) + idx - 1).min(u32::from(max_fov)) as u8
    }
}

pub fn write_slot_label(out: &mut impl std::fmt::Write, slot: u8, default_deg: u8) {
    if slot == 0 {
        let _ = write!(out, "Default ({default_deg})");
    } else {
        let _ = write!(out, "{slot}");
    }
}

pub fn write_foot_label(out: &mut impl std::fmt::Write, slot: u8) {
    write_slot_label(out, slot, DEFAULT_ON_FOOT);
}

pub fn write_vehicle_label(out: &mut impl std::fmt::Write, slot: u8) {
    write_slot_label(out, slot, DEFAULT_IN_VEHICLE);
}

#[cfg(test)]
pub fn slot_label(slot: u8, default_deg: u8) -> String {
    let mut s = String::new();
    write_slot_label(&mut s, slot, default_deg);
    s
}

#[cfg(test)]
pub fn foot_label(slot: u8) -> String {
    slot_label(slot, DEFAULT_ON_FOOT)
}

#[cfg(test)]
pub fn vehicle_label(slot: u8) -> String {
    slot_label(slot, DEFAULT_IN_VEHICLE)
}

pub const KEY_MOD_SHIFT: u32 = 1 << 0;
pub const KEY_MOD_CTRL: u32 = 1 << 1;
pub const KEY_MOD_ALT: u32 = 1 << 2;

/// Maps Win32 virtual key codes from VISE `register_key` to pause-page actions.
/// Rejects `Ctrl` / `Alt` modifier chords (e.g. `Alt+Enter` fullscreen toggle).
pub fn action_from_vk(vk_code: u32, modifiers: u32) -> Option<MenuAction> {
    if (modifiers & (KEY_MOD_CTRL | KEY_MOD_ALT)) != 0 {
        return None;
    }
    let step = if modifiers & KEY_MOD_SHIFT != 0 { 5 } else { 1 };
    match vk_code {
        0x26 | 0x57 => Some(MenuAction::Up),          // Up / W
        0x28 | 0x53 => Some(MenuAction::Down),        // Down / S
        0x25 | 0x41 => Some(MenuAction::Left(step)),  // Left / A
        0x27 | 0x44 => Some(MenuAction::Right(step)), // Right / D
        0x0D | 0x20 => Some(MenuAction::Accept),      // Enter / Space
        0x1B | 0x08 => Some(MenuAction::Back),        // Escape / Backspace
        _ => None,
    }
}

static GAME_HWND: AtomicIsize = AtomicIsize::new(0);
static OPENED_FG: AtomicIsize = AtomicIsize::new(0);

fn foreground_own_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    let mut win_pid = 0u32;
    // SAFETY: queries foreground window PID against current process ID without taking ownership.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return None;
        }
        GetWindowThreadProcessId(fg, &raw mut win_pid);
        (win_pid == GetCurrentProcessId()).then_some(fg)
    }
}

fn find_game_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindow,
        IsWindowVisible, GWL_EXSTYLE, GWL_STYLE, WS_CHILD, WS_EX_TOOLWINDOW,
    };

    struct Ctx {
        pid: u32,
        best: HWND,
        best_area: i64,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to the stack-allocated `Ctx` inside `find_game_window`.
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut pid = 0u32;
        // SAFETY: read-only Win32 window queries on the enumerated top-level HWND.
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
            if pid != ctx.pid || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (style & WS_CHILD) != 0 || (ex & WS_EX_TOOLWINDOW) != 0 {
                return 1;
            }
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &raw mut rc) == 0 {
                return 1;
            }
            let area =
                i64::from((rc.right - rc.left).max(0)) * i64::from((rc.bottom - rc.top).max(0));
            if area > ctx.best_area {
                ctx.best_area = area;
                ctx.best = hwnd;
            }
        }
        1
    }

    let cached = GAME_HWND.load(Ordering::Relaxed) as HWND;
    if !cached.is_null() {
        let mut pid = 0u32;
        // SAFETY: validates cached HWND still exists and belongs to the current process.
        let valid = unsafe {
            IsWindow(cached) != 0
                && GetWindowThreadProcessId(cached, &raw mut pid) != 0
                && pid == GetCurrentProcessId()
        };
        if valid {
            return Some(cached);
        }
    }
    if let Some(fg) = foreground_own_window() {
        GAME_HWND.store(fg as isize, Ordering::Relaxed);
        return Some(fg);
    }

    // SAFETY: `GetCurrentProcessId` is a pure OS query for this process's PID.
    let current_pid = unsafe { GetCurrentProcessId() };
    let mut ctx = Ctx {
        pid: current_pid,
        best: std::ptr::null_mut(),
        best_area: -1,
    };
    // SAFETY: `enum_proc` only reads and updates `ctx` for the synchronous duration of `EnumWindows`.
    unsafe {
        let _ = EnumWindows(Some(enum_proc), (&raw mut ctx) as LPARAM);
    }
    if !ctx.best.is_null() {
        GAME_HWND.store(ctx.best as isize, Ordering::Relaxed);
        return Some(ctx.best);
    }
    None
}

const fn is_overlay_ex_style(ex_style: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    const OVERLAY_MASK: u32 = WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    (ex_style & OVERLAY_MASK) != 0
}

/// Decides whether pause-page input should be accepted when another window sits in front of the
/// game (for example a fullscreen upscaler, frame-gen wrapper, or click-through HUD overlay).
/// Alt-Tabbing away to an unrelated desktop window stays blocked, as does any minimized state.
const fn is_modal_input_focused(
    own_foreground: bool,
    fg_hwnd: isize,
    opened_fg: isize,
    fg_is_overlay: bool,
    game_visible_unminimized: bool,
) -> bool {
    if own_foreground {
        return true;
    }
    if !game_visible_unminimized {
        return false;
    }
    fg_hwnd == 0 || fg_is_overlay || (opened_fg != 0 && fg_hwnd == opened_fg)
}

fn game_window_visible_unminimized() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};

    let Some(hwnd) = find_game_window() else {
        return false;
    };
    // SAFETY: `IsWindowVisible` and `IsIconic` are read-only Win32 window queries.
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// Returns `true` when our own window is foreground or the game window is visible & unminimized
/// behind an overlay / fullscreen scaling wrapper.
pub fn modal_input_focus_allowed() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongW, GWL_EXSTYLE,
    };

    if foreground_own_window().is_some() {
        return true;
    }
    // SAFETY: read-only Win32 foreground window and extended style queries.
    let (fg_raw, fg_is_overlay) = unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            (0isize, false)
        } else {
            let ex = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
            (fg as isize, is_overlay_ex_style(ex))
        }
    };
    let visible = game_window_visible_unminimized();
    is_modal_input_focused(
        false,
        fg_raw,
        OPENED_FG.load(Ordering::Relaxed),
        fg_is_overlay,
        visible,
    )
}

/// Captures an external foreground wrapper window handle if the pause page was opened while
/// the game was visible behind a fullscreen scaler or overlay wrapper.
pub fn capture_open_focus() {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let external_fg = if foreground_own_window().is_some() || !game_window_visible_unminimized() {
        0
    } else {
        // SAFETY: `GetForegroundWindow` returns the current top-level foreground HWND or null.
        unsafe { GetForegroundWindow() as isize }
    };
    OPENED_FG.store(external_fg, Ordering::Relaxed);
}

const GAMEINPUT_KB_HOLDOFF_MS: u64 = 250;
static KB_MOUSE_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_KB_OR_MOUSE_MS: AtomicU64 = AtomicU64::new(0);

fn kb_mouse_now_ms() -> u64 {
    (KB_MOUSE_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64)
        .saturating_add(1)
}

/// Records recent keyboard or mouse activity so virtual keyboard-to-pad `GameInput` devices do
/// not echo a key release as a spurious gamepad button press.
pub fn note_kb_or_mouse_activity() {
    LAST_KB_OR_MOUSE_MS.store(kb_mouse_now_ms(), Ordering::Release);
}

fn any_tracked_key_or_modifier_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_TAB,
    };

    const EXTRA_VKS: &[i32] = &[
        0x51, // Q
        0x45, // E
    ];

    // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
    let active = unsafe {
        ((GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0)
            || ((GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0)
            || ((GetAsyncKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0)
            || ((GetAsyncKeyState(i32::from(VK_TAB)) as u16 & 0x8000) != 0)
            || EXTRA_VKS
                .iter()
                .any(|&vk| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0)
            || POLLED_VKS
                .iter()
                .any(|&vk| (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0)
    };
    if active {
        note_kb_or_mouse_activity();
    }
    active
}

const fn is_kb_holdoff_active(now_ms: u64, last_kb_or_mouse_ms: u64) -> bool {
    last_kb_or_mouse_ms != 0 && now_ms.saturating_sub(last_kb_or_mouse_ms) < GAMEINPUT_KB_HOLDOFF_MS
}

/// Filters `GameInput` fallback output so a host's permanently-connected virtual keyboard-to-pad
/// device can never inject `Alt+Enter` as Accept or fire duplicate/echo gamepad navigation while
/// tracked keyboard keys or modifiers are held or within 250 ms after keyboard/mouse activity.
const fn filter_gameinput_fallback(
    physical_connected: bool,
    mods_or_kb_active: bool,
    now_ms: u64,
    last_kb_or_mouse_ms: u64,
    gi_mask: u16,
    gi_connected: bool,
) -> (u16, bool) {
    if physical_connected || mods_or_kb_active || is_kb_holdoff_active(now_ms, last_kb_or_mouse_ms)
    {
        (0, false)
    } else {
        (gi_mask, gi_connected)
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

/// Fallback Win32 keyboard poller so pause-page navigation still works on hosts where VISE
/// `register_key` events are suppressed or intercepted, deduplicated against `on_key` so keys
/// never double-fire.
pub struct KeyboardPoller {
    prev_mask: u16,
    was_focused: bool,
    ignore_until: Option<Instant>,
    last_polled: [Option<Instant>; 12],
}

const POLLED_VKS: &[u32; 12] = &[
    0x26, 0x57, // Up, W
    0x28, 0x53, // Down, S
    0x25, 0x41, // Left, A
    0x27, 0x44, // Right, D
    0x0D, 0x20, // Enter, Space
    0x1B, 0x08, // Esc, Backspace
];

impl KeyboardPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_focused: true,
            ignore_until: None,
            last_polled: [None; 12],
        }
    }

    fn vk_index(vk: u32) -> Option<usize> {
        POLLED_VKS.iter().position(|&k| k == vk)
    }

    fn sample_mask() -> (u16, u32, bool) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
        };
        if !modal_input_focus_allowed() {
            return (0, 0, false);
        }
        // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
        unsafe {
            let mut mask = 0u16;
            for (i, &vk) in POLLED_VKS.iter().enumerate() {
                if (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 {
                    mask |= 1u16 << i;
                }
            }
            let mut mods = 0u32;
            if (GetAsyncKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0 {
                mods |= KEY_MOD_SHIFT;
            }
            if (GetAsyncKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0 {
                mods |= KEY_MOD_CTRL;
            }
            if (GetAsyncKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0 {
                mods |= KEY_MOD_ALT;
            }
            (mask, mods, true)
        }
    }

    pub fn reset_on_open(&mut self) {
        let (mask, _, focused) = Self::sample_mask();
        self.prev_mask = mask;
        self.was_focused = focused;
        self.ignore_until = Some(Instant::now() + std::time::Duration::from_millis(160));
        self.last_polled = [None; 12];
    }

    /// Called by VISE's `on_key` callback. Returns `false` if the poller already emitted this
    /// press within the last 80 ms; otherwise marks the key bit as already seen so `poll()` will
    /// not emit a duplicate.
    pub fn accept_from_vise_key(&mut self, vk: u32) -> bool {
        note_kb_or_mouse_activity();
        let Some(idx) = Self::vk_index(vk) else {
            return true;
        };
        self.prev_mask |= 1u16 << idx;
        if let Some(t) = self.last_polled[idx] {
            if t.elapsed() < std::time::Duration::from_millis(80) {
                return false;
            }
        }
        true
    }

    pub fn poll(&mut self) -> ([MenuAction; 4], usize) {
        let mut actions = [MenuAction::Up; 4];
        let mut count = 0usize;
        let (mask, mods, focused) = Self::sample_mask();
        if !focused {
            self.was_focused = false;
            self.prev_mask = 0;
            return (actions, 0);
        }
        if !self.was_focused {
            self.was_focused = true;
            self.prev_mask = mask;
            return (actions, 0);
        }
        let now = Instant::now();
        if self.ignore_until.is_some_and(|t| now < t) {
            self.prev_mask = mask;
            return (actions, 0);
        }
        self.ignore_until = None;
        if (mods & (KEY_MOD_CTRL | KEY_MOD_ALT)) != 0 {
            // Latch keys held during a Ctrl/Alt chord so releasing the modifier first cannot misfire.
            self.prev_mask |= mask;
            return (actions, 0);
        }
        let pressed = mask & !self.prev_mask;
        self.prev_mask = mask;
        if pressed != 0 {
            note_kb_or_mouse_activity();
        }

        for (i, &vk) in POLLED_VKS.iter().enumerate() {
            if (pressed & (1u16 << i)) != 0 {
                if let Some(act) = action_from_vk(vk, mods) {
                    self.last_polled[i] = Some(now);
                    if count < actions.len() {
                        actions[count] = act;
                        count += 1;
                    }
                }
            }
        }
        (actions, count)
    }
}

fn resolve_xinput_get_state() -> Option<XInputGetStateFn> {
    static FN: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();
    *FN.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;

        const XINPUT_1_4_W: &[u16] = &[
            b'x' as u16,
            b'i' as u16,
            b'n' as u16,
            b'p' as u16,
            b'u' as u16,
            b't' as u16,
            b'1' as u16,
            b'_' as u16,
            b'4' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        const XINPUT_1_3_W: &[u16] = &[
            b'x' as u16,
            b'i' as u16,
            b'n' as u16,
            b'p' as u16,
            b'u' as u16,
            b't' as u16,
            b'1' as u16,
            b'_' as u16,
            b'3' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        const XINPUT_9_1_0_W: &[u16] = &[
            b'x' as u16,
            b'i' as u16,
            b'n' as u16,
            b'p' as u16,
            b'u' as u16,
            b't' as u16,
            b'9' as u16,
            b'_' as u16,
            b'1' as u16,
            b'_' as u16,
            b'0' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        // SAFETY: resolves standard `XInputGetState` strictly from Windows System32 so root
        // host/proxy XInput shims are never loaded by mistake.
        unsafe {
            for dll in [XINPUT_1_4_W, XINPUT_1_3_W, XINPUT_9_1_0_W] {
                let h = crate::load_system32_dll(dll);
                if h.is_null() {
                    continue;
                }
                if let Some(f) = GetProcAddress(h, c"XInputGetState".as_ptr().cast()) {
                    return Some(std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        XInputGetStateFn,
                    >(f));
                }
            }
            None
        }
    })
}

use crate::pad_bits::{PAD_A, PAD_B, PAD_DOWN, PAD_LB, PAD_LEFT, PAD_RB, PAD_RIGHT, PAD_UP};
const STICK_DEADZONE: i16 = 16000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GamepadKind {
    Xbox = 0,
    PlayStation = 1,
    Nintendo = 2,
}

impl GamepadKind {
    pub fn from_sdl_type(sdl_type: i32) -> Self {
        match sdl_type {
            4..=6 => Self::PlayStation,
            7..=10 => Self::Nintendo,
            _ => Self::Xbox,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::PlayStation,
            2 => Self::Nintendo,
            _ => Self::Xbox,
        }
    }
}

static LAST_GAMEPAD_KIND: AtomicU8 = AtomicU8::new(0);
static LAST_SDL_ACTIVE_ID: AtomicU32 = AtomicU32::new(0);

pub fn last_gamepad_kind() -> GamepadKind {
    GamepadKind::from_u8(LAST_GAMEPAD_KIND.load(Ordering::Relaxed))
}

#[derive(Clone, Copy)]
struct Sdl3PadApi {
    get_gamepads: unsafe extern "C" fn(*mut i32) -> *mut u32,
    get_gamepad_from_id: unsafe extern "C" fn(u32) -> *mut c_void,
    get_button: unsafe extern "C" fn(*mut c_void, i32) -> bool,
    get_axis: unsafe extern "C" fn(*mut c_void, i32) -> i16,
    get_type: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    sdl_free: unsafe extern "C" fn(*mut c_void),
}

fn resolve_sdl3_pad_api() -> Option<Sdl3PadApi> {
    static API: OnceLock<Option<Sdl3PadApi>> = OnceLock::new();
    *API.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        let wide: Vec<u16> = "SDL3.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: resolves standard SDL3 gamepad exports from already-loaded `SDL3.dll`.
        unsafe {
            let h = GetModuleHandleW(wide.as_ptr());
            if h.is_null() {
                return None;
            }
            let p_get_gamepads = GetProcAddress(h, c"SDL_GetGamepads".as_ptr().cast())?;
            let p_from_id = GetProcAddress(h, c"SDL_GetGamepadFromID".as_ptr().cast())?;
            let p_btn = GetProcAddress(h, c"SDL_GetGamepadButton".as_ptr().cast())?;
            let p_axis = GetProcAddress(h, c"SDL_GetGamepadAxis".as_ptr().cast())?;
            let p_type = GetProcAddress(h, c"SDL_GetGamepadType".as_ptr().cast());
            let p_free = GetProcAddress(h, c"SDL_free".as_ptr().cast())?;
            Some(Sdl3PadApi {
                get_gamepads: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn(*mut i32) -> *mut u32,
                >(p_get_gamepads),
                get_gamepad_from_id: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn(u32) -> *mut c_void,
                >(p_from_id),
                get_button: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn(*mut c_void, i32) -> bool,
                >(p_btn),
                get_axis: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn(*mut c_void, i32) -> i16,
                >(p_axis),
                get_type: p_type.map(|f| {
                    std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "C" fn(*mut c_void) -> i32,
                    >(f)
                }),
                sdl_free: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn(*mut c_void),
                >(p_free),
            })
        }
    })
}

unsafe fn sample_sdl3_pad(api: &Sdl3PadApi, pad: *mut c_void) -> u16 {
    let mut pad_mask = 0u16;
    // SAFETY: `pad` is a live SDL3 gamepad handle obtained from `SDL_GetGamepadFromID`.
    unsafe {
        // SDL3 SDL_GamepadButton values:
        // 0=SOUTH, 1=EAST, 9=LEFT_SHOULDER, 10=RIGHT_SHOULDER,
        // 11=DPAD_UP, 12=DPAD_DOWN, 13=DPAD_LEFT, 14=DPAD_RIGHT.
        if (api.get_button)(pad, 0) {
            pad_mask |= PAD_A;
        }
        if (api.get_button)(pad, 1) {
            pad_mask |= PAD_B;
        }
        if (api.get_button)(pad, 9) {
            pad_mask |= PAD_LB;
        }
        if (api.get_button)(pad, 10) {
            pad_mask |= PAD_RB;
        }
        if (api.get_button)(pad, 11) {
            pad_mask |= PAD_UP;
        }
        if (api.get_button)(pad, 12) {
            pad_mask |= PAD_DOWN;
        }
        if (api.get_button)(pad, 13) {
            pad_mask |= PAD_LEFT;
        }
        if (api.get_button)(pad, 14) {
            pad_mask |= PAD_RIGHT;
        }
        // SDL3 axes: 0=LEFTX, 1=LEFTY (negative is UP, positive is DOWN).
        let lx = (api.get_axis)(pad, 0);
        let ly = (api.get_axis)(pad, 1);
        if ly < -STICK_DEADZONE {
            pad_mask |= PAD_UP;
        } else if ly > STICK_DEADZONE {
            pad_mask |= PAD_DOWN;
        }
        if lx < -STICK_DEADZONE {
            pad_mask |= PAD_LEFT;
        } else if lx > STICK_DEADZONE {
            pad_mask |= PAD_RIGHT;
        }
    }
    pad_mask
}

fn poll_sdl3_mask() -> (u16, bool) {
    let Some(api) = resolve_sdl3_pad_api() else {
        return (0, false);
    };
    let mut count = 0i32;
    // SAFETY: `SDL_GetGamepads` returns an SDL-owned `u32` slice of length `count` freed via
    // `sdl_free` below; we only read already-opened handles via `SDL_GetGamepadFromID` so the
    // DX12 Present thread never performs blocking `SDL_OpenGamepad`/`SDL_CloseGamepad` churn.
    unsafe {
        let ids = (api.get_gamepads)(&raw mut count);
        if ids.is_null() || count <= 0 {
            if !ids.is_null() {
                (api.sdl_free)(ids.cast::<c_void>());
            }
            return (0, false);
        }
        let slice = std::slice::from_raw_parts(ids, count as usize);
        let last_active = LAST_SDL_ACTIVE_ID.load(Ordering::Relaxed);
        let mut mask = 0u16;
        let mut any_opened = false;
        let mut fallback_kind: Option<GamepadKind> = None;
        for &id in slice {
            let pad = (api.get_gamepad_from_id)(id);
            if pad.is_null() {
                continue;
            }
            any_opened = true;
            let pad_mask = sample_sdl3_pad(&api, pad);
            if let Some(get_type) = api.get_type {
                let kind = GamepadKind::from_sdl_type(get_type(pad));
                if pad_mask != 0 {
                    LAST_SDL_ACTIVE_ID.store(id, Ordering::Relaxed);
                    LAST_GAMEPAD_KIND.store(kind as u8, Ordering::Relaxed);
                } else if id == last_active || fallback_kind.is_none() {
                    fallback_kind = Some(kind);
                }
            }
            mask |= pad_mask;
        }
        if mask == 0 {
            if let Some(kind) = fallback_kind {
                if last_active == 0 || !slice.contains(&last_active) {
                    LAST_GAMEPAD_KIND.store(kind as u8, Ordering::Relaxed);
                }
            }
        }
        (api.sdl_free)(ids.cast::<c_void>());
        (mask, any_opened)
    }
}

const XINPUT_EMPTY_RETRY_MS: i64 = 2_000;
static XINPUT_NEXT_PROBE_MS: [AtomicI64; 4] = [
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
    AtomicI64::new(0),
];
static XINPUT_EPOCH: OnceLock<Instant> = OnceLock::new();

fn xinput_now_ms() -> i64 {
    XINPUT_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as i64
}

fn should_probe_xinput_slot(now_ms: i64, next_probe_ms: i64) -> bool {
    next_probe_ms == 0 || now_ms >= next_probe_ms
}

fn poll_xinput_mask() -> (u16, bool) {
    let Some(get_state) = resolve_xinput_get_state() else {
        return (0, false);
    };
    let now_ms = xinput_now_ms();
    let mut mask = 0u16;
    let mut any_connected = false;
    for user in 0..4u32 {
        let next = XINPUT_NEXT_PROBE_MS[user as usize].load(Ordering::Relaxed);
        if !should_probe_xinput_slot(now_ms, next) {
            continue;
        }
        let mut st = XInputState::default();
        // SAFETY: `st` is a valid stack `XInputState` matching the `XInputGetState` ABI.
        if unsafe { get_state(user, &raw mut st) } != 0 {
            XINPUT_NEXT_PROBE_MS[user as usize].store(
                now_ms.saturating_add(XINPUT_EMPTY_RETRY_MS),
                Ordering::Relaxed,
            );
            continue;
        }
        XINPUT_NEXT_PROBE_MS[user as usize].store(0, Ordering::Relaxed);
        any_connected = true;
        let g = st.gamepad;
        mask |= g.buttons
            & (PAD_UP | PAD_DOWN | PAD_LEFT | PAD_RIGHT | PAD_LB | PAD_RB | PAD_A | PAD_B);
        if g.thumb_ly > STICK_DEADZONE {
            mask |= PAD_UP;
        } else if g.thumb_ly < -STICK_DEADZONE {
            mask |= PAD_DOWN;
        }
        if g.thumb_lx < -STICK_DEADZONE {
            mask |= PAD_LEFT;
        } else if g.thumb_lx > STICK_DEADZONE {
            mask |= PAD_RIGHT;
        }
    }
    (mask, any_connected)
}

pub fn any_gamepad_connected() -> bool {
    if poll_sdl3_mask().1 {
        return true;
    }
    let (_, sony_connected) = crate::sony_hid::buttons();
    if sony_connected {
        LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
        return true;
    }
    if poll_xinput_mask().1 {
        LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
        return true;
    }
    let mods_or_kb = any_tracked_key_or_modifier_down();
    let now_ms = kb_mouse_now_ms();
    let last_kb_ms = LAST_KB_OR_MOUSE_MS.load(Ordering::Acquire);
    let (raw_gi_mask, raw_gi_conn) = if mods_or_kb || is_kb_holdoff_active(now_ms, last_kb_ms) {
        (0, false)
    } else {
        crate::game_input::buttons()
    };
    let (_, gi_conn) = filter_gameinput_fallback(
        false,
        mods_or_kb,
        now_ms,
        last_kb_ms,
        raw_gi_mask,
        raw_gi_conn,
    );
    gi_conn || crate::game_input::winmm_buttons().1
}

/// Detects which input device opened the Pause Menu entry (`Some(false)` for keyboard/mouse,
/// `Some(true)` for gamepad, or `None` when already initialized with no active button held).
pub fn detect_opening_device_is_gamepad(already_initialized: bool) -> Option<bool> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

    if modal_input_focus_allowed() {
        // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
        let kb_or_mouse_held = unsafe {
            (GetAsyncKeyState(0x0D) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(0x20) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0
        };
        if kb_or_mouse_held {
            note_kb_or_mouse_activity();
            return Some(false);
        }
        let (sdl_mask, sdl_conn) = poll_sdl3_mask();
        if sdl_mask != 0 {
            return Some(true);
        }
        let (sony_mask, sony_conn) = crate::sony_hid::buttons();
        if sony_mask != 0 {
            LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
            return Some(true);
        }
        let (xi_mask, xi_conn) = poll_xinput_mask();
        if xi_mask != 0 {
            LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
            return Some(true);
        }
        let physical_conn = sdl_conn || sony_conn || xi_conn;
        let mods_or_kb = any_tracked_key_or_modifier_down();
        let now_ms = kb_mouse_now_ms();
        let last_kb_ms = LAST_KB_OR_MOUSE_MS.load(Ordering::Acquire);
        if !physical_conn {
            if !mods_or_kb && !is_kb_holdoff_active(now_ms, last_kb_ms) {
                let (raw_gi_mask, raw_gi_conn) = crate::game_input::buttons();
                let (gi_mask, _) = filter_gameinput_fallback(
                    false,
                    false,
                    now_ms,
                    last_kb_ms,
                    raw_gi_mask,
                    raw_gi_conn,
                );
                if gi_mask != 0 {
                    return Some(true);
                }
            }
            if crate::game_input::winmm_buttons().0 != 0 {
                return Some(true);
            }
        }
    }
    if already_initialized {
        None
    } else {
        Some(any_gamepad_connected())
    }
}

pub fn is_back_input_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    if !modal_input_focus_allowed() {
        return false;
    }
    let (sdl_mask, sdl_connected) = poll_sdl3_mask();
    if (sdl_mask & PAD_B) != 0 {
        return true;
    }
    let (sony_mask, sony_connected) = crate::sony_hid::buttons();
    if (sony_mask & PAD_B) != 0 {
        return true;
    }
    let (xi_mask, xi_connected) = poll_xinput_mask();
    if (xi_mask & PAD_B) != 0 {
        return true;
    }
    let physical_connected = sdl_connected || sony_connected || xi_connected;
    if !physical_connected {
        let mods_or_kb = any_tracked_key_or_modifier_down();
        let now_ms = kb_mouse_now_ms();
        let last_kb_ms = LAST_KB_OR_MOUSE_MS.load(Ordering::Acquire);
        if !mods_or_kb && !is_kb_holdoff_active(now_ms, last_kb_ms) {
            let (raw_gi_mask, raw_gi_conn) = crate::game_input::buttons();
            let (gi_mask, _) = filter_gameinput_fallback(
                false,
                false,
                now_ms,
                last_kb_ms,
                raw_gi_mask,
                raw_gi_conn,
            );
            if (gi_mask & PAD_B) != 0 {
                return true;
            }
        }
        if (crate::game_input::winmm_buttons().0 & PAD_B) != 0 {
            return true;
        }
    }
    // SAFETY: `GetAsyncKeyState` only reads instantaneous virtual-key state.
    unsafe {
        (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(0x08) as u16 & 0x8000) != 0
    }
}

/// Edge-triggered + auto-repeat SDL3/XInput/`sony_hid`/`GameInput`/`winmm` poller used while the
/// pause settings page is open.
pub struct GamepadPoller {
    prev_mask: u16,
    was_focused: bool,
    repeat_dir: u16,
    next_repeat: Option<Instant>,
}

impl GamepadPoller {
    pub const fn new() -> Self {
        Self {
            prev_mask: 0,
            was_focused: true,
            repeat_dir: 0,
            next_repeat: None,
        }
    }

    pub fn reset_on_open(&mut self) {
        // Mask A/B on the opening frame so the A press that selected the entry doesn't re-trigger.
        self.prev_mask = PAD_A | PAD_B;
        self.was_focused = modal_input_focus_allowed();
        self.repeat_dir = 0;
        self.next_repeat = None;
    }

    pub fn poll(&mut self) -> Option<MenuAction> {
        if !modal_input_focus_allowed() {
            self.was_focused = false;
            self.repeat_dir = 0;
            self.next_repeat = None;
            return None;
        }
        let (sdl_mask, sdl_connected) = poll_sdl3_mask();
        // Always merge XInput alongside SDL3 (empty XInput slots are 2 s throttled via
        // `XINPUT_NEXT_PROBE_MS`, so an idle/virtual SDL3 device never masks a live XInput pad).
        let (xi_mask, xi_connected) = poll_xinput_mask();
        let (sony_mask, sony_connected) = crate::sony_hid::buttons();
        let physical_connected = sdl_connected || xi_connected || sony_connected;
        let mods_or_kb = any_tracked_key_or_modifier_down();
        let now_ms = kb_mouse_now_ms();
        let last_kb_ms = LAST_KB_OR_MOUSE_MS.load(Ordering::Acquire);
        let (raw_gi_mask, raw_gi_conn) =
            if !physical_connected && !mods_or_kb && !is_kb_holdoff_active(now_ms, last_kb_ms) {
                crate::game_input::buttons()
            } else {
                (0, false)
            };
        let (gi_mask, _) = filter_gameinput_fallback(
            physical_connected,
            mods_or_kb,
            now_ms,
            last_kb_ms,
            raw_gi_mask,
            raw_gi_conn,
        );
        if sony_mask != 0 || (sony_connected && !sdl_connected && !xi_connected) {
            LAST_GAMEPAD_KIND.store(GamepadKind::PlayStation as u8, Ordering::Relaxed);
        } else if (xi_mask != 0 && sdl_mask == 0)
            || (xi_connected && !sdl_connected && !sony_connected)
        {
            LAST_GAMEPAD_KIND.store(GamepadKind::Xbox as u8, Ordering::Relaxed);
        }
        let mut mask = sdl_mask | xi_mask | sony_mask | gi_mask;
        if !physical_connected {
            mask |= crate::game_input::winmm_buttons().0;
        }
        if !self.was_focused {
            self.was_focused = true;
            self.prev_mask = mask;
            return None;
        }

        let pressed = mask & !self.prev_mask;
        self.prev_mask = mask;

        if pressed & PAD_B != 0 {
            self.repeat_dir = 0;
            self.next_repeat = None;
            return Some(MenuAction::Back);
        }
        if pressed & PAD_A != 0 {
            return Some(MenuAction::Accept);
        }
        if pressed & PAD_LB != 0 {
            return Some(MenuAction::Left(5));
        }
        if pressed & PAD_RB != 0 {
            return Some(MenuAction::Right(5));
        }

        let now = Instant::now();
        let dir_bits = mask & (PAD_UP | PAD_DOWN | PAD_LEFT | PAD_RIGHT);
        let dir_pressed = pressed & (PAD_UP | PAD_DOWN | PAD_LEFT | PAD_RIGHT);
        if dir_pressed != 0 {
            self.repeat_dir = dir_pressed;
            self.next_repeat = Some(now + std::time::Duration::from_millis(320));
            return action_from_dir(dir_pressed);
        }
        if self.repeat_dir != 0 && (dir_bits & self.repeat_dir) != 0 {
            if self.next_repeat.is_some_and(|t| now >= t) {
                self.next_repeat = Some(now + std::time::Duration::from_millis(65));
                return action_from_dir(self.repeat_dir);
            }
        } else {
            self.repeat_dir = 0;
            self.next_repeat = None;
        }
        None
    }
}

fn action_from_dir(dir: u16) -> Option<MenuAction> {
    if dir & PAD_UP != 0 {
        Some(MenuAction::Up)
    } else if dir & PAD_DOWN != 0 {
        Some(MenuAction::Down)
    } else if dir & PAD_LEFT != 0 {
        Some(MenuAction::Left(1))
    } else if dir & PAD_RIGHT != 0 {
        Some(MenuAction::Right(1))
    } else {
        None
    }
}

/// Queries game client mouse position in overlay viewport coordinates and LMB state,
/// allowing external click-through overlays that hold foreground over the visible game window.
pub fn query_mouse(viewport_w: f32, viewport_h: f32) -> Option<(f32, f32, bool)> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos};

    if !modal_input_focus_allowed() {
        return None;
    }
    let hwnd = foreground_own_window().or_else(find_game_window)?;
    let mut pt = POINT { x: 0, y: 0 };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: queries client rect, cursor position, and mouse button state for a live game HWND
    // using valid stack structs without taking ownership of any OS handle.
    unsafe {
        if GetClientRect(hwnd, &raw mut rect) == 0
            || rect.right <= 0
            || rect.bottom <= 0
            || GetCursorPos(&raw mut pt) == 0
            || ScreenToClient(hwnd, &raw mut pt) == 0
        {
            return None;
        }
        let down = (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0;
        let x = (pt.x as f32 / rect.right as f32) * viewport_w;
        let y = (pt.y as f32 / rect.bottom as f32) * viewport_h;
        Some((x, y, down))
    }
}

pub struct MouseTracker {
    prev_down: bool,
    dragging_row: Option<usize>,
    last_pos: Option<(f32, f32)>,
}

impl MouseTracker {
    pub const fn new() -> Self {
        Self {
            prev_down: false,
            dragging_row: None,
            last_pos: None,
        }
    }

    pub fn reset_on_open(&mut self) {
        self.prev_down = true; // Ignore LMB if held while opening.
        self.dragging_row = None;
        self.last_pos = None;
    }

    /// Suppresses window-activation clicks when the game window regains foreground focus.
    pub fn on_unfocused(&mut self) {
        self.prev_down = true;
        self.dragging_row = None;
    }

    /// Returns `(just_pressed, down, moved)` so stationary cursor never fights D-Pad/keyboard focus.
    pub fn update(&mut self, x: f32, y: f32, down: bool) -> (bool, bool, bool) {
        let just_pressed = down && !self.prev_down;
        if !down {
            self.dragging_row = None;
        }
        self.prev_down = down;
        let moved = match self.last_pos {
            Some((lx, ly)) => (x - lx).abs() > 1.5 || (y - ly).abs() > 1.5,
            None => false,
        };
        if moved || self.last_pos.is_none() {
            self.last_pos = Some((x, y));
        }
        if moved || down {
            note_kb_or_mouse_activity();
        }
        (just_pressed, down, moved)
    }

    pub fn dragging_row(&self) -> Option<usize> {
        self.dragging_row
    }

    pub fn set_dragging_row(&mut self, row: Option<usize>) {
        self.dragging_row = row;
    }
}

/// Ensures `c_void` import stays in use if needed for future FFI extensions.
const _: usize = size_of::<*mut c_void>();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_steps_and_fraction_roundtrip() {
        assert_eq!(slot_from_fraction(0.0, FOV_MAX), 0);
        assert_eq!(slot_from_fraction(1.0, FOV_MAX), 120);
        assert_eq!(slot_from_fraction(slot_fraction(70, FOV_MAX), FOV_MAX), 70);
        assert_eq!(slot_from_fraction(slot_fraction(90, FOV_MAX), FOV_MAX), 90);
        assert_eq!(
            slot_from_fraction(slot_fraction(120, FOV_MAX), FOV_MAX),
            120
        );
        assert_eq!(
            slot_from_fraction(slot_fraction(150, FOV_MAX_UNLOCKED), FOV_MAX_UNLOCKED),
            150
        );

        assert_eq!(step_slot_up(0, 1, FOV_MAX), 70);
        assert_eq!(step_slot_up(70, 5, FOV_MAX), 75);
        assert_eq!(step_slot_up(118, 5, FOV_MAX), 120);
        assert_eq!(step_slot_up(120, 1, FOV_MAX), 120);
        assert_eq!(step_slot_up(120, 5, FOV_MAX_UNLOCKED), 125);
        assert_eq!(step_slot_up(148, 5, FOV_MAX_UNLOCKED), 150);

        assert_eq!(step_slot_down(120, 5), 115);
        assert_eq!(step_slot_down(72, 5), 70);
        assert_eq!(step_slot_down(70, 1), 0);
        assert_eq!(step_slot_down(0, 1), 0);
    }

    #[test]
    fn pause_page_navigation_adjust_and_reset() {
        let mut st = PausePageState::new();
        st.open_with(PauseOpenValues {
            foot_slot: 90,
            vehicle_slot: 100,
            third_person_slot: 0,
            third_person_vehicle_slot: 0,
            unlock_fov_cap: false,
            check_updates: true,
            warn_outdated_vise: true,
        });
        assert_eq!(st.selected_row(), MenuRow::OnFootFov);

        st.apply(MenuAction::Right(5));
        assert_eq!(st.foot_slot, 95);
        assert!(st.dirty_fov);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::InVehicleFov);
        st.apply(MenuAction::Left(10));
        assert_eq!(st.vehicle_slot, 90);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::ThirdPersonFov);
        st.apply(MenuAction::Right(1));
        assert_eq!(st.third_person_slot, FOV_MIN);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::ThirdPersonVehicleFov);
        st.apply(MenuAction::Right(5));
        assert_eq!(st.third_person_vehicle_slot, FOV_MIN);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::UnlockFovCap);
        st.apply(MenuAction::Accept);
        assert!(st.unlock_fov_cap);
        assert!(st.dirty_unlock_cap);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::UpdateAlerts);
        st.apply(MenuAction::Accept);
        assert!(!st.check_updates);
        assert!(st.dirty_updates);

        st.apply(MenuAction::Down);
        assert_eq!(st.selected_row(), MenuRow::WarnOutdatedVise);
        st.apply(MenuAction::Accept);
        assert!(!st.warn_outdated_vise);
        assert!(st.dirty_warn_vise);
    }

    #[test]
    fn pause_page_reset_and_back_actions() {
        let mut st = PausePageState::new();
        st.open_with(PauseOpenValues {
            foot_slot: 95,
            vehicle_slot: 90,
            third_person_slot: 75,
            third_person_vehicle_slot: 80,
            unlock_fov_cap: false,
            check_updates: true,
            warn_outdated_vise: true,
        });
        st.selected = MenuRow::ResetDefaults as usize;
        st.apply(MenuAction::Accept);
        assert_eq!(
            (
                st.foot_slot,
                st.vehicle_slot,
                st.third_person_slot,
                st.third_person_vehicle_slot,
            ),
            (0, 0, 0, 0)
        );
        st.apply(MenuAction::Back);
        assert!(st.close_requested);
    }

    #[test]
    fn vk_mapping_handles_shift_step_and_navigation() {
        assert_eq!(action_from_vk(0x26, 0), Some(MenuAction::Up));
        assert_eq!(action_from_vk(0x28, 0), Some(MenuAction::Down));
        assert_eq!(action_from_vk(0x25, 0), Some(MenuAction::Left(1)));
        assert_eq!(
            action_from_vk(0x27, KEY_MOD_SHIFT),
            Some(MenuAction::Right(5))
        );
        assert_eq!(action_from_vk(0x0D, 0), Some(MenuAction::Accept));
        assert_eq!(action_from_vk(0x1B, 0), Some(MenuAction::Back));
        assert_eq!(action_from_vk(0x70, 0), None);
        // Ctrl and Alt modifier chords (e.g. Alt+Enter fullscreen toggle) must never trigger actions.
        assert_eq!(action_from_vk(0x0D, KEY_MOD_ALT), None);
        assert_eq!(action_from_vk(0x57, KEY_MOD_CTRL), None);
        assert_eq!(action_from_vk(0x27, KEY_MOD_SHIFT | KEY_MOD_ALT), None);
    }

    #[test]
    fn stationary_mouse_does_not_steal_focus() {
        let mut mt = MouseTracker::new();
        mt.reset_on_open();
        // First sample establishes baseline without claiming movement.
        let (_, _, moved0) = mt.update(100.0, 200.0, false);
        assert!(!moved0);
        // Stationary cursor reports moved=false so D-Pad/keyboard keeps priority.
        let (_, _, moved1) = mt.update(100.5, 200.5, false);
        assert!(!moved1);
        // Deliberate movement reports moved=true.
        let (_, _, moved2) = mt.update(120.0, 200.0, false);
        assert!(moved2);

        // Losing focus latches LMB so the window-activation click does not fire `just_pressed`.
        mt.set_dragging_row(Some(1));
        mt.on_unfocused();
        assert_eq!(mt.dragging_row(), None);
        let (just_pressed_activate, _, _) = mt.update(125.0, 200.0, true);
        assert!(!just_pressed_activate);
        let _ = mt.update(125.0, 200.0, false);
        let (just_pressed_next, _, _) = mt.update(125.0, 200.0, true);
        assert!(just_pressed_next);
    }

    #[test]
    fn pause_page_clamps_bounds_and_keeps_unrelated_settings_isolated() {
        let mut st = PausePageState::new();
        st.open_with(PauseOpenValues {
            foot_slot: FOV_MAX,
            vehicle_slot: FOV_MIN,
            third_person_slot: 0,
            third_person_vehicle_slot: 0,
            unlock_fov_cap: false,
            check_updates: true,
            warn_outdated_vise: true,
        });

        // Stepping past max clamps at FOV_MAX without affecting other rows.
        st.apply(MenuAction::Right(5));
        assert_eq!(
            (st.foot_slot, st.vehicle_slot, st.check_updates),
            (FOV_MAX, FOV_MIN, true)
        );

        // Stepping below FOV_MIN snaps cleanly to 0 (Game Default).
        st.selected = MenuRow::InVehicleFov as usize;
        st.apply(MenuAction::Left(1));
        assert_eq!(st.vehicle_slot, 0);
        st.apply(MenuAction::Left(5));
        assert_eq!(st.vehicle_slot, 0);

        // Unlocking the cap lets sliders go past 120; disabling clamps them back to FOV_MAX.
        st.selected = MenuRow::UnlockFovCap as usize;
        st.apply(MenuAction::Accept);
        assert!(st.unlock_fov_cap);
        st.selected = 0;
        st.apply(MenuAction::Right(20));
        assert_eq!(st.foot_slot, 140);
        st.selected = MenuRow::UnlockFovCap as usize;
        st.apply(MenuAction::Accept);
        assert!(!st.unlock_fov_cap);
        assert_eq!(st.foot_slot, FOV_MAX);

        // Toggling UpdateAlerts / WarnOutdatedVise does not alter any FOV slot;
        // ResetDefaults preserves both alert toggles.
        st.selected = MenuRow::UpdateAlerts as usize;
        st.apply(MenuAction::Accept);
        st.selected = MenuRow::WarnOutdatedVise as usize;
        st.apply(MenuAction::Accept);
        assert_eq!(
            (
                st.check_updates,
                st.warn_outdated_vise,
                st.foot_slot,
                st.vehicle_slot,
            ),
            (false, false, FOV_MAX, 0)
        );
        st.selected = MenuRow::ResetDefaults as usize;
        st.apply(MenuAction::Accept);
        assert_eq!(
            (
                st.foot_slot,
                st.vehicle_slot,
                st.third_person_slot,
                st.third_person_vehicle_slot,
                st.check_updates,
                st.warn_outdated_vise,
            ),
            (0, 0, 0, 0, false, false)
        );
    }

    #[test]
    fn xinput_empty_slot_cooldown_gates_reprobes() {
        assert!(should_probe_xinput_slot(0, 0));
        assert!(should_probe_xinput_slot(500, 0));
        assert!(!should_probe_xinput_slot(1_999, 2_000));
        assert!(should_probe_xinput_slot(2_000, 2_000));
        assert!(should_probe_xinput_slot(2_500, 2_000));
    }

    #[test]
    fn labels_gamepad_kinds_and_key_deduplication_behave_consistently() {
        assert_eq!(foot_label(0), "Default (90)");
        assert_eq!(foot_label(105), "105");
        assert_eq!(vehicle_label(0), "Default (90)");
        assert_eq!(vehicle_label(85), "85");

        assert_eq!(GamepadKind::from_sdl_type(4), GamepadKind::PlayStation);
        assert_eq!(GamepadKind::from_sdl_type(8), GamepadKind::Nintendo);
        assert_eq!(GamepadKind::from_sdl_type(1), GamepadKind::Xbox);
        assert_eq!(GamepadKind::from_u8(1), GamepadKind::PlayStation);
        assert_eq!(GamepadKind::from_u8(2), GamepadKind::Nintendo);
        assert_eq!(GamepadKind::from_u8(0), GamepadKind::Xbox);

        let mut kp = KeyboardPoller::new();
        assert!(kp.accept_from_vise_key(0x26)); // Up
        assert!(kp.accept_from_vise_key(0x70)); // Unpolled VK
        kp.last_polled[0] = Some(Instant::now());
        assert!(!kp.accept_from_vise_key(0x26)); // Suppressed duplicate within 80 ms
    }

    #[test]
    fn overlay_focus_and_gameinput_fallback_filter_work() {
        assert!(is_modal_input_focused(true, 100, 0, false, false));
        assert!(!is_modal_input_focused(false, 200, 0, false, true));
        assert!(!is_modal_input_focused(false, 200, 200, true, false));
        assert!(is_modal_input_focused(false, 300, 0, true, true));
        assert!(is_modal_input_focused(false, 400, 400, false, true));
        assert!(is_modal_input_focused(false, 0, 0, false, true));
        assert!(!is_modal_input_focused(false, 500, 400, false, true));

        assert_eq!(
            filter_gameinput_fallback(false, false, 1_000, 0, PAD_A, true),
            (PAD_A, true)
        );
        assert_eq!(
            filter_gameinput_fallback(true, false, 1_000, 0, PAD_A, true),
            (0, false)
        );
        assert_eq!(
            filter_gameinput_fallback(false, true, 1_000, 0, PAD_A, true),
            (0, false)
        );
        assert_eq!(
            filter_gameinput_fallback(true, true, 1_000, 0, PAD_A, true),
            (0, false)
        );
        // 250 ms post-key-release holdoff suppresses virtual pad release echo.
        assert_eq!(
            filter_gameinput_fallback(false, false, 1_000, 1_000, PAD_A, true),
            (0, false)
        );
        assert_eq!(
            filter_gameinput_fallback(false, false, 1_249, 1_000, PAD_A, true),
            (0, false)
        );
        assert_eq!(
            filter_gameinput_fallback(false, false, 1_250, 1_000, PAD_A, true),
            (PAD_A, true)
        );
    }
}
