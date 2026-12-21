//! One-time in-game feature alerts tracked under `<plugins_dir>/NativeSeries/NativeFirstPerson/seen_features.txt`.
//!
//! Keeps seen-feature state outside `NativeFirstPerson.ini` so `.asi`-only upgrades still show
//! one-time announcements without cluttering user config files. To announce a new feature
//! in a future release, append a single [`FeatureAnnouncement`] entry to [`FEATURES`].

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::log;
use crate::update_check::UpdateNotice;

/// Maximum number of unseen feature alerts shown to a returning user who skipped several releases.
/// Older unseen entries beyond this cap are silently marked as seen.
pub const MAX_UNSEEN_ALERTS: usize = 2;

/// Declarative definition of a one-time feature announcement.
#[derive(Clone, Copy)]
pub struct FeatureAnnouncement {
    /// Stable ID persisted to `seen_features.txt` once shown.
    pub id: &'static str,
    /// Toast header title.
    pub title: &'static str,
    /// Primary toast body line.
    pub line1: &'static str,
    /// Secondary toast sub-line.
    pub line2: &'static str,
    /// Returns `true` when this announcement applies to the current configuration.
    pub is_applicable: fn() -> bool,
}

/// Ordered registry of one-time feature announcements. Unseen applicable entries are queued
/// FIFO on startup and shown one at a time.
pub const FEATURES: &[FeatureAnnouncement] = &[];

struct PendingQueue {
    path: PathBuf,
    entries: VecDeque<&'static FeatureAnnouncement>,
}

static HAS_PENDING: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<PendingQueue>> = Mutex::new(None);

/// Returns `<plugin_dir>/NativeSeries/NativeFirstPerson/seen_features.txt`.
pub fn state_path(plugin_dir: &Path) -> PathBuf {
    plugin_dir
        .join("NativeSeries")
        .join("NativeFirstPerson")
        .join("seen_features.txt")
}

/// Returns `true` if `feature_id` is already recorded in `path`.
pub fn is_seen(path: &Path, feature_id: &str) -> bool {
    let Ok(contents) = fs::read_to_string(path) else {
        return false;
    };
    contents
        .trim_start_matches('\u{FEFF}')
        .lines()
        .any(|line| line.trim() == feature_id)
}

/// Persists `feature_id` into `path` (creating parent directories as needed).
pub fn record_seen(path: &Path, feature_id: &str) -> std::io::Result<()> {
    if is_seen(path, feature_id) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{feature_id}")?;
    Ok(())
}

fn collect_unseen(
    path: &Path,
    features: &'static [FeatureAnnouncement],
) -> VecDeque<&'static FeatureAnnouncement> {
    let mut queue = VecDeque::new();
    for feat in features {
        if !(feat.is_applicable)() {
            continue;
        }
        if is_seen(path, feat.id) {
            continue;
        }
        queue.push_back(feat);
    }
    queue
}

fn prepare_queue(
    path: &Path,
    features: &'static [FeatureAnnouncement],
    ini_was_missing: bool,
) -> VecDeque<&'static FeatureAnnouncement> {
    if ini_was_missing && !path.exists() {
        for feat in features {
            let _ = record_seen(path, feat.id);
        }
        return VecDeque::new();
    }

    let mut queue = collect_unseen(path, features);
    while queue.len() > MAX_UNSEEN_ALERTS {
        if let Some(older) = queue.pop_front() {
            let _ = record_seen(path, older.id);
        }
    }
    queue
}

/// Queues unseen, applicable feature announcements from [`FEATURES`], seeding a silent baseline
/// on fresh installs and capping returning-user backlogs at [`MAX_UNSEEN_ALERTS`].
pub fn init(plugin_dir: Option<&Path>, ini_was_missing: bool) {
    let Some(dir) = plugin_dir else {
        return;
    };
    let path = state_path(dir);
    let entries = prepare_queue(&path, FEATURES, ini_was_missing);
    if entries.is_empty() {
        return;
    }
    let ids: Vec<&str> = entries.iter().map(|f| f.id).collect();
    log::line(&format!(
        "NativeFirstPerson: queued {} one-time feature alert(s): {}",
        ids.len(),
        ids.join(", ")
    ));
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(PendingQueue { path, entries });
    HAS_PENDING.store(true, Ordering::Release);
}

pub fn has_pending() -> bool {
    HAS_PENDING.load(Ordering::Acquire)
}

pub fn peek_pending() -> Option<UpdateNotice> {
    if !has_pending() {
        return None;
    }
    let guard = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let feat = guard.as_ref()?.entries.front()?;
    Some(UpdateNotice::FeatureAlert {
        title: feat.title.to_string(),
        line1: feat.line1.to_string(),
        line2: feat.line2.to_string(),
    })
}

/// Marks the front pending feature alert as seen on disk once it starts displaying.
pub fn mark_shown() {
    let entry = {
        let guard = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .and_then(|q| q.entries.front().map(|f| (f.id, q.path.clone())))
    };
    if let Some((id, path)) = entry {
        if let Err(err) = record_seen(&path, id) {
            log::line(&format!(
                "NativeFirstPerson: failed to write seen feature state: {err}"
            ));
        }
    }
}

/// Pops the finished front alert so any remaining queued alerts can display next.
pub fn clear_pending() {
    let mut guard = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let still_pending = if let Some(q) = guard.as_mut() {
        let _ = q.entries.pop_front();
        if q.entries.is_empty() {
            *guard = None;
            false
        } else {
            true
        }
    } else {
        false
    };
    HAS_PENDING.store(still_pending, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "native_first_person_feature_alert_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn always_on() -> bool {
        true
    }

    fn always_off() -> bool {
        false
    }

    static TEST_FEATURES: &[FeatureAnnouncement] = &[
        FeatureAnnouncement {
            id: "feat_a",
            title: "New in NativeFirstPerson",
            line1: "Feature A is now available.",
            line2: "Configure it in NativeFirstPerson.ini.",
            is_applicable: always_on,
        },
        FeatureAnnouncement {
            id: "feat_disabled",
            title: "Disabled",
            line1: "Should not appear.",
            line2: "",
            is_applicable: always_off,
        },
        FeatureAnnouncement {
            id: "feat_b",
            title: "New in NativeFirstPerson",
            line1: "Feature B is now available.",
            line2: "Configure it in NativeFirstPerson.ini.",
            is_applicable: always_on,
        },
    ];

    #[test]
    fn state_path_uses_native_series_hierarchy() {
        let path = state_path(Path::new("plugins"));
        assert_eq!(
            path,
            PathBuf::from("plugins")
                .join("NativeSeries")
                .join("NativeFirstPerson")
                .join("seen_features.txt")
        );
    }

    #[test]
    fn records_seen_features_without_clobbering_previous_entries() {
        let root = temp_dir("record");
        let path = state_path(&root);
        assert!(!is_seen(&path, "feat_a"));

        record_seen(&path, "older_feature").unwrap();
        record_seen(&path, "feat_a").unwrap();
        record_seen(&path, "feat_a").unwrap();

        assert!(is_seen(&path, "older_feature"));
        assert!(is_seen(&path, "feat_a"));
        let contents = fs::read_to_string(&path).unwrap();
        assert_eq!(contents.lines().count(), 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn collect_unseen_preserves_fifo_order_and_skips_seen_or_inapplicable() {
        let root = temp_dir("queue");
        let path = state_path(&root);

        let all = collect_unseen(&path, TEST_FEATURES);
        let ids: Vec<&str> = all.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["feat_a", "feat_b"]);

        record_seen(&path, "feat_a").unwrap();
        let remaining = collect_unseen(&path, TEST_FEATURES);
        let ids: Vec<&str> = remaining.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["feat_b"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fresh_install_seeds_silent_baseline_without_queueing_toasts() {
        let root = temp_dir("fresh");
        let path = state_path(&root);

        let queued = prepare_queue(&path, TEST_FEATURES, true);
        assert!(queued.is_empty());
        assert!(is_seen(&path, "feat_a"));
        assert!(is_seen(&path, "feat_b"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn returning_user_backlog_caps_to_latest_and_retires_older() {
        static MANY: &[FeatureAnnouncement] = &[
            FeatureAnnouncement {
                id: "f1",
                title: "New",
                line1: "1",
                line2: "",
                is_applicable: always_on,
            },
            FeatureAnnouncement {
                id: "f2",
                title: "New",
                line1: "2",
                line2: "",
                is_applicable: always_on,
            },
            FeatureAnnouncement {
                id: "f3",
                title: "New",
                line1: "3",
                line2: "",
                is_applicable: always_on,
            },
            FeatureAnnouncement {
                id: "f4",
                title: "New",
                line1: "4",
                line2: "",
                is_applicable: always_on,
            },
        ];
        let root = temp_dir("cap");
        let path = state_path(&root);

        let queued = prepare_queue(&path, MANY, false);
        let ids: Vec<&str> = queued.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["f3", "f4"]);
        assert!(is_seen(&path, "f1"));
        assert!(is_seen(&path, "f2"));
        assert!(!is_seen(&path, "f3"));
        assert!(!is_seen(&path, "f4"));

        let _ = fs::remove_dir_all(&root);
    }
}
