//! First-person FOV: `NativeFirstPerson.ini` plus live F10 from `settings.ini` (`[picture]`).

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use crate::lang::{self, Lang};
use crate::log;

/// Title storage id (persistent local storage folder name).
const TITLE_STORAGE: &str = "7952987A";
const POLL_INTERVAL_MS: u64 = 250;
const INI_FLUSH_DEBOUNCE_MS: u64 = 300;
const MAX_INI_BYTES: u64 = 256 * 1024;

pub const FOV_MIN: u8 = 70;
pub const FOV_MAX: u8 = 120;
pub const FOV_MAX_UNLOCKED: u8 = 150;
pub const DEFAULT_ON_FOOT: u8 = 90;
pub const DEFAULT_IN_VEHICLE: u8 = 90;

struct WatchedFile {
    path: PathBuf,
    mtime: Option<SystemTime>,
}

static NATIVE_WATCH: Mutex<Option<WatchedFile>> = Mutex::new(None);
static SETTINGS_WATCH: Mutex<Option<WatchedFile>> = Mutex::new(None);
static ON_FOOT: AtomicU8 = AtomicU8::new(0);
static IN_VEHICLE: AtomicU8 = AtomicU8::new(0);
static THIRD_PERSON: AtomicU8 = AtomicU8::new(0);
static THIRD_PERSON_VEHICLE: AtomicU8 = AtomicU8::new(0);
static UNLOCK_FOV_CAP: AtomicBool = AtomicBool::new(false);
static SETTINGS_FOV: AtomicU8 = AtomicU8::new(0);
static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
static WARN_OUTDATED_VISE: AtomicBool = AtomicBool::new(true);
static PAUSE_MENU: AtomicBool = AtomicBool::new(true);
static POLL_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_POLL_MS: AtomicU64 = AtomicU64::new(0);
static PENDING_INI_FLUSH: AtomicBool = AtomicBool::new(false);
static PENDING_INI_DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static FLUSH_REQ_GEN: AtomicU64 = AtomicU64::new(0);
static FLUSH_DONE_GEN: AtomicU64 = AtomicU64::new(0);
static CONFIG_GEN: AtomicU64 = AtomicU64::new(0);

struct IniWriterState {
    dirty: bool,
    force_now: bool,
    deadline: Option<Instant>,
    stop: bool,
}

static INI_WRITER_STATE: (Mutex<IniWriterState>, Condvar) = (
    Mutex::new(IniWriterState {
        dirty: false,
        force_now: false,
        deadline: None,
        stop: false,
    }),
    Condvar::new(),
);
static INI_WRITER_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static INI_WRITER_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn check_updates_enabled() -> bool {
    CHECK_UPDATES.load(Ordering::Relaxed)
}

/// Returns whether startup warnings for an outdated installed VISE version are enabled.
pub fn warn_outdated_vise_enabled() -> bool {
    WARN_OUTDATED_VISE.load(Ordering::Relaxed)
}

pub fn pause_menu_enabled() -> bool {
    PAUSE_MENU.load(Ordering::Relaxed)
}

/// Returns whether the upper horizontal FOV cap (120 deg) is bypassed up to `FOV_MAX_UNLOCKED`.
pub fn unlock_fov_cap_enabled() -> bool {
    UNLOCK_FOV_CAP.load(Ordering::Relaxed)
}

/// Active upper horizontal FOV bound (`FOV_MAX_UNLOCKED` when unlocked, else `FOV_MAX`).
pub fn max_fov() -> u8 {
    if unlock_fov_cap_enabled() {
        FOV_MAX_UNLOCKED
    } else {
        FOV_MAX
    }
}

/// Raw stored on-foot FOV (`0` = default 90°, otherwise `70..=max_fov()`).
pub fn on_foot_slot() -> u8 {
    ON_FOOT.load(Ordering::Relaxed)
}

/// Raw stored in-vehicle FOV (`0` = default 90°, otherwise `70..=max_fov()`).
pub fn in_vehicle_slot() -> u8 {
    IN_VEHICLE.load(Ordering::Relaxed)
}

/// Raw stored third-person FOV (`0` = keep game camera, otherwise `70..=max_fov()`).
pub fn third_person_slot() -> u8 {
    THIRD_PERSON.load(Ordering::Relaxed)
}

/// Raw stored third-person in-vehicle FOV (`0` = inherit `fov_third_person`, otherwise `70..=120`).
pub fn third_person_vehicle_slot() -> u8 {
    THIRD_PERSON_VEHICLE.load(Ordering::Relaxed)
}

/// Returns `true` when on-foot vs in-vehicle state can affect the effective FOV.
pub fn fov_varies_by_vehicle() -> bool {
    let fp_diff = effective_slot(on_foot_slot(), DEFAULT_ON_FOOT)
        != effective_slot(in_vehicle_slot(), DEFAULT_IN_VEHICLE);
    let tp_veh = third_person_vehicle_slot();
    let tp_diff = tp_veh != 0 && tp_veh != third_person_slot();
    fp_diff || tp_diff
}

fn sanitize_slot(slot: u8) -> u8 {
    if slot == 0 {
        0
    } else {
        slot.clamp(FOV_MIN, max_fov())
    }
}

fn monotonic_ms() -> u64 {
    let epoch = POLL_EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
fn should_flush_debounced(dirty: bool, now_ms: u64, deadline_ms: u64, force: bool) -> bool {
    dirty && (force || now_ms >= deadline_ms)
}

fn has_pending_ini_flush() -> bool {
    PENDING_INI_FLUSH.load(Ordering::Acquire)
        || FLUSH_REQ_GEN.load(Ordering::Acquire) != FLUSH_DONE_GEN.load(Ordering::Acquire)
}

fn schedule_ini_flush() {
    let deadline = monotonic_ms().saturating_add(INI_FLUSH_DEBOUNCE_MS);
    PENDING_INI_DEADLINE_MS.store(deadline, Ordering::Relaxed);
    FLUSH_REQ_GEN.fetch_add(1, Ordering::AcqRel);
    PENDING_INI_FLUSH.store(true, Ordering::Release);
    if INI_WRITER_RUNNING.load(Ordering::Acquire) {
        let (lock, cv) = &INI_WRITER_STATE;
        let mut st = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.dirty = true;
        st.deadline = Some(Instant::now() + Duration::from_millis(INI_FLUSH_DEBOUNCE_MS));
        cv.notify_one();
    }
}

fn ini_writer_loop() {
    let (lock, cv) = &INI_WRITER_STATE;
    let poll_step = Duration::from_millis(POLL_INTERVAL_MS);
    loop {
        let should_write;
        let target_gen;
        let stopping;
        {
            let mut st = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                if st.stop {
                    should_write = st.dirty || has_pending_ini_flush();
                    target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
                    st.dirty = false;
                    st.force_now = false;
                    st.deadline = None;
                    stopping = true;
                    break;
                }
                if !st.dirty {
                    let (next_st, wait_res) = cv
                        .wait_timeout(st, poll_step)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    st = next_st;
                    if wait_res.timed_out() && !st.dirty && !st.stop {
                        should_write = false;
                        target_gen = 0;
                        stopping = false;
                        break;
                    }
                    continue;
                }
                if st.force_now {
                    should_write = true;
                    target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
                    st.dirty = false;
                    st.force_now = false;
                    st.deadline = None;
                    stopping = false;
                    break;
                }
                let now = Instant::now();
                let wait = st
                    .deadline
                    .map_or(Duration::ZERO, |d| d.saturating_duration_since(now));
                if wait.is_zero() {
                    should_write = true;
                    target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
                    st.dirty = false;
                    st.deadline = None;
                    stopping = false;
                    break;
                }
                let (next_st, _) = cv
                    .wait_timeout(st, wait.min(poll_step))
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                st = next_st;
            }
        }
        if should_write {
            flush_current_state_to_disk(target_gen);
        } else if !stopping && should_poll_now() {
            reload_native_if_changed(false);
            reload_settings_if_changed(false, true);
        }
        if stopping {
            break;
        }
    }
}

/// Starts the dedicated coalescing background INI writer/poller thread so `on_tick` and DX12
/// `on_hud` never perform synchronous filesystem syscalls or `sync_all`.
pub fn start_ini_writer() {
    let mut thread_guard = INI_WRITER_THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if thread_guard.is_some() {
        return;
    }
    {
        let (lock, _) = &INI_WRITER_STATE;
        let mut st = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.stop = false;
    }
    if let Ok(handle) = std::thread::Builder::new()
        .name("nfp-ini-writer".into())
        .spawn(ini_writer_loop)
    {
        INI_WRITER_RUNNING.store(true, Ordering::Release);
        *thread_guard = Some(handle);
    }
}

/// Non-blocking nudge for the background INI writer (safe to call from the DX12 Present thread).
pub fn request_ini_flush_now() {
    if !has_pending_ini_flush() {
        return;
    }
    if INI_WRITER_RUNNING.load(Ordering::Acquire) {
        let (lock, cv) = &INI_WRITER_STATE;
        let mut st = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.dirty = true;
        st.force_now = true;
        cv.notify_one();
    } else {
        let target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
        flush_current_state_to_disk(target_gen);
    }
}

/// Flushes any pending INI changes and joins the background writer thread on plugin shutdown.
pub fn stop_ini_writer() {
    let handle = {
        let mut thread_guard = INI_WRITER_THREAD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        INI_WRITER_RUNNING.store(false, Ordering::Release);
        {
            let (lock, cv) = &INI_WRITER_STATE;
            let mut st = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.stop = true;
            st.force_now = true;
            cv.notify_all();
        }
        thread_guard.take()
    };
    if let Some(h) = handle {
        let _ = h.join();
    }
    if has_pending_ini_flush() {
        let target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
        flush_current_state_to_disk(target_gen);
    }
}

fn flush_current_state_to_disk(target_gen: u64) {
    let f = ON_FOOT.load(Ordering::Relaxed);
    let v = IN_VEHICLE.load(Ordering::Relaxed);
    let tp = THIRD_PERSON.load(Ordering::Relaxed);
    let tp_v = THIRD_PERSON_VEHICLE.load(Ordering::Relaxed);
    let mut guard = NATIVE_WATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(watch) = guard.as_mut() {
        write_ini(&watch.path, f, v, tp, tp_v);
        watch.mtime = file_mtime(&watch.path);
    }
    FLUSH_DONE_GEN.store(target_gen, Ordering::Release);
    if FLUSH_REQ_GEN.load(Ordering::Acquire) == target_gen {
        PENDING_INI_FLUSH.store(false, Ordering::Release);
    }
}

/// Persists any pending debounced INI updates once the debounce window elapses (or immediately
/// when `force` is `true`, e.g. on pause-menu close or plugin shutdown).
#[cfg(test)]
pub fn flush_pending_ini_if_due(force: bool) {
    if INI_WRITER_RUNNING.load(Ordering::Acquire) {
        if force {
            request_ini_flush_now();
        }
        return;
    }
    let dirty = has_pending_ini_flush();
    let deadline = PENDING_INI_DEADLINE_MS.load(Ordering::Relaxed);
    if !should_flush_debounced(dirty, monotonic_ms(), deadline, force) {
        return;
    }
    let target_gen = FLUSH_REQ_GEN.load(Ordering::Acquire);
    flush_current_state_to_disk(target_gen);
}

/// Updates all FOV slots in memory immediately and schedules a debounced INI disk write.
pub fn set_fov_slots_live(foot: u8, vehicle: u8, third_person: u8, third_person_vehicle: u8) {
    let f = sanitize_slot(foot);
    let v = sanitize_slot(vehicle);
    let tp = sanitize_slot(third_person);
    let tp_v = sanitize_slot(third_person_vehicle);
    ON_FOOT.store(f, Ordering::Relaxed);
    IN_VEHICLE.store(v, Ordering::Relaxed);
    THIRD_PERSON.store(tp, Ordering::Relaxed);
    THIRD_PERSON_VEHICLE.store(tp_v, Ordering::Relaxed);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    schedule_ini_flush();
}

/// Updates `unlock_fov_cap` in memory immediately (clamping stored slots when disabled) and
/// schedules a debounced INI disk write.
pub fn set_unlock_fov_cap_live(enabled: bool) {
    UNLOCK_FOV_CAP.store(enabled, Ordering::Relaxed);
    let f = sanitize_slot(ON_FOOT.load(Ordering::Relaxed));
    let v = sanitize_slot(IN_VEHICLE.load(Ordering::Relaxed));
    let tp = sanitize_slot(THIRD_PERSON.load(Ordering::Relaxed));
    let tp_v = sanitize_slot(THIRD_PERSON_VEHICLE.load(Ordering::Relaxed));
    ON_FOOT.store(f, Ordering::Relaxed);
    IN_VEHICLE.store(v, Ordering::Relaxed);
    THIRD_PERSON.store(tp, Ordering::Relaxed);
    THIRD_PERSON_VEHICLE.store(tp_v, Ordering::Relaxed);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    schedule_ini_flush();
}

/// Updates `check_updates` in memory immediately and schedules a debounced INI disk write.
pub fn set_check_updates_live(enabled: bool) {
    CHECK_UPDATES.store(enabled, Ordering::Relaxed);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    schedule_ini_flush();
}

/// Updates `warn_outdated_vise` in memory immediately and schedules a debounced INI disk write.
pub fn set_warn_outdated_vise_live(enabled: bool) {
    WARN_OUTDATED_VISE.store(enabled, Ordering::Relaxed);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    schedule_ini_flush();
}

/// Updates pinned `language` (`None` = `auto`) in memory immediately and schedules a debounced INI write.
pub fn set_language_live(pinned: Option<Lang>) {
    lang::set_pinned(pinned);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    schedule_ini_flush();
}

/// Updates `unlock_fov_cap` in memory and persists it to `NativeFirstPerson.ini`.
/// Disabling the toggle clamps any stored FOV slots above `FOV_MAX` back to `FOV_MAX`.
#[cfg(test)]
pub fn set_unlock_fov_cap(enabled: bool) {
    set_unlock_fov_cap_live(enabled);
    flush_pending_ini_if_due(true);
}

pub fn native_ini_path_for_dir(module_dir: &Path) -> PathBuf {
    module_dir.join("NativeFirstPerson.ini")
}

fn ini_header() -> &'static str {
    "; First-person horizontal FOV at 16:9. Range 70-120; invalid values reset to 90.\n\
     ; default = mod default (90 deg).\n"
}

#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    reason = "formats all nine canonical NativeFirstPerson.ini keys directly"
)]
fn format_canonical_ini(
    foot: u8,
    vehicle: u8,
    third_person: u8,
    third_person_vehicle: u8,
    unlock_fov_cap: bool,
    check_updates: bool,
    warn_outdated_vise: bool,
    pause_menu: bool,
    language: Option<Lang>,
) -> String {
    let f = format_slot(foot);
    let v = format_slot(vehicle);
    let tp = format_slot(third_person);
    let tp_v = format_slot(third_person_vehicle);
    let unlock = if unlock_fov_cap { "true" } else { "false" };
    let check = if check_updates { "true" } else { "false" };
    let warn_vise = if warn_outdated_vise { "true" } else { "false" };
    let pm = if pause_menu { "true" } else { "false" };
    let lang_val = language.map_or("auto", Lang::code);
    format!(
        "{}fov_on_foot = {f}\n\
         fov_in_vehicle = {v}\n\
         ; Optional third-person horizontal FOV override (70-120 or default to leave untouched).\n\
         fov_third_person = {tp}\n\
         ; Optional third-person in-vehicle horizontal FOV override (70-120 or default to inherit fov_third_person).\n\
         fov_third_person_vehicle = {tp_v}\n\n\
         ; Bypass the standard 120 deg horizontal FOV upper cap (extends range to 70-150).\n\
         unlock_fov_cap = {unlock}\n\n\
         ; Check GitHub Releases once on startup and show an in-game alert if a newer version is available.\n\
         check_updates = {check}\n\n\
         ; Show an in-game warning on startup if the installed VISE version is below this release's minimum.\n\
         warn_outdated_vise = {warn_vise}\n\n\
         ; Show the \"Native First Person\" settings page inside the in-game Pause Menu (true/false).\n\
         pause_menu = {pm}\n\n\
         ; Language for the in-game VISE Settings page (auto = follow game language, or en, fr, de, it, es, pt, pl, ru, ko, ja, zh, zh-tw, tr).\n\
         language = {lang_val}\n",
        ini_header()
    )
}

fn write_text_file_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("NativeFirstPerson.ini");
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".{file_name}.tmp.{}.{seq}", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);

    let write_tmp = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(contents.as_bytes())?;
        let _ = f.sync_all();
        Ok(())
    })();

    if write_tmp.is_ok() {
        if std::fs::rename(&tmp_path, path).is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp_path);
    } else {
        let _ = std::fs::remove_file(&tmp_path);
    }

    std::fs::write(path, contents)
}

const INI_TEMPLATE: &[(&str, &str)] = &[
    (
        "fov_on_foot",
        "; First-person horizontal FOV on foot at 16:9 (70-120, or default = 90).\n\
fov_on_foot = default",
    ),
    (
        "fov_in_vehicle",
        "; First-person horizontal FOV in vehicles at 16:9 (70-120, or default = 90).\n\
fov_in_vehicle = default",
    ),
    (
        "fov_third_person",
        "; Third-person horizontal FOV override at 16:9 (70-120, or default = keep game camera).\n\
fov_third_person = default",
    ),
    (
        "fov_third_person_vehicle",
        "; Third-person in-vehicle horizontal FOV override at 16:9 (70-120, or default = inherit fov_third_person).\n\
fov_third_person_vehicle = default",
    ),
    (
        "unlock_fov_cap",
        "; Bypass the standard 120 deg horizontal FOV upper cap (extends range to 70-150).\n\
unlock_fov_cap = false",
    ),
    (
        "check_updates",
        "; Check GitHub Releases once on startup and show an in-game alert if a newer version is available.\n\
check_updates = true",
    ),
    (
        "warn_outdated_vise",
        "; Show an in-game warning on startup if the installed VISE version is below this release's minimum.\n\
warn_outdated_vise = true",
    ),
    (
        "pause_menu",
        "; Show the \"Native First Person\" settings page inside the in-game Pause Menu (true/false).\n\
pause_menu = true",
    ),
    (
        "language",
        "; Language for the in-game VISE Settings page (auto = follow game language, or en, fr, de, it, es, pt, pl, ru, ko, ja, zh, zh-tw, tr).\n\
language = auto",
    ),
];

/// Explicitly retired keys pruned automatically from outdated `NativeFirstPerson.ini` files.
/// Unknown/custom user keys not listed here are never removed.
const DEPRECATED_KEYS: &[&str] = &[];

struct IniSync {
    text: String,
    added: Vec<&'static str>,
    removed: Vec<&'static str>,
}

fn is_section_divider_comment(trimmed: &str) -> bool {
    trimmed.starts_with("; ---") || trimmed.starts_with("# ---")
}

fn collapse_duplicate_blank_lines(lines: &mut Vec<String>) {
    let mut prev_blank = false;
    lines.retain(|line| {
        let blank = line.trim().is_empty();
        let keep = !(blank && prev_blank);
        prev_blank = blank;
        keep
    });
}

fn key_on_line(raw: &str) -> Option<String> {
    let (k, _) = entry(raw)?;
    (!k.is_empty()).then(|| k.to_ascii_lowercase())
}

fn prune_deprecated_keys(
    lines: &mut Vec<String>,
    deprecated_keys: &[&'static str],
) -> Vec<&'static str> {
    let mut removed = Vec::new();
    for &dep in deprecated_keys {
        let mut removed_this = false;
        while let Some(pos) = lines
            .iter()
            .position(|l| key_on_line(l).as_deref() == Some(dep))
        {
            let mut start = pos;
            while start > 0 {
                let prev = lines[start - 1].trim();
                if (prev.starts_with(';') || prev.starts_with('#'))
                    && !is_section_divider_comment(prev)
                {
                    start -= 1;
                } else {
                    break;
                }
            }
            if start == 0 && start < pos {
                start = pos;
            }
            lines.drain(start..=pos);
            removed_this = true;
        }
        if removed_this {
            removed.push(dep);
        }
    }
    if !removed.is_empty() {
        collapse_duplicate_blank_lines(lines);
    }
    removed
}

fn insert_missing_keys(lines: &mut Vec<String>) -> Vec<&'static str> {
    let mut added_keys = Vec::new();
    for (tmpl_idx, &(key, block)) in INI_TEMPLATE.iter().enumerate() {
        if lines.iter().any(|l| key_on_line(l).as_deref() == Some(key)) {
            continue;
        }

        let anchor_info = INI_TEMPLATE[tmpl_idx + 1..]
            .iter()
            .find_map(|(next_key, next_block)| {
                lines
                    .iter()
                    .position(|l| key_on_line(l).as_deref() == Some(*next_key))
                    .map(|pos| (pos, *next_block))
            });

        let block_lines: Vec<String> = block.lines().map(str::to_string).collect();

        if let Some((mut insert_at, anchor_block)) = anchor_info {
            let anchor_comments: Vec<&str> = anchor_block
                .lines()
                .map(str::trim)
                .filter(|l| l.starts_with(';') || l.starts_with('#'))
                .collect();
            while insert_at > 0 {
                let prev = lines[insert_at - 1].trim();
                if (prev.starts_with(';') || prev.starts_with('#'))
                    && !is_section_divider_comment(prev)
                {
                    let has_earlier_key = lines[..insert_at - 1]
                        .iter()
                        .any(|l| key_on_line(l).is_some());
                    if !has_earlier_key && !anchor_comments.contains(&prev) {
                        break;
                    }
                    insert_at -= 1;
                } else {
                    break;
                }
            }
            while insert_at > 0 && lines[insert_at - 1].trim().is_empty() {
                insert_at -= 1;
                lines.remove(insert_at);
            }
            let mut to_insert = Vec::with_capacity(block_lines.len() + 2);
            if insert_at > 0 {
                to_insert.push(String::new());
            }
            to_insert.extend(block_lines);
            to_insert.push(String::new());
            lines.splice(insert_at..insert_at, to_insert);
        } else {
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend(block_lines);
        }
        added_keys.push(key);
    }
    added_keys
}

/// Returns a new file body with any missing template keys inserted in canonical template order
/// and explicitly deprecated keys pruned (preserving all existing lines, comments, and values
/// untouched), or `None` when already up to date.
fn sync_ini_keys(existing: &str, deprecated_keys: &[&'static str]) -> Option<IniSync> {
    let has_bom = existing.starts_with('\u{FEFF}');
    let body = existing.trim_start_matches('\u{FEFF}');
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };

    let mut lines: Vec<String> = body
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();

    let any_missing = INI_TEMPLATE.iter().any(|(key, _)| {
        !lines
            .iter()
            .any(|l| key_on_line(l).as_deref() == Some(*key))
    });
    let any_deprecated = deprecated_keys.iter().any(|dep| {
        lines
            .iter()
            .any(|l| key_on_line(l).as_deref() == Some(*dep))
    });
    if !any_missing && !any_deprecated {
        return None;
    }

    let removed = prune_deprecated_keys(&mut lines, deprecated_keys);
    let added = insert_missing_keys(&mut lines);

    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{FEFF}');
    }
    out.push_str(&lines.join(eol));
    out.push_str(eol);
    Some(IniSync {
        text: out,
        added,
        removed,
    })
}

#[cfg(test)]
fn append_missing_keys(existing: &str) -> Option<(String, Vec<&'static str>)> {
    let synced = sync_ini_keys(existing, DEPRECATED_KEYS)?;
    Some((synced.text, synced.added))
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = t.split_once('=')?;
    let value = value.split([';', '#']).next().unwrap_or("");
    Some((key.trim(), value.trim()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parsed {
    Default,
    Degrees(u8),
    Invalid,
}

fn parse_key_with_max(value: &str, max_fov: u8) -> Parsed {
    if value.eq_ignore_ascii_case("default") {
        return Parsed::Default;
    }
    let token = value.split_whitespace().next().unwrap_or(value).trim();
    let f = match token.parse::<f32>() {
        Ok(v) if v.is_finite() => v,
        _ => return Parsed::Invalid,
    };
    let d = f.round() as i32;
    if (i32::from(FOV_MIN)..=i32::from(max_fov)).contains(&d) {
        Parsed::Degrees(d as u8)
    } else {
        Parsed::Invalid
    }
}

fn parse_key(value: &str) -> Parsed {
    parse_key_with_max(value, max_fov())
}

fn effective_slot(stored: u8, default: u8) -> u8 {
    if stored == 0 {
        default
    } else {
        stored
    }
}

fn format_slot(stored: u8) -> Cow<'static, str> {
    if stored == 0 {
        Cow::Borrowed("default")
    } else {
        Cow::Owned(stored.to_string())
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    let token = value.split_whitespace().next().unwrap_or(value).trim();
    if token.eq_ignore_ascii_case("true")
        || token == "1"
        || token.eq_ignore_ascii_case("yes")
        || token.eq_ignore_ascii_case("on")
    {
        Some(true)
    } else if token.eq_ignore_ascii_case("false")
        || token == "0"
        || token.eq_ignore_ascii_case("no")
        || token.eq_ignore_ascii_case("off")
    {
        Some(false)
    } else {
        None
    }
}

fn rewrite_ini_line_value(raw_line: &str, new_val: &str) -> String {
    let lead_len = raw_line.len() - raw_line.trim_start().len();
    let leading = &raw_line[..lead_len];
    let rest = &raw_line[lead_len..];
    let Some(eq_idx) = rest.find('=') else {
        return raw_line.to_string();
    };
    let key_part = rest[..eq_idx].trim_end();
    let after_eq = &rest[eq_idx + 1..];
    let trailing_comment = after_eq.find([';', '#']).map_or_else(String::new, |idx| {
        let before = &after_eq[..idx];
        let ws_start = before.trim_end().len();
        let ws = &before[ws_start..];
        let sep = if ws.is_empty() { " " } else { ws };
        format!("{sep}{}", &after_eq[idx..])
    });
    format!("{leading}{key_part} = {new_val}{trailing_comment}")
}

/// Updates known INI keys in-place inside `existing` while preserving user comments,
/// custom keys, UTF-8 BOM, and CRLF/LF line endings (inserting any missing template keys).
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    reason = "rewrites all nine NativeFirstPerson.ini keys in-place"
)]
fn update_existing_ini_text(
    existing: &str,
    foot: u8,
    vehicle: u8,
    third_person: u8,
    third_person_vehicle: u8,
    unlock_fov_cap: bool,
    check_updates: bool,
    warn_outdated_vise: bool,
    pause_menu: bool,
    language: Option<Lang>,
) -> String {
    let synced =
        sync_ini_keys(existing, DEPRECATED_KEYS).map_or_else(|| existing.to_string(), |s| s.text);
    let has_bom = synced.starts_with('\u{FEFF}');
    let body = synced.trim_start_matches('\u{FEFF}');
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };

    let f = format_slot(foot);
    let v = format_slot(vehicle);
    let tp = format_slot(third_person);
    let tp_v = format_slot(third_person_vehicle);
    let unlock = if unlock_fov_cap { "true" } else { "false" };
    let check = if check_updates { "true" } else { "false" };
    let warn_vise = if warn_outdated_vise { "true" } else { "false" };
    let pm = if pause_menu { "true" } else { "false" };
    let lang_val = language.map_or("auto", Lang::code);

    let mut out_lines: Vec<String> = Vec::new();
    for raw in body.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let replacement = entry(line).and_then(|(k, _)| match k.to_ascii_lowercase().as_str() {
            "fov_on_foot" => Some(f.as_ref()),
            "fov_in_vehicle" => Some(v.as_ref()),
            "fov_third_person" => Some(tp.as_ref()),
            "fov_third_person_vehicle" => Some(tp_v.as_ref()),
            "unlock_fov_cap" => Some(unlock),
            "check_updates" => Some(check),
            "warn_outdated_vise" => Some(warn_vise),
            "pause_menu" => Some(pm),
            "language" => Some(lang_val),
            _ => None,
        });
        if let Some(val) = replacement {
            out_lines.push(rewrite_ini_line_value(line, val));
        } else {
            out_lines.push(line.to_string());
        }
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{FEFF}');
    }
    out.push_str(&out_lines.join(eol));
    out.push_str(eol);
    out
}

fn write_ini(path: &Path, foot: u8, vehicle: u8, third_person: u8, third_person_vehicle: u8) {
    let unlock = UNLOCK_FOV_CAP.load(Ordering::Relaxed);
    let check = CHECK_UPDATES.load(Ordering::Relaxed);
    let warn_vise = WARN_OUTDATED_VISE.load(Ordering::Relaxed);
    let pm = PAUSE_MENU.load(Ordering::Relaxed);
    let pinned_lang = lang::pinned();

    let body = match crate::read_bounded_utf8(path, MAX_INI_BYTES) {
        Some(existing) if !existing.trim().is_empty() => update_existing_ini_text(
            &existing,
            foot,
            vehicle,
            third_person,
            third_person_vehicle,
            unlock,
            check,
            warn_vise,
            pm,
            pinned_lang,
        ),
        _ => format_canonical_ini(
            foot,
            vehicle,
            third_person,
            third_person_vehicle,
            unlock,
            check,
            warn_vise,
            pm,
            pinned_lang,
        ),
    };
    let _ = write_text_file_atomic(path, &body);
}

fn parse_ini_flags(body: &str) -> (bool, bool, bool, bool, Option<Lang>) {
    let mut unlock_fov_cap = false;
    let mut check_updates = true;
    let mut warn_outdated_vise = true;
    let mut pause_menu = true;
    let mut language = None;

    for line in body.lines() {
        let Some((key, value)) = entry(line) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "unlock_fov_cap" => {
                if let Some(enabled) = parse_bool(value) {
                    unlock_fov_cap = enabled;
                }
            }
            "check_updates" => {
                if let Some(enabled) = parse_bool(value) {
                    check_updates = enabled;
                }
            }
            "warn_outdated_vise" => {
                if let Some(enabled) = parse_bool(value) {
                    warn_outdated_vise = enabled;
                }
            }
            "pause_menu" => {
                if let Some(enabled) = parse_bool(value) {
                    pause_menu = enabled;
                }
            }
            "language" => {
                language = Lang::parse(value);
            }
            _ => {}
        }
    }
    (
        unlock_fov_cap,
        check_updates,
        warn_outdated_vise,
        pause_menu,
        language,
    )
}

fn parsed_to_stored(p: Parsed) -> u8 {
    match p {
        Parsed::Default | Parsed::Invalid => 0,
        Parsed::Degrees(d) => d,
    }
}

fn parse_ini_fov_slots(body: &str, cap: u8) -> (u8, u8, u8, u8, bool) {
    let mut foot = Parsed::Default;
    let mut vehicle = Parsed::Default;
    let mut third_person = Parsed::Default;
    let mut third_person_vehicle = Parsed::Default;
    let mut invalid = false;

    for line in body.lines() {
        let Some((key, value)) = entry(line) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "fov_on_foot" => {
                foot = parse_key_with_max(value, cap);
                if matches!(foot, Parsed::Invalid) {
                    invalid = true;
                    foot = Parsed::Degrees(DEFAULT_ON_FOOT);
                }
            }
            "fov_in_vehicle" => {
                vehicle = parse_key_with_max(value, cap);
                if matches!(vehicle, Parsed::Invalid) {
                    invalid = true;
                    vehicle = Parsed::Degrees(DEFAULT_IN_VEHICLE);
                }
            }
            "fov_third_person" => {
                third_person = parse_key_with_max(value, cap);
                if matches!(third_person, Parsed::Invalid) {
                    invalid = true;
                    third_person = Parsed::Default;
                }
            }
            "fov_third_person_vehicle" => {
                third_person_vehicle = parse_key_with_max(value, cap);
                if matches!(third_person_vehicle, Parsed::Invalid) {
                    invalid = true;
                    third_person_vehicle = Parsed::Default;
                }
            }
            _ => {}
        }
    }
    (
        parsed_to_stored(foot),
        parsed_to_stored(vehicle),
        parsed_to_stored(third_person),
        parsed_to_stored(third_person_vehicle),
        invalid,
    )
}

fn load_native_ini_checked(path: &Path, expected_gen: Option<u64>) -> bool {
    let Some(text) = crate::read_bounded_utf8(path, MAX_INI_BYTES) else {
        return false;
    };
    let body = text.trim_start_matches('\u{FEFF}');
    let (unlock_fov_cap, check_updates, warn_outdated_vise, pause_menu, language) =
        parse_ini_flags(body);
    let cap = if unlock_fov_cap {
        FOV_MAX_UNLOCKED
    } else {
        FOV_MAX
    };
    let (foot_deg, veh_deg, tp_deg, tp_veh_deg, invalid) = parse_ini_fov_slots(body, cap);

    if let Some(gen_before) = expected_gen {
        if CONFIG_GEN.load(Ordering::Acquire) != gen_before || has_pending_ini_flush() {
            return false;
        }
    }

    ON_FOOT.store(foot_deg, Ordering::Relaxed);
    IN_VEHICLE.store(veh_deg, Ordering::Relaxed);
    THIRD_PERSON.store(tp_deg, Ordering::Relaxed);
    THIRD_PERSON_VEHICLE.store(tp_veh_deg, Ordering::Relaxed);
    UNLOCK_FOV_CAP.store(unlock_fov_cap, Ordering::Relaxed);
    CHECK_UPDATES.store(check_updates, Ordering::Relaxed);
    WARN_OUTDATED_VISE.store(warn_outdated_vise, Ordering::Relaxed);
    PAUSE_MENU.store(pause_menu, Ordering::Relaxed);
    lang::set_pinned(language);

    if invalid {
        log::line("NativeFirstPerson: invalid FOV in ini reset to default");
        write_ini(path, foot_deg, veh_deg, tp_deg, tp_veh_deg);
    }
    true
}

#[cfg(test)]
fn load_native_ini(path: &Path) -> bool {
    load_native_ini_checked(path, None)
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn reload_native_if_changed(force: bool) {
    if !force && has_pending_ini_flush() {
        return;
    }
    let gen_before = (!force).then(|| CONFIG_GEN.load(Ordering::Acquire));
    let mut guard = NATIVE_WATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(watch) = guard.as_mut() else {
        return;
    };
    let mtime = file_mtime(&watch.path);
    if !force && (mtime.is_none() || watch.mtime == mtime) {
        return;
    }
    if load_native_ini_checked(&watch.path, gen_before) {
        watch.mtime = file_mtime(&watch.path);
    }
}

fn settings_under(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(TITLE_STORAGE).join("settings.ini");
    p.is_file().then_some(p)
}

fn is_save_child_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("data")
        || name.eq_ignore_ascii_case("save")
        || (name.len() > 5 && name[name.len() - 5..].eq_ignore_ascii_case("-save"))
}

fn search_ancestors_for_settings(start: &Path, depth: usize) -> Option<PathBuf> {
    for anc in start.ancestors().take(depth) {
        for sub in [
            anc.to_path_buf(),
            anc.join("data"),
            anc.join("save"),
            anc.join("user").join("save"),
        ] {
            if let Some(p) = settings_under(&sub) {
                return Some(p);
            }
        }
        if let Ok(entries) = std::fs::read_dir(anc) {
            for entry in entries.flatten() {
                let path = entry.path();
                let matches_name = entry.file_name().to_str().is_some_and(is_save_child_name);
                if matches_name && path.is_dir() {
                    if let Some(p) = settings_under(&path) {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn resolve_settings_from_local_app_data() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let entries = std::fs::read_dir(PathBuf::from(local)).ok()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let dir = entry.path().join("data");
        let Some(p) = settings_under(&dir) else {
            continue;
        };
        let mtime = file_mtime(&p).unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(bt, _)| mtime > *bt) {
            best = Some((mtime, p));
        }
    }
    best.map(|(_, p)| p)
}

fn resolve_settings_ini() -> Option<PathBuf> {
    for (k, v) in std::env::vars_os() {
        let is_data_dir = k
            .to_str()
            .is_some_and(|s| s.len() > 9 && s[s.len() - 9..].eq_ignore_ascii_case("_data_dir"));
        if is_data_dir {
            if let Some(p) = settings_under(&PathBuf::from(v)) {
                return Some(p);
            }
        }
    }
    if let Some(info) = crate::host_info_snapshot() {
        if let Some(root) = info.runner_root.as_deref() {
            if let Some(p) = search_ancestors_for_settings(root, 4) {
                return Some(p);
            }
        }
        if let Some(game) = info.game_dir.as_deref() {
            if let Some(p) = search_ancestors_for_settings(game, 3) {
                return Some(p);
            }
        }
    }
    if let Some(mod_dir) = crate::module_dir() {
        if let Some(p) = search_ancestors_for_settings(&mod_dir, 5) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Some(p) = search_ancestors_for_settings(dir, 6) {
                return Some(p);
            }
        }
    }
    resolve_settings_from_local_app_data()
}

fn parse_settings_fov(text: &str) -> Parsed {
    let has_picture = text
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("[picture]"));
    let mut in_picture = false;
    let mut last = Parsed::Default;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_picture = t.eq_ignore_ascii_case("[picture]");
            continue;
        }
        let Some((key, value)) = entry(line) else {
            continue;
        };
        if key == "first_person_fov" && (in_picture || !has_picture) {
            last = parse_key(value);
        }
    }
    last
}

fn mirror_settings_to_native(foot: u8, vehicle: u8) {
    let mut guard = NATIVE_WATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(watch) = guard.as_mut() else {
        return;
    };
    write_ini(
        &watch.path,
        foot,
        vehicle,
        THIRD_PERSON.load(Ordering::Relaxed),
        THIRD_PERSON_VEHICLE.load(Ordering::Relaxed),
    );
    ON_FOOT.store(foot, Ordering::Relaxed);
    IN_VEHICLE.store(vehicle, Ordering::Relaxed);
    CONFIG_GEN.fetch_add(1, Ordering::Release);
    watch.mtime = file_mtime(&watch.path);
}

fn load_settings_ini(path: &Path, allow_empty: bool) -> Result<Option<u8>, ()> {
    let text = crate::read_bounded_utf8(path, MAX_INI_BYTES).ok_or(())?;
    if !allow_empty && text.trim().is_empty() {
        return Err(());
    }
    match parse_settings_fov(&text) {
        Parsed::Default => {
            SETTINGS_FOV.store(0, Ordering::Relaxed);
            Ok(Some(0))
        }
        Parsed::Degrees(d) => {
            SETTINGS_FOV.store(d, Ordering::Relaxed);
            Ok(Some(d))
        }
        Parsed::Invalid => {
            log::line("NativeFirstPerson: invalid first_person_fov in settings.ini ignored");
            SETTINGS_FOV.store(0, Ordering::Relaxed);
            Ok(None)
        }
    }
}

fn reload_settings_if_changed(force: bool, apply_mirror: bool) {
    let (path, observed_mtime) = {
        let guard = SETTINGS_WATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(watch) = guard.as_ref() else {
            return;
        };
        let mtime = file_mtime(&watch.path);
        if !force && (mtime.is_none() || watch.mtime == mtime) {
            return;
        }
        (watch.path.clone(), mtime)
    };
    let before = SETTINGS_FOV.load(Ordering::Relaxed);
    let Ok(parsed) = load_settings_ini(&path, force) else {
        // Leave `watch.mtime` unchanged so transient lock/truncation retries on the next poll.
        return;
    };
    {
        let mut guard = SETTINGS_WATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(watch) = guard.as_mut() {
            watch.mtime = observed_mtime;
        }
    }
    let Some(after) = parsed else {
        return;
    };
    if apply_mirror && after != before {
        if after != 0 {
            mirror_settings_to_native(after, after);
        } else {
            // F10 slider explicitly reset from a non-default value back to default.
            mirror_settings_to_native(DEFAULT_ON_FOOT, DEFAULT_IN_VEHICLE);
        }
    }
    if after != before {
        log::line(&format!(
            "NativeFirstPerson: F10 settings.ini first_person_fov -> {}",
            if after == 0 {
                "default".to_string()
            } else {
                after.to_string()
            }
        ));
    }
}

fn read_vise_menu_language(ini_path: &Path) -> Option<Lang> {
    let settings_path = ini_path.parent()?.join("vise-menu-settings.json");
    let json = crate::read_bounded_utf8(&settings_path, MAX_INI_BYTES)?;
    lang::parse_vise_menu_language(&json)
}

pub fn init(native_ini: PathBuf) {
    lang::set_host_fallback(read_vise_menu_language(&native_ini));
    let created_native = !native_ini.exists();
    if created_native {
        let initial = format_canonical_ini(
            DEFAULT_ON_FOOT,
            DEFAULT_IN_VEHICLE,
            0,
            0,
            false,
            true,
            true,
            true,
            None,
        );
        let _ = write_text_file_atomic(&native_ini, &initial);
    } else if let Some(existing) = crate::read_bounded_utf8(&native_ini, MAX_INI_BYTES) {
        if let Some(synced) = sync_ini_keys(&existing, DEPRECATED_KEYS) {
            if write_text_file_atomic(&native_ini, &synced.text).is_ok() {
                if !synced.added.is_empty() {
                    log::line(&format!(
                        "NativeFirstPerson: appended missing NativeFirstPerson.ini setting(s): {}",
                        synced.added.join(", ")
                    ));
                }
                if !synced.removed.is_empty() {
                    log::line(&format!(
                        "NativeFirstPerson: pruned deprecated NativeFirstPerson.ini setting(s): {}",
                        synced.removed.join(", ")
                    ));
                }
            }
        }
    }
    let native_mtime = file_mtime(&native_ini);
    *NATIVE_WATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(WatchedFile {
        path: native_ini,
        mtime: native_mtime,
    });
    reload_native_if_changed(true);

    if let Some(settings) = resolve_settings_ini() {
        log::line(&format!(
            "NativeFirstPerson: F10 settings at {}",
            settings.display()
        ));
        let settings_mtime = file_mtime(&settings);
        let settings_is_newer = created_native
            || match (settings_mtime, native_mtime) {
                (Some(s), Some(n)) => s > n,
                (Some(_), None) => true,
                _ => false,
            };
        *SETTINGS_WATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(WatchedFile {
            path: settings,
            mtime: settings_mtime,
        });
        reload_settings_if_changed(true, settings_is_newer);
    } else {
        log::line("NativeFirstPerson: settings.ini not found (F10 file sync off)");
    }

    let _ = POLL_EPOCH.get_or_init(Instant::now);
    LAST_POLL_MS.store(0, Ordering::Relaxed);
    start_ini_writer();

    log::line(&format!(
        "NativeFirstPerson: FOV native ini (foot={}, vehicle={}); settings={}",
        effective_slot(ON_FOOT.load(Ordering::Relaxed), DEFAULT_ON_FOOT),
        effective_slot(IN_VEHICLE.load(Ordering::Relaxed), DEFAULT_IN_VEHICLE),
        SETTINGS_FOV.load(Ordering::Relaxed)
    ));
}

fn should_poll_now() -> bool {
    let now_ms = monotonic_ms();
    let last = LAST_POLL_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(last) < POLL_INTERVAL_MS {
        return false;
    }
    LAST_POLL_MS
        .compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
}

/// Lock-free horizontal FOV getter safe to call from the camera publish hook.
pub fn horizontal_fov(in_vehicle: bool) -> f32 {
    let stored = if in_vehicle {
        IN_VEHICLE.load(Ordering::Relaxed)
    } else {
        ON_FOOT.load(Ordering::Relaxed)
    };
    let default = if in_vehicle {
        DEFAULT_IN_VEHICLE
    } else {
        DEFAULT_ON_FOOT
    };
    f32::from(effective_slot(stored, default))
}

/// Optional third-person horizontal FOV override (`None` = leave game camera untouched).
/// Lock-free getter safe to call from the camera publish hook.
pub fn third_person_horizontal_fov() -> Option<f32> {
    let stored = THIRD_PERSON.load(Ordering::Relaxed);
    (stored != 0).then(|| f32::from(stored))
}

/// Optional third-person in-vehicle horizontal FOV override. Falls back to `fov_third_person`
/// when left at `default` (`0`). Lock-free getter safe to call from the camera publish hook.
pub fn third_person_vehicle_horizontal_fov() -> Option<f32> {
    let stored = THIRD_PERSON_VEHICLE.load(Ordering::Relaxed);
    if stored != 0 {
        Some(f32::from(stored))
    } else {
        let fallback = THIRD_PERSON.load(Ordering::Relaxed);
        (fallback != 0).then(|| f32::from(fallback))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nfp_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_key_respects_70_to_120_range() {
        assert_eq!(parse_key("default"), Parsed::Default);
        assert_eq!(parse_key("DEFAULT"), Parsed::Default);
        assert_eq!(parse_key("70"), Parsed::Degrees(70));
        assert_eq!(parse_key("75"), Parsed::Degrees(75));
        assert_eq!(parse_key("80"), Parsed::Degrees(80));
        assert_eq!(parse_key("105.4"), Parsed::Degrees(105));
        assert_eq!(parse_key("120"), Parsed::Degrees(120));
        assert_eq!(parse_key("69"), Parsed::Invalid);
        assert_eq!(parse_key("121"), Parsed::Invalid);
        assert_eq!(parse_key("NaN"), Parsed::Invalid);
        assert_eq!(parse_key("abc"), Parsed::Invalid);
        assert_eq!(parse_bool("true"), Some(true));
        assert_eq!(parse_bool("OFF"), Some(false));
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }

    #[test]
    fn parse_settings_fov_handles_case_insensitive_picture_section() {
        let ini = "[Audio]\nfirst_person_fov = 115\n[Picture]\nfirst_person_fov = 98\n[Misc]\nfirst_person_fov = 85\n";
        assert_eq!(parse_settings_fov(ini), Parsed::Degrees(98));

        let no_section = "first_person_fov = 104\n";
        assert_eq!(parse_settings_fov(no_section), Parsed::Degrees(104));

        let wrong_section = "[Graphics]\nfirst_person_fov = 104\n[Picture]\n";
        assert_eq!(parse_settings_fov(wrong_section), Parsed::Default);
    }

    #[test]
    fn load_native_ini_resets_only_invalid_key_and_preserves_default() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("invalid_reset");
        let ini = dir.join("NativeFirstPerson.ini");
        std::fs::write(&ini, "fov_on_foot = 65\nfov_in_vehicle = default\n").unwrap();

        load_native_ini(&ini);
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 90);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 0);

        let rewritten = std::fs::read_to_string(&ini).unwrap();
        assert!(rewritten.contains("fov_on_foot = 90"));
        assert!(rewritten.contains("fov_in_vehicle = default"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_native_ini_edit_is_not_shadowed_by_unchanged_settings() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("precedence");
        let native = dir.join("NativeFirstPerson.ini");
        let settings = dir.join("settings.ini");

        std::fs::write(&native, "fov_on_foot = 90\nfov_in_vehicle = 90\n").unwrap();
        std::fs::write(&settings, "[picture]\nfirst_person_fov = 105\n").unwrap();

        *NATIVE_WATCH.lock().unwrap() = Some(WatchedFile {
            path: native.clone(),
            mtime: file_mtime(&native),
        });
        *SETTINGS_WATCH.lock().unwrap() = Some(WatchedFile {
            path: settings.clone(),
            mtime: file_mtime(&settings),
        });

        // Simulate F10 settings change -> mirrors 105 to NativeFirstPerson.ini.
        SETTINGS_FOV.store(0, Ordering::Relaxed);
        reload_settings_if_changed(true, true);
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 105);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 105);

        // User edits NativeFirstPerson.ini afterwards (settings.ini unchanged).
        std::fs::write(&native, "fov_on_foot = 112\nfov_in_vehicle = 88\n").unwrap();
        reload_native_if_changed(true);
        reload_settings_if_changed(false, true);
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 112);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 88);

        // Changing an unrelated setting in settings.ini (first_person_fov still 105)
        // must not overwrite manual NativeFirstPerson.ini edits.
        std::fs::write(&settings, "[picture]\ngamma = 24\nfirst_person_fov = 105\n").unwrap();
        reload_settings_if_changed(true, true);
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 112);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 88);

        // Resetting first_person_fov in F10 back to default resets both slots to 90.
        std::fs::write(
            &settings,
            "[picture]\ngamma = 24\nfirst_person_fov = default\n",
        )
        .unwrap();
        reload_settings_if_changed(true, true);
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 90);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 90);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_missing_keys_preserves_order_values_and_comments() {
        let old =
            "; custom comment\nfov_on_foot = 105\ncheck_updates = false\npause_menu = false\n";
        let (updated, added) = append_missing_keys(old).expect("missing keys should be inserted");
        assert_eq!(
            added,
            vec![
                "fov_in_vehicle",
                "fov_third_person",
                "fov_third_person_vehicle",
                "unlock_fov_cap",
                "warn_outdated_vise",
                "language"
            ]
        );
        let pos_foot = updated.find("fov_on_foot = 105").unwrap();
        let pos_veh = updated.find("fov_in_vehicle = default").unwrap();
        let pos_tp = updated.find("fov_third_person = default").unwrap();
        let pos_tp_v = updated.find("fov_third_person_vehicle = default").unwrap();
        let pos_unlock = updated.find("unlock_fov_cap = false").unwrap();
        let pos_chk = updated.find("check_updates = false").unwrap();
        let pos_warn = updated.find("warn_outdated_vise = true").unwrap();
        let pos_pm = updated.find("pause_menu = false").unwrap();
        let pos_lang = updated.find("language = auto").unwrap();
        assert!(updated.starts_with("; custom comment\nfov_on_foot = 105\n"));
        assert!(
            pos_foot < pos_veh
                && pos_veh < pos_tp
                && pos_tp < pos_tp_v
                && pos_tp_v < pos_unlock
                && pos_unlock < pos_chk
                && pos_chk < pos_warn
                && pos_warn < pos_pm
                && pos_pm < pos_lang
        );
        assert!(!updated.contains("\n\n\n"));
        assert!(append_missing_keys(&updated).is_none());
    }

    #[test]
    fn append_missing_keys_handles_bom_case_insensitivity_crlf_and_trailing_blank_lines() {
        let old = "\u{FEFF}FOV_On_Foot = 100\r\nFov_In_Vehicle = 95\r\nFov_Third_Person = default\r\nFov_Third_Person_Vehicle = default\r\nUnlock_Fov_Cap = false\r\nCheck_Updates = false\r\nWarn_Outdated_Vise = false\r\nLanguage = auto\r\n\r\n\r\n";
        let (updated, added) =
            append_missing_keys(old).expect("only pause_menu should be appended");
        assert_eq!(added, vec!["pause_menu"]);
        assert!(updated.starts_with("\u{FEFF}FOV_On_Foot = 100\r\n"));
        assert!(updated.contains("pause_menu = true\r\n"));
        assert!(
            !updated.contains("\r\n\r\n\r\n"),
            "extra trailing blank lines should be collapsed to one blank line"
        );
        assert!(append_missing_keys(&updated).is_none());
    }

    #[test]
    fn sync_ini_keys_prunes_explicitly_deprecated_keys_and_preserves_custom_lines() {
        let old = "; Header comment\nfov_on_foot = 90\nfov_in_vehicle = 95\nfov_third_person = default\nfov_third_person_vehicle = default\nunlock_fov_cap = false\ncheck_updates = true\nwarn_outdated_vise = true\npause_menu = true\nlanguage = auto\n\n; --- Legacy ---\n; Retired option comment\nlegacy_option = true\n\n; Keep my note\ncustom_note = keep\n";
        let synced =
            sync_ini_keys(old, &["legacy_option"]).expect("deprecated key should be pruned");
        assert!(synced.added.is_empty());
        assert_eq!(synced.removed, vec!["legacy_option"]);
        assert!(!synced.text.contains("legacy_option"));
        assert!(!synced.text.contains("Retired option comment"));
        assert!(synced.text.contains("; Header comment"));
        assert!(synced.text.contains("; --- Legacy ---"));
        assert!(synced.text.contains("custom_note = keep"));
        assert!(!synced.text.contains("\n\n\n"));
        assert!(sync_ini_keys(&synced.text, &["legacy_option"]).is_none());
    }

    #[test]
    fn canonical_default_ini_matches_example_file_verbatim() {
        let example = include_str!("../NativeFirstPerson.ini.example")
            .trim_start_matches('\u{FEFF}')
            .replace("\r\n", "\n");
        let generated = format_canonical_ini(
            DEFAULT_ON_FOOT,
            DEFAULT_IN_VEHICLE,
            0,
            0,
            false,
            true,
            true,
            true,
            None,
        );
        assert_eq!(generated.trim_end(), example.trim_end());
    }

    #[test]
    fn write_ini_updates_in_place_preserving_custom_comments_and_keys() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("in_place_write");
        let ini = dir.join("NativeFirstPerson.ini");
        let initial = "\u{FEFF}; My personal camera notes\r\n\
                       fov_on_foot = 90 ; keep inline note\r\n\
                       fov_in_vehicle = 95\r\n\
                       fov_third_person = default\r\n\
                       fov_third_person_vehicle = default\r\n\
                       check_updates = true\r\n\
                       warn_outdated_vise = false\r\n\
                       pause_menu = true\r\n\
                       custom_user_key = 42\r\n";
        std::fs::write(&ini, initial).unwrap();
        assert!(load_native_ini(&ini));
        assert!(!WARN_OUTDATED_VISE.load(Ordering::Relaxed));

        write_ini(&ini, 108, 0, 82, 104);
        let rewritten = std::fs::read_to_string(&ini).unwrap();
        assert!(rewritten.starts_with("\u{FEFF}; My personal camera notes\r\n"));
        assert!(rewritten.contains("fov_on_foot = 108 ; keep inline note\r\n"));
        assert!(rewritten.contains("fov_in_vehicle = default\r\n"));
        assert!(rewritten.contains("fov_third_person = 82\r\n"));
        assert!(rewritten.contains("fov_third_person_vehicle = 104\r\n"));
        assert!(rewritten.contains("warn_outdated_vise = false\r\n"));
        assert!(rewritten.contains("custom_user_key = 42\r\n"));

        // Removing boolean keys on hot-reload restores their true defaults.
        std::fs::write(&ini, "fov_on_foot = 100\n").unwrap();
        assert!(load_native_ini(&ini));
        assert!(WARN_OUTDATED_VISE.load(Ordering::Relaxed));
        assert!(CHECK_UPDATES.load(Ordering::Relaxed));
        assert!(PAUSE_MENU.load(Ordering::Relaxed));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transient_read_failure_or_truncated_settings_preserves_active_fov() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("transient_fail");
        let missing_native = dir.join("MissingNative.ini");
        let settings = dir.join("settings.ini");

        ON_FOOT.store(110, Ordering::Relaxed);
        IN_VEHICLE.store(96, Ordering::Relaxed);
        assert!(!load_native_ini(&missing_native));
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 110);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 96);

        // Empty truncated settings.ini during live reload is rejected without resetting native INI.
        std::fs::write(&settings, "").unwrap();
        assert!(load_settings_ini(&settings, false).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_ini_keys_respects_section_dividers_and_file_header() {
        let old = "; First-person horizontal FOV at 16:9.\n\
                   ; default = mod default (90 deg).\n\
                   ; --- Camera ---\n\
                   fov_in_vehicle = 95\n\
                   fov_third_person = default\n\
                   fov_third_person_vehicle = default\n\
                   unlock_fov_cap = false\n\
                   check_updates = true\n\
                   warn_outdated_vise = true\n\
                   pause_menu = true\n\
                   language = auto\n";
        let synced = sync_ini_keys(old, DEPRECATED_KEYS).expect("fov_on_foot should be inserted");
        assert_eq!(synced.added, vec!["fov_on_foot"]);
        let pos_hdr = synced.text.find("; --- Camera ---").unwrap();
        let pos_foot = synced.text.find("fov_on_foot = default").unwrap();
        let pos_veh = synced.text.find("fov_in_vehicle = 95").unwrap();
        assert!(
            pos_hdr < pos_foot && pos_foot < pos_veh,
            "fov_on_foot must stay below section divider, got:\n{}",
            synced.text
        );
    }

    #[test]
    fn unlock_fov_cap_extends_range_regardless_of_key_order() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("unlock_cap");
        let ini = dir.join("NativeFirstPerson.ini");
        // Values above 120 succeed when `unlock_fov_cap = true` appears after the FOV keys.
        std::fs::write(
            &ini,
            "fov_on_foot = 140\nfov_in_vehicle = 150\nfov_third_person = 135\nfov_third_person_vehicle = 138\nunlock_fov_cap = true\n",
        )
        .unwrap();
        assert!(load_native_ini(&ini));
        assert!(unlock_fov_cap_enabled());
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 140);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 150);
        assert_eq!(THIRD_PERSON.load(Ordering::Relaxed), 135);
        assert_eq!(THIRD_PERSON_VEHICLE.load(Ordering::Relaxed), 138);
        assert_eq!(parse_key("150"), Parsed::Degrees(150));
        assert_eq!(parse_key("151"), Parsed::Invalid);

        // Turning the toggle off clamps active slots back to 120.
        set_unlock_fov_cap(false);
        assert!(!unlock_fov_cap_enabled());
        assert_eq!(ON_FOOT.load(Ordering::Relaxed), 120);
        assert_eq!(IN_VEHICLE.load(Ordering::Relaxed), 120);
        assert_eq!(THIRD_PERSON.load(Ordering::Relaxed), 120);
        assert_eq!(THIRD_PERSON_VEHICLE.load(Ordering::Relaxed), 120);
        assert_eq!(parse_key("121"), Parsed::Invalid);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn third_person_vehicle_fov_falls_back_to_third_person_when_default() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        THIRD_PERSON.store(0, Ordering::Relaxed);
        THIRD_PERSON_VEHICLE.store(0, Ordering::Relaxed);
        assert_eq!(third_person_vehicle_horizontal_fov(), None);

        THIRD_PERSON.store(95, Ordering::Relaxed);
        assert_eq!(third_person_vehicle_horizontal_fov(), Some(95.0));

        THIRD_PERSON_VEHICLE.store(108, Ordering::Relaxed);
        assert_eq!(third_person_vehicle_horizontal_fov(), Some(108.0));
        assert_eq!(third_person_horizontal_fov(), Some(95.0));
    }

    #[test]
    fn debounced_ini_flush_waits_for_deadline_unless_forced() {
        assert!(!should_flush_debounced(false, 500, 100, false));
        assert!(!should_flush_debounced(false, 500, 100, true));
        assert!(!should_flush_debounced(true, 299, 300, false));
        assert!(should_flush_debounced(true, 300, 300, false));
        assert!(should_flush_debounced(true, 350, 300, false));
        assert!(should_flush_debounced(true, 0, 300, true));
    }

    #[test]
    fn readme_documents_every_example_ini_key() {
        let example = include_str!("../NativeFirstPerson.ini.example");
        let readme = include_str!("../README.md");
        let mut key_count = 0usize;
        for line in example.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if let Some((key, _)) = trimmed.split_once('=') {
                let key = key.trim();
                assert!(
                    readme.contains(key),
                    "NativeFirstPerson.ini.example key `{key}` is not documented in README.md"
                );
                key_count += 1;
            }
        }
        assert!(
            key_count >= 9,
            "expected at least 9 keys in NativeFirstPerson.ini.example, found {key_count}"
        );
    }

    #[test]
    fn language_key_round_trips_and_hot_reloads() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("language_roundtrip");
        let ini = dir.join("NativeFirstPerson.ini");
        std::fs::write(&ini, "fov_on_foot = 90\nlanguage = zh-tw\n").unwrap();
        assert!(load_native_ini(&ini));
        assert_eq!(lang::pinned(), Some(Lang::ZhTw));

        lang::set_pinned(Some(Lang::Ja));
        write_ini(&ini, 90, 90, 0, 0);
        let rewritten = std::fs::read_to_string(&ini).unwrap();
        assert!(rewritten.contains("language = ja"));

        std::fs::write(&ini, "fov_on_foot = 90\nlanguage = auto\n").unwrap();
        assert!(load_native_ini(&ini));
        assert_eq!(lang::pinned(), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn warn_outdated_vise_live_updates_atomic_and_persists_to_ini() {
        let _g = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = temp_dir("warn_vise_live");
        let ini = dir.join("NativeFirstPerson.ini");
        std::fs::write(
            &ini,
            "fov_on_foot = 95\ncheck_updates = true\nwarn_outdated_vise = true\n",
        )
        .unwrap();
        assert!(load_native_ini(&ini));
        assert!(warn_outdated_vise_enabled());

        let gen_before = CONFIG_GEN.load(Ordering::Acquire);
        set_warn_outdated_vise_live(false);
        assert!(!warn_outdated_vise_enabled());
        assert!(CONFIG_GEN.load(Ordering::Acquire) > gen_before);

        write_ini(&ini, 95, 0, 0, 0);
        let rewritten = std::fs::read_to_string(&ini).unwrap();
        assert!(rewritten.contains("warn_outdated_vise = false"));
        assert!(rewritten.contains("check_updates = true"));

        set_warn_outdated_vise_live(true);
        assert!(warn_outdated_vise_enabled());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
