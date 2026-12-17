//! Game-process first-person mod: camera menu on gamepad, Y on first-person prompt; FOV INI. Stock vodka + VISE plugin.

#![allow(unsafe_op_in_unsafe_fn)]

mod firstperson;
mod fov;
mod fov_sync;
mod fp_state;
mod hooks;
mod log;
mod thread_pause;
mod vise;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

pub(crate) static INSTALLED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static MODULE: AtomicUsize = AtomicUsize::new(0);

fn module_dir() -> Option<std::path::PathBuf> {
    let h = MODULE.load(Ordering::Relaxed) as isize;
    if h == 0 {
        return None;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            h as _,
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    if len == 0 {
        return None;
    }
    let path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
    path.parent().map(std::path::Path::to_path_buf)
}

fn init_fov_config() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    let native = module_dir()
        .map(|dir| fov_sync::native_ini_path_for_dir(&dir))
        .unwrap_or_else(|| std::path::PathBuf::from("plugins/NativeFirstPerson.ini"));
    fov_sync::init(native);
}

fn worker() {
    loop {
        if INSTALLED.load(Ordering::Acquire) {
            return;
        }
        init_fov_config();
        let Some(base) = (unsafe { hooks::find_title_base() }) else {
            thread::sleep(Duration::from_millis(25));
            continue;
        };
        vise::try_install_with_base(base, None);
        if INSTALLED.load(Ordering::Acquire) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn spawn_worker_once() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    thread::Builder::new()
        .name("NativeFirstPerson".into())
        .spawn(worker)
        .ok();
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(
    module: *mut std::ffi::c_void,
    reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::Release);
        log::init_beside_module(module as usize);
        log::line("NativeFirstPerson: DllMain attach");
        spawn_worker_once();
    }
    1
}