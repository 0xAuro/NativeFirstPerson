//! Title RVAs and camera `view_state` offsets for supported title build 1.0.2.1.
//! Uses `view_state::Update` hooks so native 1P/3P camera prompts stay intact.

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_field_names,
    reason = "every field is a byte offset inside the native view_state struct"
)]
pub struct ViewStateLayout {
    pub suppress_owner_at: usize,
    pub suppress_flag_ptr_at: usize,
    pub mode_at: usize,
    pub override_target_at: usize,
    pub suppress_frame_at: usize,
    pub suspended_fp_at: usize,
    pub override_active_at: usize,
    pub pref_tp_at: usize,
    pub ped_forbids_fp_at: usize,
    pub user_toggled_at: usize,
    pub use_pref_dist_at: usize,
    pub director_override_at: usize,
}

/// Verified RVA table for the supported title build's first-person camera hooks.
pub struct NativeFirstPersonHooks {
    pub view_state_pre_toggle_call: usize,
    pub view_state_pre_toggle_target: usize,
    pub register_prompt_call: usize,
    pub register_prompt_target: usize,
    pub native_prompt_allow_patch: usize,
    pub cam_postfx_start_call: usize,
    pub cam_postfx_start_target: usize,
    pub prompt_mgr: usize,
    pub prompt_fired: usize,
    pub dominant_director: usize,
    pub gameplay_director: usize,
    pub set_view_mode: usize,
    pub get_pref_dist: usize,
    pub apply_dist_mode: usize,
    pub update_presets: usize,
    pub view_state_layout: ViewStateLayout,
}

/// Declarative title build profile so future title builds require adding one table entry.
pub struct TitleProfile {
    pub build: &'static str,
    pub expected_image_size: usize,
    pub hooks: NativeFirstPersonHooks,
}

pub const CLASS_ON_FOOT: u32 = 0xa2e9_2989;
pub const CLASS_IN_VEHICLE: u32 = 0x1f13_c983;

pub const TITLE_PROFILES: &[TitleProfile] = &[TitleProfile {
    build: "1.0.2.1",
    expected_image_size: 0,
    hooks: HOOKS,
}];

pub const HOOKS: NativeFirstPersonHooks = NativeFirstPersonHooks {
    view_state_pre_toggle_call: 0x422_42BA,
    view_state_pre_toggle_target: 0x20B_9640,
    register_prompt_call: 0x422_426F,
    register_prompt_target: 0x41_7E80,
    native_prompt_allow_patch: 0x36C_A407,
    cam_postfx_start_call: 0x423_8A7D,
    cam_postfx_start_target: 0xB2_CB00,
    prompt_mgr: 0xA9B_3E18,
    prompt_fired: 0x14_C9A0,
    dominant_director: 0x98C_14E8,
    gameplay_director: 0x99F_ECE8,
    set_view_mode: 0x571_1080,
    get_pref_dist: 0x6D_E5D0,
    apply_dist_mode: 0x571_0FC0,
    update_presets: 0x422_4500,
    view_state_layout: ViewStateLayout {
        suppress_owner_at: 0x30,
        suppress_flag_ptr_at: 0x38,
        mode_at: 0x98,
        override_target_at: 0xA8,
        suppress_frame_at: 0xD3,
        suspended_fp_at: 0xD4,
        override_active_at: 0xD6,
        pref_tp_at: 0xD8,
        ped_forbids_fp_at: 0xDE,
        user_toggled_at: 0xDF,
        use_pref_dist_at: 0xE8,
        director_override_at: 0xE9,
    },
};

pub(crate) fn ptr_ok(addr: u64) -> bool {
    crate::mem_probe::ptr_ok(addr)
}

/// Checks via `VirtualQuery` that `[addr, addr + len)` lies entirely within committed,
/// readable (non-guard, non-noaccess) pages.
pub(crate) fn range_readable(addr: usize, len: usize) -> bool {
    crate::mem_probe::is_readable_range(addr, len)
}

pub(crate) fn rva_in_image(base: usize, image_size: usize, rva: usize, len: usize) -> bool {
    let Some(rva_end) = rva.checked_add(len) else {
        return false;
    };
    if image_size != 0 && rva_end > image_size {
        return false;
    }
    let Some(addr) = base.checked_add(rva) else {
        return false;
    };
    range_readable(addr, len)
}

pub fn find_matching_profile(base: usize, image_size: usize) -> Option<&'static TitleProfile> {
    TITLE_PROFILES.iter().find(|p| {
        if p.expected_image_size != 0 && image_size != 0 && image_size != p.expected_image_size {
            return false;
        }
        let pre_toggle_ok = rva_in_image(base, image_size, p.hooks.view_state_pre_toggle_call, 5)
            && call_targets(
                base + p.hooks.view_state_pre_toggle_call,
                base + p.hooks.view_state_pre_toggle_target,
            );
        if pre_toggle_ok {
            return true;
        }
        // An external hook may have already redirected `view_state_pre_toggle_call`; fall back
        // to verifying two independent call sites in the same title build.
        let register_ok = rva_in_image(base, image_size, p.hooks.register_prompt_call, 5)
            && call_targets(
                base + p.hooks.register_prompt_call,
                base + p.hooks.register_prompt_target,
            );
        let postfx_ok = rva_in_image(base, image_size, p.hooks.cam_postfx_start_call, 5)
            && call_targets(
                base + p.hooks.cam_postfx_start_call,
                base + p.hooks.cam_postfx_start_target,
            );
        register_ok && postfx_ok
    })
}

fn title_base_matches(base: usize) -> bool {
    find_matching_profile(base, 0).is_some()
}

/// VISE maps the title image as a loaded module (see `vise.log` `matched target image`).
unsafe fn find_mapped_title_module() -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    const NAME: &[u16] = &[
        b'g' as u16,
        b'a' as u16,
        b'm' as u16,
        b'e' as u16,
        b'_' as u16,
        b's' as u16,
        b'c' as u16,
        b'a' as u16,
        b'r' as u16,
        b'l' as u16,
        b'e' as u16,
        b't' as u16,
        b't' as u16,
        b'_' as u16,
        b'm' as u16,
        b'a' as u16,
        b's' as u16,
        b't' as u16,
        b'e' as u16,
        b'r' as u16,
        b'.' as u16,
        b'e' as u16,
        b'x' as u16,
        b'e' as u16,
        0,
    ];
    // SAFETY: `NAME` is a static NUL-terminated UTF-16 module name.
    let h = unsafe { GetModuleHandleW(NAME.as_ptr()) };
    if h.is_null() {
        return None;
    }
    let base = h as usize;
    title_base_matches(base).then_some(base)
}

pub unsafe fn find_title_base() -> Option<usize> {
    use windows_sys::Win32::System::Memory::{
        VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ,
        PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
    };

    // SAFETY: queries whether the title module is already mapped by name.
    if let Some(base) = unsafe { find_mapped_title_module() } {
        return Some(base);
    }

    let site_off = HOOKS.view_state_pre_toggle_call;
    let mut addr = 0usize;
    // SAFETY: `MEMORY_BASIC_INFORMATION` is a plain C struct safe to zero-initialize.
    let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `mbi` is a valid stack `MEMORY_BASIC_INFORMATION` output buffer.
        let n = unsafe {
            VirtualQuery(
                addr as _,
                &raw mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if n == 0 {
            break;
        }
        let region = mbi.BaseAddress as usize;
        let end = region.saturating_add(mbi.RegionSize);
        if mbi.State == MEM_COMMIT
            && matches!(
                mbi.Protect,
                PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
            )
            && end > site_off + 5
        {
            // Check AllocationBase first in case .text is mapped separately from the PE header.
            let alloc_base = mbi.AllocationBase as usize;
            if alloc_base != 0
                && alloc_base <= region
                && alloc_base + site_off >= region
                && alloc_base + site_off + 5 <= end
                && title_base_matches(alloc_base)
            {
                return Some(alloc_base);
            }
            let mut p = region;
            let last = end.saturating_sub(site_off + 5);
            while p <= last {
                if title_base_matches(p) {
                    return Some(p);
                }
                p += 0x1000;
            }
        }
        if end <= addr {
            break;
        }
        addr = end;
    }
    None
}

/// Resolved `call rel32` destination for `site`, if those five bytes are a call.
/// Mirrors the standard `is_call_to` helper pattern while returning the resolved target address.
pub(crate) fn rel32_call_target(code: &[u8], site: usize) -> Option<usize> {
    if code.len() < 5 || code[0] != 0xE8 {
        return None;
    }
    let rel = i32::from_le_bytes([code[1], code[2], code[3], code[4]]);
    Some((site as i64 + 5 + i64::from(rel)) as usize)
}

pub(crate) fn call_targets(site: usize, target: usize) -> bool {
    if !range_readable(site, 5) {
        return false;
    }
    // SAFETY: `range_readable(site, 5)` verified all 5 bytes lie in committed readable pages.
    let code = unsafe { std::slice::from_raw_parts(site as *const u8, 5) };
    crate::callhook::is_call_to(code, site, target)
}

#[cfg(test)]
mod tests {
    use super::{ptr_ok, rel32_call_target, TITLE_PROFILES};

    #[test]
    fn title_profiles_contains_supported_build() {
        assert!(!TITLE_PROFILES.is_empty());
        assert_eq!(TITLE_PROFILES[0].build, "1.0.2.1");
        assert_eq!(
            TITLE_PROFILES[0].hooks.view_state_pre_toggle_call,
            0x422_42BA
        );
        assert_eq!(
            super::find_matching_profile(0, 0x100).map(|p| p.build),
            None
        );
    }

    #[test]
    fn rel32_resolves_positive_and_negative_offsets() {
        let mut forward = [0xE8, 0, 0, 0, 0];
        forward[1..5].copy_from_slice(&0x1234i32.to_le_bytes());
        assert_eq!(
            rel32_call_target(&forward, 0x1000),
            Some(0x1000 + 5 + 0x1234)
        );

        let mut backward = [0xE8, 0, 0, 0, 0];
        backward[1..5].copy_from_slice(&(-0x200i32).to_le_bytes());
        assert_eq!(
            rel32_call_target(&backward, 0x2000),
            Some(0x2000 + 5 - 0x200)
        );
    }

    #[test]
    fn rel32_rejects_non_call_and_short_slice() {
        assert_eq!(rel32_call_target(&[0xE8, 1, 2, 3], 0x1000), None);
        assert_eq!(rel32_call_target(&[0xE9, 0, 0, 0, 0], 0x1000), None);
    }

    #[test]
    fn ptr_ok_bounds() {
        assert!(!ptr_ok(0));
        assert!(!ptr_ok(0xFFFF));
        assert!(ptr_ok(0x10000));
        assert!(ptr_ok(0x0000_7FFF_FFFE_FFFF));
        assert!(!ptr_ok(0x0000_7FFF_FFFF_0000));
        assert!(!ptr_ok(u64::MAX));
    }
}
