//! Lightweight background update check via GitHub Releases redirect (`HEAD /releases/latest`).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use crate::log;

const REPO_HOST: &str = "github.com";
const LATEST_RELEASE_PATH: &str = "/0xAuro/NativeFirstPerson/releases/latest";
const TIMEOUT_MS: i32 = 3000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    pub current: String,
    pub latest: String,
}

impl UpdateNotice {
    pub fn hint_title(&self) -> &'static str {
        "NativeFirstPerson Update"
    }

    pub fn hint_body(&self) -> String {
        format!(
            "v{} is available (installed: v{}). Download the latest release on GitHub.",
            self.latest, self.current
        )
    }
}

static PENDING: Mutex<Option<UpdateNotice>> = Mutex::new(None);
static HAS_PENDING: AtomicBool = AtomicBool::new(false);

pub fn has_pending() -> bool {
    HAS_PENDING.load(Ordering::Acquire)
}

pub fn peek_pending() -> Option<UpdateNotice> {
    if !has_pending() {
        return None;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn clear_pending() {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    HAS_PENDING.store(false, Ordering::Release);
}

fn set_pending(notice: UpdateNotice) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(notice);
    HAS_PENDING.store(true, Ordering::Release);
}

/// Parses `vX.Y.Z` or `X.Y.Z` (ignoring optional `-prerelease`/`+build` suffixes).
pub(crate) fn parse_semver(version: &str) -> Option<(u32, u32, u32)> {
    let trimmed = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Extracts the release tag (without leading `v`) from a GitHub `/releases/tag/<tag>` URL.
pub(crate) fn version_from_redirect_location(location: &str) -> Option<String> {
    const MARKER: &str = "/releases/tag/";
    let idx = location.find(MARKER)?;
    let rest = &location[idx + MARKER.len()..];
    let raw_tag = rest.split(['?', '#', '/']).next()?.trim();
    let (maj, min, pat) = parse_semver(raw_tag)?;
    Some(format!("{maj}.{min}.{pat}"))
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_latest_redirect_location() -> Option<String> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_LOCATION,
    };

    let agent = wide_nul(concat!("NativeFirstPerson/", env!("CARGO_PKG_VERSION")));
    let mut session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        session = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return None;
    }
    let _session = WinHttpHandle(session);

    unsafe {
        WinHttpSetTimeouts(session, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
    }

    let host = wide_nul(REPO_HOST);
    let conn = unsafe { WinHttpConnect(session, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) };
    if conn.is_null() {
        return None;
    }
    let _conn = WinHttpHandle(conn);

    let verb = wide_nul("HEAD");
    let path = wide_nul(LATEST_RELEASE_PATH);
    let req = unsafe {
        WinHttpOpenRequest(
            conn,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        return None;
    }
    let _req = WinHttpHandle(req);

    // Disable redirects so we read the 302 Location header directly (no JSON / API rate limit).
    let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
    if unsafe {
        WinHttpSetOption(
            req,
            WINHTTP_OPTION_DISABLE_FEATURE,
            std::ptr::addr_of!(disable_redirects).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        )
    } == 0
    {
        return None;
    }

    if unsafe { WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) } == 0 {
        return None;
    }
    if unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) } == 0 {
        return None;
    }

    let mut buf = [0u16; 512];
    let mut bytes = (buf.len() * std::mem::size_of::<u16>()) as u32;
    if unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            buf.as_mut_ptr().cast::<c_void>(),
            &mut bytes,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return None;
    }
    let chars = (bytes as usize) / std::mem::size_of::<u16>();
    Some(String::from_utf16_lossy(&buf[..chars.min(buf.len())]))
}

/// Spawns a single non-blocking background update check if enabled in `NativeFirstPerson.ini`.
pub fn start_async_if_enabled() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if !crate::fov_sync::check_updates_enabled() {
            log::line("NativeFirstPerson: update check disabled in NativeFirstPerson.ini");
            return;
        }
        let _ = std::thread::Builder::new()
            .name("NativeFirstPerson-Update".into())
            .spawn(|| {
                let current = env!("CARGO_PKG_VERSION");
                let Some(location) = fetch_latest_redirect_location() else {
                    log::line("NativeFirstPerson: update check skipped (offline or unavailable)");
                    return;
                };
                let Some(latest) = version_from_redirect_location(&location) else {
                    log::line("NativeFirstPerson: update check returned no release tag");
                    return;
                };
                if is_newer(&latest, current) {
                    log::line(&format!(
                        "NativeFirstPerson: update available: v{latest} (installed: v{current})"
                    ));
                    set_pending(UpdateNotice {
                        current: current.to_string(),
                        latest,
                    });
                } else {
                    log::line(&format!(
                        "NativeFirstPerson: up to date (v{current}, latest v{latest})"
                    ));
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("0.1.1"), Some((0, 1, 1)));
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_semver("1.2"), None);
        assert_eq!(parse_semver("1.2.3.4"), None);
        assert_eq!(parse_semver("abc"), None);

        assert!(is_newer("0.1.2", "0.1.1"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
    }

    #[test]
    fn extracts_version_from_github_release_redirect() {
        assert_eq!(
            version_from_redirect_location(
                "https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.2.0"
            ),
            Some("0.2.0".to_string())
        );
        assert_eq!(
            version_from_redirect_location(
                "https://github.com/0xAuro/NativeFirstPerson/releases/tag/v1.0.0?foo=bar"
            ),
            Some("1.0.0".to_string())
        );
        assert_eq!(
            version_from_redirect_location("https://github.com/0xAuro/NativeFirstPerson/releases"),
            None
        );
    }

    #[test]
    fn notice_hint_text_fits_vise_255_byte_limit() {
        let notice = UpdateNotice {
            current: "0.1.1".to_string(),
            latest: "0.2.0".to_string(),
        };
        assert!(notice.hint_title().len() <= 255);
        assert!(notice.hint_body().len() <= 255);
        assert!(notice.hint_body().contains("v0.2.0"));
        assert!(notice.hint_body().contains("v0.1.1"));
    }
}
