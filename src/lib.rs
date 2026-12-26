//! Standalone VISE plugin: native first-person camera toggle (gamepad camera menu Y prompt) and horizontal FOV INI.

#![allow(non_snake_case, reason = "Windows DLL crate name and DllMain ABI")]

mod button_icons;
mod callhook;
mod feature_alert;
mod firstperson;
mod fov;
mod fov_sync;
mod game_input;
mod hooks;
mod log;
mod pause_menu;
mod sony_hid;
mod thread_pause;
mod update_check;
mod vise;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Once;

pub(crate) static INSTALLED: AtomicBool = AtomicBool::new(false);
static MODULE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn module_file_path(module: usize) -> Option<std::path::PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    if module == 0 {
        return None;
    }
    let mut cap = 1024usize;
    loop {
        let mut buf = vec![0u16; cap];
        // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()` and `module` is the
        // non-zero HMODULE saved from `DllMain`.
        let len = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                module as *mut std::ffi::c_void,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        } as usize;
        if len == 0 {
            return None;
        }
        if len < buf.len() {
            return Some(std::path::PathBuf::from(OsString::from_wide(&buf[..len])));
        }
        if cap >= 32_768 {
            return None;
        }
        cap *= 2;
    }
}

pub(crate) fn plugin_dir_from_module_path(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let parent = path.parent()?;
    if parent
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(".vise-hot"))
    {
        return parent
            .parent()
            .map(std::path::Path::to_path_buf)
            .or_else(|| Some(parent.to_path_buf()));
    }
    Some(parent.to_path_buf())
}

pub(crate) fn module_dir() -> Option<std::path::PathBuf> {
    let h = MODULE.load(Ordering::Acquire);
    let path = module_file_path(h)?;
    plugin_dir_from_module_path(&path)
}

/// Initializes sidecar logging and FOV configuration once outside the DLL loader lock.
pub(crate) fn ensure_runtime_init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let h = MODULE.load(Ordering::Acquire);
        if h != 0 {
            log::init_beside_module(h);
        }
        log::line("NativeFirstPerson: runtime initialized");
        let dir = module_dir();
        let native = dir.as_deref().map_or_else(
            || std::path::PathBuf::from("plugins/NativeFirstPerson.ini"),
            fov_sync::native_ini_path_for_dir,
        );
        fov_sync::init(native);
        sony_hid::start();
        game_input::prewarm();
        feature_alert::init(dir.as_deref());
        update_check::check_vise_version(dir.as_deref());
        update_check::start_async_if_enabled();
    });
}

/// Windows DLL entry point invoked by the OS loader.
///
/// # Safety
/// Must only be called by the Windows loader with a valid module handle and attach/detach reason.
#[no_mangle]
pub unsafe extern "system" fn DllMain(
    module: *mut std::ffi::c_void,
    reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::Release);
        // SAFETY: `module` is the valid HMODULE supplied by the Windows loader on attach.
        unsafe {
            windows_sys::Win32::System::LibraryLoader::DisableThreadLibraryCalls(module);
        }
    }
    1
}

#[cfg(test)]
mod path_tests {
    use std::path::Path;

    use super::plugin_dir_from_module_path;

    #[test]
    fn plugin_dir_strips_vise_hot_shadow_folder() {
        assert_eq!(
            plugin_dir_from_module_path(Path::new(r"C:\game\plugins\NativeFirstPerson.asi"))
                .as_deref(),
            Some(Path::new(r"C:\game\plugins"))
        );
        assert_eq!(
            plugin_dir_from_module_path(Path::new(
                r"C:\game\plugins\.vise-hot\NativeFirstPerson.1.2.asi"
            ))
            .as_deref(),
            Some(Path::new(r"C:\game\plugins"))
        );
    }
}
