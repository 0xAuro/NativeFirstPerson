//! First-person FOV: `NativeFirstPerson.ini` plus live F10 from `settings.ini` (`[picture]`).

use std::borrow::Cow;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};

use crate::log;

/// Title storage id (persistent local storage folder name).
const TITLE_STORAGE: &str = "7952987A";
const POLL_INTERVAL_MS: u64 = 250;

pub const FOV_MIN: u8 = 70;
pub const FOV_MAX: u8 = 120;
pub const DEFAULT_ON_FOOT: u8 = 90;
pub const DEFAULT_IN_VEHICLE: u8 = 90;
pub const BOBBING_MAX: u8 = 100;
/// Off by default while the effect is experimental.
pub const DEFAULT_BOBBING: u8 = 0;

struct WatchedFile {
    path: PathBuf,
    mtime: Option<SystemTime>,
}

static NATIVE_WATCH: Mutex<Option<WatchedFile>> = Mutex::new(None);
static SETTINGS_WATCH: Mutex<Option<WatchedFile>> = Mutex::new(None);
static ON_FOOT: AtomicU8 = AtomicU8::new(0);
static IN_VEHICLE: AtomicU8 = AtomicU8::new(0);
static THIRD_PERSON: AtomicU8 = AtomicU8::new(0);
static SETTINGS_FOV: AtomicU8 = AtomicU8::new(0);
static BOBBING: AtomicU8 = AtomicU8::new(DEFAULT_BOBBING);
static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
static WARN_OUTDATED_VISE: AtomicBool = AtomicBool::new(true);
static PAUSE_MENU: AtomicBool = AtomicBool::new(true);
static POLL_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_POLL_MS: AtomicU64 = AtomicU64::new(0);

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

/// Raw stored on-foot FOV (`0` = default 90°, otherwise `70..=120`).
pub fn on_foot_slot() -> u8 {
    ON_FOOT.load(Ordering::Relaxed)
}

/// Raw stored in-vehicle FOV (`0` = default 90°, otherwise `70..=120`).
pub fn in_vehicle_slot() -> u8 {
    IN_VEHICLE.load(Ordering::Relaxed)
}

/// Raw stored third-person FOV (`0` = keep game camera, otherwise `70..=120`).
pub fn third_person_slot() -> u8 {
    THIRD_PERSON.load(Ordering::Relaxed)
}

/// Head bobbing intensity (`0` = off, otherwise `1..=100` percent).
pub fn bobbing_intensity() -> u8 {
    BOBBING.load(Ordering::Relaxed)
}

/// Clamps to `0..=100`, stores and persists to `NativeFirstPerson.ini`.
pub fn set_bobbing_intensity(intensity: u8) {
    let mut guard = NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    BOBBING.store(intensity.min(BOBBING_MAX), Ordering::Relaxed);
    if let Some(watch) = guard.as_mut() {
        write_ini(
            &watch.path,
            ON_FOOT.load(Ordering::Relaxed),
            IN_VEHICLE.load(Ordering::Relaxed),
            THIRD_PERSON.load(Ordering::Relaxed),
        );
        watch.mtime = file_mtime(&watch.path);
    }
}

fn sanitize_slot(slot: u8) -> u8 {
    if slot == 0 {
        0
    } else {
        slot.clamp(FOV_MIN, FOV_MAX)
    }
}

/// Updates all FOV slots in memory and persists them to `NativeFirstPerson.ini`.
pub fn set_fov_slots(foot: u8, vehicle: u8, third_person: u8) {
    let f = sanitize_slot(foot);
    let v = sanitize_slot(vehicle);
    let tp = sanitize_slot(third_person);
    ON_FOOT.store(f, Ordering::Relaxed);
    IN_VEHICLE.store(v, Ordering::Relaxed);
    THIRD_PERSON.store(tp, Ordering::Relaxed);
    let mut guard = NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(watch) = guard.as_mut() {
        write_ini(&watch.path, f, v, tp);
        watch.mtime = file_mtime(&watch.path);
    }
}

/// Updates `check_updates` in memory and persists it to `NativeFirstPerson.ini`.
pub fn set_check_updates(enabled: bool) {
    CHECK_UPDATES.store(enabled, Ordering::Relaxed);
    let f = ON_FOOT.load(Ordering::Relaxed);
    let v = IN_VEHICLE.load(Ordering::Relaxed);
    let tp = THIRD_PERSON.load(Ordering::Relaxed);
    let mut guard = NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(watch) = guard.as_mut() {
        write_ini(&watch.path, f, v, tp);
        watch.mtime = file_mtime(&watch.path);
    }
}

pub fn native_ini_path_for_dir(module_dir: &Path) -> PathBuf {
    module_dir.join("NativeFirstPerson.ini")
}

fn ini_header() -> &'static str {
    "; First-person horizontal FOV at 16:9. Range 70-120; invalid values reset to 90.\n\
     ; default = mod default (90 deg).\n"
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
        "bobbing_intensity",
        "; Head bobbing intensity in percent (0-100, 0 = off). Experimental.\n\
bobbing_intensity = 0",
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

    let key_on_line = |raw: &str| -> Option<String> {
        let (k, _) = entry(raw)?;
        (!k.is_empty()).then(|| k.to_ascii_lowercase())
    };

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
        collapse_duplicate_blank_lines(&mut lines);
    }

    let mut added_keys = Vec::new();
    for (tmpl_idx, &(key, block)) in INI_TEMPLATE.iter().enumerate() {
        if lines.iter().any(|l| key_on_line(l).as_deref() == Some(key)) {
            continue;
        }

        let anchor_line = INI_TEMPLATE[tmpl_idx + 1..]
            .iter()
            .find_map(|(next_key, _)| {
                lines
                    .iter()
                    .position(|l| key_on_line(l).as_deref() == Some(*next_key))
            });

        let block_lines: Vec<String> = block.lines().map(str::to_string).collect();

        if let Some(mut insert_at) = anchor_line {
            while insert_at > 0 {
                let prev = lines[insert_at - 1].trim();
                if prev.starts_with(';') || prev.starts_with('#') {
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
        added: added_keys,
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

fn parse_key(value: &str) -> Parsed {
    if value.eq_ignore_ascii_case("default") {
        return Parsed::Default;
    }
    let token = value.split_whitespace().next().unwrap_or(value).trim();
    let f = match token.parse::<f32>() {
        Ok(v) if v.is_finite() => v,
        _ => return Parsed::Invalid,
    };
    let d = f.round() as i32;
    if (i32::from(FOV_MIN)..=i32::from(FOV_MAX)).contains(&d) {
        Parsed::Degrees(d as u8)
    } else {
        Parsed::Invalid
    }
}

/// Returns the intensity and whether the file needs rewriting (out of range or not a number).
fn parse_bobbing(value: &str) -> (u8, bool) {
    if value.eq_ignore_ascii_case("default") {
        return (DEFAULT_BOBBING, false);
    }
    let token = value.split_whitespace().next().unwrap_or(value);
    match token.parse::<f32>() {
        Ok(v) if v.is_finite() => {
            let rounded = v.round();
            let clamped = rounded.clamp(0.0, f32::from(BOBBING_MAX));
            (clamped as u8, clamped != rounded)
        }
        _ => (DEFAULT_BOBBING, true),
    }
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

fn write_ini(path: &Path, foot: u8, vehicle: u8, third_person: u8) {
    let f = format_slot(foot);
    let v = format_slot(vehicle);
    let tp = format_slot(third_person);
    let check = if CHECK_UPDATES.load(Ordering::Relaxed) {
        "true"
    } else {
        "false"
    };
    let warn_vise = if WARN_OUTDATED_VISE.load(Ordering::Relaxed) {
        "true"
    } else {
        "false"
    };
    let pause_menu = if PAUSE_MENU.load(Ordering::Relaxed) {
        "true"
    } else {
        "false"
    };
    let bobbing = BOBBING.load(Ordering::Relaxed);
    let body = format!(
        "{}fov_on_foot = {f}\nfov_in_vehicle = {v}\nfov_third_person = {tp}\n\n\
         ; Head bobbing intensity in percent (0-100, 0 = off). Experimental.\n\
         bobbing_intensity = {bobbing}\n\n\
         ; Check GitHub Releases once on startup and show an in-game alert if a newer version is available.\n\
         check_updates = {check}\n\n\
         ; Show an in-game warning on startup if the installed VISE version is below this release's minimum.\n\
         warn_outdated_vise = {warn_vise}\n\n\
         ; Show the \"Native First Person\" settings page inside the in-game Pause Menu (true/false).\n\
         pause_menu = {pause_menu}\n",
        ini_header()
    );
    let _ = std::fs::write(path, body);
}

fn load_native_ini(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut foot = Parsed::Default;
    let mut vehicle = Parsed::Default;
    let mut third_person = Parsed::Default;
    let mut invalid = false;
    let mut bobbing = DEFAULT_BOBBING;
    let mut invalid_bobbing = false;

    for line in text.trim_start_matches('\u{FEFF}').lines() {
        let Some((key, value)) = entry(line) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "fov_on_foot" => {
                foot = parse_key(value);
                if matches!(foot, Parsed::Invalid) {
                    invalid = true;
                    foot = Parsed::Degrees(DEFAULT_ON_FOOT);
                }
            }
            "fov_in_vehicle" => {
                vehicle = parse_key(value);
                if matches!(vehicle, Parsed::Invalid) {
                    invalid = true;
                    vehicle = Parsed::Degrees(DEFAULT_IN_VEHICLE);
                }
            }
            "fov_third_person" => {
                third_person = parse_key(value);
                if matches!(third_person, Parsed::Invalid) {
                    invalid = true;
                    third_person = Parsed::Default;
                }
            }
            "bobbing_intensity" => {
                (bobbing, invalid_bobbing) = parse_bobbing(value);
            }
            "check_updates" => {
                if let Some(enabled) = parse_bool(value) {
                    CHECK_UPDATES.store(enabled, Ordering::Relaxed);
                }
            }
            "warn_outdated_vise" => {
                if let Some(enabled) = parse_bool(value) {
                    WARN_OUTDATED_VISE.store(enabled, Ordering::Relaxed);
                }
            }
            "pause_menu" => {
                if let Some(enabled) = parse_bool(value) {
                    PAUSE_MENU.store(enabled, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }

    let foot_deg = match foot {
        Parsed::Default | Parsed::Invalid => 0,
        Parsed::Degrees(d) => d,
    };
    let veh_deg = match vehicle {
        Parsed::Default | Parsed::Invalid => 0,
        Parsed::Degrees(d) => d,
    };
    let tp_deg = match third_person {
        Parsed::Default | Parsed::Invalid => 0,
        Parsed::Degrees(d) => d,
    };

    ON_FOOT.store(foot_deg, Ordering::Relaxed);
    IN_VEHICLE.store(veh_deg, Ordering::Relaxed);
    THIRD_PERSON.store(tp_deg, Ordering::Relaxed);

    BOBBING.store(bobbing, Ordering::Relaxed);

    if invalid {
        log::line("NativeFirstPerson: invalid FOV in ini reset to default");
    }
    if invalid_bobbing {
        log::line("NativeFirstPerson: invalid bobbing_intensity in ini corrected");
    }
    if invalid || invalid_bobbing {
        write_ini(path, foot_deg, veh_deg, tp_deg);
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn reload_native_if_changed(force: bool) {
    let mut guard = NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(watch) = guard.as_mut() else {
        return;
    };
    let mtime = file_mtime(&watch.path);
    if !force && watch.mtime == mtime {
        return;
    }
    load_native_ini(&watch.path);
    watch.mtime = file_mtime(&watch.path);
}

fn resolve_settings_ini() -> Option<PathBuf> {
    let from_env = |dir: OsString| {
        let p = PathBuf::from(dir).join(TITLE_STORAGE).join("settings.ini");
        p.is_file().then_some(p)
    };
    if let Some(p) = std::env::var_os("LARP_DATA_DIR").and_then(from_env) {
        return Some(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for ancestor in dir.ancestors().take(8) {
                let candidate = ancestor
                    .join("gta-save")
                    .join(TITLE_STORAGE)
                    .join("settings.ini");
                if candidate.is_file() {
                    return Some(candidate);
                }
                let candidate = ancestor
                    .join("data")
                    .join(TITLE_STORAGE)
                    .join("settings.ini");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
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
    let mut guard = NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(watch) = guard.as_mut() else {
        return;
    };
    write_ini(
        &watch.path,
        foot,
        vehicle,
        THIRD_PERSON.load(Ordering::Relaxed),
    );
    ON_FOOT.store(foot, Ordering::Relaxed);
    IN_VEHICLE.store(vehicle, Ordering::Relaxed);
    watch.mtime = file_mtime(&watch.path);
}

fn load_settings_ini(path: &Path) -> Option<u8> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match parse_settings_fov(&text) {
        Parsed::Default => {
            SETTINGS_FOV.store(0, Ordering::Relaxed);
            Some(0)
        }
        Parsed::Degrees(d) => {
            SETTINGS_FOV.store(d, Ordering::Relaxed);
            Some(d)
        }
        Parsed::Invalid => {
            log::line("NativeFirstPerson: invalid first_person_fov in settings.ini ignored");
            SETTINGS_FOV.store(0, Ordering::Relaxed);
            None
        }
    }
}

fn reload_settings_if_changed(force: bool, apply_mirror: bool) {
    let path = {
        let mut guard = SETTINGS_WATCH.lock().unwrap_or_else(|e| e.into_inner());
        let Some(watch) = guard.as_mut() else {
            return;
        };
        let mtime = file_mtime(&watch.path);
        if !force && watch.mtime == mtime {
            return;
        }
        watch.mtime = mtime;
        watch.path.clone()
    };
    let before = SETTINGS_FOV.load(Ordering::Relaxed);
    let Some(after) = load_settings_ini(&path) else {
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

pub fn init(native_ini: PathBuf) {
    let created_native = !native_ini.exists();
    if created_native {
        write_ini(&native_ini, DEFAULT_ON_FOOT, DEFAULT_IN_VEHICLE, 0);
    } else if let Ok(existing) = std::fs::read_to_string(&native_ini) {
        if let Some(synced) = sync_ini_keys(&existing, DEPRECATED_KEYS) {
            if std::fs::write(&native_ini, synced.text).is_ok() {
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
    *NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(WatchedFile {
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
        *SETTINGS_WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(WatchedFile {
            path: settings,
            mtime: settings_mtime,
        });
        reload_settings_if_changed(true, settings_is_newer);
    } else {
        log::line(
            "NativeFirstPerson: settings.ini not found (F10 file sync off; env LARP_DATA_DIR)",
        );
    }

    let _ = POLL_EPOCH.get_or_init(Instant::now);
    LAST_POLL_MS.store(0, Ordering::Relaxed);

    log::line(&format!(
        "NativeFirstPerson: FOV native ini (foot={}, vehicle={}); settings={}",
        effective_slot(ON_FOOT.load(Ordering::Relaxed), DEFAULT_ON_FOOT),
        effective_slot(IN_VEHICLE.load(Ordering::Relaxed), DEFAULT_IN_VEHICLE),
        SETTINGS_FOV.load(Ordering::Relaxed)
    ));
}

fn should_poll_now() -> bool {
    let epoch = POLL_EPOCH.get_or_init(Instant::now);
    let now_ms = epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let last = LAST_POLL_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(last) < POLL_INTERVAL_MS {
        return false;
    }
    LAST_POLL_MS
        .compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
}

/// Called from the camera hook while in first-person (view mode 2).
/// Throttled (250 ms) hot-reload of `NativeFirstPerson.ini` and `settings.ini`.
pub fn poll_if_due() {
    if should_poll_now() {
        reload_native_if_changed(false);
        reload_settings_if_changed(false, true);
    }
}

pub fn horizontal_fov(in_vehicle: bool) -> f32 {
    poll_if_due();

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
pub fn third_person_horizontal_fov() -> Option<f32> {
    poll_if_due();
    let stored = THIRD_PERSON.load(Ordering::Relaxed);
    (stored != 0).then(|| f32::from(stored))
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
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
                "bobbing_intensity",
                "warn_outdated_vise"
            ]
        );
        let pos_foot = updated.find("fov_on_foot = 105").unwrap();
        let pos_veh = updated.find("fov_in_vehicle = default").unwrap();
        let pos_tp = updated.find("fov_third_person = default").unwrap();
        let pos_chk = updated.find("check_updates = false").unwrap();
        let pos_warn = updated.find("warn_outdated_vise = true").unwrap();
        let pos_pm = updated.find("pause_menu = false").unwrap();
        assert!(updated.starts_with("; custom comment\nfov_on_foot = 105\n"));
        assert!(
            pos_foot < pos_veh
                && pos_veh < pos_tp
                && pos_tp < pos_chk
                && pos_chk < pos_warn
                && pos_warn < pos_pm
        );
        assert!(!updated.contains("\n\n\n"));
        assert!(append_missing_keys(&updated).is_none());
    }

    #[test]
    fn append_missing_keys_handles_bom_case_insensitivity_crlf_and_trailing_blank_lines() {
        let old = "\u{FEFF}FOV_On_Foot = 100\r\nFov_In_Vehicle = 95\r\nFov_Third_Person = default\r\nBobbing_Intensity = 10\r\nCheck_Updates = false\r\nWarn_Outdated_Vise = false\r\n\r\n\r\n";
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
        let old = "; Header comment\nfov_on_foot = 90\nfov_in_vehicle = 95\nfov_third_person = default\nbobbing_intensity = 0\ncheck_updates = true\nwarn_outdated_vise = true\npause_menu = true\n\n; --- Legacy ---\n; Retired option comment\nlegacy_option = true\n\n; Keep my note\ncustom_note = keep\n";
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
    fn parse_bobbing_clamps_to_0_to_100() {
        assert_eq!(parse_bobbing("0"), (0, false));
        assert_eq!(parse_bobbing("50"), (50, false));
        assert_eq!(parse_bobbing("100"), (100, false));
        assert_eq!(parse_bobbing("default"), (DEFAULT_BOBBING, false));
        assert_eq!(parse_bobbing("150"), (100, true));
        assert_eq!(parse_bobbing("-5"), (0, true));
        assert_eq!(parse_bobbing("abc"), (DEFAULT_BOBBING, true));
        assert_eq!(parse_bobbing("NaN"), (DEFAULT_BOBBING, true));
    }

    #[test]
    fn bobbing_intensity_loads_persists_and_survives_other_writes() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = temp_dir("bobbing");
        let ini = dir.join("NativeFirstPerson.ini");
        std::fs::write(&ini, "bobbing_intensity = 250\n").unwrap();

        load_native_ini(&ini);
        assert_eq!(bobbing_intensity(), 100);
        let text = std::fs::read_to_string(&ini).unwrap();
        assert!(text.contains("bobbing_intensity = 100"));

        *NATIVE_WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(WatchedFile {
            path: ini.clone(),
            mtime: file_mtime(&ini),
        });
        set_bobbing_intensity(35);
        set_fov_slots(100, 95, 0);
        let text = std::fs::read_to_string(&ini).unwrap();
        assert!(text.contains("bobbing_intensity = 35"));
        assert!(text.contains("fov_on_foot = 100"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
