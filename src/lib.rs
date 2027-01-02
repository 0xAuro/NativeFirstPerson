//! Standalone VISE plugin: native first-person camera toggle (gamepad camera menu Y prompt) and horizontal FOV INI.

#![allow(non_snake_case, reason = "Windows DLL crate name and DllMain ABI")]

mod button_icon_data;
mod button_icons;
mod callhook;
mod feature_alert;
mod firstperson;
mod fov;
mod fov_sync;
mod game_input;
mod hooks;
mod lang;
mod log;
mod mem_probe;
mod native_settings;
mod pad_bits;
mod pause_menu;
mod settings_lang;
mod sony_hid;
mod thread_pause;
mod toast_board;
mod ui_pause;
mod ui_toast;
mod update_check;
mod vise;
mod vise_abi;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once, PoisonError};

pub(crate) static INSTALLED: AtomicBool = AtomicBool::new(false);
static MODULE: AtomicUsize = AtomicUsize::new(0);
static HOST_INFO: Mutex<Option<vise_abi::HostInfoSnapshot>> = Mutex::new(None);

pub(crate) fn set_host_info(info: Option<vise_abi::HostInfoSnapshot>) {
    *HOST_INFO.lock().unwrap_or_else(PoisonError::into_inner) = info;
}

pub(crate) fn host_info_snapshot() -> Option<vise_abi::HostInfoSnapshot> {
    HOST_INFO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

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

/// Loads a Windows system DLL strictly from `System32` (`LOAD_LIBRARY_SEARCH_SYSTEM32`),
/// preventing DLL planting or binding to third-party proxy DLLs in the game directory.
pub(crate) fn load_system32_dll(wide_nul_name: &[u16]) -> *mut std::ffi::c_void {
    use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    if wide_nul_name.last().copied() != Some(0) {
        return std::ptr::null_mut();
    }
    // SAFETY: `wide_nul_name` is verified NUL-terminated UTF-16 and `LOAD_LIBRARY_SEARCH_SYSTEM32`
    // restricts resolution strictly to Windows System32.
    unsafe {
        LoadLibraryExW(
            wide_nul_name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    }
}

/// Reads a regular UTF-8 text file bounded to `max_bytes`, rejecting non-regular files or
/// files larger than `max_bytes` before allocating unbounded memory.
pub(crate) fn read_bounded_utf8(path: &std::path::Path, max_bytes: u64) -> Option<String> {
    use std::io::Read as _;

    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .ok()?;
    if (buf.len() as u64) > max_bytes {
        return None;
    }
    String::from_utf8(buf).ok()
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
        vise::preopen_toast_board();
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

    #[test]
    fn read_bounded_utf8_enforces_size_limit_and_reads_valid_files() {
        let dir = std::env::temp_dir().join(format!(
            "nfp_bounded_utf8_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.txt");
        std::fs::write(&small, "hello world").unwrap();
        assert_eq!(
            super::read_bounded_utf8(&small, 11).as_deref(),
            Some("hello world")
        );
        assert_eq!(super::read_bounded_utf8(&small, 10), None);
        assert_eq!(super::read_bounded_utf8(&dir, 1024), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
