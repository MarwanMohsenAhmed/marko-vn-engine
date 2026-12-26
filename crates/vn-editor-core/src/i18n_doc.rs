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

/// Structured diff & validation summary returned by CSV and JSON translation imports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslationImportReport {
    /// Number of translation cells whose value changed or was newly populated.
    pub updated_cells: usize,
    /// Number of imported cells that already matched the existing value.
    pub unchanged_cells: usize,
    /// New locale tags added to the project during import.
    pub added_locales: Vec<String>,
    /// Keys existing in the project before import that were absent from the imported file.
    pub missing_keys: Vec<String>,
    /// Keys present in the imported file that did not exist in the project before import.
    pub extra_keys: Vec<String>,
    /// Non-fatal warnings (e.g. `{placeholder}` mismatches against `default_locale`).
    pub placeholder_warnings: Vec<String>,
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

    /// Exports all keys and locales to deterministic RFC 4180 UTF-8 CSV (`key,<loc1>,<loc2>,...`).
    ///
    /// Preserves commas, quotes, newlines, Unicode text, and `{placeholder}` tokens losslessly.
    #[must_use]
    pub fn export_csv(&self) -> String {
        let mut out = String::new();
        write_csv_field(&mut out, "key");
        for loc in &self.locales {
            out.push(',');
            write_csv_field(&mut out, loc);
        }
        out.push('\n');
        for key in &self.all_keys {
            write_csv_field(&mut out, key);
            for loc in &self.locales {
                out.push(',');
                let val = self.get(key, loc).unwrap_or("");
                write_csv_field(&mut out, val);
            }
            out.push('\n');
        }
        out
    }

    /// Imports translations from RFC 4180 UTF-8 CSV (`key,<loc1>,<loc2>,...`), reporting
    /// updated/unchanged cells, added locales, missing project keys, extra imported keys,
    /// and any `{placeholder}` mismatches against `default_locale`.
    pub fn import_csv(&mut self, csv_text: &str) -> Result<TranslationImportReport, EditorError> {
        let rows = parse_rfc4180_csv(csv_text)?;
        let Some((header, data_rows)) = rows.split_first() else {
            return Err(EditorError::Parse(
                "CSV translation file is empty".to_string(),
            ));
        };
        if header.len() < 2 || header[0].trim() != "key" {
            return Err(EditorError::Parse(
                "CSV header must start with `key` followed by at least one locale column"
                    .to_string(),
            ));
        }

        let mut col_locales = Vec::with_capacity(header.len() - 1);
        for raw in &header[1..] {
            let code = raw.trim();
            if !is_valid_locale_tag(code) {
                return Err(EditorError::InvalidLocale(raw.clone()));
            }
            col_locales.push(code.to_string());
        }

        let mut incoming: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (row_idx, row) in data_rows.iter().enumerate() {
            if row.iter().all(|c| c.is_empty()) {
                continue;
            }
            if row.len() != header.len() {
                return Err(EditorError::Parse(format!(
                    "CSV row {} has {} column(s), expected {}",
                    row_idx + 2,
                    row.len(),
                    header.len()
                )));
            }
            let key = row[0].trim();
            if key.is_empty() {
                return Err(EditorError::Parse(format!(
                    "CSV row {} has an empty localization key",
                    row_idx + 2
                )));
            }
            for (ci, loc) in col_locales.iter().enumerate() {
                let val = &row[ci + 1];
                incoming
                    .entry(loc.clone())
                    .or_default()
                    .insert(key.to_string(), val.clone());
            }
        }

        Ok(self.apply_imported_tables(&col_locales, incoming))
    }

    /// Exports all locales into a single deterministic multilingual JSON bundle:
    /// `{ "default_locale": "...", "locales": { "<loc>": { "<key>": "<val>" } } }`.
    #[must_use]
    pub fn export_bundle_json(&self) -> String {
        let mut out = String::from("{\n  \"default_locale\": ");
        write_json_str(&mut out, &self.default_locale);
        out.push_str(",\n  \"locales\": {\n");
        let loc_count = self.locales.len();
        for (li, loc) in self.locales.iter().enumerate() {
            out.push_str("    ");
            write_json_str(&mut out, loc);
            out.push_str(": {\n");
            if let Some(entries) = self.tables.get(loc) {
                let len = entries.len();
                for (ki, (k, v)) in entries.iter().enumerate() {
                    out.push_str("      ");
                    write_json_str(&mut out, k);
                    out.push_str(": ");
                    write_json_str(&mut out, v);
                    if ki + 1 < len {
                        out.push(',');
                    }
                    out.push('\n');
                }
            }
            out.push_str("    }");
            if li + 1 < loc_count {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  }\n}\n");
        out
    }

    /// Imports a multilingual JSON bundle produced by [`Self::export_bundle_json`].
    pub fn import_bundle_json(
        &mut self,
        json_text: &str,
    ) -> Result<TranslationImportReport, EditorError> {
        let parsed = parse_json_bytes("translations.json", json_text.as_bytes())
            .map_err(|d| EditorError::Parse(d.message))?;
        let JsonValue::Object(root) = parsed.value else {
            return Err(EditorError::Parse(
                "translation JSON root must be an object".to_string(),
            ));
        };
        let Some(locales_entry) = root.get("locales") else {
            return Err(EditorError::Parse(
                "translation JSON bundle must contain a `locales` object".to_string(),
            ));
        };
        let JsonValue::Object(locales_obj) = &locales_entry.value.value else {
            return Err(EditorError::Parse(
                "`locales` field must be a JSON object mapping locale tags to key/value maps"
                    .to_string(),
            ));
        };

        let mut ordered_locales = Vec::new();
        let mut incoming: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (loc_code, entry) in locales_obj {
            if !is_valid_locale_tag(loc_code) {
                return Err(EditorError::InvalidLocale(loc_code.clone()));
            }
            let JsonValue::Object(map) = &entry.value.value else {
                return Err(EditorError::Parse(format!(
                    "locale `{loc_code}` must map to a JSON object of string entries"
                )));
            };
            ordered_locales.push(loc_code.clone());
            let mut tbl = BTreeMap::new();
            for (k, val_entry) in map {
                match &val_entry.value.value {
                    JsonValue::Str(s) => {
                        tbl.insert(k.clone(), s.clone());
                    }
                    _ => {
                        return Err(EditorError::Parse(format!(
                            "locale `{loc_code}` key `{k}` must be a string"
                        )));
                    }
                }
            }
            incoming.insert(loc_code.clone(), tbl);
        }

        Ok(self.apply_imported_tables(&ordered_locales, incoming))
    }

    /// Imports a single-locale flat JSON object (`{ "<key>": "<value>" }`) into `locale`.
    pub fn import_locale_json(
        &mut self,
        locale: &str,
        json_text: &str,
    ) -> Result<TranslationImportReport, EditorError> {
        let code = locale.trim();
        if !is_valid_locale_tag(code) {
            return Err(EditorError::InvalidLocale(locale.to_string()));
        }
        let table = parse_locale_table(&format!("{code}.json"), json_text.as_bytes())?;
        let mut incoming = BTreeMap::new();
        incoming.insert(code.to_string(), table);
        Ok(self.apply_imported_tables(&[code.to_string()], incoming))
    }

    fn apply_imported_tables(
        &mut self,
        imported_locales: &[String],
        incoming: BTreeMap<String, BTreeMap<String, String>>,
    ) -> TranslationImportReport {
        let existing_keys: BTreeSet<String> = self.all_keys.iter().cloned().collect();
        let mut imported_keys: BTreeSet<String> = BTreeSet::new();
        for tbl in incoming.values() {
            for k in tbl.keys() {
                imported_keys.insert(k.clone());
            }
        }

        let missing_keys: Vec<String> = existing_keys.difference(&imported_keys).cloned().collect();
        let extra_keys: Vec<String> = imported_keys.difference(&existing_keys).cloned().collect();

        let mut report = TranslationImportReport {
            missing_keys,
            extra_keys,
            ..TranslationImportReport::default()
        };

        for loc in imported_locales {
            if !self.tables.contains_key(loc) && self.add_locale(loc) {
                report.added_locales.push(loc.clone());
            }
        }

        for (loc, tbl) in incoming {
            let map = self.tables.entry(loc.clone()).or_default();
            let mut loc_changed = false;
            for (k, v) in tbl {
                let prev = map.get(&k).map(String::as_str);
                if prev == Some(v.as_str()) {
                    report.unchanged_cells += 1;
                } else {
                    map.insert(k, v);
                    report.updated_cells += 1;
                    loc_changed = true;
                }
            }
            if loc_changed {
                self.dirty_locales.insert(loc);
            }
        }

        self.rebuild_key_index();

        for key in &imported_keys {
            if self.row_status(key).status == I18nRowStatus::PlaceholderError {
                report.placeholder_warnings.push(format!(
                    "key `{key}` has placeholder mismatch or invalid syntax relative to `{}`",
                    self.default_locale
                ));
            }
        }

        report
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

fn write_csv_field(out: &mut String, field: &str) {
    let needs_quotes =
        field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r');
    if !needs_quotes {
        out.push_str(field);
        return;
    }
    out.push('"');
    for ch in field.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
}

fn parse_rfc4180_csv(raw: &str) -> Result<Vec<Vec<String>>, EditorError> {
    let input = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if !field_started => {
                    in_quotes = true;
                    field_started = true;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    field_started = false;
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    field_started = false;
                }
                other => {
                    field.push(other);
                    field_started = true;
                }
            }
        }
    }
    if in_quotes {
        return Err(EditorError::Parse(
            "unclosed quoted field in CSV translation file".to_string(),
        ));
    }
    if field_started || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}
