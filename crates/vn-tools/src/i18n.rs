//! Localization (`i18n`) table representation, placeholder parsing, and cross-locale validation.
//!
//! # Placeholder Syntax
//! Interpolation placeholders use `{identifier}` where `identifier` matches
//! `[A-Za-z_][A-Za-z0-9_]*`. Literal braces are escaped by doubling: `{{` and `}}`.
//! Unmatched braces, empty `{}`, or invalid characters inside `{...}` are errors.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::StateHasher;

use crate::diagnostic::{code, Diagnostic, Diagnostics};
use crate::json::{SourceLoc, SourcePos};

const I18N_HASH_DOMAIN: &[u8] = b"vn-tools:I18nTables:v1";

/// Validated localization tables for all locales declared in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nTables {
    /// Default/fallback locale code (e.g. `"en"`).
    pub default_locale: String,
    /// Map of `locale -> (key -> localized string)` in deterministic `BTreeMap` order.
    pub tables: BTreeMap<String, BTreeMap<String, String>>,
}

impl I18nTables {
    /// Computes a deterministic 64-bit content hash over all locales and key/value pairs.
    #[must_use]
    pub fn content_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_bytes(I18N_HASH_DOMAIN);
        hasher.write_u64(self.default_locale.len() as u64);
        hasher.write_bytes(self.default_locale.as_bytes());
        hasher.write_u64(self.tables.len() as u64);
        for (locale, map) in &self.tables {
            hasher.write_u64(locale.len() as u64);
            hasher.write_bytes(locale.as_bytes());
            hasher.write_u64(map.len() as u64);
            for (k, v) in map {
                hasher.write_u64(k.len() as u64);
                hasher.write_bytes(k.as_bytes());
                hasher.write_u64(v.len() as u64);
                hasher.write_bytes(v.as_bytes());
            }
        }
        hasher.finish()
    }

    /// Returns key counts per locale in deterministic locale order.
    #[must_use]
    pub fn key_counts(&self) -> BTreeMap<String, usize> {
        self.tables
            .iter()
            .map(|(loc, map)| (loc.clone(), map.len()))
            .collect()
    }
}

/// Raw parsed locale file with per-key source positions for diagnostics.
#[derive(Debug, Clone)]
pub(crate) struct RawLocaleTable {
    pub file: String,
    pub entries: BTreeMap<String, (SourcePos, String)>,
}

/// Extracts all `{identifier}` placeholder names from a localization string.
///
/// Escaped `{{` and `}}` are treated as literal braces.
pub fn extract_placeholders(text: &str) -> Result<BTreeSet<String>, String> {
    let mut placeholders = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                    i += 2;
                    continue;
                }
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'}' && bytes[end] != b'{' {
                    end += 1;
                }
                if end >= bytes.len() || bytes[end] != b'}' {
                    return Err("unclosed `{` in localization string".to_string());
                }
                let name = &text[start..end];
                if !is_valid_placeholder_ident(name) {
                    return Err(format!(
                        "invalid placeholder `{{{name}}}`: expected [A-Za-z_][A-Za-z0-9_]*"
                    ));
                }
                placeholders.insert(name.to_string());
                i = end + 1;
            }
            b'}' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                    i += 2;
                    continue;
                }
                return Err("unmatched `}` in localization string".to_string());
            }
            _ => {
                i += 1;
            }
        }
    }

    Ok(placeholders)
}

fn is_valid_placeholder_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Validates all locale tables, placeholder syntax, cross-locale parity, referenced keys,
/// and unused keys, returning [`I18nTables`].
pub(crate) fn validate_i18n(
    default_locale: &str,
    raw_locales: &BTreeMap<String, RawLocaleTable>,
    referenced_keys: &[(String, SourceLoc)],
    diags: &mut Diagnostics,
) -> I18nTables {
    // 1. Parse and validate placeholders in every locale entry.
    let mut parsed_placeholders: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    for (locale, table) in raw_locales {
        let mut locale_ph = BTreeMap::new();
        for (key, (pos, val)) in &table.entries {
            match extract_placeholders(val) {
                Ok(set) => {
                    locale_ph.insert(key.clone(), set);
                }
                Err(msg) => {
                    diags.push(Diagnostic::error(
                        code::I18N_INVALID_PLACEHOLDER,
                        &table.file,
                        pos.line,
                        pos.column,
                        format!("i18n.{locale}.{key}"),
                        msg,
                    ));
                }
            }
        }
        parsed_placeholders.insert(locale.clone(), locale_ph);
    }

    // 2. Verify every referenced key exists in the default locale.
    let mut used_keys = BTreeSet::new();
    let default_table = raw_locales.get(default_locale);
    for (key, loc) in referenced_keys {
        used_keys.insert(key.as_str());
        if let Some(def) = default_table {
            if !def.entries.contains_key(key) {
                diags.push(Diagnostic::error(
                    code::I18N_MISSING_KEY,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!("i18n key `{key}` is missing from default locale `{default_locale}`"),
                ));
            }
        }
    }

    // 3. Check unused keys in default locale and cross-locale parity.
    if let Some(def) = default_table {
        for (key, (pos, _)) in &def.entries {
            if !used_keys.contains(key.as_str()) {
                diags.push(Diagnostic::warning(
                    code::I18N_UNUSED_KEY,
                    &def.file,
                    pos.line,
                    pos.column,
                    format!("i18n.{default_locale}.{key}"),
                    format!(
                        "i18n key `{key}` in default locale `{default_locale}` is never referenced"
                    ),
                ));
            }
        }

        let default_ph = parsed_placeholders.get(default_locale);
        for (locale, table) in raw_locales {
            if locale == default_locale {
                continue;
            }
            // Missing translations in non-default locale -> Warning.
            for key in def.entries.keys() {
                if !table.entries.contains_key(key) {
                    diags.push(Diagnostic::warning(
                        code::I18N_MISSING_TRANSLATION,
                        &table.file,
                        1,
                        1,
                        format!("i18n.{locale}.{key}"),
                        format!(
                            "i18n key `{key}` from default locale `{default_locale}` is missing in locale `{locale}`"
                        ),
                    ));
                }
            }
            // Extra keys & placeholder parity in non-default locale.
            let loc_ph = parsed_placeholders.get(locale);
            for (key, (pos, _)) in &table.entries {
                if !def.entries.contains_key(key) {
                    diags.push(Diagnostic::warning(
                        code::I18N_EXTRA_TRANSLATION,
                        &table.file,
                        pos.line,
                        pos.column,
                        format!("i18n.{locale}.{key}"),
                        format!(
                            "i18n key `{key}` in locale `{locale}` does not exist in default locale `{default_locale}`"
                        ),
                    ));
                    continue;
                }
                if let (Some(def_map), Some(cur_map)) = (default_ph, loc_ph) {
                    if let (Some(expected), Some(actual)) = (def_map.get(key), cur_map.get(key)) {
                        if expected != actual {
                            let exp_list: Vec<&str> = expected.iter().map(String::as_str).collect();
                            let act_list: Vec<&str> = actual.iter().map(String::as_str).collect();
                            diags.push(Diagnostic::error(
                                code::I18N_PLACEHOLDER_MISMATCH,
                                &table.file,
                                pos.line,
                                pos.column,
                                format!("i18n.{locale}.{key}"),
                                format!(
                                    "placeholders for key `{key}` in locale `{locale}` ({act_list:?}) do not match default locale `{default_locale}` ({exp_list:?})"
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }

    let tables = raw_locales
        .iter()
        .map(|(locale, raw)| {
            let map = raw
                .entries
                .iter()
                .map(|(k, (_, v))| (k.clone(), v.clone()))
                .collect();
            (locale.clone(), map)
        })
        .collect();

    I18nTables {
        default_locale: default_locale.to_string(),
        tables,
    }
}
