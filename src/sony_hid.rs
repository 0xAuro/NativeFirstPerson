//! `PlayStation` pads (`DualShock 4`, `DualSense`, `DualSense Edge`) read straight from HID,
//! over USB or Bluetooth.
//!
//! `XInput` never lists Sony pads, and some hosts keep them out of SDL3 so their own HID
//! reader can drive adaptive triggers, light bar, and rumble. `winmm` stops following Bluetooth
//! pads once the host switches them to full input reports (0x31 / 0x11). Opening the HID device
//! shared (`FILE_SHARE_READ | FILE_SHARE_WRITE`) gives this plugin its own copy of each input
//! report without interfering with the host or game.
//!
//! Adapted from @nickolasdeluca's `sony_hid` reader (`NativeQuit` PR #18), extended with L1/R1
//! shoulder buttons for slider fast-step and connection state for `PlayStation` icon auto-detection.

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;
const PAD_LB: u16 = 0x0100;
const PAD_RB: u16 = 0x0200;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;

const IDLE: Duration = Duration::from_secs(1);

static LATEST: AtomicU16 = AtomicU16::new(0);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// Returns `(buttons_mask, any_sony_connected)` for `PlayStation` pads read via shared HID.
pub fn buttons() -> (u16, bool) {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return (0, false);
    }
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    let mut thread = THREAD.lock().unwrap_or_else(PoisonError::into_inner);
    if thread.is_none() && !ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        STOP.store(false, Ordering::Release);
        *thread = std::thread::Builder::new()
            .name("nfp-sony-hid".into())
            .spawn(reader::run)
            .ok();
    }
    (
        LATEST.load(Ordering::Acquire),
        CONNECTED.load(Ordering::Acquire),
    )
}

/// Stops the reader thread cleanly on plugin shutdown and clears cached pad state.
pub fn stop() {
    ACTIVE_SHUTDOWN.store(true, Ordering::Release);
    STOP.store(true, Ordering::Release);
    let handle = THREAD.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(thread) = handle {
        let _ = thread.join();
    }
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    CONNECTED.store(false, Ordering::Release);
    LATEST.store(0, Ordering::Release);
    ACTIVE_SHUTDOWN.store(false, Ordering::Release);
}

fn wanted() -> bool {
    WANTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some_and(|at| at.elapsed() <= IDLE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sony {
    DualShock4,
    DualSense,
}

impl Sony {
    pub fn of(vendor: u16, product: u16) -> Option<Sony> {
        match (vendor, product) {
            (0x054C, 0x05C4 | 0x09CC | 0x0BA0) => Some(Sony::DualShock4),
            (0x054C, 0x0CE6 | 0x0DF2) => Some(Sony::DualSense),
            _ => None,
        }
    }
}

fn offsets(pad: Sony, report_id: u8, bluetooth: bool) -> Option<(usize, usize)> {
    match (pad, report_id, bluetooth) {
        (Sony::DualSense, 0x01, false) => Some((1, 8)),
        (Sony::DualSense, 0x31, _) => Some((2, 9)),
        (Sony::DualSense, 0x01, true) | (Sony::DualShock4, 0x01, _) => Some((1, 5)),
        (Sony::DualShock4, 0x11, _) => Some((3, 7)),
        _ => None,
    }
}

/// Parses one Sony HID input report into `XInput`-compatible button bits (including L1/R1).
pub fn parse(pad: Sony, report: &[u8], bluetooth: bool) -> Option<u16> {
    let (stick, at) = offsets(pad, *report.first()?, bluetooth)?;
    if report.len() < stick + 2 || report.len() < at + 3 {
        return None;
    }
    let b0 = report[at];
    let b1 = report[at + 1];
    let mut out = match b0 & 0x0F {
        0 => PAD_UP,
        1 => PAD_UP | PAD_RIGHT,
        2 => PAD_RIGHT,
        3 => PAD_RIGHT | PAD_DOWN,
        4 => PAD_DOWN,
        5 => PAD_DOWN | PAD_LEFT,
        6 => PAD_LEFT,
        7 => PAD_LEFT | PAD_UP,
        _ => 0,
    };
    if b0 & 0x20 != 0 {
        out |= PAD_A; // Cross
    }
    if b0 & 0x40 != 0 {
        out |= PAD_B; // Circle
    }
    if b1 & 0x01 != 0 {
        out |= PAD_LB; // L1
    }
    if b1 & 0x02 != 0 {
        out |= PAD_RB; // R1
    }
    let (x, y) = (report[stick], report[stick + 1]);
    if x < 64 {
        out |= PAD_LEFT;
    }
    if x > 192 {
        out |= PAD_RIGHT;
    }
    if y < 64 {
        out |= PAD_UP;
    }
    if y > 192 {
        out |= PAD_DOWN;
    }
    Some(out)
}

mod reader {
    use super::{parse, wanted, Duration, Instant, Ordering, Sony, CONNECTED, LATEST, STOP};
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_GetAttributes, HidD_GetHidGuid, HIDD_ATTRIBUTES,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

    const SCAN: Duration = Duration::from_secs(2);
    const BLUETOOTH_HID: &str = "00001124-0000-1000-8000-00805f9b34fb";

    struct Pad {
        kind: Sony,
        bluetooth: bool,
        handle: HANDLE,
        overlapped: Box<OVERLAPPED>,
        buffer: Box<[u8; 128]>,
        pending: bool,
        state: u16,
    }

    impl Pad {
        fn start(&mut self) -> bool {
            // SAFETY: `buffer` and `overlapped` are boxed and remain live until `Drop` cancels
            // and waits on any pending read.
            let (ok, err) = unsafe {
                let ok = ReadFile(
                    self.handle,
                    self.buffer.as_mut_ptr(),
                    self.buffer.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::from_mut(&mut *self.overlapped),
                );
                (ok, if ok == 0 { GetLastError() } else { 0 })
            };
            if ok == 0 && err != ERROR_IO_PENDING {
                return false;
            }
            self.pending = true;
            true
        }

        fn drain(&mut self) -> bool {
            for _ in 0..64 {
                if !self.pending && !self.start() {
                    return false;
                }
                // SAFETY: `hEvent` is a live manual-reset event owned by `self`.
                if unsafe { WaitForSingleObject(self.overlapped.hEvent, 0) } != WAIT_OBJECT_0 {
                    return true;
                }
                let mut read = 0u32;
                self.pending = false;
                // SAFETY: `handle` and boxed `overlapped` outlive the completed read.
                if unsafe {
                    GetOverlappedResult(
                        self.handle,
                        std::ptr::from_ref(&*self.overlapped),
                        &raw mut read,
                        0,
                    )
                } == 0
                {
                    return false;
                }
                let report = &self.buffer[..(read as usize).min(self.buffer.len())];
                if let Some(state) = parse(self.kind, report, self.bluetooth) {
                    self.state = state;
                }
            }
            true
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // SAFETY: cancels and waits for any pending overlapped read before closing handles.
            unsafe {
                if self.pending {
                    CancelIoEx(self.handle, std::ptr::from_ref(&*self.overlapped));
                    let mut read = 0u32;
                    GetOverlappedResult(
                        self.handle,
                        std::ptr::from_ref(&*self.overlapped),
                        &raw mut read,
                        1,
                    );
                }
                CloseHandle(self.handle);
                CloseHandle(self.overlapped.hEvent);
            }
        }
    }

    pub fn run() {
        let mut pads: Vec<Pad> = Vec::new();
        let mut next_scan: Option<Instant> = None;
        let mut logged = false;
        while !STOP.load(Ordering::Acquire) {
            if !wanted() {
                pads.clear();
                logged = false;
                CONNECTED.store(false, Ordering::Release);
                LATEST.store(0, Ordering::Release);
                next_scan = None;
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if pads.is_empty() && next_scan.is_none_or(|at| Instant::now() >= at) {
                pads = scan();
                next_scan = Some(Instant::now() + SCAN);
                if !pads.is_empty() && !logged {
                    logged = true;
                    let names: Vec<String> = pads
                        .iter()
                        .map(|p| {
                            let link = if p.bluetooth { "Bluetooth" } else { "USB" };
                            format!("{:?} ({link})", p.kind)
                        })
                        .collect();
                    crate::log::line(&format!(
                        "NativeFirstPerson: reading PlayStation pad from HID: {}",
                        names.join(", ")
                    ));
                }
            }
            pads.retain_mut(Pad::drain);
            if pads.is_empty() {
                logged = false;
            }
            CONNECTED.store(!pads.is_empty(), Ordering::Release);
            LATEST.store(
                pads.iter().fold(0, |all, p| all | p.state),
                Ordering::Release,
            );
            let rest = if pads.is_empty() { 50 } else { 4 };
            std::thread::sleep(Duration::from_millis(rest));
        }
    }

    fn scan() -> Vec<Pad> {
        let mut found = Vec::new();
        // SAFETY: SetupAPI device enumeration with properly sized `cbSize` structs and u64-aligned
        // detail storage; device info list is destroyed before returning.
        unsafe {
            let mut guid: GUID = std::mem::zeroed();
            HidD_GetHidGuid(&raw mut guid);
            let set = SetupDiGetClassDevsW(
                &raw const guid,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == INVALID_HANDLE_VALUE as isize {
                return found;
            }
            let start = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
            for index in 0.. {
                let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                iface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    set,
                    std::ptr::null(),
                    &raw const guid,
                    index,
                    &raw mut iface,
                ) == 0
                {
                    break;
                }
                let mut size = 0u32;
                SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &raw const iface,
                    std::ptr::null_mut(),
                    0,
                    &raw mut size,
                    std::ptr::null_mut(),
                );
                if (size as usize) <= start {
                    continue;
                }
                let mut storage = vec![0u64; (size as usize).div_ceil(8)];
                let detail = storage
                    .as_mut_ptr()
                    .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &raw const iface,
                    detail,
                    size,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
                {
                    continue;
                }
                let len = (size as usize - start) / 2;
                let path = std::slice::from_raw_parts((*detail).DevicePath.as_ptr(), len);
                if let Some(pad) = open(path) {
                    found.push(pad);
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        found
    }

    unsafe fn open(path: &[u16]) -> Option<Pad> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: `path` is a NUL-terminated UTF-16 device path; all handles opened here are
        // either closed on error or transferred into the returned `Pad`.
        unsafe {
            let probe = CreateFileW(
                path.as_ptr(),
                0,
                share,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if probe == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut attrs: HIDD_ATTRIBUTES = std::mem::zeroed();
            attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
            let ok = HidD_GetAttributes(probe, &raw mut attrs);
            CloseHandle(probe);
            let kind = Sony::of(attrs.VendorID, attrs.ProductID).filter(|_| ok)?;
            let handle = CreateFileW(
                path.as_ptr(),
                FILE_GENERIC_READ,
                share,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                CloseHandle(handle);
                return None;
            }
            let mut overlapped: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
            overlapped.hEvent = event;
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            let bluetooth = String::from_utf16_lossy(&path[..end])
                .to_ascii_lowercase()
                .contains(BLUETOOTH_HID);
            Some(Pad {
                kind,
                bluetooth,
                handle,
                overlapped,
                buffer: Box::new([0; 128]),
                pending: false,
                state: 0,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dualsense_full_bluetooth_report_with_bumpers() {
        let mut r = [0u8; 78];
        r[0] = 0x31;
        r[2..6].copy_from_slice(&[128, 128, 128, 128]);
        r[9] = 0x08 | 0x40; // circle
        r[10] = 0x01; // L1
        assert_eq!(parse(Sony::DualSense, &r, true), Some(PAD_B | PAD_LB));
        r[9] = 0x06 | 0x20; // left + cross
        r[10] = 0x02; // R1
        assert_eq!(
            parse(Sony::DualSense, &r, true),
            Some(PAD_LEFT | PAD_A | PAD_RB)
        );
    }

    #[test]
    fn dualsense_usb_and_dualshock4_reports() {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[1..5].copy_from_slice(&[128, 128, 128, 128]);
        r[8] = 0x02;
        assert_eq!(parse(Sony::DualSense, &r, false), Some(PAD_RIGHT));
        r[8] = 0;
        r[5] = 0x06 | 0x40;
        assert_eq!(parse(Sony::DualShock4, &r, false), Some(PAD_LEFT | PAD_B));
    }

    #[test]
    fn vendor_matching_truncated_packets_and_short_bt_reports() {
        assert_eq!(Sony::of(0x054C, 0x0CE6), Some(Sony::DualSense));
        assert_eq!(Sony::of(0x054C, 0x0DF2), Some(Sony::DualSense));
        assert_eq!(Sony::of(0x054C, 0x09CC), Some(Sony::DualShock4));
        assert_eq!(Sony::of(0x045E, 0x028E), None);

        assert_eq!(parse(Sony::DualSense, &[], false), None);
        assert_eq!(parse(Sony::DualSense, &[0x31; 8], true), None);
        assert_eq!(parse(Sony::DualShock4, &[0x99; 64], false), None);

        // Short Bluetooth 0x01 DualSense report + stick deflection.
        let mut bt_short = [0u8; 10];
        bt_short[0] = 0x01;
        bt_short[1] = 10; // left stick X < 64
        bt_short[2] = 240; // left stick Y > 192
        bt_short[5] = 0x08 | 0x20; // neutral d-pad + cross
        bt_short[6] = 0x03; // L1 + R1
        assert_eq!(
            parse(Sony::DualSense, &bt_short, true),
            Some(PAD_LEFT | PAD_DOWN | PAD_A | PAD_LB | PAD_RB)
        );
    }

    #[test]
    fn stop_resets_cached_state_and_permits_restart() {
        CONNECTED.store(true, Ordering::Release);
        LATEST.store(PAD_A, Ordering::Release);
        stop();
        assert!(!CONNECTED.load(Ordering::Acquire));
        assert_eq!(LATEST.load(Ordering::Acquire), 0);
        assert!(!ACTIVE_SHUTDOWN.load(Ordering::Acquire));
    }
}
