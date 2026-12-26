//! Multilingual localization document supporting arbitrary BCP-47 locales
//! (e.g. `ar`, `en`, `fr`, `zh-Hans`, `zh-Hant`, `ja`, `ko`, `ru`, ...).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vn_i18n::{extract_placeholders, Catalog, Direction, Locale, Localizer};
use vn_tools::json::{parse_json_bytes, write_json_str, JsonValue};
use vn_tools::{resolve_safe_relative_path, write_atomic_bytes};

/// Returns `true` when `code` is a safe BCP-47 locale tag suitable as a single
/// `i18n/<code>.json` filename without any path separators or traversal segments.
#[must_use]
pub fn is_valid_locale_tag(code: &str) -> bool {
    !code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

use crate::workspace::EditorError;

/// Filter criteria for the virtualized multilingual i18n table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct I18nFilter {
    /// Case-insensitive substring matched against key or any locale's text.
    pub query: String,
    /// Show only keys missing a non-empty translation in at least one locale.
    pub only_missing: bool,
    /// Show only keys with placeholder mismatches or invalid `{...}` syntax.
    pub only_placeholder_errors: bool,
}

/// Validation status for a single row across all project locales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I18nRowStatus {
    /// All locales have non-empty strings with matching placeholders.
    Ok,
    /// At least one locale is missing or empty for this key.
    Missing,
    /// At least one locale has mismatched or malformed `{placeholder}` tokens.
    PlaceholderError,
}

/// Summary metadata for a single row in the virtualized i18n grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nRowSummary {
    /// Dotted localization key.
    pub key: String,
    /// Status across all locales.
    pub status: I18nRowStatus,
    /// Number of locales containing a non-empty translation for this key.
    pub filled_locales: usize,
}

/// Editable in-memory multilingual string catalog for a project.
///
/// Unlike a fixed AR/EN table, `I18nDoc` dynamically tracks any number of
/// BCP-47 locales (`ar`, `en`, `fr`, `zh-Hans`, `ja`, `ko`, `ru`, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nDoc {
    default_locale: String,
    locales: Vec<String>,
    tables: BTreeMap<String, BTreeMap<String, String>>,
    all_keys: Vec<String>,
    dirty_locales: BTreeSet<String>,
}

impl I18nDoc {
    /// Loads all declared locale JSON files from `<project_dir>/i18n/<locale>.json`.
    pub fn load_from_dir(
        project_dir: &Path,
        default_locale: &str,
        declared_locales: &[String],
    ) -> Result<Self, EditorError> {
        let default_trimmed = default_locale.trim();
        if !is_valid_locale_tag(default_trimmed) {
            return Err(EditorError::InvalidLocale(default_locale.to_string()));
        }

        let mut tables: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut locales: Vec<String> = Vec::new();
        let mut seen = BTreeSet::new();

        for code in declared_locales {
            let trimmed = code.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !is_valid_locale_tag(trimmed) {
                return Err(EditorError::InvalidLocale(code.clone()));
            }
            if !seen.insert(trimmed.to_string()) {
                continue;
            }
            locales.push(trimmed.to_string());
            let rel = format!("i18n/{trimmed}.json");
            let path =
                resolve_safe_relative_path(project_dir, &rel).map_err(|e| EditorError::Io {
                    path: project_dir.join(&rel),
                    message: e.to_string(),
                })?;
            let entries = if path.is_file() {
                let bytes = std::fs::read(&path).map_err(|e| EditorError::Io {
                    path: path.clone(),
                    message: e.to_string(),
                })?;
                let label = format!("i18n/{trimmed}.json");
                parse_locale_table(&label, &bytes)?
            } else {
                BTreeMap::new()
            };
            tables.insert(trimmed.to_string(), entries);
        }

        // Also discover any extra locale JSON files in i18n/ so nothing gets dropped.
        let i18n_dir = project_dir.join("i18n");
        if i18n_dir.is_dir() {
            if let Ok(read_dir) = std::fs::read_dir(&i18n_dir) {
                let mut extras: Vec<String> = read_dir
                    .filter_map(Result::ok)
                    .filter_map(|e| {
                        let p = e.path();
                        if p.extension().and_then(|s| s.to_str()) == Some("json") {
                            p.file_stem()
                                .and_then(|s| s.to_str())
                                .map(ToOwned::to_owned)
                        } else {
                            None
                        }
                    })
                    .filter(|code| is_valid_locale_tag(code) && !seen.contains(code))
                    .collect();
                extras.sort();
                for code in extras {
                    let rel = format!("i18n/{code}.json");
                    let path = resolve_safe_relative_path(project_dir, &rel).map_err(|e| {
                        EditorError::Io {
                            path: project_dir.join(&rel),
                            message: e.to_string(),
                        }
                    })?;
                    seen.insert(code.clone());
                    locales.push(code.clone());
                    let entries = if path.is_file() {
                        let bytes = std::fs::read(&path).map_err(|e| EditorError::Io {
                            path: path.clone(),
                            message: e.to_string(),
                        })?;
                        let label = format!("i18n/{code}.json");
                        parse_locale_table(&label, &bytes)?
                    } else {
                        BTreeMap::new()
                    };
                    tables.insert(code, entries);
                }
            }
        }

        let mut doc = Self {
            default_locale: default_trimmed.to_string(),
            locales,
            tables,
            all_keys: Vec::new(),
            dirty_locales: BTreeSet::new(),
        };
        doc.rebuild_key_index();
        Ok(doc)
    }

    /// Creates an empty `I18nDoc` with `default_locale` and `locales`.
    #[must_use]
    pub fn empty(default_locale: impl Into<String>, locales: Vec<String>) -> Self {
        let mut tables = BTreeMap::new();
        for l in &locales {
            tables.insert(l.clone(), BTreeMap::new());
        }
        Self {
            default_locale: default_locale.into(),
            locales,
            tables,
            all_keys: Vec::new(),
            dirty_locales: BTreeSet::new(),
        }
    }

    /// Project default/fallback locale code.
    #[must_use]
    pub fn default_locale(&self) -> &str {
        &self.default_locale
    }

    /// Ordered list of all locale codes currently in the project.
    #[must_use]
    pub fn locales(&self) -> &[String] {
        &self.locales
    }

    /// Layout/text direction (`Rtl` or `Ltr`) for any locale tag.
    #[must_use]
    pub fn direction_for(locale: &str) -> Direction {
        Locale::new(locale).direction()
    }

    /// Adds a new locale (e.g. `"fr"`, `"zh-Hans"`, `"ja"`, `"ko"`) if valid and not already present.
    ///
    /// Returns `true` if the locale was newly added, or `false` if it is invalid or already existed.
    pub fn add_locale(&mut self, locale: &str) -> bool {
        let code = locale.trim();
        if !is_valid_locale_tag(code) || self.tables.contains_key(code) {
            return false;
        }
        self.locales.push(code.to_string());
        self.tables.insert(code.to_string(), BTreeMap::new());
        self.dirty_locales.insert(code.to_string());
        true
    }

    /// Removes a newly added locale (used when undoing `AddLocale`).
    pub fn remove_locale(&mut self, locale: &str) -> bool {
        if locale == self.default_locale {
            return false;
        }
        let removed = self.tables.remove(locale).is_some();
        if removed {
            self.locales.retain(|l| l != locale);
            self.dirty_locales.remove(locale);
            self.rebuild_key_index();
        }
        removed
    }

    /// Returns the translation value for `(key, locale)`, if present.
    #[must_use]
    pub fn get(&self, key: &str, locale: &str) -> Option<&str> {
        self.tables
            .get(locale)
            .and_then(|map| map.get(key))
            .map(String::as_str)
    }

    /// Sets or removes a single translation cell, returning the previous value.
    pub fn set(&mut self, key: &str, locale: &str, value: Option<String>) -> Option<String> {
        let locale = locale.trim();
        if !self.tables.contains_key(locale) {
            self.add_locale(locale);
        }
        let had_key = value.is_some();
        let prev = match value {
            Some(v) => self
                .tables
                .entry(locale.to_string())
                .or_default()
                .insert(key.to_string(), v),
            None => self.tables.get_mut(locale).and_then(|m| m.remove(key)),
        };
        self.dirty_locales.insert(locale.to_string());
        if had_key {
            // Fast O(log N) check; avoids O(N^2) full rebuild on every insert.
            if prev.is_none() {
                if let Err(pos) = self.all_keys.binary_search_by(|k| k.as_str().cmp(key)) {
                    self.all_keys.insert(pos, key.to_string());
                }
            }
        } else if prev.is_some() && !self.tables.values().any(|map| map.contains_key(key)) {
            if let Ok(pos) = self.all_keys.binary_search_by(|k| k.as_str().cmp(key)) {
                self.all_keys.remove(pos);
            }
        }
        prev
    }

    /// Bulk-inserts `(key, locale, value)` cells and rebuilds the sorted key index once.
    pub fn set_many(&mut self, entries: impl IntoIterator<Item = (String, String, String)>) {
        for (key, locale, value) in entries {
            let trimmed = locale.trim();
            if !is_valid_locale_tag(trimmed) {
                continue;
            }
            let loc = trimmed.to_string();
            if !self.tables.contains_key(&loc) {
                self.add_locale(&loc);
            }
            self.dirty_locales.insert(loc.clone());
            self.tables.entry(loc).or_default().insert(key, value);
        }
        self.rebuild_key_index();
    }

    /// All unique keys across all locales in sorted deterministic order.
    #[must_use]
    pub fn keys(&self) -> &[String] {
        &self.all_keys
    }

    /// Total unique key count across all locales.
    #[must_use]
    pub fn key_count(&self) -> usize {
        self.all_keys.len()
    }

    /// Whether any locale has unsaved edits.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        !self.dirty_locales.is_empty()
    }

    /// Evaluates validation status for `key` against the project's `default_locale`.
    #[must_use]
    pub fn row_status(&self, key: &str) -> I18nRowSummary {
        let mut filled_locales = 0usize;
        let mut missing = false;
        let mut placeholder_error = false;
        let ref_placeholders = self
            .get(key, &self.default_locale)
            .map(extract_placeholders);

        for locale in &self.locales {
            match self.get(key, locale) {
                Some(val) if !val.trim().is_empty() => {
                    filled_locales += 1;
                    match (extract_placeholders(val), &ref_placeholders) {
                        (Err(_), _) => placeholder_error = true,
                        (Ok(set), Some(Ok(expected))) if &set != expected => {
                            placeholder_error = true;
                        }
                        _ => {}
                    }
                }
                _ => missing = true,
            }
        }

        let status = if placeholder_error {
            I18nRowStatus::PlaceholderError
        } else if missing {
            I18nRowStatus::Missing
        } else {
            I18nRowStatus::Ok
        };
        I18nRowSummary {
            key: key.to_string(),
            status,
            filled_locales,
        }
    }

    /// Computes filtered row indices matching `filter` for virtualized rendering.
    #[must_use]
    pub fn filtered_rows(&self, filter: &I18nFilter) -> Vec<I18nRowSummary> {
        let needle = filter.query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for key in &self.all_keys {
            if !needle.is_empty() {
                let key_hit = key.to_ascii_lowercase().contains(&needle);
                let val_hit = !key_hit
                    && self.locales.iter().any(|loc| {
                        self.get(key, loc)
                            .is_some_and(|v| v.to_lowercase().contains(&needle))
                    });
                if !key_hit && !val_hit {
                    continue;
                }
            }
            let summary = self.row_status(key);
            if filter.only_missing && summary.status != I18nRowStatus::Missing {
                continue;
            }
            if filter.only_placeholder_errors && summary.status != I18nRowStatus::PlaceholderError {
                continue;
            }
            out.push(summary);
        }
        out
    }

    /// Builds a live [`vn_i18n::Localizer`] from the current in-memory translations.
    #[must_use]
    pub fn to_localizer(&self) -> Localizer {
        let mut loc = Localizer::with_default_locale(Locale::new(&self.default_locale));
        for code in &self.locales {
            let mut cat = Catalog::new(Locale::new(code));
            if let Some(entries) = self.tables.get(code) {
                for (k, v) in entries {
                    cat.insert(k.clone(), v.clone());
                }
            }
            loc.add_catalog(cat);
        }
        loc
    }

    /// Atomically writes all dirty locale files to `<project_dir>/i18n/<locale>.json`.
    ///
    /// Validates every dirty locale tag and target path before writing any file so
    /// an invalid locale cannot partially flush other dirty locales.
    pub fn save_dirty(&mut self, project_dir: &Path) -> Result<usize, EditorError> {
        let dirty: Vec<String> = self.dirty_locales.iter().cloned().collect();
        if dirty.is_empty() {
            return Ok(0);
        }

        // Pre-validate all dirty locale tags and safe target paths before any disk write.
        let mut planned = Vec::with_capacity(dirty.len());
        for code in &dirty {
            if !is_valid_locale_tag(code) {
                return Err(EditorError::InvalidLocale(code.clone()));
            }
            let rel = format!("i18n/{code}.json");
            let path =
                resolve_safe_relative_path(project_dir, &rel).map_err(|e| EditorError::Io {
                    path: project_dir.join(&rel),
                    message: e.to_string(),
                })?;
            let json = self.serialize_locale_json(code);
            planned.push((code.clone(), path, json));
        }

        let i18n_dir = project_dir.join("i18n");
        std::fs::create_dir_all(&i18n_dir).map_err(|e| EditorError::Io {
            path: i18n_dir.clone(),
            message: e.to_string(),
        })?;

        let mut written = 0usize;
        for (code, path, json) in planned {
            write_atomic_bytes(&path, json.as_bytes()).map_err(|e| EditorError::Io {
                path,
                message: e.to_string(),
            })?;
            self.dirty_locales.remove(&code);
            written += 1;
        }
        Ok(written)
    }

    /// Serializes a single locale table to deterministic pretty UTF-8 JSON.
    #[must_use]
    pub fn serialize_locale_json(&self, locale: &str) -> String {
        let mut out = String::from("{\n");
        if let Some(entries) = self.tables.get(locale) {
            let len = entries.len();
            for (i, (k, v)) in entries.iter().enumerate() {
                out.push_str("  ");
                write_json_str(&mut out, k);
                out.push_str(": ");
                write_json_str(&mut out, v);
                if i + 1 < len {
                    out.push(',');
                }
                out.push('\n');
            }
        }
        out.push_str("}\n");
        out
    }

    fn rebuild_key_index(&mut self) {
        let mut set = BTreeSet::new();
        for map in self.tables.values() {
            for k in map.keys() {
                set.insert(k.clone());
            }
        }
        self.all_keys = set.into_iter().collect();
    }
}

fn parse_locale_table(label: &str, bytes: &[u8]) -> Result<BTreeMap<String, String>, EditorError> {
    let parsed = parse_json_bytes(label, bytes).map_err(|d| EditorError::Parse(d.message))?;
    let JsonValue::Object(obj) = parsed.value else {
        return Err(EditorError::Parse(format!(
            "{label}: locale file root must be a JSON object"
        )));
    };
    let mut entries = BTreeMap::new();
    for (k, entry) in obj {
        match entry.value.value {
            JsonValue::Str(s) => {
                entries.insert(k, s);
            }
            _ => {
                return Err(EditorError::Parse(format!(
                    "{label}:{}:{}: locale value for key `{k}` must be a string",
                    entry.value.pos.line, entry.value.pos.column
                )));
            }
        }
    }
    Ok(entries)
}
