//! First-person FOV: `NativeFirstPerson.ini` plus live F10 from `settings.ini` (`[picture]`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::SystemTime;

use crate::log;

/// Title storage id (persistent local storage folder name).
const TITLE_STORAGE: &str = "7952987A";

pub const FOV_MIN: u8 = 80;
pub const FOV_MAX: u8 = 120;
pub const DEFAULT_ON_FOOT: u8 = 90;
pub const DEFAULT_IN_VEHICLE: u8 = 90;

static INI_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static INI_MTIME: Mutex<Option<SystemTime>> = Mutex::new(None);
static ON_FOOT: AtomicU8 = AtomicU8::new(0);
static IN_VEHICLE: AtomicU8 = AtomicU8::new(0);

static SETTINGS_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static SETTINGS_MTIME: Mutex<Option<SystemTime>> = Mutex::new(None);
/// Whole degrees from `settings.ini` `first_person_fov`; 0 means default / use native ini split.
static SETTINGS_FOV: AtomicU8 = AtomicU8::new(0);

pub fn native_ini_path_for_dir(module_dir: &Path) -> PathBuf {
    module_dir.join("NativeFirstPerson.ini")
}

fn ini_header() -> &'static str {
    "; First-person horizontal FOV at 16:9. Range 80–120; invalid values reset to 90.\n\
     ; default = mod default (90°).\n"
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
        Ok(v) => v,
        Err(_) => return Parsed::Invalid,
    };
    let d = f.round() as i32;
    if (70..=120).contains(&d) {
        Parsed::Degrees(clamp_fov(d as u8))
    } else {
        Parsed::Invalid
    }
}

fn clamp_fov(degrees: u8) -> u8 {
    degrees.clamp(FOV_MIN, FOV_MAX)
}

fn effective_slot(stored: u8, default: u8) -> u8 {
    if stored == 0 {
        default
    } else {
        stored
    }
}

fn write_ini(path: &Path, foot: u8, vehicle: u8) {
    let body = format!(
        "{}fov_on_foot = {foot}\nfov_in_vehicle = {vehicle}\n",
        ini_header()
    );
    let _ = std::fs::write(path, body);
}

fn load_native_ini(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut foot = Parsed::Default;
    let mut vehicle = Parsed::Default;
    let mut invalid = false;

    for line in text.lines() {
        let Some((key, value)) = entry(line) else {
            continue;
        };
        match key {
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
            _ => {}
        }
    }

    let foot_deg = match foot {
        Parsed::Default => 0,
        Parsed::Degrees(d) => d,
        Parsed::Invalid => 0,
    };
    let veh_deg = match vehicle {
        Parsed::Default => 0,
        Parsed::Degrees(d) => d,
        Parsed::Invalid => 0,
    };

    ON_FOOT.store(foot_deg, Ordering::Relaxed);
    IN_VEHICLE.store(veh_deg, Ordering::Relaxed);

    if invalid {
        log::line("NativeFirstPerson: invalid FOV in ini reset to 90");
        let f = if foot_deg == 0 {
            DEFAULT_ON_FOOT
        } else {
            foot_deg
        };
        let v = if veh_deg == 0 {
            DEFAULT_IN_VEHICLE
        } else {
            veh_deg
        };
        write_ini(path, f, v);
    }
}

fn reload_native_if_changed(force: bool) {
    let path = INI_PATH.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(path) = path else {
        return;
    };
    let mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if !force {
        let same = {
            let g = INI_MTIME.lock().unwrap_or_else(|e| e.into_inner());
            g.as_ref().zip(mtime.as_ref()).is_some_and(|(a, b)| a == b)
        };
        if same {
            return;
        }
    }
    load_native_ini(&path);
    if let Some(t) = mtime {
        *INI_MTIME.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
    }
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
        if key == "first_person_fov" && (in_picture || !text.contains("[picture]")) {
            last = parse_key(value);
        }
    }
    last
}

fn mirror_settings_to_native(degrees: u8) {
    let path = INI_PATH.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(path) = path else {
        return;
    };
    write_ini(&path, degrees, degrees);
    ON_FOOT.store(degrees, Ordering::Relaxed);
    IN_VEHICLE.store(degrees, Ordering::Relaxed);
    if let Ok(m) = std::fs::metadata(&path) {
        if let Ok(t) = m.modified() {
            *INI_MTIME.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
        }
    }
}

fn load_settings_ini(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match parse_settings_fov(&text) {
        Parsed::Default => SETTINGS_FOV.store(0, Ordering::Relaxed),
        Parsed::Degrees(d) => {
            SETTINGS_FOV.store(d, Ordering::Relaxed);
            mirror_settings_to_native(d);
        }
        Parsed::Invalid => {
            log::line("NativeFirstPerson: invalid first_person_fov in settings.ini ignored");
            SETTINGS_FOV.store(0, Ordering::Relaxed);
        }
    }
}

fn reload_settings_if_changed(force: bool) {
    let path = SETTINGS_PATH.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(path) = path else {
        return;
    };
    let mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if !force {
        let same = {
            let g = SETTINGS_MTIME.lock().unwrap_or_else(|e| e.into_inner());
            g.as_ref().zip(mtime.as_ref()).is_some_and(|(a, b)| a == b)
        };
        if same {
            return;
        }
    }
    let before = SETTINGS_FOV.load(Ordering::Relaxed);
    load_settings_ini(&path);
    if let Some(t) = mtime {
        *SETTINGS_MTIME.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
    }
    let after = SETTINGS_FOV.load(Ordering::Relaxed);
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
    if !native_ini.exists() {
        write_ini(&native_ini, DEFAULT_ON_FOOT, DEFAULT_IN_VEHICLE);
    }
    *INI_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(native_ini);
    reload_native_if_changed(true);

    if let Some(settings) = resolve_settings_ini() {
        log::line(&format!(
            "NativeFirstPerson: F10 settings at {}",
            settings.display()
        ));
        *SETTINGS_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings.clone());
        reload_settings_if_changed(true);
    } else {
        log::line("NativeFirstPerson: settings.ini not found (F10 file sync off; env LARP_DATA_DIR)");
    }

    log::line(&format!(
        "NativeFirstPerson: FOV native ini (foot={}, vehicle={}); settings={}",
        effective_slot(ON_FOOT.load(Ordering::Relaxed), DEFAULT_ON_FOOT),
        effective_slot(IN_VEHICLE.load(Ordering::Relaxed), DEFAULT_IN_VEHICLE),
        SETTINGS_FOV.load(Ordering::Relaxed)
    ));
}

/// Called from the camera hook while in first-person (view mode 2).
pub fn horizontal_fov(in_vehicle: bool) -> f32 {
    reload_native_if_changed(false);
    reload_settings_if_changed(false);

    let settings = SETTINGS_FOV.load(Ordering::Relaxed);
    if settings != 0 {
        return f32::from(settings);
    }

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