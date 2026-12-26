# Phase 6 Report: `vn-i18n` & `vn-tools`

- **Base**: `engine-phase5.zip` (`55cdcb6`)
- **Scope**: `crates/vn-i18n`, `crates/vn-tools`, and this report (`docs/reports/phase6-vn-i18n-vn-tools-report.md`). No other engine crates were modified.
- **Verification**:
  - `cargo fmt --all -- --check`: PASS (0 diffs)
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (**275 passed, 0 failed, 0 ignored**)
  - Static audits:
    - Third-party dependencies in `vn-i18n` / `vn-tools`: **0**
    - Raw Arabic codepoints in `crates/vn-i18n/**/*.rs` and `crates/vn-tools/**/*.rs`: **0**
    - `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`: enforced in both `vn-i18n` and `vn-tools`
    - `unwrap()` / `expect(` / `panic!(` in library `src/**/*.rs` (outside `#[cfg(test)]`): **0**

## 1. `crates/vn-i18n` Deliverables

1. **Correct BiDi Isolation (`RLI` / `LRI` + `PDI`)**:
   - Interpolated placeholder values inspect strong directional runs relative to the resolved catalog locale's base direction (`Direction::Ltr` vs `Direction::Rtl`).
   - Mixed-direction or opposite-direction values (including digits/Latin inside RTL base text) are wrapped in Unicode First-Strong / directional isolates (`LRI` `\u{2066}` / `RLI` `\u{2067}` + `PDI` `\u{2069}`), preventing visual reordering artifacts without mutating same-direction runs.
2. **Locale-Outer, Suffix-Inner Fallback**:
   - `Localizer::lookup_candidates` iterates the locale fallback chain in the outer loop and candidate key suffixes (gender/plural) in the inner loop so a specific locale's fallback key wins over a broader locale's specialized key.
3. **Gendered, Plural & Combined Formatting**:
   - Added `gendered_format`, `plural_format`, and `gendered_plural_format` (supporting CLDR 6-category Arabic plural rules `zero`/`one`/`two`/`few`/`many`/`other` alongside `Gender::{Masc, Fem, Neutral}`), applying BiDi-safe placeholder interpolation relative to the resolved locale's direction.
4. **`{{` / `}}` Literal Brace Escaping & Placeholder Extraction**:
   - Escaped `{{` and `}}` emit literal `{` and `}` in `interpolate` without triggering placeholder substitution.
   - `extract_placeholders` returns deterministic placeholder names while ignoring escaped `{{...}}` sequences.
5. **Configurable Default Fallback Locale**:
   - Added `Localizer::with_default_locale`, `set_default_locale`, `default_locale`, and `Locale::fallback_chain_with_default`, allowing Arabic-first projects (e.g., `ar-EG` -> `ar`) to set non-English default fallback locales.
6. **Arabic Test Escapes**:
   - All Arabic test literals in `crates/vn-i18n/src/lib.rs` use `\u{...}` Unicode escapes (0 raw Arabic codepoints in `.rs` files).

## 2. `crates/vn-tools` Deliverables

1. **Unified `vn-i18n` Integration (Duplicate Deleted)**:
   - Added `vn-i18n = { path = "../vn-i18n" }` to `crates/vn-tools/Cargo.toml` and removed the duplicate `crates/vn-tools/src/i18n.rs`.
   - `CompiledProject::i18n` now exposes `vn_i18n::Localizer` configured with the project's `default_locale`.
2. **Project `vars` Defaults**:
   - `project.json` supports top-level `"vars"` default declarations.
   - `compile.rs` synthesizes entry-point `Set` instructions for declared defaults (using `@symbol` syntax for `Value::Id`) and rejects collisions with actor/sim/world catalog-owned variables.
3. **Extended Story & Catalog Schema**:
   - **Story nodes**: multi-arg `Host` / `Effect::Host` with `ArgKind::Named`, `AddVar`, `Let`, `Cue::Scene`, `Switch`, `StartMinigame`, parameterized `Call` (with `preserve_stage` and arity checks), and `Say` with `args` + `voice` asset references.
   - **Catalogs**: `SimCatalog` crafting `recipes` (`inputs`, `currency_costs`, `outputs`, `time_cost`) and `WorldCatalog` `clues` (`id`, `title_key`, `body_key`, `tags`).
   - **Pose Templates**: `actors.json` `"pose_templates"` (`asset_pattern`, `poses`) expand per-actor poses automatically while allowing explicit per-actor pose overrides.
   - **13 `std.*` Builtins**: compile-time signature/argument validation and automatic registration during `vn-tools play` execution.
4. **Auto Asset Manifest & Decoded RGBA RAM Budgets**:
   - Pure-Rust binary header dimension parsers (`parse_image_dimensions`) for **PNG, JPEG, WebP (VP8/VP8L/VP8X), BMP (positive/negative height), and GIF** with overflow-safe `decoded_rgba_ram_bytes`.
   - Optional auto-discovery when `assets/assets.json` is omitted (`auto_assets: true`), enforcing per-asset and total decoded RGBA RAM budgets (`ASSET_RAM_BUDGET_EXCEEDED`, `ASSET_TOTAL_RAM_BUDGET_EXCEEDED`).
5. **Placeholder Parity Validation**:
   - Cross-checks every `Say.args` key against `vn_i18n::extract_placeholders` for the referenced localization key across loaded locales, flagging missing or extra placeholders (`I18N_PLACEHOLDER_MISMATCH`).
6. **CFG Dataflow Staging Scanner (`src/staging.rs`)**:
   - Fixed-point control-flow dataflow pass over the compiled story graph detecting 4 presentation warnings:
     - `STAGE_NO_BACKGROUND`: dialogue displayed with no background set on an incoming path.
     - `STAGE_HIDE_NOT_SHOWN`: hiding an actor not shown on any incoming path.
     - `STAGE_STOP_AUDIO_NOT_PLAYING`: stopping an audio channel not playing on any incoming path.
     - `STAGE_BRANCH_MISMATCH`: merge point where incoming branches disagree on visible actor stage state.
7. **`voice-export` Subcommand & Library API (`src/voice.rs`)**:
   - Exports all dialogue lines (voiced and unvoiced) to RFC 4180 CSV (`node_id,speaker,face,voice_id,text_key,locale,text,placeholders`), supporting `--locale`, `--out`, and `--json` summary output.
8. **`play --update-hashes` (`src/play.rs`, `src/cli.rs`)**:
   - Re-runs a playthrough script and atomically updates expected `state_hash` entries when all non-hash expectations pass.
   - Preserves the original script file untouched on disk and exits with `EXIT_VALIDATION_FAILURE` if any non-hash expectation fails.

## 3. Test Suite Breakdown

| Crate / Target | Passed | Failed | Ignored |
|---|---:|---:|---:|
| `vn-actor` (unit + acceptance/hostile) | 19 | 0 | 0 |
| `vn-core` (unit + determinism/hostile) | 38 | 0 | 0 |
| `vn-gpu` (unit) | 1 | 0 | 0 |
| **`vn-i18n` (unit + Phase 6 hostile)** | **10** | **0** | **0** |
| `vn-media` (unit) | 3 | 0 | 0 |
| `vn-runtime` (minigame/save + phase5 + suite) | 38 | 0 | 0 |
| `vn-save` (unit + acceptance + phase4 v2) | 22 | 0 | 0 |
| `vn-sim` (unit + acceptance/hostile) | 22 | 0 | 0 |
| `vn-state` (unit + acceptance/hostile) | 25 | 0 | 0 |
| `vn-story` (unit + acceptance/hostile) | 31 | 0 | 0 |
| **`vn-tools` (`integration.rs`)** | **17** | **0** | **0** |
| **`vn-tools` (`phase6_and_hostile.rs`)** | **9** | **0** | **0** |
| `vn-ui` (unit + phase8 hostile) | 14 | 0 | 0 |
| `vn-world` (unit + acceptance/hostile) | 26 | 0 | 0 |
| **Workspace Total** | **275** | **0** | **0** |

### Phase 6 Hostile Coverage Highlights
- `vn-i18n`: opposite-direction BiDi isolation, locale-outer vs suffix-inner fallback precedence, Arabic 6-form plural + gender matrix, `{{}}` escape edge cases, custom default fallback chains, missing-key sentinels.
- `vn-tools` (`tests/phase6_and_hostile.rs`):
  1. `image_dimensions_parser_all_formats_and_hostile_inputs` (PNG, JPEG, BMP +/- height, GIF, WebP VP8X, `u32::MAX` overflow saturation, truncated/corrupted/zero-dim inputs).
  2. `auto_asset_manifest_and_ram_budget_enforcement` (auto-discovery + per-asset & total RGBA RAM budget errors).
  3. `var_defaults_synthesize_entry_sets_and_reject_collisions` (entry `Set` synthesis + catalog variable collision rejection).
  4. `phase6_schema_builtins_recipes_clues_switch_call_and_pose_templates` (end-to-end compilation & playthrough of `pose_templates`, `recipes`, `clues`, `std.craft`, `std.discover_clue`, `std.add_stat`, `std.advance_time`, `add_var`, `let`, parameterized `call`, `switch`, `scene`).
  5. `hostile_schema_call_arity_empty_switch_and_bad_std_args` (call arity mismatch, empty switch, invalid `std.*` arg sets).
  6. `cfg_staging_scanner_detects_all_four_presentation_warnings` (all 4 staging warning codes).
  7. `voice_export_csv_escaping_locale_and_cli` (RFC 4180 quote escaping, placeholder column, `--locale ar --out --json`).
  8. `play_update_hashes_rewrites_atomically_and_preserves_on_non_hash_failure` (atomic rewrite on stale hashes + untouched script file on non-hash mismatch).
  9. `compiled_project_exposes_vn_i18n_localizer_with_gendered_plural_and_bidi` (`ar-EG` default locale, `gendered_plural_format`, LRI/PDI isolation).
