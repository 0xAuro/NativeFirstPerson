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

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};

const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;
const PAD_LB: u16 = 0x0100;
const PAD_RB: u16 = 0x0200;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;

const IDLE_MS: u64 = 1_000;

static EPOCH: OnceLock<Instant> = OnceLock::new();
static LATEST: AtomicU16 = AtomicU16::new(0);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static WANTED_AT_MS: AtomicU64 = AtomicU64::new(0);
static WORKER_IDLE: AtomicBool = AtomicBool::new(true);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static WORKER_HANDLE: Mutex<Option<Thread>> = Mutex::new(None);

fn now_ms() -> u64 {
    (EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

/// Starts the background HID worker (parked while idle) outside the DX12 render thread.
pub fn start() {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    let mut thread = THREAD.lock().unwrap_or_else(PoisonError::into_inner);
    if thread.is_none() && !ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        STOP.store(false, Ordering::Release);
        WORKER_IDLE.store(true, Ordering::Release);
        if let Ok(handle) = std::thread::Builder::new()
            .name("nfp-sony-hid".into())
            .spawn(reader::run)
        {
            *WORKER_HANDLE.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(handle.thread().clone());
            *thread = Some(handle);
        }
    }
}

/// Lock-free on the DX12 Present thread: refreshes the wanted timestamp, unparks the worker
/// only on idle->active transitions, and returns `(buttons_mask, any_sony_connected)`.
pub fn buttons() -> (u16, bool) {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return (0, false);
    }
    WANTED_AT_MS.store(now_ms(), Ordering::Release);
    if WORKER_IDLE.swap(false, Ordering::AcqRel) {
        if let Ok(guard) = WORKER_HANDLE.try_lock() {
            if let Some(t) = guard.as_ref() {
                t.unpark();
            }
        }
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
    if let Some(t) = WORKER_HANDLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        t.unpark();
    }
    let handle = THREAD.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(thread) = handle {
        let _ = thread.join();
    }
    WANTED_AT_MS.store(0, Ordering::Release);
    WORKER_IDLE.store(true, Ordering::Release);
    CONNECTED.store(false, Ordering::Release);
    LATEST.store(0, Ordering::Release);
    ACTIVE_SHUTDOWN.store(false, Ordering::Release);
}

fn wanted() -> bool {
    let at = WANTED_AT_MS.load(Ordering::Acquire);
    at != 0 && now_ms().saturating_sub(at) <= IDLE_MS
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

/// Returns true when a Sony HID device is paired over Bluetooth based on its device path or
/// HID descriptor input report byte length (> 64 bytes: `DualSense` BT = 78, `DualShock` 4 BT = 547).
pub(crate) fn is_bluetooth_hid(path_key: &str, input_len: usize) -> bool {
    path_key.contains("00001124-0000-1000-8000-00805f9b34fb")
        || path_key.contains("00001812-0000-1000-8000-00805f9b34fb")
        || path_key.contains("bthenum")
        || input_len > 64
}

/// Parses one Sony HID input report into `XInput`-compatible button bits (including L1/R1).
pub fn parse(pad: Sony, report: &[u8], bluetooth: bool) -> Option<u16> {
    let report_id = *report.first()?;
    // Self-heal DualSense report 0x01 layout from packet length on newer Windows 11 BT stacks:
    // USB report 0x01 is 64 bytes (buttons at offset 8), BT simple report 0x01 is 10 bytes (offset 5).
    let effective_bt = if pad == Sony::DualSense && report_id == 0x01 {
        if !bluetooth && (10..=16).contains(&report.len()) {
            true
        } else if bluetooth && report.len() >= 64 {
            false
        } else {
            bluetooth
        }
    } else {
        bluetooth
    };
    let (stick, at) = offsets(pad, report_id, effective_bt)?;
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
    use super::{
        is_bluetooth_hid, parse, wanted, Duration, Instant, NonNull, Ordering, Sony, CONNECTED,
        LATEST, STOP, WORKER_IDLE,
    };
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

    const SCAN: Duration = Duration::from_secs(2);
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_JOYSTICK: u16 = 0x04;
    const HID_USAGE_GAMEPAD: u16 = 0x05;

    struct Pad {
        path_key: String,
        kind: Sony,
        bluetooth: bool,
        handle: HANDLE,
        event: HANDLE,
        /// Raw heap allocations so no `&`/`&mut` `Box` aliases kernel overlapped writes.
        overlapped: NonNull<OVERLAPPED>,
        buffer: NonNull<u8>,
        buffer_len: usize,
        pending: bool,
        state: u16,
    }

    impl Pad {
        fn start(&mut self) -> bool {
            // SAFETY: `buffer` (of `buffer_len` bytes) and `overlapped` are valid heap allocations
            // owned by `self` and remain live until `Drop` cancels and waits on pending I/O.
            // `self.pending` is false, so no kernel overlapped I/O is currently referencing them.
            let (ok, err) = unsafe {
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = self.event;
                self.overlapped.as_ptr().write(ov);
                let _ = ResetEvent(self.event);
                let ok = ReadFile(
                    self.handle,
                    self.buffer.as_ptr(),
                    self.buffer_len as u32,
                    std::ptr::null_mut(),
                    self.overlapped.as_ptr(),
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
                // SAFETY: `event` is a live manual-reset Win32 event owned directly by `self`.
                if unsafe { WaitForSingleObject(self.event, 0) } != WAIT_OBJECT_0 {
                    return true;
                }
                let mut read = 0u32;
                self.pending = false;
                // SAFETY: `handle` and `overlapped` are live and the overlapped I/O completed.
                if unsafe {
                    GetOverlappedResult(self.handle, self.overlapped.as_ptr(), &raw mut read, 0)
                } == 0
                {
                    return false;
                }
                // SAFETY: `pending == false`, so no kernel write to `buffer` is in flight.
                let report = unsafe {
                    std::slice::from_raw_parts(
                        self.buffer.as_ptr(),
                        (read as usize).min(self.buffer_len),
                    )
                };
                if let Some(state) = parse(self.kind, report, self.bluetooth) {
                    self.state = state;
                }
            }
            true
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // SAFETY: cancels and waits for any pending overlapped read before closing handles
            // and freeing the raw `OVERLAPPED` and boxed byte slice allocations.
            unsafe {
                if self.pending {
                    CancelIoEx(self.handle, self.overlapped.as_ptr());
                    let mut read = 0u32;
                    GetOverlappedResult(self.handle, self.overlapped.as_ptr(), &raw mut read, 1);
                    self.pending = false;
                }
                CloseHandle(self.handle);
                CloseHandle(self.event);
                drop(Box::from_raw(self.overlapped.as_ptr()));
                let slice_ptr =
                    std::ptr::slice_from_raw_parts_mut(self.buffer.as_ptr(), self.buffer_len);
                drop(Box::from_raw(slice_ptr));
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
                WORKER_IDLE.store(true, Ordering::Release);
                if !STOP.load(Ordering::Acquire) && !wanted() {
                    std::thread::park();
                }
                WORKER_IDLE.store(false, Ordering::Release);
                continue;
            }
            if next_scan.is_none_or(|at| Instant::now() >= at) {
                let before = pads.len();
                merge_scan_pads(&mut pads);
                next_scan = Some(Instant::now() + SCAN);
                if pads.len() > before && !logged {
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

    fn merge_scan_pads(pads: &mut Vec<Pad>) {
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
                return;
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
                let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
                let path_key = String::from_utf16_lossy(&path[..end]).to_ascii_lowercase();
                if pads.iter().any(|p| p.path_key == path_key) {
                    continue;
                }
                if let Some(pad) = open(path, path_key) {
                    pads.push(pad);
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
    }

    unsafe fn gamepad_hid_input_len(probe: HANDLE) -> Option<usize> {
        let mut preparsed = 0isize;
        // SAFETY: `probe` is a live HID handle; `preparsed` is freed immediately after `HidP_GetCaps`.
        unsafe {
            if !HidD_GetPreparsedData(probe, &raw mut preparsed) || preparsed == 0 {
                return None;
            }
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            let st = HidP_GetCaps(preparsed, &raw mut caps);
            HidD_FreePreparsedData(preparsed);
            (st == HIDP_STATUS_SUCCESS
                && caps.UsagePage == HID_USAGE_PAGE_GENERIC
                && matches!(caps.Usage, HID_USAGE_GAMEPAD | HID_USAGE_JOYSTICK))
            .then_some(usize::from(caps.InputReportByteLength))
        }
    }

    unsafe fn open(path: &[u16], path_key: String) -> Option<Pad> {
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
            let kind = ok
                .then(|| Sony::of(attrs.VendorID, attrs.ProductID))
                .flatten();
            let input_len = if kind.is_some() {
                gamepad_hid_input_len(probe)
            } else {
                None
            };
            CloseHandle(probe);
            let (kind, input_len) = (kind?, input_len?);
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
            let mut overlapped_box: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
            overlapped_box.hEvent = event;
            let overlapped = NonNull::from(Box::leak(overlapped_box));
            let buffer_len = input_len.max(128);
            let raw_buf = Box::into_raw(vec![0u8; buffer_len].into_boxed_slice());
            let Some(buffer) = NonNull::new(raw_buf.cast::<u8>()) else {
                CloseHandle(handle);
                CloseHandle(event);
                drop(Box::from_raw(overlapped.as_ptr()));
                drop(Box::from_raw(raw_buf));
                return None;
            };
            let bluetooth = is_bluetooth_hid(&path_key, input_len);
            Some(Pad {
                path_key,
                kind,
                bluetooth,
                handle,
                event,
                overlapped,
                buffer,
                buffer_len,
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

        // Short Bluetooth 0x01 DualSense report + stick deflection (and packet-length self-heal).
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
        assert_eq!(
            parse(Sony::DualSense, &bt_short, false),
            Some(PAD_LEFT | PAD_DOWN | PAD_A | PAD_LB | PAD_RB)
        );

        // USB 64-byte DualSense report 0x01 self-heals if misclassified as Bluetooth.
        let mut usb_64 = [0u8; 64];
        usb_64[0] = 0x01;
        usb_64[1] = 128;
        usb_64[2] = 128;
        usb_64[8] = 0x08 | 0x40; // circle
        usb_64[9] = 0x02; // R1
        assert_eq!(parse(Sony::DualSense, &usb_64, true), Some(PAD_B | PAD_RB));

        assert!(is_bluetooth_hid(
            r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&054c",
            78
        ));
        assert!(is_bluetooth_hid(
            r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}_vid&054c",
            64
        ));
        assert!(is_bluetooth_hid(r"\\?\hid#bthenum#dev_054c", 64));
        assert!(is_bluetooth_hid(r"\\?\hid#vid_054c&pid_09cc", 547));
        assert!(!is_bluetooth_hid(r"\\?\hid#vid_054c&pid_0ce6", 64));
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
