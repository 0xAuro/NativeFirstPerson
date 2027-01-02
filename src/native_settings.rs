//! Native Settings Page integration via VISE `vise_core_get_gameui_api`.
//!
//! When the active VISE runtime exposes Native Settings Pages, `NativeFirstPerson` renders inside
//! the title's own Settings screen (native tabs, section headers, switches, sliders, descriptions,
//! and Restore Default / Restore All). Older VISE runtimes cleanly fall back to the overlay page.

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::fov_sync::{
    self, DEFAULT_IN_VEHICLE, DEFAULT_ON_FOOT, FOV_MAX, FOV_MAX_UNLOCKED, FOV_MIN,
};
use crate::lang::{self, Lang};
use crate::settings_lang::{self, SettingsStrings};
use crate::vise_abi::VISE_OK;

const VISE_SETTINGS_ROW_BOOL: u32 = 0;
const VISE_SETTINGS_ROW_INT: u32 = 1;
const VISE_SETTINGS_ROW_LIST: u32 = 3;

const GAMEUI_OFF_SIZE: usize = 0;
const GAMEUI_OFF_CTX: usize = 16;
const GAMEUI_OFF_PAGE_CREATE: usize = 792;
const GAMEUI_OFF_PAGE_DESTROY: usize = 800;
const GAMEUI_OFF_TAB_ADD: usize = 808;
const GAMEUI_OFF_SECTION_ADD: usize = 816;
const GAMEUI_OFF_ROW_ADD: usize = 824;
const GAMEUI_OFF_ROW_SET_INT: usize = 832;
const GAMEUI_OFF_ROW_SET_RANGE: usize = 848;
const GAMEUI_OFF_ROW_POLL: usize = 856;
const GAMEUI_OFF_PAGE_OPEN: usize = 864;
const GAMEUI_OFF_PAGE_IS_OPEN: usize = 872;
const GAMEUI_MIN_SIZE_SETTINGS_PAGES: usize = GAMEUI_OFF_PAGE_IS_OPEN + size_of::<usize>();

const OPEN_GRACE: Duration = Duration::from_millis(1500);

#[repr(C)]
struct ViseGameUiSettingsRowDesc {
    size: u32,
    kind: u32,
    label: *const c_char,
    help: *const c_char,
    int_value: i32,
    int_min: i32,
    int_max: i32,
    int_step: i32,
    int_default: i32,
    float_value: f32,
    float_min: f32,
    float_max: f32,
    float_step: f32,
    float_default: f32,
    options: *const *const c_char,
    option_count: u32,
    flags: u32,
}

type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type PageCreateFn = unsafe extern "C" fn(*mut c_void, *const c_char, *mut u32) -> i32;
type PageDestroyFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type TabAddFn = unsafe extern "C" fn(*mut c_void, u32, *const c_char, *mut u32) -> i32;
type SectionAddFn = unsafe extern "C" fn(*mut c_void, u32, *const c_char, *mut u32) -> i32;
type RowAddFn =
    unsafe extern "C" fn(*mut c_void, u32, *const ViseGameUiSettingsRowDesc, *mut u32) -> i32;
type RowSetIntFn = unsafe extern "C" fn(*mut c_void, u32, i32) -> i32;
type RowSetRangeFn = unsafe extern "C" fn(*mut c_void, u32, i32, i32, i32, f32, f32, f32) -> i32;
type RowPollFn = unsafe extern "C" fn(*mut c_void, u32, *mut i32, *mut f32, *mut i32) -> i32;
type PageOpenFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type PageIsOpenFn = unsafe extern "C" fn(*mut c_void, u32, *mut i32) -> i32;

#[derive(Clone, Copy)]
struct SettingsPagesApi {
    ctx: *mut c_void,
    page_create: PageCreateFn,
    page_destroy: PageDestroyFn,
    tab_add: TabAddFn,
    section_add: SectionAddFn,
    row_add: RowAddFn,
    row_set_int: RowSetIntFn,
    row_set_range: RowSetRangeFn,
    row_poll: RowPollFn,
    page_open: PageOpenFn,
    page_is_open: PageIsOpenFn,
}

// SAFETY: VISE's `vise_gameui_api_v1` function pointers and `ctx` are process-lifetime runtime
// pointers designed for cross-thread access (UI, script, and render threads).
unsafe impl Send for SettingsPagesApi {}

impl SettingsPagesApi {
    fn from_raw_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() < GAMEUI_MIN_SIZE_SETTINGS_PAGES {
            return None;
        }
        let reported_size = read_u32(buf, GAMEUI_OFF_SIZE)? as usize;
        if reported_size < GAMEUI_MIN_SIZE_SETTINGS_PAGES || reported_size > buf.len() {
            return None;
        }
        let ctx = read_ptr::<c_void>(buf, GAMEUI_OFF_CTX)?;
        if ctx.is_null() {
            return None;
        }
        Some(Self {
            ctx,
            page_create: read_opt_fn::<PageCreateFn>(buf, GAMEUI_OFF_PAGE_CREATE)?,
            page_destroy: read_opt_fn::<PageDestroyFn>(buf, GAMEUI_OFF_PAGE_DESTROY)?,
            tab_add: read_opt_fn::<TabAddFn>(buf, GAMEUI_OFF_TAB_ADD)?,
            section_add: read_opt_fn::<SectionAddFn>(buf, GAMEUI_OFF_SECTION_ADD)?,
            row_add: read_opt_fn::<RowAddFn>(buf, GAMEUI_OFF_ROW_ADD)?,
            row_set_int: read_opt_fn::<RowSetIntFn>(buf, GAMEUI_OFF_ROW_SET_INT)?,
            row_set_range: read_opt_fn::<RowSetRangeFn>(buf, GAMEUI_OFF_ROW_SET_RANGE)?,
            row_poll: read_opt_fn::<RowPollFn>(buf, GAMEUI_OFF_ROW_POLL)?,
            page_open: read_opt_fn::<PageOpenFn>(buf, GAMEUI_OFF_PAGE_OPEN)?,
            page_is_open: read_opt_fn::<PageIsOpenFn>(buf, GAMEUI_OFF_PAGE_IS_OPEN)?,
        })
    }

    fn resolve() -> Option<Self> {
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
        // resolves `vise_core_get_gameui_api`, and copies at most `buf.len()` bytes into an
        // aligned stack buffer before validating `size`.
        unsafe {
            let h = GetModuleHandleW(VISE_CORE_W.as_ptr());
            if h.is_null() {
                return None;
            }
            let raw_fn = GetProcAddress(h, c"vise_core_get_gameui_api".as_ptr().cast())?;
            let get_api: GetGameUiApiFn = std::mem::transmute(raw_fn);
            let mut storage = [0u64; GAMEUI_MIN_SIZE_SETTINGS_PAGES.div_ceil(8)];
            let byte_len = storage.len() * size_of::<u64>();
            if get_api(storage.as_mut_ptr().cast::<c_void>(), byte_len as u32) == 0 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), byte_len);
            Self::from_raw_bytes(bytes)
        }
    }
}

fn read_u32(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off + 4)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_ptr<T>(buf: &[u8], off: usize) -> Option<*mut T> {
    let slice = buf.get(off..off + size_of::<usize>())?;
    let arr: [u8; size_of::<usize>()] = slice.try_into().ok()?;
    Some(usize::from_le_bytes(arr) as *mut T)
}

fn read_opt_fn<T: Copy>(buf: &[u8], off: usize) -> Option<T> {
    let slice = buf.get(off..off + size_of::<Option<T>>())?;
    // SAFETY: `slice` has exact length `size_of::<Option<T>>()` where `T` is a C function pointer
    // with null-pointer niche optimization, matching the C ABI pointer layout.
    unsafe { slice.as_ptr().cast::<Option<T>>().read_unaligned() }
}

/// Pure: maps an optional pinned language to its `language_options` index (`0` = Auto).
pub(crate) const fn lang_to_list_index(lang: Option<Lang>) -> i32 {
    match lang {
        None => 0,
        Some(Lang::En) => 1,
        Some(Lang::Fr) => 2,
        Some(Lang::De) => 3,
        Some(Lang::It) => 4,
        Some(Lang::Es) => 5,
        Some(Lang::Pt) => 6,
        Some(Lang::Pl) => 7,
        Some(Lang::Ru) => 8,
        Some(Lang::Ko) => 9,
        Some(Lang::Ja) => 10,
        Some(Lang::Zh) => 11,
        Some(Lang::ZhTw) => 12,
        Some(Lang::Tr) => 13,
    }
}

/// Pure: maps a `language_options` index back to an optional pinned language (`0` = Auto).
pub(crate) const fn list_index_to_lang(idx: i32) -> Option<Lang> {
    match idx {
        1 => Some(Lang::En),
        2 => Some(Lang::Fr),
        3 => Some(Lang::De),
        4 => Some(Lang::It),
        5 => Some(Lang::Es),
        6 => Some(Lang::Pt),
        7 => Some(Lang::Pl),
        8 => Some(Lang::Ru),
        9 => Some(Lang::Ko),
        10 => Some(Lang::Ja),
        11 => Some(Lang::Zh),
        12 => Some(Lang::ZhTw),
        13 => Some(Lang::Tr),
        _ => None,
    }
}

/// Pure representation of the 4 FOV camera modes plus options for unit-tested reconciliation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NativeConfigSnapshot {
    pub foot_slot: u8,
    pub vehicle_slot: u8,
    pub third_person_slot: u8,
    pub third_person_vehicle_slot: u8,
    pub unlock_fov_cap: bool,
    pub check_updates: bool,
    pub warn_outdated_vise: bool,
    pub language: Option<Lang>,
}

impl NativeConfigSnapshot {
    fn from_live() -> Self {
        Self {
            foot_slot: fov_sync::on_foot_slot(),
            vehicle_slot: fov_sync::in_vehicle_slot(),
            third_person_slot: fov_sync::third_person_slot(),
            third_person_vehicle_slot: fov_sync::third_person_vehicle_slot(),
            unlock_fov_cap: fov_sync::unlock_fov_cap_enabled(),
            check_updates: fov_sync::check_updates_enabled(),
            warn_outdated_vise: fov_sync::warn_outdated_vise_enabled(),
            language: lang::pinned(),
        }
    }

    pub(crate) const fn max_fov(self) -> u8 {
        if self.unlock_fov_cap {
            FOV_MAX_UNLOCKED
        } else {
            FOV_MAX
        }
    }
}

/// Reconciles one paired `(custom_toggle, fov_slider)` mode after polling the native rows.
///
/// Moving the slider automatically turns the custom toggle on; turning the toggle off resets the
/// stored slot to `0` (Default); turning it on adopts the current slider value.
pub(crate) fn reconcile_fov_pair(
    prev_slot: u8,
    custom_val: i32,
    custom_changed: bool,
    slider_val: i32,
    slider_changed: bool,
    max_fov: u8,
) -> (u8, Option<i32>) {
    let clamped = slider_val.clamp(i32::from(FOV_MIN), i32::from(max_fov)) as u8;
    // When both rows change in the same poll (e.g. native Hold-Y Restore All),
    // turning Custom off takes precedence so the slot returns to Game Default (0).
    if custom_changed && custom_val == 0 {
        return (0, None);
    }
    if slider_changed {
        let sync_toggle = (custom_val == 0).then_some(1);
        return (clamped, sync_toggle);
    }
    if custom_changed {
        let next_slot = if custom_val != 0 { clamped } else { 0 };
        return (next_slot, None);
    }
    if prev_slot != 0 && prev_slot > max_fov {
        return (max_fov, None);
    }
    (prev_slot, None)
}

const fn slider_display_for_slot(slot: u8, default_deg: u8, max_fov: u8) -> (i32, i32) {
    if slot == 0 {
        (0, default_deg as i32)
    } else {
        let clamped = if slot < FOV_MIN {
            FOV_MIN
        } else if slot > max_fov {
            max_fov
        } else {
            slot
        };
        (1, clamped as i32)
    }
}

#[derive(Clone, Copy)]
struct FovRowPair {
    custom_id: u32,
    slider_id: u32,
    default_deg: u8,
}

#[derive(Clone, Copy)]
struct OptionsTabHandles {
    unlock_cap: u32,
    update_alerts: u32,
    warn_outdated_vise: u32,
    language: u32,
}

#[derive(Clone, Copy)]
struct NativePageHandles {
    api: SettingsPagesApi,
    page_id: u32,
    foot: FovRowPair,
    vehicle: FovRowPair,
    third_person: FovRowPair,
    third_person_vehicle: FovRowPair,
    unlock_cap_id: u32,
    update_alerts_id: u32,
    warn_outdated_vise_id: u32,
    language_id: u32,
    synced_max_fov: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageAction {
    Reuse,
    BuildFresh,
    Rebuild,
}

const fn plan_page_action(
    has_handles: bool,
    built_lang: Option<Lang>,
    target_lang: Lang,
) -> PageAction {
    if !has_handles {
        return PageAction::BuildFresh;
    }
    match built_lang {
        Some(built) if built as u8 == target_lang as u8 => PageAction::Reuse,
        _ => PageAction::Rebuild,
    }
}

struct ControllerState {
    handles: Option<NativePageHandles>,
    built_lang: Option<Lang>,
    opened_at: Option<Instant>,
    seen_open: bool,
}

static CONTROLLER: Mutex<ControllerState> = Mutex::new(ControllerState {
    handles: None,
    built_lang: None,
    opened_at: None,
    seen_open: false,
});
static NATIVE_ACTIVE: AtomicBool = AtomicBool::new(false);

fn make_bool_desc(
    label: &'static CStr,
    help: &'static CStr,
    initial: i32,
    default: i32,
) -> ViseGameUiSettingsRowDesc {
    ViseGameUiSettingsRowDesc {
        size: size_of::<ViseGameUiSettingsRowDesc>() as u32,
        kind: VISE_SETTINGS_ROW_BOOL,
        label: label.as_ptr(),
        help: help.as_ptr(),
        int_value: initial,
        int_min: 0,
        int_max: 1,
        int_step: 1,
        int_default: default,
        float_value: 0.0,
        float_min: 0.0,
        float_max: 0.0,
        float_step: 0.0,
        float_default: 0.0,
        options: std::ptr::null(),
        option_count: 0,
        flags: 0,
    }
}

fn make_int_desc(
    label: &'static CStr,
    help: &'static CStr,
    initial: i32,
    max_fov: u8,
    default: i32,
) -> ViseGameUiSettingsRowDesc {
    ViseGameUiSettingsRowDesc {
        size: size_of::<ViseGameUiSettingsRowDesc>() as u32,
        kind: VISE_SETTINGS_ROW_INT,
        label: label.as_ptr(),
        help: help.as_ptr(),
        int_value: initial,
        int_min: i32::from(FOV_MIN),
        int_max: i32::from(max_fov),
        int_step: 1,
        int_default: default,
        float_value: 0.0,
        float_min: 0.0,
        float_max: 0.0,
        float_step: 0.0,
        float_default: 0.0,
        options: std::ptr::null(),
        option_count: 0,
        flags: 0,
    }
}

fn make_list_desc(
    label: &'static CStr,
    help: &'static CStr,
    options: &'static [*const c_char],
    initial: i32,
    default: i32,
) -> ViseGameUiSettingsRowDesc {
    ViseGameUiSettingsRowDesc {
        size: size_of::<ViseGameUiSettingsRowDesc>() as u32,
        kind: VISE_SETTINGS_ROW_LIST,
        label: label.as_ptr(),
        help: help.as_ptr(),
        int_value: initial,
        int_min: 0,
        int_max: options.len().saturating_sub(1) as i32,
        int_step: 1,
        int_default: default,
        float_value: 0.0,
        float_min: 0.0,
        float_max: 0.0,
        float_step: 0.0,
        float_default: 0.0,
        options: options.as_ptr(),
        option_count: options.len() as u32,
        flags: 0,
    }
}

unsafe fn add_row(
    api: &SettingsPagesApi,
    section_id: u32,
    desc: &ViseGameUiSettingsRowDesc,
) -> Option<u32> {
    let mut id = 0u32;
    // SAFETY: `api` is a validated `SettingsPagesApi` and `desc`/`id` are valid pointers.
    let status = unsafe { (api.row_add)(api.ctx, section_id, desc, &raw mut id) };
    (status == VISE_OK && id != 0).then_some(id)
}

#[derive(Clone, Copy)]
struct FovPairSpec {
    custom_label: &'static CStr,
    custom_help: &'static CStr,
    slider_label: &'static CStr,
    slider_help: &'static CStr,
    slot: u8,
    default_deg: u8,
    max_fov: u8,
}

unsafe fn add_fov_pair(
    api: &SettingsPagesApi,
    section_id: u32,
    spec: FovPairSpec,
) -> Option<FovRowPair> {
    let (custom_val, slider_val) =
        slider_display_for_slot(spec.slot, spec.default_deg, spec.max_fov);
    // SAFETY: forwarded to `add_row` with static NUL-terminated C strings.
    let custom_id = unsafe {
        add_row(
            api,
            section_id,
            &make_bool_desc(spec.custom_label, spec.custom_help, custom_val, 0),
        )
    }?;
    // SAFETY: forwarded to `add_row` with static NUL-terminated C strings.
    let slider_id = unsafe {
        add_row(
            api,
            section_id,
            &make_int_desc(
                spec.slider_label,
                spec.slider_help,
                slider_val,
                spec.max_fov,
                i32::from(spec.default_deg),
            ),
        )
    }?;
    Some(FovRowPair {
        custom_id,
        slider_id,
        default_deg: spec.default_deg,
    })
}

fn build_camera_tab(
    api: &SettingsPagesApi,
    page_id: u32,
    snap: NativeConfigSnapshot,
    max_fov: u8,
    strings: &'static SettingsStrings,
) -> Option<(FovRowPair, FovRowPair, FovRowPair, FovRowPair)> {
    let mut tab_camera = 0u32;
    let mut sec_first_person = 0u32;
    let mut sec_third_person = 0u32;
    // SAFETY: `api` and `page_id` are valid; all labels/help strings are `'static` CStrs.
    unsafe {
        if (api.tab_add)(
            api.ctx,
            page_id,
            strings.tab_camera.as_ptr(),
            &raw mut tab_camera,
        ) != VISE_OK
            || tab_camera == 0
        {
            return None;
        }
        if (api.section_add)(
            api.ctx,
            tab_camera,
            strings.section_first_person_fov.as_ptr(),
            &raw mut sec_first_person,
        ) != VISE_OK
            || sec_first_person == 0
        {
            return None;
        }
        let foot = add_fov_pair(
            api,
            sec_first_person,
            FovPairSpec {
                custom_label: strings.custom_on_foot_label,
                custom_help: strings.custom_on_foot_help,
                slider_label: strings.on_foot_fov_label,
                slider_help: strings.on_foot_fov_help,
                slot: snap.foot_slot,
                default_deg: DEFAULT_ON_FOOT,
                max_fov,
            },
        )?;
        let vehicle = add_fov_pair(
            api,
            sec_first_person,
            FovPairSpec {
                custom_label: strings.custom_in_vehicle_label,
                custom_help: strings.custom_in_vehicle_help,
                slider_label: strings.in_vehicle_fov_label,
                slider_help: strings.in_vehicle_fov_help,
                slot: snap.vehicle_slot,
                default_deg: DEFAULT_IN_VEHICLE,
                max_fov,
            },
        )?;
        if (api.section_add)(
            api.ctx,
            tab_camera,
            strings.section_third_person_fov.as_ptr(),
            &raw mut sec_third_person,
        ) != VISE_OK
            || sec_third_person == 0
        {
            return None;
        }
        let third_person = add_fov_pair(
            api,
            sec_third_person,
            FovPairSpec {
                custom_label: strings.custom_third_person_label,
                custom_help: strings.custom_third_person_help,
                slider_label: strings.third_person_fov_label,
                slider_help: strings.third_person_fov_help,
                slot: snap.third_person_slot,
                default_deg: DEFAULT_ON_FOOT,
                max_fov,
            },
        )?;
        let third_person_vehicle = add_fov_pair(
            api,
            sec_third_person,
            FovPairSpec {
                custom_label: strings.custom_third_person_vehicle_label,
                custom_help: strings.custom_third_person_vehicle_help,
                slider_label: strings.third_person_vehicle_fov_label,
                slider_help: strings.third_person_vehicle_fov_help,
                slot: snap.third_person_vehicle_slot,
                default_deg: DEFAULT_IN_VEHICLE,
                max_fov,
            },
        )?;
        Some((foot, vehicle, third_person, third_person_vehicle))
    }
}

fn build_options_tab(
    api: &SettingsPagesApi,
    page_id: u32,
    snap: NativeConfigSnapshot,
    strings: &'static SettingsStrings,
    lang_options: &'static [*const c_char; 14],
) -> Option<OptionsTabHandles> {
    let mut tab_options = 0u32;
    let mut sec_opts = 0u32;
    let mut sec_lang = 0u32;
    // SAFETY: `api` and `page_id` are valid; all labels/help/option pointers are `'static`.
    unsafe {
        if (api.tab_add)(
            api.ctx,
            page_id,
            strings.tab_options.as_ptr(),
            &raw mut tab_options,
        ) != VISE_OK
            || tab_options == 0
        {
            return None;
        }
        if (api.section_add)(
            api.ctx,
            tab_options,
            strings.section_settings.as_ptr(),
            &raw mut sec_opts,
        ) != VISE_OK
            || sec_opts == 0
        {
            return None;
        }
        let unlock_cap_id = add_row(
            api,
            sec_opts,
            &make_bool_desc(
                strings.unlock_fov_cap_label,
                strings.unlock_fov_cap_help,
                i32::from(snap.unlock_fov_cap),
                0,
            ),
        )?;
        let update_alerts_id = add_row(
            api,
            sec_opts,
            &make_bool_desc(
                strings.update_alerts_label,
                strings.update_alerts_help,
                i32::from(snap.check_updates),
                1,
            ),
        )?;
        let warn_outdated_vise_id = add_row(
            api,
            sec_opts,
            &make_bool_desc(
                strings.warn_outdated_vise_label,
                strings.warn_outdated_vise_help,
                i32::from(snap.warn_outdated_vise),
                1,
            ),
        )?;
        if (api.section_add)(
            api.ctx,
            tab_options,
            strings.section_language.as_ptr(),
            &raw mut sec_lang,
        ) != VISE_OK
            || sec_lang == 0
        {
            return None;
        }
        let language_id = add_row(
            api,
            sec_lang,
            &make_list_desc(
                strings.language_label,
                strings.language_help,
                lang_options,
                lang_to_list_index(snap.language),
                0,
            ),
        )?;
        Some(OptionsTabHandles {
            unlock_cap: unlock_cap_id,
            update_alerts: update_alerts_id,
            warn_outdated_vise: warn_outdated_vise_id,
            language: language_id,
        })
    }
}

fn build_page(
    api: SettingsPagesApi,
    snap: NativeConfigSnapshot,
    lang: Lang,
) -> Option<NativePageHandles> {
    let strings = settings_lang::table(lang);
    let lang_options = settings_lang::language_option_ptrs(lang);
    let max_fov = snap.max_fov();
    let mut page_id = 0u32;
    // SAFETY: `api` was validated from `vise_core_get_gameui_api` and labels are static CStrs.
    unsafe {
        if (api.page_create)(
            api.ctx,
            settings_lang::PAGE_TITLE.as_ptr(),
            &raw mut page_id,
        ) != VISE_OK
            || page_id == 0
        {
            return None;
        }
    }
    let built = build_camera_tab(&api, page_id, snap, max_fov, strings).and_then(
        |(foot, vehicle, third_person, third_person_vehicle)| {
            build_options_tab(&api, page_id, snap, strings, lang_options).map(|opts| {
                NativePageHandles {
                    api,
                    page_id,
                    foot,
                    vehicle,
                    third_person,
                    third_person_vehicle,
                    unlock_cap_id: opts.unlock_cap,
                    update_alerts_id: opts.update_alerts,
                    warn_outdated_vise_id: opts.warn_outdated_vise,
                    language_id: opts.language,
                    synced_max_fov: max_fov,
                }
            })
        },
    );
    if built.is_none() {
        // SAFETY: cleans up partially constructed page on failure.
        unsafe {
            let _ = (api.page_destroy)(api.ctx, page_id);
        }
    }
    built
}

fn sync_handles_from_snapshot(h: &mut NativePageHandles, snap: NativeConfigSnapshot) {
    let max_fov = snap.max_fov();
    // SAFETY: `h.api` and all row IDs belong to the live native settings page owned by `CONTROLLER`.
    unsafe {
        if h.synced_max_fov != max_fov {
            for pair in [h.foot, h.vehicle, h.third_person, h.third_person_vehicle] {
                let _ = (h.api.row_set_range)(
                    h.api.ctx,
                    pair.slider_id,
                    i32::from(FOV_MIN),
                    i32::from(max_fov),
                    1,
                    0.0,
                    0.0,
                    0.0,
                );
            }
            h.synced_max_fov = max_fov;
        }
        for (pair, slot) in [
            (h.foot, snap.foot_slot),
            (h.vehicle, snap.vehicle_slot),
            (h.third_person, snap.third_person_slot),
            (h.third_person_vehicle, snap.third_person_vehicle_slot),
        ] {
            let (custom, slider) = slider_display_for_slot(slot, pair.default_deg, max_fov);
            let _ = (h.api.row_set_int)(h.api.ctx, pair.custom_id, custom);
            let _ = (h.api.row_set_int)(h.api.ctx, pair.slider_id, slider);
        }
        let _ = (h.api.row_set_int)(h.api.ctx, h.unlock_cap_id, i32::from(snap.unlock_fov_cap));
        let _ = (h.api.row_set_int)(h.api.ctx, h.update_alerts_id, i32::from(snap.check_updates));
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.warn_outdated_vise_id,
            i32::from(snap.warn_outdated_vise),
        );
        let _ = (h.api.row_set_int)(h.api.ctx, h.language_id, lang_to_list_index(snap.language));
    }
}

fn poll_row(api: &SettingsPagesApi, row_id: u32) -> Option<(i32, bool)> {
    let mut val = 0i32;
    let mut changed = 0i32;
    // SAFETY: `api` and `row_id` belong to our active native settings page; stack outputs are valid.
    let status = unsafe {
        (api.row_poll)(
            api.ctx,
            row_id,
            &raw mut val,
            std::ptr::null_mut(),
            &raw mut changed,
        )
    };
    (status == VISE_OK).then_some((val, changed != 0))
}

fn poll_fov_pair(
    api: &SettingsPagesApi,
    pair: FovRowPair,
    prev_slot: u8,
    max_fov: u8,
) -> (u8, bool) {
    let Some((custom_val, custom_ch)) = poll_row(api, pair.custom_id) else {
        return (prev_slot, false);
    };
    let Some((slider_val, slider_ch)) = poll_row(api, pair.slider_id) else {
        return (prev_slot, false);
    };
    let (next_slot, sync_toggle) = reconcile_fov_pair(
        prev_slot, custom_val, custom_ch, slider_val, slider_ch, max_fov,
    );
    if let Some(toggle_v) = sync_toggle {
        // SAFETY: `api` and `pair.custom_id` belong to our active native settings page.
        unsafe {
            let _ = (api.row_set_int)(api.ctx, pair.custom_id, toggle_v);
        }
    }
    (next_slot, next_slot != prev_slot)
}

fn poll_unlock_fov_cap(h: &mut NativePageHandles, snap: &mut NativeConfigSnapshot) -> bool {
    let Some((unlock_v, true)) = poll_row(&h.api, h.unlock_cap_id) else {
        return false;
    };
    let enabled = unlock_v != 0;
    if enabled == snap.unlock_fov_cap {
        return false;
    }
    snap.unlock_fov_cap = enabled;
    fov_sync::set_unlock_fov_cap_live(enabled);
    let new_max = snap.max_fov();
    // SAFETY: `h.api` and slider IDs belong to our live page.
    unsafe {
        for pair in [h.foot, h.vehicle, h.third_person, h.third_person_vehicle] {
            let _ = (h.api.row_set_range)(
                h.api.ctx,
                pair.slider_id,
                i32::from(FOV_MIN),
                i32::from(new_max),
                1,
                0.0,
                0.0,
                0.0,
            );
        }
    }
    h.synced_max_fov = new_max;
    let mut fov_dirty = false;
    if !enabled {
        for slot in [
            &mut snap.foot_slot,
            &mut snap.vehicle_slot,
            &mut snap.third_person_slot,
            &mut snap.third_person_vehicle_slot,
        ] {
            if *slot > FOV_MAX {
                *slot = FOV_MAX;
                fov_dirty = true;
            }
        }
    }
    fov_dirty
}

fn poll_rows_and_apply(h: &mut NativePageHandles) {
    let mut snap = NativeConfigSnapshot::from_live();
    let fov_dirty = poll_unlock_fov_cap(h, &mut snap);

    if let Some((upd_v, true)) = poll_row(&h.api, h.update_alerts_id) {
        let enabled = upd_v != 0;
        if enabled != snap.check_updates {
            snap.check_updates = enabled;
            fov_sync::set_check_updates_live(enabled);
        }
    }

    if let Some((warn_v, true)) = poll_row(&h.api, h.warn_outdated_vise_id) {
        let enabled = warn_v != 0;
        if enabled != snap.warn_outdated_vise {
            snap.warn_outdated_vise = enabled;
            fov_sync::set_warn_outdated_vise_live(enabled);
        }
    }

    if let Some((lang_v, true)) = poll_row(&h.api, h.language_id) {
        let next_lang = list_index_to_lang(lang_v);
        if next_lang != snap.language {
            snap.language = next_lang;
            fov_sync::set_language_live(next_lang);
        }
    }

    let max_fov = snap.max_fov();
    let (next_foot, d0) = poll_fov_pair(&h.api, h.foot, snap.foot_slot, max_fov);
    let (next_veh, d1) = poll_fov_pair(&h.api, h.vehicle, snap.vehicle_slot, max_fov);
    let (next_tp, d2) = poll_fov_pair(&h.api, h.third_person, snap.third_person_slot, max_fov);
    let (next_tp_veh, d3) = poll_fov_pair(
        &h.api,
        h.third_person_vehicle,
        snap.third_person_vehicle_slot,
        max_fov,
    );
    if fov_dirty || d0 || d1 || d2 || d3 {
        fov_sync::set_fov_slots_live(next_foot, next_veh, next_tp, next_tp_veh);
    }
}

fn destroy_existing_page(guard: &mut ControllerState) -> Option<SettingsPagesApi> {
    guard.built_lang = None;
    guard.opened_at = None;
    guard.seen_open = false;
    NATIVE_ACTIVE.store(false, Ordering::Release);
    let old = guard.handles.take()?;
    // SAFETY: `old.api` and `old.page_id` belong to our live native settings page.
    unsafe {
        let _ = (old.api.page_destroy)(old.api.ctx, old.page_id);
    }
    Some(old.api)
}

fn ensure_page_for_lang(
    guard: &mut ControllerState,
    snap: NativeConfigSnapshot,
    target_lang: Lang,
    resolve_api: impl FnOnce() -> Option<SettingsPagesApi>,
) -> Option<&mut NativePageHandles> {
    let api = match plan_page_action(guard.handles.is_some(), guard.built_lang, target_lang) {
        PageAction::Reuse => return guard.handles.as_mut(),
        PageAction::Rebuild => destroy_existing_page(guard).or_else(resolve_api)?,
        PageAction::BuildFresh => resolve_api()?,
    };
    let handles = build_page(api, snap, target_lang)?;
    guard.handles = Some(handles);
    guard.built_lang = Some(target_lang);
    guard.handles.as_mut()
}

/// Attempts to open the native VISE Settings Page for `NativeFirstPerson`.
/// Returns `true` when the native page open request succeeded (caller should NOT open the
/// fallback overlay page), or `false` to fall back cleanly on older VISE runtimes.
pub(crate) fn try_open_from_live_config() -> bool {
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let snap = NativeConfigSnapshot::from_live();
    let Some(h) =
        ensure_page_for_lang(&mut guard, snap, lang::current(), SettingsPagesApi::resolve)
    else {
        return false;
    };
    sync_handles_from_snapshot(h, snap);
    // Drain any stale change flags before opening so opening never rewrites INI needlessly.
    for row_id in [
        h.foot.custom_id,
        h.foot.slider_id,
        h.vehicle.custom_id,
        h.vehicle.slider_id,
        h.third_person.custom_id,
        h.third_person.slider_id,
        h.third_person_vehicle.custom_id,
        h.third_person_vehicle.slider_id,
        h.unlock_cap_id,
        h.update_alerts_id,
        h.warn_outdated_vise_id,
        h.language_id,
    ] {
        let _ = poll_row(&h.api, row_id);
    }
    // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
    let status = unsafe { (h.api.page_open)(h.api.ctx, h.page_id) };
    if status != VISE_OK {
        return false;
    }
    guard.opened_at = Some(Instant::now());
    guard.seen_open = false;
    NATIVE_ACTIVE.store(true, Ordering::Release);
    true
}

/// Polls active native Settings rows on each DX12 HUD frame while our page is open.
pub(crate) fn poll_if_active() {
    if !NATIVE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(mut h) = guard.handles else {
        NATIVE_ACTIVE.store(false, Ordering::Release);
        return;
    };
    poll_rows_and_apply(&mut h);
    let mut is_open = 0i32;
    // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
    let open_ok =
        unsafe { (h.api.page_is_open)(h.api.ctx, h.page_id, &raw mut is_open) == VISE_OK };
    guard.handles = Some(h);
    if open_ok && is_open != 0 {
        guard.seen_open = true;
        return;
    }
    let past_grace = guard.opened_at.is_none_or(|t| t.elapsed() >= OPEN_GRACE);
    if guard.seen_open || past_grace {
        guard.opened_at = None;
        guard.seen_open = false;
        NATIVE_ACTIVE.store(false, Ordering::Release);
        drop(guard);
        fov_sync::request_ini_flush_now();
    }
}

/// Called from `on_tick` once gameplay resumes so any pending INI write is flushed promptly.
pub(crate) fn on_tick_resumed() {
    if !NATIVE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let still_open = guard.handles.is_some_and(|h| {
        let mut is_open = 0i32;
        // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
        unsafe {
            (h.api.page_is_open)(h.api.ctx, h.page_id, &raw mut is_open) == VISE_OK && is_open != 0
        }
    });
    if !still_open {
        guard.opened_at = None;
        guard.seen_open = false;
        NATIVE_ACTIVE.store(false, Ordering::Release);
        drop(guard);
        fov_sync::request_ini_flush_now();
    }
}

/// Destroys the registered native Settings page on plugin shutdown / hot-reload.
pub(crate) fn shutdown() {
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = destroy_existing_page(&mut guard);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_row_desc_matches_c_abi_layout() {
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, size), 0);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, kind), 4);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, label), 8);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, help), 16);
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, int_value),
            24
        );
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, float_value),
            44
        );
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, options), 64);
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, option_count),
            72
        );
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, flags), 76);
        assert_eq!(size_of::<ViseGameUiSettingsRowDesc>(), 80);
    }

    #[test]
    fn gameui_api_rejects_undersized_or_null_tables() {
        let mut buf = vec![0u8; GAMEUI_MIN_SIZE_SETTINGS_PAGES];
        // Older VISE table ending right after `glyph_atlas` (792 bytes) must be rejected.
        buf[0..4].copy_from_slice(&(GAMEUI_OFF_PAGE_CREATE as u32).to_le_bytes());
        assert!(SettingsPagesApi::from_raw_bytes(&buf).is_none());

        // Full size with null function pointers must still be rejected.
        buf[0..4].copy_from_slice(&(GAMEUI_MIN_SIZE_SETTINGS_PAGES as u32).to_le_bytes());
        let ctx_addr = 0x1234usize;
        buf[GAMEUI_OFF_CTX..GAMEUI_OFF_CTX + size_of::<usize>()]
            .copy_from_slice(&ctx_addr.to_le_bytes());
        assert!(SettingsPagesApi::from_raw_bytes(&buf).is_none());
    }

    #[test]
    fn reconcile_fov_pair_handles_slider_toggle_and_cap_clamp() {
        // Sliding while Custom is off enables Custom and adopts the slider value.
        assert_eq!(
            reconcile_fov_pair(0, 0, false, 105, true, FOV_MAX),
            (105, Some(1))
        );
        // Sliding while Custom is already on keeps toggle untouched.
        assert_eq!(
            reconcile_fov_pair(100, 1, false, 112, true, FOV_MAX),
            (112, None)
        );
        // Toggling Custom off restores Default (0).
        assert_eq!(
            reconcile_fov_pair(112, 0, true, 112, false, FOV_MAX),
            (0, None)
        );
        // Toggling Custom on adopts current slider value.
        assert_eq!(
            reconcile_fov_pair(0, 1, true, 95, false, FOV_MAX),
            (95, None)
        );
        // Shrinking max cap clamps previously unlocked value.
        assert_eq!(
            reconcile_fov_pair(140, 1, false, 140, false, FOV_MAX),
            (FOV_MAX, None)
        );
        // Native Hold-Y Restore All resets both Custom=0 and Slider=default in the same poll;
        // Custom=0 must win instead of re-enabling Custom.
        assert_eq!(
            reconcile_fov_pair(105, 0, true, i32::from(DEFAULT_ON_FOOT), true, FOV_MAX),
            (0, None)
        );
    }

    #[test]
    fn language_list_round_trips_auto_and_every_language() {
        let all = [
            None,
            Some(Lang::En),
            Some(Lang::Fr),
            Some(Lang::De),
            Some(Lang::It),
            Some(Lang::Es),
            Some(Lang::Pt),
            Some(Lang::Pl),
            Some(Lang::Ru),
            Some(Lang::Ko),
            Some(Lang::Ja),
            Some(Lang::Zh),
            Some(Lang::ZhTw),
            Some(Lang::Tr),
        ];
        assert_eq!(
            all.len(),
            settings_lang::table(Lang::En).language_options.len()
        );
        for (expected_idx, lang) in all.iter().enumerate() {
            let idx = lang_to_list_index(*lang);
            assert_eq!(idx, expected_idx as i32);
            assert_eq!(list_index_to_lang(idx), *lang);
        }
        assert_eq!(list_index_to_lang(-1), None);
        assert_eq!(list_index_to_lang(99), None);
    }

    #[test]
    fn page_action_plans_build_reuse_and_rebuild_on_language_change() {
        assert_eq!(
            plan_page_action(false, None, Lang::En),
            PageAction::BuildFresh
        );
        assert_eq!(
            plan_page_action(false, Some(Lang::En), Lang::En),
            PageAction::BuildFresh
        );
        assert_eq!(
            plan_page_action(true, Some(Lang::En), Lang::En),
            PageAction::Reuse
        );
        assert_eq!(
            plan_page_action(true, Some(Lang::En), Lang::Zh),
            PageAction::Rebuild
        );
        assert_eq!(plan_page_action(true, None, Lang::En), PageAction::Rebuild);
    }
}
