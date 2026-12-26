//! Zero-dependency cross-platform filesystem watcher (`Phase 7` hot reload).
//!
//! Polls file modification timestamps across `project.json`, `story.json`, `graph.json`,
//! `i18n/`, `catalogs/`, `ui/`, and `assets/` on a configurable interval, returning
//! project-relative forward-slash paths that changed or were added/removed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Polling watcher tracking mtime snapshots of a project directory.
pub struct ProjectWatcher {
    root: PathBuf,
    interval: Duration,
    last_poll: Instant,
    snapshot: BTreeMap<String, (u64, Option<SystemTime>)>,
}

impl ProjectWatcher {
    /// Creates a new watcher initialized with the current state of `root`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, interval: Duration) -> Self {
        let root = root.into();
        let snapshot = scan_project_files(&root);
        Self {
            root,
            interval,
            last_poll: Instant::now(),
            snapshot,
        }
    }

    /// Forces an immediate poll regardless of `interval`, returning changed relative paths.
    pub fn poll_now(&mut self) -> Vec<String> {
        self.last_poll = Instant::now();
        let next = scan_project_files(&self.root);
        let mut changed = Vec::new();
        for (k, v) in &next {
            if self.snapshot.get(k) != Some(v) {
                changed.push(k.clone());
            }
        }
        for k in self.snapshot.keys() {
            if !next.contains_key(k) {
                changed.push(k.clone());
            }
        }
        self.snapshot = next;
        changed
    }

    /// Polls if `interval` has elapsed since the previous poll; returns `None` otherwise.
    pub fn poll_if_due(&mut self) -> Option<Vec<String>> {
        if self.last_poll.elapsed() < self.interval {
            return None;
        }
        let changed = self.poll_now();
        if changed.is_empty() {
            None
        } else {
            Some(changed)
        }
    }
}

fn scan_project_files(root: &Path) -> BTreeMap<String, (u64, Option<SystemTime>)> {
    let mut out = BTreeMap::new();
    for top in ["project.json", "story.json", "graph.json", "ui/theme.json"] {
        record_file(root, top, &mut out);
    }
    for sub in ["i18n", "catalogs", "ui/screens", "ui/prefabs", "assets"] {
        let dir = root.join(sub);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    record_file(root, &format!("{sub}/{name}"), &mut out);
                }
            }
        }
    }
    out
}

fn record_file(root: &Path, rel: &str, out: &mut BTreeMap<String, (u64, Option<SystemTime>)>) {
    if let Ok(meta) = std::fs::metadata(root.join(rel)) {
        out.insert(rel.to_string(), (meta.len(), meta.modified().ok()));
    }
}
