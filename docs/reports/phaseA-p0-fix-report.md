# Phase A P0 Security & Crash Fix Report

**Scope:** Phase A P0 only (`div-zero rng`, `UTF8 slicing`, `.mvn brackets`, `path traversal all`, `JSON/HTML injection escaping`).  
**Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`  
**Hygiene:** `#![forbid(unsafe_code)]`, zero `unwrap()`/`expect()`/`panic!()` added in library crates.

---

## 1. Fixes Implemented

### A1. Division-by-Zero & Overflow in Sandboxed RNG (`div-zero rng`)
- **File:** `crates/vn-script/src/sandbox.rs`
- **Root Cause:** `rng_range(min, max)` computed `let span = (max as i128 - min as i128 + 1) as u64` and `guard.next_u64() % span`. For `min == i64::MIN, max == i64::MAX`, `span` (`2^64`) truncated to `0u64`, causing a division-by-zero panic (`% 0`). Spans exceeding `i64::MAX` also wrapped `offset as i64` negative and saturated to `i64::MIN`, and `% span` introduced modulo bias.
- **Fix:** Delegated `rng_range` directly to `vn_core::Rng::next_range_inclusive(min, max)`, which handles full `[i64::MIN, i64::MAX]` cleanly with unbiased rejection sampling and zero overflow/div-zero risk.

### A2. Multi-Byte UTF-8 Slicing Panic (`UTF8 slicing`)
- **File:** `crates/vn-ui/src/richtext.rs`
- **Root Cause:** `parse_hex_color` checked `digits.len() == 6` or `8` (byte length) before slicing `&digits[0..2]`, `&digits[2..4]`, `&digits[4..6]`, `&digits[6..8]`. Multi-byte UTF-8 inputs of 6 or 8 bytes (e.g. `{color=#€€}`, `{color=#اaأb}`, `{color=#🔥💧}`) panicked on non-char-boundary byte slices.
- **Fix:** Added `if !digits.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }` before any byte-range slicing.
- **Audit:** Audited all other string-slicing sites across all 19 crates (`vn-core/src/expr.rs`, `vn-editor-core/src/play_session.rs`, `vn-i18n/src/lib.rs`, `vn-tools/src/json.rs`, `vn-ui/src/lib.rs`); all operate on verified ASCII/char boundaries.

### A3. `.mvn` Label Bracket / Parenthesis Panic (`.mvn brackets`)
- **File:** `crates/vn-tools/src/mvn.rs`
- **Root Cause:** Label parameter parsing used `header.find('(')` and `header.find(')')` independently, then sliced `header[paren + 1..end]`. If `)` appeared before `(` (e.g. `label foo)(bar:` or `label )(:`), `end < paren + 1` panicked with a slice-order error. Stray `)`, nested `(`, and trailing garbage after `)` were also unchecked.
- **Fix:** Validated that no `)` precedes `(`, searched for `)` strictly within `&header[paren + 1..]`, rejected nested `(` or trailing non-whitespace after `)`, and rejected stray `)` when no `(` is present.

### A4. Path Traversal & Symlink Containment (`path traversal all`)
- **`crates/vn-tools/src/vfs.rs` & `crates/vn-tools/src/lib.rs`:** Added `pub fn resolve_safe_relative_path(root: &Path, rel_path: &str) -> io::Result<PathBuf>` rejecting empty paths, NUL bytes, leading `/` or `\`, Windows drive prefixes (`C:`), `..` segments across both `/` and `\`, and symlink escapes (including nearest-existing-ancestor canonicalization for write targets). Enforced in both `DiskFs` and `OverlayFs`.
- **`crates/vn-tools/src/compile.rs`:** Routed `pack_assets_archive` asset disk paths through `resolve_safe_relative_path(project_dir, &asset.path)`.
- **`crates/vn-audio/src/desktop.rs`:** Tightened `validate_contained_audio_path` to also reject leading `/` or `\` and NUL bytes (`\0`).
- **`crates/vn-editor-core/src/i18n_doc.rs` & `crates/vn-editor-core/src/lib.rs`:** Added `pub fn is_valid_locale_tag(code: &str) -> bool` and enforced strict locale validation + `resolve_safe_relative_path` in both `I18nDoc::load_from_dir` (including `default_locale`, `declared_locales`, and discovered `extras`) and `I18nDoc::save_dirty`.
- **`crates/vn-editor-core/src/workspace.rs`:** Validated `story_or_graph_file` in `Workspace::open`, validated `rel_path` in `EditorCommand::EditTextBuffer` and `Workspace::save_all`, and validated `game_id` as a safe single filename stem in `Workspace::export_bundles`.
- **`crates/vn-editor-core/src/play_session.rs`:** Guarded `assets/assets.json` relative paths in `register_project_assets` via `resolve_safe_relative_path`.
- **`crates/vn-editor-core/src/export.rs`:** Added canonical symlink containment check in `audit_project_assets` so symlinks escaping `assets/` are flagged as budget violations instead of being read.
- **`crates/vn-app/src/main.rs` & `crates/vn-editor-app/src/audio.rs`:** Guarded `assets/assets.json` audio mappings via `resolve_safe_relative_path`.
- **`crates/vn-editor-app/src/ui_designer_panel.rs`:** Guarded user-editable `self.screen_name` in `ensure_loaded`, `Save & Validate`, and `Load` via `resolve_safe_relative_path`.

### A5. JSON & HTML Injection Escaping (`JSON/HTML injection escaping`)
- **`crates/vn-editor-core/src/export.rs` & `crates/vn-editor-core/src/lib.rs`:**
  - Added `pub fn escape_html(input: &str) -> String` escaping `&`, `<`, `>`, `"`, `'`.
  - Added `format_windows_manifest_json`, `format_android_pack_json` (using `vn_tools::json::write_json_str` for RFC 8259 JSON escaping), and `format_web_index_html` (using `escape_html` for `lang`, `<title>`, and body text).
  - Updated `export_windows_bundle`, `export_web_pack`, and `export_android_pack` to use these helpers and propagate manifest/launcher write errors.
- **`crates/vn-editor-app/src/graph_panel.rs`:** Replaced raw `format!("\"{entry}\"")` JSON string interpolation in Jump/JumpIf/Call node creation with `json_quote` backed by `vn_tools::json::write_json_str`.

---

## 2. New Phase A Tests Added

| Test File | Test(s) | Coverage |
|---|---|---|
| `crates/vn-script/tests/determinism_and_hostile.rs` | `rng_range_full_i64_and_extreme_bounds_never_div_zero_or_overflow` | Full `i64::MIN..=i64::MAX`, large spans `> i64::MAX`, equal/inverted bounds, determinism |
| `crates/vn-ui/tests/phase_a_utf8_richtext.rs` | `parse_rich_text_multibyte_utf8_hex_color_never_panics` | 6/8/9-byte Arabic/symbol/emoji `{color=#...}` payloads + valid 6/8-digit hex regression |
| `crates/vn-tools/tests/mvn_dsl.rs` | `mvn_rejects_reversed_nested_and_stray_label_parentheses` | `label foo)(bar:`, `label )(:`, `label foo):`, `label foo((a)):`, trailing tokens, valid params |
| `crates/vn-tools/tests/phase_a_path_traversal.rs` | `vfs_rejects_traversal_absolute_drive_nul_and_symlink_escape` | `DiskFs`, `OverlayFs`, `resolve_safe_relative_path` vs `..`, `\`, `/etc`, UNC, `C:\`, NUL, symlinks |
| `crates/vn-editor-core/tests/phase_a_security.rs` | 5 security tests (`workspace_open_*`, `workspace_edit_and_export_*`, `i18n_doc_*`, `export_audit_*`, `export_json_and_html_*`) | Workspace/I18n/export traversal, symlink audit, Windows/Android JSON injection, Web HTML/XSS escaping |

---

## 3. Verification Results

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (all 19 crates, zero warnings)
- `cargo test -p vn-script -p vn-ui -p vn-tools -p vn-audio`: **57/57 PASSED**
- `cargo test -p vn-audio --features desktop`: **7/7 PASSED**
- `cargo test -p vn-audio --features android`: **6/6 PASSED**
- `cargo test -p vn-editor-core --test phase_a_security`: **5/5 PASSED**
- `cargo test --workspace --no-fail-fast`: **336 passed, 8 failed**
  - All 8 failures are pre-existing `vn-editor-core` slice integration tests (`core_tests`: 4, `export_budget_gate`: 2, `renpy_parity_tests`: 2) failing solely with `ASSET_MISSING_FILE` because binary `.webp`/`.ogg` assets are intentionally omitted from `examples/last-night-cafe-slice/assets/` in the source-only `engine-src.zip` archive.
- `target/` directory deleted prior to packaging (`engine-src-phaseA.zip` verified clean with zero `target/` entries).
