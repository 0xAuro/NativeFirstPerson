//! Cross-plugin shared-memory toast slot coordination with bounds sanitization.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use crate::vise_abi::{MAX_VISIBLE_TOASTS, TOAST_PRIO_FEATURE, TOAST_STALE_MS};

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

#[repr(C)]
#[derive(Clone, Copy)]
struct ToastBoardEntry {
    active: u32,
    priority: u32,
    pub(crate) owner_key: u64,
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

pub(crate) fn close_toast_board() {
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

pub(crate) struct ToastActiveState {
    pub(crate) started: Instant,
    pub(crate) last_frame: Instant,
    pub(crate) owner_key: u64,
    pub(crate) smooth_y: Option<f32>,
    pub(crate) released: bool,
}

impl ToastActiveState {
    pub(crate) fn try_acquire(owner_key: u64, priority: u32, initial_height: f32) -> Option<Self> {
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

    pub(crate) fn advance_y(&mut self, card_h: f32, base_y: f32, gap_px: f32) -> f32 {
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

pub(crate) fn clear_toast_state_on_shutdown(slot: &Mutex<Option<ToastActiveState>>) {
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(st) = guard.as_mut() {
        st.release_on_shutdown();
    }
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vise_abi::{TOAST_PRIO_MOD, TOAST_PRIO_VISE};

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
}
