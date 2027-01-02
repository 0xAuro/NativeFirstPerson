//! Supported languages and automatic detection via the game's localization state.
//!
//! The game exposes its active language through `LOCALIZATION::GET_CURRENT_LANGUAGE`,
//! which returns the RAGE `joaat32` hash of the language code (e.g. `joaat("ru")` =
//! `0xCF07_9985`), or a legacy small integer id on older/other hosts. A fallback is
//! also read from `vise-menu-settings.json` when present, and players can pin a
//! specific language in `NativeFirstPerson.ini` (`language = auto`).

use std::sync::atomic::{AtomicU8, Ordering};

/// Native hash of `LOCALIZATION::GET_CURRENT_LANGUAGE` in build 1.0.2.1.
pub const GET_CURRENT_LANGUAGE_HASH: u64 = 0x397C_A033_246E_825A;

/// Sentinel stored when no language has been detected or pinned.
const UNKNOWN: u8 = u8::MAX;

/// Languages supported by the native VISE Settings page, matching the shipped game set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lang {
    En = 0,
    Fr = 1,
    De = 2,
    It = 3,
    Es = 4,
    Pt = 5,
    Pl = 6,
    Ru = 7,
    Ko = 8,
    Ja = 9,
    Zh = 10,
    Tr = 11,
    ZhTw = 12,
}

impl Lang {
    /// Short code persisted in `NativeFirstPerson.ini` and written to logs.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::De => "de",
            Self::It => "it",
            Self::Es => "es",
            Self::Pt => "pt",
            Self::Pl => "pl",
            Self::Ru => "ru",
            Self::Ko => "ko",
            Self::Ja => "ja",
            Self::Zh => "zh",
            Self::Tr => "tr",
            Self::ZhTw => "zh-tw",
        }
    }

    /// Compact atomic discriminant.
    pub const fn index(self) -> u8 {
        self as u8
    }

    const fn from_index(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::En),
            1 => Some(Self::Fr),
            2 => Some(Self::De),
            3 => Some(Self::It),
            4 => Some(Self::Es),
            5 => Some(Self::Pt),
            6 => Some(Self::Pl),
            7 => Some(Self::Ru),
            8 => Some(Self::Ko),
            9 => Some(Self::Ja),
            10 => Some(Self::Zh),
            11 => Some(Self::Tr),
            12 => Some(Self::ZhTw),
            _ => None,
        }
    }

    /// Parses a short code (`ru`), locale (`zh-tw`, `pt-br`), or English name (`russian`)
    /// from `NativeFirstPerson.ini` or `vise-menu-settings.json`. `"auto"` or empty returns `None`.
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw.trim().to_ascii_lowercase();
        if token.is_empty() || token == "auto" {
            return None;
        }
        LANG_CODES
            .iter()
            .find_map(|(lang, codes)| codes.iter().any(|code| *code == token).then_some(*lang))
    }
}

/// RAGE `joaat32` over the lowercased ASCII bytes of `text`.
///
/// `LOCALIZATION::GET_CURRENT_LANGUAGE` returns `joaat("ru") == 0xCF07_9985` on a Russian client.
pub fn joaat(text: &str) -> u32 {
    let mut hash: u32 = 0;
    for byte in text.bytes() {
        hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash = hash.wrapping_add(hash << 15);
    hash
}

const LANG_CODES: [(Lang, &[&str]); 13] = [
    (
        Lang::En,
        &[
            "en", "en-us", "en-gb", "en_us", "en_gb", "american", "english",
        ],
    ),
    (Lang::Fr, &["fr", "fr-fr", "fr_fr", "french"]),
    (Lang::De, &["de", "de-de", "de_de", "german"]),
    (Lang::It, &["it", "it-it", "it_it", "italian"]),
    (
        Lang::Es,
        &[
            "es", "es-es", "es_es", "es-mx", "es_mx", "es-419", "mx", "mex", "spanish", "mexican",
        ],
    ),
    (
        Lang::Pt,
        &[
            "pt",
            "pt-br",
            "pt_br",
            "pt-pt",
            "br",
            "portuguese",
            "brazilian",
        ],
    ),
    (Lang::Pl, &["pl", "pl-pl", "pl_pl", "polish"]),
    (Lang::Ru, &["ru", "ru-ru", "ru_ru", "russian"]),
    (Lang::Ko, &["ko", "ko-kr", "ko_kr", "kr", "korean"]),
    (Lang::Ja, &["ja", "ja-jp", "ja_jp", "jp", "japanese"]),
    (
        Lang::Zh,
        &[
            "zh",
            "zh-cn",
            "zh_cn",
            "zh-hans",
            "chs",
            "cn",
            "chinese",
            "chinesesimp",
        ],
    ),
    (
        Lang::ZhTw,
        &[
            "zh-tw",
            "zh_tw",
            "zh-hant",
            "zh-hk",
            "zh_hk",
            "cht",
            "tw",
            "hk",
            "chinesetrad",
        ],
    ),
    (Lang::Tr, &["tr", "tr-tr", "tr_tr", "turkish"]),
];

/// Legacy small language ids kept as fallback for hosts that return them directly.
const LEGACY_RAGE_LANG_IDS: [Lang; 13] = [
    Lang::En,
    Lang::Fr,
    Lang::De,
    Lang::It,
    Lang::Es,
    Lang::Pt,
    Lang::Pl,
    Lang::Ru,
    Lang::Ko,
    Lang::ZhTw,
    Lang::Ja,
    Lang::Es,
    Lang::Zh,
];

/// Maps the raw `u32` returned by `LOCALIZATION::GET_CURRENT_LANGUAGE` to a [`Lang`].
pub fn from_native_id(raw: u32) -> Option<Lang> {
    if raw < LEGACY_RAGE_LANG_IDS.len() as u32 {
        return Some(LEGACY_RAGE_LANG_IDS[raw as usize]);
    }
    LANG_CODES
        .iter()
        .find_map(|(lang, codes)| codes.iter().any(|code| raw == joaat(code)).then_some(*lang))
}

static DETECTED: AtomicU8 = AtomicU8::new(UNKNOWN);
static HOST_FALLBACK: AtomicU8 = AtomicU8::new(UNKNOWN);
static PINNED: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Records the language reported by `LOCALIZATION::GET_CURRENT_LANGUAGE`.
pub fn set_detected(lang: Lang) {
    DETECTED.store(lang.index(), Ordering::Release);
}

/// Records the language read from `vise-menu-settings.json` as a fallback before native detection.
pub fn set_host_fallback(lang: Option<Lang>) {
    HOST_FALLBACK.store(lang.map_or(UNKNOWN, Lang::index), Ordering::Release);
}

/// Returns the VISE menu fallback language, if set.
pub fn host_fallback() -> Option<Lang> {
    Lang::from_index(HOST_FALLBACK.load(Ordering::Acquire))
}

/// Sets the pinned language from `NativeFirstPerson.ini` (`None` = `auto`).
pub fn set_pinned(lang: Option<Lang>) {
    PINNED.store(lang.map_or(UNKNOWN, Lang::index), Ordering::Release);
}

/// Returns the currently pinned language, if any.
pub fn pinned() -> Option<Lang> {
    Lang::from_index(PINNED.load(Ordering::Acquire))
}

/// Returns the last language reported by the game native, if any.
pub fn detected() -> Option<Lang> {
    Lang::from_index(DETECTED.load(Ordering::Acquire))
}

/// Precedence: pinned INI language > game native language > VISE menu fallback > English.
pub const fn resolve(
    pinned: Option<Lang>,
    detected: Option<Lang>,
    host_fallback: Option<Lang>,
) -> Lang {
    if let Some(lang) = pinned {
        lang
    } else if let Some(lang) = detected {
        lang
    } else if let Some(lang) = host_fallback {
        lang
    } else {
        Lang::En
    }
}

/// Returns the active language for the native VISE Settings page.
pub fn current() -> Lang {
    resolve(pinned(), detected(), host_fallback())
}

fn skip_json_ws(bytes: &[u8], i: &mut usize) {
    while let Some(&b) = bytes.get(*i) {
        if b.is_ascii_whitespace() {
            *i += 1;
        } else {
            break;
        }
    }
}

fn read_json_string(bytes: &[u8], i: &mut usize) -> Option<String> {
    if bytes.get(*i).copied() != Some(b'"') {
        return None;
    }
    *i += 1;
    let mut out = Vec::new();
    while let Some(&b) = bytes.get(*i) {
        *i += 1;
        if b == b'\\' {
            let esc = *bytes.get(*i)?;
            *i += 1;
            match esc {
                b'"' => out.push(b'"'),
                b'\\' => out.push(b'\\'),
                b'/' => out.push(b'/'),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                other => out.push(other),
            }
        } else if b == b'"' {
            return String::from_utf8(out).ok();
        } else {
            out.push(b);
        }
    }
    None
}

/// Brace-depth-aware extractor for `"ui": { "language": "..." }` or top-level `"language"` in
/// `vise-menu-settings.json`, supporting both pretty-printed and minified JSON.
pub fn parse_vise_menu_language(json: &str) -> Option<Lang> {
    let bytes = json.trim_start_matches('\u{FEFF}').as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut expect_ui_object = false;
    let mut in_ui_object = false;
    let mut ui_lang: Option<String> = None;
    let mut top_lang: Option<String> = None;

    while i < bytes.len() {
        skip_json_ws(bytes, &mut i);
        let Some(&b) = bytes.get(i) else {
            break;
        };
        match b {
            b'{' => {
                depth += 1;
                if depth == 2 && expect_ui_object {
                    in_ui_object = true;
                }
                expect_ui_object = false;
                i += 1;
            }
            b'}' => {
                if depth == 2 {
                    in_ui_object = false;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let s = read_json_string(bytes, &mut i)?;
                skip_json_ws(bytes, &mut i);
                if bytes.get(i).copied() == Some(b':') {
                    i += 1;
                    skip_json_ws(bytes, &mut i);
                    if depth == 1 && s == "ui" && bytes.get(i).copied() == Some(b'{') {
                        expect_ui_object = true;
                    } else if depth == 1 && s == "language" && bytes.get(i).copied() == Some(b'"') {
                        top_lang = read_json_string(bytes, &mut i);
                    } else if depth == 2
                        && in_ui_object
                        && s == "language"
                        && bytes.get(i).copied() == Some(b'"')
                    {
                        ui_lang = read_json_string(bytes, &mut i);
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    ui_lang.or(top_lang).and_then(|raw| Lang::parse(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ids_map_onto_languages() {
        assert_eq!(joaat("ru"), 0xCF07_9985);
        assert_eq!(from_native_id(0xCF07_9985), Some(Lang::Ru));
        assert_eq!(from_native_id(7), Some(Lang::Ru));
        assert_eq!(from_native_id(0), Some(Lang::En));
        assert_eq!(from_native_id(joaat("es")), Some(Lang::Es));
        assert_eq!(from_native_id(joaat("zh-cn")), Some(Lang::Zh));
        assert_eq!(from_native_id(joaat("zh-tw")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(joaat("zh-hant")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(joaat("chinesetrad")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(9), Some(Lang::ZhTw));
        assert_eq!(from_native_id(12), Some(Lang::Zh));
        assert_eq!(from_native_id(joaat("pt-br")), Some(Lang::Pt));
        assert_eq!(from_native_id(joaat("turkish")), Some(Lang::Tr));
        assert_eq!(from_native_id(0xFFFF_FFFF), None);
    }

    #[test]
    fn config_codes_parse_and_auto_clears_pin() {
        assert_eq!(Lang::parse("ru"), Some(Lang::Ru));
        assert_eq!(Lang::parse(" ru-RU "), Some(Lang::Ru));
        assert_eq!(Lang::parse("russian"), Some(Lang::Ru));
        assert_eq!(Lang::parse("zh-tw"), Some(Lang::ZhTw));
        assert_eq!(Lang::parse("cht"), Some(Lang::ZhTw));
        assert_eq!(Lang::parse("zh-cn"), Some(Lang::Zh));
        assert_eq!(Lang::parse("auto"), None);
        assert_eq!(Lang::parse(""), None);
        assert_eq!(Lang::parse("klingon"), None);
    }

    #[test]
    fn pinned_language_wins_over_detection_and_host_fallback() {
        assert_eq!(resolve(None, Some(Lang::De), Some(Lang::Zh)), Lang::De);
        assert_eq!(
            resolve(Some(Lang::Ru), Some(Lang::De), Some(Lang::Zh)),
            Lang::Ru
        );
        assert_eq!(resolve(Some(Lang::Ru), None, Some(Lang::Zh)), Lang::Ru);
        assert_eq!(resolve(None, None, Some(Lang::Zh)), Lang::Zh);
        assert_eq!(resolve(None, None, Some(Lang::ZhTw)), Lang::ZhTw);
        assert_eq!(resolve(None, None, None), Lang::En);
    }

    #[test]
    fn parses_vise_menu_settings_json_language() {
        let pretty =
            "{\n  \"ui\": {\n    \"theme\": \"dark\",\n    \"language\": \"zh-tw\"\n  }\n}";
        assert_eq!(parse_vise_menu_language(pretty), Some(Lang::ZhTw));

        let minified = "\u{FEFF}{\"language\":\"fr\",\"ui\":{\"language\":\"ja\"}}";
        assert_eq!(parse_vise_menu_language(minified), Some(Lang::Ja));

        let top_only = "{\"language\":\"pt-br\"}";
        assert_eq!(parse_vise_menu_language(top_only), Some(Lang::Pt));

        let nested_other = "{\"other\":{\"language\":\"de\"}}";
        assert_eq!(parse_vise_menu_language(nested_other), None);

        let auto_lang = "{\"ui\":{\"language\":\"auto\"}}";
        assert_eq!(parse_vise_menu_language(auto_lang), None);
    }
}
