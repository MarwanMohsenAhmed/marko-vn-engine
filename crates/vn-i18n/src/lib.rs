//! `vn-i18n` — localization sub-engine for the Marko VN Engine.
//!
//! Resolves *which* string to show: locale catalogs, configurable fallback chains,
//! CLDR plural selection (Arabic 6-form, French/Romance, Slavic, CJK/SE-Asian
//! invariant, and default one/other), grammatical gender variants, placeholder
//! extraction, and Unicode BiDi-isolated interpolation with `{{` / `}}` escaping.
//!
//! This crate has zero third-party dependencies and no UI or media coupling;
//! platform shells shape and render the returned logical-order UTF-8 text.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Unicode Left-to-Right Isolate (`U+2066`).
pub const BIDI_LRI: char = '\u{2066}';
/// Unicode Right-to-Left Isolate (`U+2067`).
pub const BIDI_RLI: char = '\u{2067}';
/// Unicode Pop Directional Isolate (`U+2069`).
pub const BIDI_PDI: char = '\u{2069}';

/// Text direction for layout and paragraph embedding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
}

/// A locale identifier such as `ar`, `ar-EG`, or `en`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Locale(String);

impl Locale {
    /// Creates a locale from a BCP-47-ish code, normalized to lowercase ASCII
    /// with POSIX underscores (`_`) canonicalized to BCP-47 hyphens (`-`).
    #[must_use]
    pub fn new(code: &str) -> Self {
        Self(code.trim().replace('_', "-").to_ascii_lowercase())
    }

    /// The full normalized code, e.g. `ar-eg`.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.0
    }

    /// Primary language subtag, e.g. `ar` for `ar-eg`.
    #[must_use]
    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    /// Base direction of the language.
    #[must_use]
    pub fn direction(&self) -> Direction {
        match self.language() {
            "ar" | "fa" | "ur" | "he" | "ps" | "sd" | "ug" | "yi" => Direction::Rtl,
            _ => Direction::Ltr,
        }
    }

    /// Fallback chain ending at `"en"`: e.g. `ar-eg` -> `ar` -> `en`.
    #[must_use]
    pub fn fallback_chain(&self) -> Vec<Locale> {
        self.fallback_chain_with_default(&Locale::new("en"))
    }

    /// Fallback chain ending at a configurable `default_locale`.
    ///
    /// Walks BCP-47 parent subtags by stripping trailing `-subtag` segments
    /// (e.g. `ar-arab-eg` -> `ar-arab` -> `ar` -> `default_locale`), deduplicated
    /// in priority order.
    #[must_use]
    pub fn fallback_chain_with_default(&self, default_locale: &Locale) -> Vec<Locale> {
        let mut chain = Vec::with_capacity(6);
        let mut push_parents = |loc: &Locale| {
            let mut cur = loc.code();
            while !cur.is_empty() {
                let candidate = Locale(cur.to_string());
                if !chain.contains(&candidate) {
                    chain.push(candidate);
                }
                match cur.rfind('-') {
                    Some(idx) => cur = &cur[..idx],
                    None => break,
                }
            }
        };
        push_parents(self);
        push_parents(default_locale);
        chain
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Grammatical gender variant selector for gendered strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gender {
    /// Masculine form (`key.masc`).
    Masc,
    /// Feminine form (`key.fem`).
    Fem,
    /// Neutral form (`key.neutral`), also the fallback.
    Neutral,
}

impl Gender {
    const fn suffix(self) -> &'static str {
        match self {
            Gender::Masc => "masc",
            Gender::Fem => "fem",
            Gender::Neutral => "neutral",
        }
    }
}

/// CLDR plural category.
///
/// Arabic uses all six forms; Slavic languages use one/few/many; French,
/// Portuguese, Spanish, Italian, and Catalan distinguish one/many/other;
/// CJK and SE-Asian invariant languages always use `Other`; English and most
/// other languages use one/other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plural {
    /// E.g. Arabic `n = 0`.
    Zero,
    /// Singular form (exact rule depends on locale; e.g. French `0` and `1`).
    One,
    /// E.g. Arabic `n = 2`.
    Two,
    /// E.g. Arabic `n % 100 in 3..=10`, Slavic `n % 10 in 2..=4` (excluding `12..=14`).
    Few,
    /// E.g. Arabic `n % 100 in 11..=99`, French/Romance exact millions, Slavic others.
    Many,
    /// General/fallback category (and the sole category for CJK/SE-Asian invariant locales).
    Other,
}

impl Plural {
    const fn suffix(self) -> &'static str {
        match self {
            Plural::Zero => "zero",
            Plural::One => "one",
            Plural::Two => "two",
            Plural::Few => "few",
            Plural::Many => "many",
            Plural::Other => "other",
        }
    }
}

/// CLDR plural category for `n` in `locale` (integer cardinal rules).
#[must_use]
pub fn plural_category(locale: &Locale, n: u64) -> Plural {
    match locale.language() {
        "ar" => match n {
            0 => Plural::Zero,
            1 => Plural::One,
            2 => Plural::Two,
            _ => match n % 100 {
                3..=10 => Plural::Few,
                11..=99 => Plural::Many,
                _ => Plural::Other,
            },
        },
        // French and Brazilian Portuguese treat 0 and 1 as `One`; CLDR uses `Many`
        // for exact millions (>= 1_000_000).
        "fr" => match n {
            0 | 1 => Plural::One,
            _ if n.is_multiple_of(1_000_000) => Plural::Many,
            _ => Plural::Other,
        },
        "pt" => {
            let is_european = locale.code() == "pt-pt";
            if (!is_european && n <= 1) || (is_european && n == 1) {
                Plural::One
            } else if n != 0 && n.is_multiple_of(1_000_000) {
                Plural::Many
            } else {
                Plural::Other
            }
        }
        // Romance languages with `one` for 1 and `many` for exact millions.
        "es" | "it" | "ca" => {
            if n == 1 {
                Plural::One
            } else if n != 0 && n.is_multiple_of(1_000_000) {
                Plural::Many
            } else {
                Plural::Other
            }
        }
        // CJK & SE-Asian languages with no grammatical plural inflection.
        "zh" | "ja" | "ko" | "vi" | "th" | "id" | "ms" | "my" | "km" | "lo" => Plural::Other,
        // East Slavic integer cardinal rules.
        "ru" | "uk" | "be" => {
            let m10 = n % 10;
            let m100 = n % 100;
            if m10 == 1 && m100 != 11 {
                Plural::One
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                Plural::Few
            } else {
                Plural::Many
            }
        }
        // Polish integer cardinal rules.
        "pl" => {
            let m10 = n % 10;
            let m100 = n % 100;
            if n == 1 {
                Plural::One
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                Plural::Few
            } else {
                Plural::Many
            }
        }
        _ => {
            if n == 1 {
                Plural::One
            } else {
                Plural::Other
            }
        }
    }
}

/// One locale's string table. Keys are stable dotted IDs (`menu.new_game`,
/// `vs.d1.open.001`); variants append suffixes (`.masc`, `.few`, ...).
/// Empty or whitespace-only translations are rejected at insert time so a blank
/// string can never shadow a real fallback.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    locale: Option<Locale>,
    entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Empty catalog for `locale`.
    #[must_use]
    pub fn new(locale: Locale) -> Self {
        Self {
            locale: Some(locale),
            entries: BTreeMap::new(),
        }
    }

    /// Builds from `(key, text)` pairs; empty/whitespace text is skipped
    /// and reported in the returned count of rejected entries.
    #[must_use]
    pub fn from_pairs<I, K, V>(locale: Locale, pairs: I) -> (Self, usize)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut catalog = Self::new(locale);
        let mut rejected = 0;
        for (key, text) in pairs {
            if !catalog.insert(key.into(), text.into()) {
                rejected += 1;
            }
        }
        (catalog, rejected)
    }

    /// Inserts one entry. Returns `false` (and stores nothing) for empty
    /// or whitespace-only text.
    pub fn insert(&mut self, key: String, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        self.entries.insert(key, text);
        true
    }

    /// The catalog locale, if set.
    #[must_use]
    pub fn locale(&self) -> Option<&Locale> {
        self.locale.as_ref()
    }

    /// Number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the catalog is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Raw lookup without fallback or interpolation.
    #[must_use]
    pub fn get_raw(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// All keys, sorted (`BTreeMap` order) for deterministic parity checks.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// All `(key, value)` pairs in deterministic sorted key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// A set of catalogs with configurable default-locale fallback resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Localizer {
    catalogs: BTreeMap<Locale, Catalog>,
    active: Option<Locale>,
    default_locale: Locale,
}

impl Default for Localizer {
    fn default() -> Self {
        Self {
            catalogs: BTreeMap::new(),
            active: None,
            default_locale: Locale::new("en"),
        }
    }
}

impl Localizer {
    /// Creates an empty localizer with `"en"` as the default fallback locale.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty localizer with a custom `default_locale`.
    #[must_use]
    pub fn with_default_locale(default_locale: Locale) -> Self {
        Self {
            catalogs: BTreeMap::new(),
            active: None,
            default_locale,
        }
    }

    /// Sets the fallback default locale used at the end of the fallback chain.
    pub fn set_default_locale(&mut self, default_locale: Locale) {
        self.default_locale = default_locale;
    }

    /// Returns the configured default fallback locale.
    #[must_use]
    pub fn default_locale(&self) -> &Locale {
        &self.default_locale
    }

    /// Adds or replaces a catalog.
    pub fn add_catalog(&mut self, catalog: Catalog) {
        if let Some(locale) = catalog.locale().cloned() {
            if self.active.is_none() {
                self.active = Some(locale.clone());
            }
            self.catalogs.insert(locale, catalog);
        }
    }

    /// Returns a reference to the catalog for `locale`, if loaded.
    #[must_use]
    pub fn catalog(&self, locale: &Locale) -> Option<&Catalog> {
        self.catalogs.get(locale)
    }

    /// Returns all loaded catalogs in deterministic sorted locale order.
    #[must_use]
    pub fn catalogs(&self) -> &BTreeMap<Locale, Catalog> {
        &self.catalogs
    }

    /// Sets the active locale (catalog need not exist; fallback applies).
    pub fn set_locale(&mut self, locale: Locale) {
        self.active = Some(locale);
    }

    /// Active locale, falling back to `default_locale` when unset.
    #[must_use]
    pub fn locale(&self) -> Locale {
        self.active
            .clone()
            .unwrap_or_else(|| self.default_locale.clone())
    }

    /// Computes the active fallback chain using `default_locale`.
    #[must_use]
    pub fn fallback_chain(&self) -> Vec<Locale> {
        self.locale()
            .fallback_chain_with_default(&self.default_locale)
    }

    /// Direction of the active locale.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.locale().direction()
    }

    fn lookup_with_locale(&self, key: &str) -> Option<(Locale, &str)> {
        for locale in self.fallback_chain() {
            if let Some(text) = self.catalogs.get(&locale).and_then(|c| c.get_raw(key)) {
                return Some((locale, text));
            }
        }
        None
    }

    /// Locale-outer, suffix-inner resolution: checks all `candidates` in the most
    /// specific locale before falling back to broader locales.
    fn lookup_candidates(&self, candidates: &[String]) -> Option<(Locale, &str)> {
        for locale in self.fallback_chain() {
            if let Some(catalog) = self.catalogs.get(&locale) {
                for candidate in candidates {
                    if let Some(text) = catalog.get_raw(candidate) {
                        return Some((locale, text));
                    }
                }
            }
        }
        None
    }

    fn missing_sentinel(key: &str) -> String {
        format!("\u{27e6}{key}\u{27e7}")
    }

    /// Resolves `key` in the active locale with fallback. Missing keys
    /// return the key wrapped in `⟦ ⟧` so gaps remain visible.
    #[must_use]
    pub fn text(&self, key: &str) -> String {
        match self.lookup_with_locale(key) {
            Some((_, text)) => text.to_string(),
            None => Self::missing_sentinel(key),
        }
    }

    /// Whether `key` resolves in any catalog in the active fallback chain.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.lookup_with_locale(key).is_some()
    }

    /// Resolves `key` and interpolates `{name}` placeholders using Unicode BiDi
    /// isolates (`LRI`/`RLI` + `PDI`) relative to the resolved locale's direction.
    #[must_use]
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        match self.lookup_with_locale(key) {
            Some((loc, text)) => interpolate(text, args, loc.direction()),
            None => Self::missing_sentinel(key),
        }
    }

    fn gender_candidates(key: &str, gender: Gender) -> Vec<String> {
        let mut candidates = Vec::with_capacity(3);
        candidates.push(format!("{key}.{}", gender.suffix()));
        if gender != Gender::Neutral {
            candidates.push(format!("{key}.neutral"));
        }
        candidates.push(key.to_string());
        candidates
    }

    /// Gendered variant using locale-outer, suffix-inner fallback:
    /// in each locale of the fallback chain, tries `key.<gender>`, then
    /// `key.neutral`, then plain `key`.
    #[must_use]
    pub fn gendered(&self, key: &str, gender: Gender) -> String {
        let candidates = Self::gender_candidates(key, gender);
        match self.lookup_candidates(&candidates) {
            Some((_, text)) => text.to_string(),
            None => Self::missing_sentinel(key),
        }
    }

    /// Gendered variant with `{name}` placeholder interpolation and BiDi isolation.
    #[must_use]
    pub fn gendered_format(&self, key: &str, gender: Gender, args: &[(&str, &str)]) -> String {
        let candidates = Self::gender_candidates(key, gender);
        match self.lookup_candidates(&candidates) {
            Some((loc, text)) => interpolate(text, args, loc.direction()),
            None => Self::missing_sentinel(key),
        }
    }

    fn lookup_plural(&self, key: &str, n: u64) -> Option<(Locale, &str)> {
        for locale in self.fallback_chain() {
            let Some(catalog) = self.catalogs.get(&locale) else {
                continue;
            };
            let category = plural_category(&locale, n);
            let primary = format!("{key}.{}", category.suffix());
            if let Some(text) = catalog.get_raw(&primary) {
                return Some((locale, text));
            }
            if category != Plural::Other {
                let other = format!("{key}.other");
                if let Some(text) = catalog.get_raw(&other) {
                    return Some((locale, text));
                }
            }
            if let Some(text) = catalog.get_raw(key) {
                return Some((locale, text));
            }
        }
        None
    }

    /// Pluralized variant for count `n` using locale-outer, suffix-inner fallback:
    /// in each locale, tries `key.<category>`, `key.other`, then plain `key`,
    /// interpolating `{n}` with BiDi isolation.
    #[must_use]
    pub fn plural(&self, key: &str, n: u64) -> String {
        self.plural_format(key, n, &[])
    }

    /// Pluralized variant for count `n` with additional `{name}` interpolation arguments.
    ///
    /// `{n}` is automatically bound to `n.to_string()` unless overridden in `args`.
    #[must_use]
    pub fn plural_format(&self, key: &str, n: u64, args: &[(&str, &str)]) -> String {
        let n_str = n.to_string();
        let mut combined = Vec::with_capacity(args.len() + 1);
        combined.extend_from_slice(args);
        if !args.iter().any(|(k, _)| *k == "n") {
            combined.push(("n", n_str.as_str()));
        }
        match self.lookup_plural(key, n) {
            Some((loc, text)) => interpolate(text, &combined, loc.direction()),
            None => Self::missing_sentinel(key),
        }
    }

    /// Combined gendered and pluralized formatting using locale-outer, suffix-inner fallback.
    ///
    /// In each locale, checks `key.<gender>.<plural>`, `key.<gender>.other`, `key.<gender>`,
    /// `key.neutral.<plural>`, `key.neutral.other`, `key.neutral`, `key.<plural>`,
    /// `key.other`, and plain `key`.
    #[must_use]
    pub fn gendered_plural_format(
        &self,
        key: &str,
        gender: Gender,
        n: u64,
        args: &[(&str, &str)],
    ) -> String {
        let n_str = n.to_string();
        let mut combined = Vec::with_capacity(args.len() + 1);
        combined.extend_from_slice(args);
        if !args.iter().any(|(k, _)| *k == "n") {
            combined.push(("n", n_str.as_str()));
        }
        for locale in self.fallback_chain() {
            let Some(catalog) = self.catalogs.get(&locale) else {
                continue;
            };
            let cat = plural_category(&locale, n).suffix();
            let gs = gender.suffix();
            let candidates = [
                format!("{key}.{gs}.{cat}"),
                format!("{key}.{gs}.other"),
                format!("{key}.{gs}"),
                format!("{key}.neutral.{cat}"),
                format!("{key}.neutral.other"),
                format!("{key}.neutral"),
                format!("{key}.{cat}"),
                format!("{key}.other"),
                key.to_string(),
            ];
            for candidate in &candidates {
                if let Some(text) = catalog.get_raw(candidate) {
                    return interpolate(text, &combined, loc_dir(&locale));
                }
            }
        }
        Self::missing_sentinel(key)
    }

    /// Keys present in `reference` catalog locale but missing in the active fallback
    /// chain, sorted deterministically.
    #[must_use]
    pub fn missing_keys(&self, reference: &Locale) -> Vec<String> {
        let Some(reference_catalog) = self.catalogs.get(reference) else {
            return Vec::new();
        };
        reference_catalog
            .keys()
            .filter(|key| !self.has(key))
            .map(str::to_string)
            .collect()
    }

    /// Checks every loaded catalog against `reference` for malformed `{placeholder}`
    /// syntax or placeholder-set drift (`missing` / `extra` placeholders).
    ///
    /// Results are returned in deterministic `(locale, key)` order.
    #[must_use]
    pub fn placeholder_parity_warnings(&self, reference: &Locale) -> Vec<PlaceholderParityWarning> {
        let mut warnings = Vec::new();
        let ref_catalog = self.catalogs.get(reference);
        let mut ref_parsed: BTreeMap<&str, Result<BTreeSet<String>, String>> = BTreeMap::new();

        if let Some(rc) = ref_catalog {
            for (k, v) in rc.iter() {
                let parsed = extract_placeholders(v);
                if let Err(err) = &parsed {
                    warnings.push(PlaceholderParityWarning {
                        locale: reference.clone(),
                        key: k.to_string(),
                        missing: Vec::new(),
                        extra: Vec::new(),
                        syntax_error: Some(err.clone()),
                    });
                }
                ref_parsed.insert(k, parsed);
            }
        }

        for (loc, cat) in &self.catalogs {
            if loc == reference {
                continue;
            }
            for (k, v) in cat.iter() {
                match extract_placeholders(v) {
                    Err(err) => {
                        warnings.push(PlaceholderParityWarning {
                            locale: loc.clone(),
                            key: k.to_string(),
                            missing: Vec::new(),
                            extra: Vec::new(),
                            syntax_error: Some(err),
                        });
                    }
                    Ok(actual) => {
                        if let Some(Ok(expected)) = ref_parsed.get(k) {
                            if actual != *expected {
                                let missing: Vec<String> =
                                    expected.difference(&actual).cloned().collect();
                                let extra: Vec<String> =
                                    actual.difference(expected).cloned().collect();
                                warnings.push(PlaceholderParityWarning {
                                    locale: loc.clone(),
                                    key: k.to_string(),
                                    missing,
                                    extra,
                                    syntax_error: None,
                                });
                            }
                        }
                    }
                }
            }
        }

        warnings.sort_by(|a, b| a.locale.cmp(&b.locale).then_with(|| a.key.cmp(&b.key)));
        warnings
    }
}

/// A deterministic placeholder parity or syntax warning for a `(locale, key)` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceholderParityWarning {
    /// Locale where the issue was detected.
    pub locale: Locale,
    /// Localization key with mismatched or malformed placeholders.
    pub key: String,
    /// Placeholders present in the reference locale but missing here.
    pub missing: Vec<String>,
    /// Placeholders present here that do not exist in the reference locale.
    pub extra: Vec<String>,
    /// Parse error if `{...}` syntax in this string is invalid.
    pub syntax_error: Option<String>,
}

fn loc_dir(locale: &Locale) -> Direction {
    locale.direction()
}

/// Extracts all `{identifier}` placeholder names from a localization template.
///
/// Escaped `{{` and `}}` are treated as literal braces. Placeholder names must
/// match `[A-Za-z_][A-Za-z0-9_]*`. Unclosed `{`, stray `}`, empty `{}`, or
/// invalid identifiers return `Err`.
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

/// Interpolates `{name}` placeholders with `{{` / `}}` literal brace escaping
/// and Unicode BiDi isolation.
///
/// Unknown placeholders are left untouched so authoring errors stay visible.
#[must_use]
pub fn interpolate(template: &str, args: &[(&str, &str)], base: Direction) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                    out.push('{');
                    i += 2;
                    continue;
                }
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'}' && bytes[end] != b'{' {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == b'}' {
                    let name = &template[start..end];
                    match args.iter().find(|(key, _)| *key == name) {
                        Some((_, value)) => out.push_str(&isolate(value, base)),
                        None => {
                            out.push('{');
                            out.push_str(name);
                            out.push('}');
                        }
                    }
                    i = end + 1;
                } else {
                    out.push('{');
                    i += 1;
                }
            }
            b'}' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                    out.push('}');
                    i += 2;
                } else {
                    out.push('}');
                    i += 1;
                }
            }
            _ => {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'{' && bytes[i] != b'}' {
                    i += 1;
                }
                out.push_str(&template[start..i]);
            }
        }
    }

    out
}

/// Wraps `value` in Unicode BiDi isolates (`LRI`/`PDI` or `RLI`/`PDI`) whenever
/// its directionality conflicts with the surrounding `base` direction.
#[must_use]
pub fn isolate(value: &str, base: Direction) -> String {
    let value_dir = detect_direction(value);
    match (base, value_dir) {
        (Direction::Rtl, Some(Direction::Ltr)) => format!("{BIDI_LRI}{value}{BIDI_PDI}"),
        (Direction::Rtl, None) if value.chars().any(|c| c.is_ascii_digit()) => {
            format!("{BIDI_LRI}{value}{BIDI_PDI}")
        }
        (Direction::Ltr, Some(Direction::Rtl)) => format!("{BIDI_RLI}{value}{BIDI_PDI}"),
        _ => value.to_string(),
    }
}

/// First strong directional character decides; digits (ASCII and Arabic-Indic)
/// and punctuation are weak/neutral and skipped. Returns `None` for neutral-only text.
#[must_use]
pub fn detect_direction(text: &str) -> Option<Direction> {
    for ch in text.chars() {
        if is_arabic_indic_digit(ch) {
            continue;
        }
        if is_rtl_strong_char(ch) {
            return Some(Direction::Rtl);
        }
        if ch.is_alphabetic() {
            return Some(Direction::Ltr);
        }
    }
    None
}

fn is_arabic_indic_digit(ch: char) -> bool {
    matches!(ch, '\u{0660}'..='\u{0669}' | '\u{06f0}'..='\u{06f9}')
}

fn is_rtl_strong_char(ch: char) -> bool {
    (is_arabic_char(ch) && !is_arabic_indic_digit(ch))
        || matches!(
            ch,
            '\u{0590}'..='\u{05ff}'
                | '\u{0700}'..='\u{074f}'
                | '\u{0780}'..='\u{07bf}'
                | '\u{07c0}'..='\u{07ff}'
                | '\u{0870}'..='\u{089f}'
        )
}

/// Whether `ch` is in an Arabic Unicode block.
#[must_use]
pub fn is_arabic_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{0600}'..='\u{06ff}'
            | '\u{0750}'..='\u{077f}'
            | '\u{08a0}'..='\u{08ff}'
            | '\u{fb50}'..='\u{fdff}'
            | '\u{fe70}'..='\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Unicode-escaped Arabic fixtures (zero raw Arabic codepoints in .rs).
    const AR_NEW_GAME: &str =
        "\u{0644}\u{0639}\u{0628}\u{0629} \u{062c}\u{062f}\u{064a}\u{062f}\u{0629}";
    const AR_WELCOME: &str = "\u{0623}\u{0647}\u{0644}\u{0627}\u{064b} \u{064a}\u{0627} {name}\u{060c} \u{0645}\u{0639}\u{0627}\u{0643} {amount} \u{062c}\u{0646}\u{064a}\u{0647}";
    const AR_NOUR: &str = "\u{0646}\u{0648}\u{0631}";
    const AR_MARHABA: &str = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}";
    const AR_STOCK_ZERO: &str =
        "\u{062e}\u{0644}\u{0635} \u{0627}\u{0644}\u{0646}\u{0647}\u{0627}\u{0631}\u{062f}\u{0647}";
    const AR_STOCK_ONE: &str = "\u{0628}\u{0627}\u{0642}\u{064a} \u{0639}\u{0644}\u{0628}\u{0629} \u{0648}\u{0627}\u{062d}\u{062f}\u{0629}";
    const AR_STOCK_TWO: &str =
        "\u{0628}\u{0627}\u{0642}\u{064a} \u{0639}\u{0644}\u{0628}\u{062a}\u{064a}\u{0646}";
    const AR_STOCK_FEW: &str = "\u{0628}\u{0627}\u{0642}\u{064a} {n} \u{0639}\u{0644}\u{0628}";
    const AR_STOCK_MANY: &str =
        "\u{0628}\u{0627}\u{0642}\u{064a} {n} \u{0639}\u{0644}\u{0628}\u{0629}";
    const AR_STOCK_UNIT: &str = "\u{0639}\u{0644}\u{0628}\u{0629}";
    const AR_OWNER_MASC: &str = "\u{0625}\u{0646}\u{062a} \u{0628}\u{0642}\u{064a}\u{062a} \u{0635}\u{0627}\u{062d}\u{0628} \u{0627}\u{0644}\u{0645}\u{0643}\u{0627}\u{0646}";
    const AR_OWNER_FEM: &str = "\u{0625}\u{0646}\u{062a}\u{0650} \u{0628}\u{0642}\u{064a}\u{062a}\u{0650} \u{0635}\u{0627}\u{062d}\u{0628}\u{0629} \u{0627}\u{0644}\u{0645}\u{0643}\u{0627}\u{0646}";
    const AR_OWNER_NEUTRAL: &str = "\u{0627}\u{0644}\u{0645}\u{0643}\u{0627}\u{0646} \u{0628}\u{0642}\u{0649} \u{0623}\u{0645}\u{0627}\u{0646}\u{0629} \u{0641}\u{064a} \u{0625}\u{064a}\u{062f}\u{0643}";
    const AR_SAHIB: &str = "\u{0635}\u{0627}\u{062d}\u{0628}";
    const AR_SAHIBA: &str = "\u{0635}\u{0627}\u{062d}\u{0628}\u{0629}";
    const AR_AMANA: &str = "\u{0623}\u{0645}\u{0627}\u{0646}\u{0629}";

    fn localizer() -> Localizer {
        let (ar, rejected) = Catalog::from_pairs(
            Locale::new("ar-EG"),
            [
                ("menu.new_game", AR_NEW_GAME),
                ("menu.welcome", AR_WELCOME),
                ("stock.zero", AR_STOCK_ZERO),
                ("stock.one", AR_STOCK_ONE),
                ("stock.two", AR_STOCK_TWO),
                ("stock.few", AR_STOCK_FEW),
                ("stock.many", AR_STOCK_MANY),
                ("stock.other", AR_STOCK_MANY),
                ("owner.masc", AR_OWNER_MASC),
                ("owner.fem", AR_OWNER_FEM),
                ("owner.neutral", AR_OWNER_NEUTRAL),
                ("blank", "   "),
            ],
        );
        assert_eq!(rejected, 1);
        let (en, _) = Catalog::from_pairs(
            Locale::new("en"),
            [
                ("menu.new_game", "New Game"),
                ("menu.only_en", "Only English"),
                ("stock.one", "{n} pack left"),
                ("stock.other", "{n} packs left"),
            ],
        );
        let mut loc = Localizer::new();
        loc.add_catalog(en);
        loc.add_catalog(ar);
        loc.set_locale(Locale::new("ar-EG"));
        loc
    }

    #[test]
    fn arabic_locale_is_rtl_and_falls_back() {
        let loc = localizer();
        assert_eq!(loc.direction(), Direction::Rtl);
        assert_eq!(loc.text("menu.new_game"), AR_NEW_GAME);
        assert_eq!(loc.text("menu.only_en"), "Only English");
        assert!(loc.text("menu.missing").contains("menu.missing"));
        assert!(!loc.has("blank"));
    }

    #[test]
    fn arabic_six_plural_forms() {
        let loc = localizer();
        assert_eq!(loc.plural("stock", 0), AR_STOCK_ZERO);
        assert_eq!(loc.plural("stock", 1), AR_STOCK_ONE);
        assert_eq!(loc.plural("stock", 2), AR_STOCK_TWO);
        assert!(loc.plural("stock", 5).contains('5'));
        assert!(loc.plural("stock", 25).contains(AR_STOCK_UNIT));
        assert_eq!(plural_category(&Locale::new("ar"), 100), Plural::Other);
        assert_eq!(plural_category(&Locale::new("ar"), 103), Plural::Few);
        assert_eq!(plural_category(&Locale::new("en"), 1), Plural::One);
        assert_eq!(plural_category(&Locale::new("en"), 2), Plural::Other);
    }

    #[test]
    fn gender_variants_and_neutral_fallback() {
        let loc = localizer();
        assert!(loc.gendered("owner", Gender::Masc).contains(AR_SAHIB));
        assert!(loc.gendered("owner", Gender::Fem).contains(AR_SAHIBA));
        assert!(loc.gendered("owner", Gender::Neutral).contains(AR_AMANA));
    }

    #[test]
    fn bidi_isolate_uses_rli_for_rtl_in_ltr_and_lri_for_ltr_or_digits_in_rtl() {
        // RTL value inside LTR base MUST use RLI (U+2067) ... PDI (U+2069), never LRI.
        let ltr_with_ar = interpolate("Welcome {name}!", &[("name", AR_NOUR)], Direction::Ltr);
        let expected_rli = format!("Welcome {BIDI_RLI}{AR_NOUR}{BIDI_PDI}!");
        assert_eq!(ltr_with_ar, expected_rli);
        assert!(!ltr_with_ar.contains(BIDI_LRI));

        // LTR value inside RTL base MUST use LRI (U+2066) ... PDI (U+2069).
        let rtl_with_en = interpolate(
            AR_WELCOME,
            &[("name", "Alex"), ("amount", "285")],
            Direction::Rtl,
        );
        assert!(rtl_with_en.contains(&format!("{BIDI_LRI}Alex{BIDI_PDI}")));
        assert!(rtl_with_en.contains(&format!("{BIDI_LRI}285{BIDI_PDI}")));
        assert!(!rtl_with_en.contains(BIDI_RLI));

        // Same-direction values are NOT wrapped.
        let rtl_with_ar = interpolate(
            AR_WELCOME,
            &[("name", AR_NOUR), ("amount", "285")],
            Direction::Rtl,
        );
        assert!(!rtl_with_ar.contains(&format!("{BIDI_RLI}{AR_NOUR}")));
        assert!(!rtl_with_ar.contains(&format!("{BIDI_LRI}{AR_NOUR}")));
        assert!(rtl_with_ar.contains(AR_NOUR));

        // Hostile: neutral punctuation without digits is not wrapped in RTL.
        assert_eq!(isolate("...", Direction::Rtl), "...");
        // Hostile: LTR digits in LTR base are not wrapped.
        assert_eq!(isolate("285", Direction::Ltr), "285");
    }

    #[test]
    fn locale_outer_suffix_inner_fallback_never_leaks_foreign_locale() {
        // Hostile: ar-EG has `greet.neutral` only; en has `greet.masc`.
        // Locale-outer MUST choose ar-EG's `greet.neutral`, NOT en's `greet.masc`!
        let (ar, _) = Catalog::from_pairs(
            Locale::new("ar-EG"),
            [
                ("greet.neutral", AR_OWNER_NEUTRAL),
                ("cups.other", AR_STOCK_MANY),
            ],
        );
        let (en, _) = Catalog::from_pairs(
            Locale::new("en"),
            [
                ("greet.masc", "English Masculine"),
                ("cups.one", "{n} English cup"),
                ("cups.other", "{n} English cups"),
            ],
        );
        let mut loc = Localizer::new();
        loc.add_catalog(en);
        loc.add_catalog(ar);
        loc.set_locale(Locale::new("ar-EG"));

        assert_eq!(loc.gendered("greet", Gender::Masc), AR_OWNER_NEUTRAL);
        // Plural: ar-EG has `cups.other` (no `cups.one`), en has `cups.one`.
        // Locale-outer MUST stay in ar-EG and pick `cups.other`, NOT en's `cups.one`!
        let cups1 = loc.plural("cups", 1);
        assert!(cups1.contains(AR_STOCK_UNIT), "got: {cups1}");
        assert!(!cups1.contains("English"), "leaked English: {cups1}");
    }

    #[test]
    fn gendered_and_plural_format_with_args() {
        let (ar, _) = Catalog::from_pairs(
            Locale::new("ar-EG"),
            [
                (
                    "greet.fem",
                    "{name}: \u{0623}\u{0647}\u{0644}\u{0627}\u{064b} {code}",
                ),
                (
                    "order.few",
                    "{customer}: {n} \u{0639}\u{0644}\u{0628} ({item})",
                ),
            ],
        );
        let mut loc = Localizer::with_default_locale(Locale::new("ar-EG"));
        loc.add_catalog(ar);

        let g = loc.gendered_format(
            "greet",
            Gender::Fem,
            &[("name", AR_NOUR), ("code", "VIP-7")],
        );
        assert!(g.contains(AR_NOUR));
        assert!(g.contains(&format!("{BIDI_LRI}VIP-7{BIDI_PDI}")));

        let p = loc.plural_format("order", 5, &[("customer", AR_NOUR), ("item", "Tea")]);
        assert!(p.contains(&format!("{BIDI_LRI}5{BIDI_PDI}")));
        assert!(p.contains(&format!("{BIDI_LRI}Tea{BIDI_PDI}")));
        assert!(p.contains(AR_NOUR));
    }

    #[test]
    fn double_brace_escaping_and_hostile_braces() {
        assert_eq!(
            interpolate(
                "Literal {{name}} and real {name}",
                &[("name", "Nour")],
                Direction::Ltr
            ),
            "Literal {name} and real Nour"
        );
        assert_eq!(
            interpolate("{{{name}}}", &[("name", "X")], Direction::Ltr),
            "{X}"
        );
        assert_eq!(
            interpolate("{{}} and }}}}", &[], Direction::Ltr),
            "{} and }}"
        );
        // Hostile unclosed / nested braces must not panic and still interpolate later valid tokens.
        assert_eq!(
            interpolate("broken {foo {bar}", &[("bar", "ok")], Direction::Ltr),
            "broken {foo ok"
        );
        assert_eq!(interpolate("trailing {", &[], Direction::Ltr), "trailing {");
        assert_eq!(interpolate("stray }", &[], Direction::Ltr), "stray }");
    }

    #[test]
    fn configurable_default_locale_replaces_hardcoded_en() {
        let mut loc = Localizer::with_default_locale(Locale::new("ar-EG"));
        let (ar, _) = Catalog::from_pairs(Locale::new("ar"), [("k", AR_NEW_GAME)]);
        let (en, _) = Catalog::from_pairs(
            Locale::new("en"),
            [("k", "English"), ("only_en", "Only EN")],
        );
        loc.add_catalog(ar);
        loc.add_catalog(en);
        loc.set_locale(Locale::new("fr-CA"));

        let chain: Vec<String> = loc
            .fallback_chain()
            .into_iter()
            .map(|l| l.code().to_string())
            .collect();
        assert_eq!(chain, vec!["fr-ca", "fr", "ar-eg", "ar"]);
        assert_eq!(loc.text("k"), AR_NEW_GAME);
        // Must NOT leak into "en" since default_locale is "ar-EG".
        assert!(!loc.has("only_en"));
        assert_eq!(loc.text("only_en"), "\u{27e6}only_en\u{27e7}");
    }

    #[test]
    fn direction_detection_skips_ascii_and_arabic_indic_digits() {
        let ar_with_ascii = format!("123 {AR_MARHABA}");
        assert_eq!(detect_direction(&ar_with_ascii), Some(Direction::Rtl));
        assert_eq!(detect_direction("... hello"), Some(Direction::Ltr));
        assert_eq!(detect_direction("123 !"), None);
        // Arabic-Indic digits alone are weak, not strong RTL.
        assert_eq!(detect_direction("\u{0661}\u{0662}\u{0663}"), None);
        assert_eq!(
            detect_direction("\u{0661}\u{0662}\u{0663} hello"),
            Some(Direction::Ltr)
        );
    }

    #[test]
    fn extract_placeholders_handles_escapes_and_rejects_malformed() {
        let ok = extract_placeholders("Hello {{literal}} {player} and {count_2}!").unwrap();
        assert_eq!(
            ok.into_iter().collect::<Vec<_>>(),
            vec!["count_2".to_string(), "player".to_string()]
        );
        assert!(extract_placeholders("{{}}").unwrap().is_empty());
        assert!(extract_placeholders("Unclosed {abc").is_err());
        assert!(extract_placeholders("Stray }").is_err());
        assert!(extract_placeholders("Empty {}").is_err());
        assert!(extract_placeholders("DigitStart {123}").is_err());
        assert!(extract_placeholders("Nested {a{b}}").is_err());
    }

    #[test]
    fn multilingual_cldr_plural_rules() {
        // French: 0 and 1 are One, exact millions are Many, rest are Other.
        let fr = Locale::new("fr-FR");
        assert_eq!(plural_category(&fr, 0), Plural::One);
        assert_eq!(plural_category(&fr, 1), Plural::One);
        assert_eq!(plural_category(&fr, 2), Plural::Other);
        assert_eq!(plural_category(&fr, 1_000_000), Plural::Many);
        assert_eq!(plural_category(&fr, 1_000_001), Plural::Other);

        // Portuguese: BR treats 0/1 as One; PT-PT treats only 1 as One.
        assert_eq!(plural_category(&Locale::new("pt-BR"), 0), Plural::One);
        assert_eq!(plural_category(&Locale::new("pt-PT"), 0), Plural::Other);
        assert_eq!(plural_category(&Locale::new("pt-PT"), 1), Plural::One);
        assert_eq!(
            plural_category(&Locale::new("pt-PT"), 2_000_000),
            Plural::Many
        );

        // Spanish / Italian: 1 is One, exact millions are Many.
        for code in ["es", "it", "ca"] {
            let loc = Locale::new(code);
            assert_eq!(plural_category(&loc, 0), Plural::Other);
            assert_eq!(plural_category(&loc, 1), Plural::One);
            assert_eq!(plural_category(&loc, 2), Plural::Other);
            assert_eq!(plural_category(&loc, 1_000_000), Plural::Many);
        }

        // CJK & SE-Asian invariant languages: always Other.
        for code in [
            "zh", "zh-Hans", "zh-Hant", "ja", "ko", "vi", "th", "id", "ms",
        ] {
            let loc = Locale::new(code);
            for n in [0, 1, 2, 5, 11, 100] {
                assert_eq!(plural_category(&loc, n), Plural::Other, "{code} n={n}");
            }
        }

        // East Slavic (Russian/Ukrainian/Belarusian).
        for code in ["ru", "uk", "be"] {
            let loc = Locale::new(code);
            assert_eq!(plural_category(&loc, 0), Plural::Many);
            assert_eq!(plural_category(&loc, 1), Plural::One);
            assert_eq!(plural_category(&loc, 2), Plural::Few);
            assert_eq!(plural_category(&loc, 5), Plural::Many);
            assert_eq!(plural_category(&loc, 11), Plural::Many);
            assert_eq!(plural_category(&loc, 21), Plural::One);
            assert_eq!(plural_category(&loc, 22), Plural::Few);
            assert_eq!(plural_category(&loc, 25), Plural::Many);
        }

        // Polish.
        let pl = Locale::new("pl");
        assert_eq!(plural_category(&pl, 0), Plural::Many);
        assert_eq!(plural_category(&pl, 1), Plural::One);
        assert_eq!(plural_category(&pl, 2), Plural::Few);
        assert_eq!(plural_category(&pl, 5), Plural::Many);
        assert_eq!(plural_category(&pl, 12), Plural::Many);
        assert_eq!(plural_category(&pl, 22), Plural::Few);
    }

    #[test]
    fn phase_d_cldr_plural_spot_checks_ar_en_and_other_locales() {
        let ar = Locale::new("ar");
        let ar_eg = Locale::new("ar-EG");
        let ar_uscore = Locale::new("ar_EG");
        assert_eq!(ar_uscore.code(), "ar-eg");
        assert_eq!(ar_uscore.direction(), Direction::Rtl);

        let ar_cases = [
            (0, Plural::Zero),
            (1, Plural::One),
            (2, Plural::Two),
            (3, Plural::Few),
            (10, Plural::Few),
            (11, Plural::Many),
            (99, Plural::Many),
            (100, Plural::Other),
            (101, Plural::Other),
            (102, Plural::Other),
            (103, Plural::Few),
            (110, Plural::Few),
            (111, Plural::Many),
            (199, Plural::Many),
            (200, Plural::Other),
            (1000, Plural::Other),
            (1002, Plural::Other),
            (1003, Plural::Few),
            (1011, Plural::Many),
        ];
        for (n, expected) in ar_cases {
            assert_eq!(plural_category(&ar, n), expected, "ar n={n}");
            assert_eq!(plural_category(&ar_eg, n), expected, "ar-EG n={n}");
            assert_eq!(plural_category(&ar_uscore, n), expected, "ar_EG n={n}");
        }

        let en = Locale::new("en-US");
        assert_eq!(en.direction(), Direction::Ltr);
        for (n, expected) in [
            (0, Plural::Other),
            (1, Plural::One),
            (2, Plural::Other),
            (11, Plural::Other),
            (21, Plural::Other),
            (100, Plural::Other),
        ] {
            assert_eq!(plural_category(&en, n), expected, "en n={n}");
        }
    }

    #[test]
    fn phase_d_bcp47_fallback_chain_and_missing_key_sentinels() {
        let chain = Locale::new("ar_Arab_EG").fallback_chain();
        let codes: Vec<&str> = chain.iter().map(Locale::code).collect();
        assert_eq!(codes, vec!["ar-arab-eg", "ar-arab", "ar", "en"]);

        let zh = Locale::new("zh-Hans-CN").fallback_chain_with_default(&Locale::new("ar-EG"));
        let zh_codes: Vec<&str> = zh.iter().map(Locale::code).collect();
        assert_eq!(zh_codes, vec!["zh-hans-cn", "zh-hans", "zh", "ar-eg", "ar"]);

        let loc = localizer();
        assert_eq!(loc.text("does.not.exist"), "\u{27e6}does.not.exist\u{27e7}");
        assert_eq!(
            loc.format("does.not.exist", &[("n", "5")]),
            "\u{27e6}does.not.exist\u{27e7}"
        );
        assert_eq!(
            loc.plural("does.not.exist", 3),
            "\u{27e6}does.not.exist\u{27e7}"
        );
        assert_eq!(
            loc.gendered("does.not.exist", Gender::Fem),
            "\u{27e6}does.not.exist\u{27e7}"
        );
        assert_eq!(
            loc.gendered_plural_format("does.not.exist", Gender::Masc, 2, &[]),
            "\u{27e6}does.not.exist\u{27e7}"
        );
    }

    #[test]
    fn phase_d_placeholder_parity_warnings_detect_missing_extra_and_syntax() {
        let mut loc = Localizer::new();
        let (en, _) = Catalog::from_pairs(
            Locale::new("en"),
            [
                ("greet", "Hello {name}, you have {count} coins {{ok}}"),
                ("bad_ref", "Broken {unclosed"),
            ],
        );
        let (ar, _) = Catalog::from_pairs(
            Locale::new("ar"),
            [
                (
                    "greet",
                    "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} {name} {bonus}",
                ),
                ("bad_ar", "\u{062e}\u{0637}\u{0623} {123}"),
            ],
        );
        loc.add_catalog(en);
        loc.add_catalog(ar);

        let warnings = loc.placeholder_parity_warnings(&Locale::new("en"));
        assert_eq!(warnings.len(), 3, "got {warnings:?}");

        let ar_bad = warnings
            .iter()
            .find(|w| w.locale == Locale::new("ar") && w.key == "bad_ar")
            .unwrap();
        assert!(ar_bad.syntax_error.is_some());

        let ar_greet = warnings
            .iter()
            .find(|w| w.locale == Locale::new("ar") && w.key == "greet")
            .unwrap();
        assert_eq!(ar_greet.missing, vec!["count"]);
        assert_eq!(ar_greet.extra, vec!["bonus"]);
        assert!(ar_greet.syntax_error.is_none());

        let en_bad = warnings
            .iter()
            .find(|w| w.locale == Locale::new("en") && w.key == "bad_ref")
            .unwrap();
        assert!(en_bad.syntax_error.is_some());
    }
}
