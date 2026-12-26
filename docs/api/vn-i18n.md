# `vn-i18n` API Summary

- **Version:** `0.1.0`
- **Purpose:** Localization for the Marko VN engine: locale catalogs, Arabic plural/gender selection, BiDi-safe interpolation. No UI or media dependencies; shells shape and render the resolved text.
- **Workspace dependencies:** None (`std`-only leaf crate)
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-i18n/src/lib.rs` | `vn-i18n` — localization sub-engine for the Marko VN Engine. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const BIDI_LRI: char = '\u` | `lib` | Unicode Left-to-Right Isolate (`U+2066`). |
| `pub const BIDI_RLI: char = '\u` | `lib` | Unicode Right-to-Left Isolate (`U+2067`). |
| `pub const BIDI_PDI: char = '\u` | `lib` | Unicode Pop Directional Isolate (`U+2069`). |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `enum` | `Direction` | `lib` | Text direction for layout and paragraph embedding. |
| `struct` | `Locale` | `lib` | A locale identifier such as `ar`, `ar-EG`, or `en`. |
| `enum` | `Gender` | `lib` | Grammatical gender variant selector for gendered strings. |
| `enum` | `Plural` | `lib` | CLDR plural category. Arabic uses all six; English uses one/other. |
| `struct` | `Catalog` | `lib` | One locale's string table. Keys are stable dotted IDs (`menu.new_game`, `vs.d1.open.001`); variants append suffixes (`.masc`, `.few`, ...). Empty or whitespace-only translations are rejected at insert time so a blank string can never shadow a real fallback. |
| `struct` | `Localizer` | `lib` | A set of catalogs with configurable default-locale fallback resolution. |

## Public Free Functions

- `pub fn plural_category(locale: &Locale, n: u64) -> Plural` (`lib`) — CLDR plural category for `n` in `locale` (integer rules).
- `pub fn extract_placeholders(text: &str) -> Result<BTreeSet<String>, String>` (`lib`) — Extracts all `{identifier}` placeholder names from a localization template.
- `pub fn interpolate(template: &str, args: &[(&str, &str)], base: Direction) -> String` (`lib`) — Interpolates `{name}` placeholders with `{{` / `}}` literal brace escaping and Unicode BiDi isolation.
- `pub fn isolate(value: &str, base: Direction) -> String` (`lib`) — Wraps `value` in Unicode BiDi isolates (`LRI`/`PDI` or `RLI`/`PDI`) whenever its directionality conflicts with the surrounding `base` direction.
- `pub fn detect_direction(text: &str) -> Option<Direction>` (`lib`) — First strong directional character decides; digits (ASCII and Arabic-Indic) and punctuation are weak/neutral and skipped. Returns `None` for neutral-only text.
- `pub fn is_arabic_char(ch: char) -> bool` (`lib`) — Whether `ch` is in an Arabic Unicode block.

## Type Methods

### `Catalog`

- `pub fn new(locale: Locale) -> Self` — Empty catalog for `locale`.
- `pub fn from_pairs<I, K, V>(locale: Locale, pairs: I) -> (Self, usize) where I: IntoIterator<Item = (K, V)>, K: Into<String>, V: Into<String>,` — Builds from `(key, text)` pairs; empty/whitespace text is skipped and reported in the returned count of rejected entries.
- `pub fn insert(&mut self, key: String, text: String) -> bool` — Inserts one entry. Returns `false` (and stores nothing) for empty or whitespace-only text.
- `pub fn locale(&self) -> Option<&Locale>` — The catalog locale, if set.
- `pub fn len(&self) -> usize` — Number of entries.
- `pub fn is_empty(&self) -> bool` — Whether the catalog is empty.
- `pub fn get_raw(&self, key: &str) -> Option<&str>` — Raw lookup without fallback or interpolation.
- `pub fn keys(&self) -> impl Iterator<Item = &str>` — All keys, sorted (`BTreeMap` order) for deterministic parity checks.
- `pub fn iter(&self) -> impl Iterator<Item = (&str, &str)>` — All `(key, value)` pairs in deterministic sorted key order.

### `Locale`

- `pub fn new(code: &str) -> Self` — Creates a locale from a BCP-47-ish code, normalized to lowercase ASCII.
- `pub fn code(&self) -> &str` — The full normalized code, e.g. `ar-eg`.
- `pub fn language(&self) -> &str` — Primary language subtag, e.g. `ar` for `ar-eg`.
- `pub fn direction(&self) -> Direction` — Base direction of the language.
- `pub fn fallback_chain(&self) -> Vec<Locale>` — Fallback chain ending at `"en"`: e.g. `ar-eg` -> `ar` -> `en`.
- `pub fn fallback_chain_with_default(&self, default_locale: &Locale) -> Vec<Locale>` — Fallback chain ending at a configurable `default_locale`.

### `Localizer`

- `pub fn new() -> Self` — Creates an empty localizer with `"en"` as the default fallback locale.
- `pub fn with_default_locale(default_locale: Locale) -> Self` — Creates an empty localizer with a custom `default_locale`.
- `pub fn set_default_locale(&mut self, default_locale: Locale)` — Sets the fallback default locale used at the end of the fallback chain.
- `pub fn default_locale(&self) -> &Locale` — Returns the configured default fallback locale.
- `pub fn add_catalog(&mut self, catalog: Catalog)` — Adds or replaces a catalog.
- `pub fn catalog(&self, locale: &Locale) -> Option<&Catalog>` — Returns a reference to the catalog for `locale`, if loaded.
- `pub fn catalogs(&self) -> &BTreeMap<Locale, Catalog>` — Returns all loaded catalogs in deterministic sorted locale order.
- `pub fn set_locale(&mut self, locale: Locale)` — Sets the active locale (catalog need not exist; fallback applies).
- `pub fn locale(&self) -> Locale` — Active locale, falling back to `default_locale` when unset.
- `pub fn fallback_chain(&self) -> Vec<Locale>` — Computes the active fallback chain using `default_locale`.
- `pub fn direction(&self) -> Direction` — Direction of the active locale.
- `pub fn text(&self, key: &str) -> String` — Resolves `key` in the active locale with fallback. Missing keys return the key wrapped in `⟦ ⟧` so gaps remain visible.
- `pub fn has(&self, key: &str) -> bool` — Whether `key` resolves in any catalog in the active fallback chain.
- `pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String` — Resolves `key` and interpolates `{name}` placeholders using Unicode BiDi isolates (`LRI`/`RLI` + `PDI`) relative to the resolved locale's direction.
- `pub fn gendered(&self, key: &str, gender: Gender) -> String` — Gendered variant using locale-outer, suffix-inner fallback: in each locale of the fallback chain, tries `key.<gender>`, then `key.neutral`, then plain `key`.
- `pub fn gendered_format(&self, key: &str, gender: Gender, args: &[(&str, &str)]) -> String` — Gendered variant with `{name}` placeholder interpolation and BiDi isolation.
- `pub fn plural(&self, key: &str, n: u64) -> String` — Pluralized variant for count `n` using locale-outer, suffix-inner fallback: in each locale, tries `key.<category>`, `key.other`, then plain `key`, interpolating `{n}` with BiDi isolation.
- `pub fn plural_format(&self, key: &str, n: u64, args: &[(&str, &str)]) -> String` — Pluralized variant for count `n` with additional `{name}` interpolation arguments.
- `pub fn gendered_plural_format( &self, key: &str, gender: Gender, n: u64, args: &[(&str, &str)], ) -> String` — Combined gendered and pluralized formatting using locale-outer, suffix-inner fallback.
- `pub fn missing_keys(&self, reference: &Locale) -> Vec<String>` — Keys present in `reference` catalog locale but missing in the active fallback chain, sorted deterministically.
