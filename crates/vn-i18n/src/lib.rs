//! vn-i18n — localization sub-engine.
//!
//! Design notes (ideas adapted from Layla's extracted vn-i18n, rebuilt
//! with clean boundaries): this crate resolves *which* string to show —
//! locale catalogs, Arabic CLDR plural selection, gender variants,
//! placeholder interpolation with BiDi isolation, direction detection.
//! It has no UI, media, or platform dependency. Shaping Arabic glyphs
//! and rasterising them is the shell's job (cosmic-text/HarfBuzz class
//! shaper); this crate always returns logical-order text.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::fmt;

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
    /// Create a locale from a BCP-47-ish code; stored lowercased.
    pub fn new(code: &str) -> Self {
        Self(code.trim().to_ascii_lowercase())
    }
    /// The full code, e.g. `ar-eg`.
    pub fn code(&self) -> &str {
        &self.0
    }
    /// Primary language subtag, e.g. `ar` for `ar-eg`.
    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }
    /// Base direction of the language.
    pub fn direction(&self) -> Direction {
        match self.language() {
            "ar" | "fa" | "ur" | "he" | "ps" | "sd" | "ug" | "yi" => Direction::Rtl,
            _ => Direction::Ltr,
        }
    }
    /// Fallback chain: `ar-eg` -> `ar` -> `en`.
    pub fn fallback_chain(&self) -> Vec<Locale> {
        let mut chain = vec![self.clone()];
        if self.language() != self.code() {
            chain.push(Locale::new(self.language()));
        }
        if self.language() != "en" {
            chain.push(Locale::new("en"));
        }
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
    fn suffix(self) -> &'static str {
        match self {
            Gender::Masc => "masc",
            Gender::Fem => "fem",
            Gender::Neutral => "neutral",
        }
    }
}

/// CLDR plural category. Arabic uses all six; English uses one/other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plural {
    /// Arabic: n = 0.
    Zero,
    /// n = 1.
    One,
    /// Arabic: n = 2.
    Two,
    /// Arabic: n % 100 in 3..=10.
    Few,
    /// Arabic: n % 100 in 11..=99.
    Many,
    /// Everything else.
    Other,
}

impl Plural {
    fn suffix(self) -> &'static str {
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

/// CLDR plural category for `n` in `locale` (integer rules).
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
        _ => {
            if n == 1 {
                Plural::One
            } else {
                Plural::Other
            }
        }
    }
}

/// One locale's string table. Keys are stable dotted ids
/// (`menu.new_game`, `vs.d1.open.001`); variants append suffixes
/// (`.masc`, `.few`, ...). Empty translations are rejected at insert
/// time so a blank string can never shadow a real fallback.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    locale: Option<Locale>,
    entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Empty catalog for `locale`.
    pub fn new(locale: Locale) -> Self {
        Self {
            locale: Some(locale),
            entries: BTreeMap::new(),
        }
    }
    /// Build from `(key, text)` pairs; empty/whitespace text is skipped
    /// and reported in the returned count of rejected entries.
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
    /// Insert one entry. Returns false (and stores nothing) for empty
    /// or whitespace-only text.
    pub fn insert(&mut self, key: String, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        self.entries.insert(key, text);
        true
    }
    /// The catalog locale, if set.
    pub fn locale(&self) -> Option<&Locale> {
        self.locale.as_ref()
    }
    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    /// Whether the catalog is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// Raw lookup without fallback or interpolation.
    pub fn get_raw(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }
    /// All keys, sorted (BTree order) for parity checks in tools.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
}

/// A set of catalogs with locale fallback resolution.
#[derive(Clone, Debug, Default)]
pub struct Localizer {
    catalogs: BTreeMap<Locale, Catalog>,
    active: Option<Locale>,
}

impl Localizer {
    /// Empty localizer; add catalogs then set the active locale.
    pub fn new() -> Self {
        Self::default()
    }
    /// Add or replace a catalog.
    pub fn add_catalog(&mut self, catalog: Catalog) {
        if let Some(locale) = catalog.locale().cloned() {
            if self.active.is_none() {
                self.active = Some(locale.clone());
            }
            self.catalogs.insert(locale, catalog);
        }
    }
    /// Set the active locale (catalog need not exist; fallback applies).
    pub fn set_locale(&mut self, locale: Locale) {
        self.active = Some(locale);
    }
    /// Active locale, defaulting to English.
    pub fn locale(&self) -> Locale {
        self.active.clone().unwrap_or_else(|| Locale::new("en"))
    }
    /// Direction of the active locale.
    pub fn direction(&self) -> Direction {
        self.locale().direction()
    }
    fn lookup(&self, key: &str) -> Option<&str> {
        for locale in self.locale().fallback_chain() {
            if let Some(text) = self.catalogs.get(&locale).and_then(|c| c.get_raw(key)) {
                return Some(text);
            }
        }
        None
    }
    /// Resolve `key` in the active locale with fallback. Missing keys
    /// return the key itself wrapped in `⟦ ⟧` so gaps are visible in
    /// development builds instead of silently blank.
    pub fn text(&self, key: &str) -> String {
        match self.lookup(key) {
            Some(text) => text.to_string(),
            None => format!("\u{27e6}{key}\u{27e7}"),
        }
    }
    /// Whether `key` resolves in any fallback catalog.
    pub fn has(&self, key: &str) -> bool {
        self.lookup(key).is_some()
    }
    /// Resolve with `{name}` placeholder interpolation. Values are
    /// wrapped in Unicode BiDi isolates (LRI/PDI) when the surrounding
    /// text direction differs from the value's, so numbers and Latin
    /// names cannot scramble Arabic sentence order.
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        interpolate(&self.text(key), args, self.direction())
    }
    /// Gendered variant: tries `key.masc|fem`, then `key.neutral`,
    /// then plain `key`.
    pub fn gendered(&self, key: &str, gender: Gender) -> String {
        for candidate in [
            format!("{key}.{}", gender.suffix()),
            format!("{key}.neutral"),
            key.to_string(),
        ] {
            if let Some(text) = self.lookup(&candidate) {
                return text.to_string();
            }
        }
        self.text(key)
    }
    /// Pluralized variant for count `n`: tries `key.<category>`, then
    /// `key.other`, then plain `key`; interpolates `{n}`.
    pub fn plural(&self, key: &str, n: u64) -> String {
        let category = plural_category(&self.locale(), n);
        let mut resolved = None;
        for candidate in [
            format!("{key}.{}", category.suffix()),
            format!("{key}.other"),
            key.to_string(),
        ] {
            if let Some(text) = self.lookup(&candidate) {
                resolved = Some(text.to_string());
                break;
            }
        }
        let template = resolved.unwrap_or_else(|| self.text(key));
        interpolate(&template, &[("n", &n.to_string())], self.direction())
    }
    /// Keys present in `other` catalog locale but missing here, for
    /// translation-parity reports. Sorted.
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
}

/// Interpolate `{name}` placeholders. Unknown placeholders are left
/// untouched so authoring errors stay visible.
pub fn interpolate(template: &str, args: &[(&str, &str)], base: Direction) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match args.iter().find(|(key, _)| *key == name) {
                    Some((_, value)) => out.push_str(&isolate(value, base)),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn isolate(value: &str, base: Direction) -> String {
    let value_dir = detect_direction(value);
    let needs = match (base, value_dir) {
        (Direction::Rtl, Some(Direction::Ltr)) => true,
        (Direction::Rtl, None) => value.chars().any(|c| c.is_ascii_digit()),
        (Direction::Ltr, Some(Direction::Rtl)) => true,
        _ => false,
    };
    if needs {
        format!("\u{2066}{value}\u{2069}")
    } else {
        value.to_string()
    }
}

/// First strong directional character decides; digits and punctuation
/// are weak and skipped. Returns `None` for neutral-only text.
pub fn detect_direction(text: &str) -> Option<Direction> {
    for ch in text.chars() {
        if is_arabic_char(ch) || ('\u{0590}'..='\u{05ff}').contains(&ch) {
            return Some(Direction::Rtl);
        }
        if ch.is_alphabetic() {
            return Some(Direction::Ltr);
        }
    }
    None
}

/// Whether `ch` is in an Arabic Unicode block.
pub fn is_arabic_char(ch: char) -> bool {
    matches!(ch,
        '\u{0600}'..='\u{06ff}'
        | '\u{0750}'..='\u{077f}'
        | '\u{08a0}'..='\u{08ff}'
        | '\u{fb50}'..='\u{fdff}'
        | '\u{fe70}'..='\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn localizer() -> Localizer {
        let (ar, rejected) = Catalog::from_pairs(
            Locale::new("ar-EG"),
            [
                ("menu.new_game", "لعبة جديدة"),
                ("menu.welcome", "أهلاً يا {name}، معاك {amount} جنيه"),
                ("stock.zero", "خلص النهارده"),
                ("stock.one", "باقي علبة واحدة"),
                ("stock.two", "باقي علبتين"),
                ("stock.few", "باقي {n} علب"),
                ("stock.many", "باقي {n} علبة"),
                ("stock.other", "باقي {n} علبة"),
                ("owner.masc", "إنت بقيت صاحب المكان"),
                ("owner.fem", "إنتِ بقيتِ صاحبة المكان"),
                ("owner.neutral", "المكان بقى أمانة في إيدك"),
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
        assert_eq!(loc.text("menu.new_game"), "لعبة جديدة");
        assert_eq!(loc.text("menu.only_en"), "Only English");
        assert!(loc.text("menu.missing").contains("menu.missing"));
        assert!(!loc.has("blank"));
    }

    #[test]
    fn arabic_six_plural_forms() {
        let loc = localizer();
        assert_eq!(loc.plural("stock", 0), "خلص النهارده");
        assert_eq!(loc.plural("stock", 1), "باقي علبة واحدة");
        assert_eq!(loc.plural("stock", 2), "باقي علبتين");
        assert!(loc.plural("stock", 5).contains('5'));
        assert!(loc.plural("stock", 25).contains("علبة"));
        assert_eq!(plural_category(&Locale::new("ar"), 100), Plural::Other);
        assert_eq!(plural_category(&Locale::new("ar"), 103), Plural::Few);
        assert_eq!(plural_category(&Locale::new("en"), 1), Plural::One);
        assert_eq!(plural_category(&Locale::new("en"), 2), Plural::Other);
    }

    #[test]
    fn gender_variants_and_neutral_fallback() {
        let loc = localizer();
        assert!(loc.gendered("owner", Gender::Masc).contains("صاحب"));
        assert!(loc.gendered("owner", Gender::Fem).contains("صاحبة"));
        assert!(loc.gendered("owner", Gender::Neutral).contains("أمانة"));
    }

    #[test]
    fn interpolation_isolates_numbers_in_rtl() {
        let loc = localizer();
        let text = loc.format("menu.welcome", &[("name", "نور"), ("amount", "285")]);
        assert!(text.contains("\u{2066}285\u{2069}"), "{text}");
        assert!(text.contains("نور"));
        assert_eq!(interpolate("hi {x}", &[], Direction::Ltr), "hi {x}");
    }

    #[test]
    fn direction_detection_first_strong_char() {
        assert_eq!(detect_direction("123 مرحبا"), Some(Direction::Rtl));
        assert_eq!(detect_direction("... hello"), Some(Direction::Ltr));
        assert_eq!(detect_direction("123 !"), None);
    }
}
