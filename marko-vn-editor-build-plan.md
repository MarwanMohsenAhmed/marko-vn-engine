# Marko VN Engine — Phased GUI Editor Build Plan Report

**Date:** 2026-12-26  
**Target Codebase:** `marko-vn-engine` (`engine-final.zip`, Phases 1–11 complete, 15 workspace crates, 54,077 src LOC + 22,403 test LOC = 76,480 Rust LOC, 303/303 workspace tests passing on `rustc 1.100.1`)  
**Target Editor Stack:** Pure Rust — `egui` / `eframe` / `wgpu` + `egui_dock` + `egui-snarl` (Blueprint nodes) + `rhai` (sandboxed deterministic script nodes) + data-driven drag-drop `vn-ui` designer with zero-copy `vn-gpu` live preview + first-class Arabic RTL  
**Target Development Hardware:** Windows 10/11 desktop (Ryzen 5 3400G / Vega 11 integrated GPU, 16 GB shared RAM) targeting low-RAM, fast-startup native performance, while preserving weak-Android (2–3 GB RAM, ≤ 180 MB Total PSS) game runtime constraints  
**Scope:** Complete phased architectural and engineering build plan — phases, crates/files, verified dependency versions, tests per phase, risks, and MVP cut. **No code implementation.**

---

## 1. Executive Summary & Architectural Reconciliation

### 1.1 Current Engine Baseline (`engine-final.zip`)

The Marko VN Engine headless core and runtime subsystems are verified across 15 pure-Rust (`#![forbid(unsafe_code)]`, Rust edition 2021) crates:

| Layer | Crates | Source LOC | Test LOC | Current Status |
|---|---|---:|---:|---|
| **Core & State** | `vn-core`, `vn-state`, `vn-i18n` | 6,210 | 1,214 | Verified (`std`-only, deterministic hashing) |
| **Story, Save & Domain** | `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim` | 17,609 | 11,331 | Verified (15 `Instruction` variants, 9 `Cue` variants) |
| **Orchestration & Bundles** | `vn-runtime`, `vn-bundle`, `vn-tools` | 22,925 | 9,532 | Verified (`vn-tools` has `graph.rs` DAG lowering, read-only today) |
| **Presentation & Media** | `vn-media`, `vn-ui`, `vn-gpu`, `vn-audio` | 7,333 | 1,366 | Verified (`wgpu 24`, `cosmic-text 0.12`, `rodio 0.20`, `image 0.25`) |
| **Total Workspace** | **15 crates** | **54,077** | **23,443** | **303/303 tests pass; Roast Audit 66/100 (Editor Readiness 48/100)** |

### 1.2 Why This Plan Uses `egui` / `wgpu` (Reconciling Prior `docs/ui-editor-discussion/`)

An earlier pre-Phase-8 architecture memo (`docs/ui-editor-discussion/`) recommended Tauri 2 for the desktop editor primarily because `egui` lacked Arabic text shaping at the time and the engine had no `wgpu` renderer yet. Two verified 2026 changes overturn that assumption for this build plan:

1. **`vn-gpu` now ships a real `wgpu` renderer:** Because `vn-gpu` renders `vn-ui::DrawCmd` via `wgpu`, hosting the editor in `eframe` + `egui-wgpu` allows **zero-copy GPU texture sharing** (`wgpu::Device` + `wgpu::Queue` shared between `egui_wgpu::RenderState` and `vn-gpu::GpuRenderer`). The editor's Live Preview and UI Designer render the exact game frame directly into a `wgpu::Texture` registered with `egui`—eliminating WebView2's 200–300 MB RAM tax, IPC serialization overhead, and native `HWND` z-order conflicts on Windows.
2. **`egui 0.35–0.38` now includes `harfrust` text shaping:** Native Arabic contextual joining now works inside `egui` itself (verified in `egui 0.35+` changelog), while `egui-snarl 0.14` provides mature Blueprint-style node graphs and `egui_dock 0.23` provides native docking. Remaining `egui` BiDi/RTL input edge cases are explicitly isolated and gated in Phase 2 and Phase 6.

### 1.3 Non-Negotiable Architectural Invariants

1. **Headless Split (`vn-editor-core` vs `vn-editor-app`):** All project state, undo/redo commands, `VirtualFs` live validation, graph editing, UI schema mutations, Rhai AST validation, Play Mode orchestration, and export logic live in `vn-editor-core` with zero `egui`/`winit` dependencies.
2. **Zero Determinism Leakage:** Authoring undo/redo never mutates `vn_runtime::Engine` gameplay rollback; Rhai nodes execute inside a strictly deterministic sandbox (bounded op budget, no wall-clock/OS/FS/network/unseeded RNG, transactional `GameState` delta buffer) so `vn-save` and `state_hash` remain 100% reproducible.
3. **Strict `#![forbid(unsafe_code)]`:** Maintained across all existing 15 crates and all 4 new crates (`vn-app`, `vn-script`, `vn-editor-core`, `vn-editor-app`).
4. **Zero Arabic Literals in `.rs` Files:** All Arabic UI labels, test corpus strings, and sample game dialogue live in UTF-8 JSON/fixture files (`i18n/ar.json`, `tests/fixtures/`), keeping Rust source files ASCII-clean per workspace hygiene rules.
5. **Single Source of Truth in `vn-tools`:** The editor calls `vn-tools` directly as a library crate for parsing, validation, graph lowering, compilation, and asset packing—never duplicating schema rules.

---

## 2. Complete Phased Build Plan (Phases 0–8)

### Phase 0 — Fix-Plan Prerequisites & Engine Hardening (Mandatory Gate Before Editor UI)

**Goal:** Close every high-severity security, RTL, rendering, audio, runtime, and toolchain blocker identified in the 2026-12-26 audit (`Editor Readiness: 48/100 → 85+/100`) and prove the full runtime stack in a runnable desktop shell.

| Task ID | Crate(s) | Exact Changes Required | Audit Blocker Resolved |
|---|---|---|---|
| **P0.1** | `vn-media`, `vn-audio` | Add `image::Limits` (`max_image_width: 8192`, `max_image_height: 8192`, `max_alloc: 256 MiB`) to `vn-media::decode_image` (`crates/vn-media/src/lib.rs:227`). Add root-containment validation (`canonicalize`, reject `..`, absolute paths, drive prefixes, symlink escapes) to `vn-audio::FileAssetLoader::load_bytes` (`crates/vn-audio/src/desktop.rs:39`). | High-severity security fixes (decompression bomb + path traversal) |
| **P0.2** | `vn-ui`, `vn-gpu` | Remove `slice_reveal_chars` pre-slicing in `vn-ui` (`crates/vn-ui/src/lib.rs:93,1190`); add `reveal_clusters: Option<usize>` directly onto `DrawCmd::Text`. In `vn-gpu::shape_text_cached` (`crates/vn-gpu/src/lib.rs:1322–1414`), replace scalar `char_indices()` with `unicode-segmentation` grapheme clusters, and split `text_cache` into (a) full-paragraph shaped layout cache keyed *without* `reveal_clusters` and (b) lightweight glyph-mask rasterization so typewriter reveal never splits tashkeel, never breaks Arabic joining/Lam-Alef ligatures, and never thrashes the 8 MiB `text_cache`. | Broken Arabic typewriter reveal & 8 MiB text cache thrashing |
| **P0.3** | `vn-ui`, `vn-tools` | Add `TextMeasurer` trait hook to `vn-ui` layout pass (so wrapped label heights match `cosmic-text` instead of estimates), add `scale_factor: f32` HiDPI support, add `Widget::TextInput` (single-line value/cursor/placeholder/selection), and add `Widget::Image` / `NineSlice` / `CompositeDoll` variants if not yet exposed. Define data-driven JSON UI schema (`ui/theme.json`, `ui/prefabs/*.json`, `ui/screens/*.json`) and register its validator in `vn-tools`. | Missing text measurement, DPI scaling, `TextInput`, and data-driven UI schema |
| **P0.4** | `vn-gpu` | Upgrade `vn-gpu` from `wgpu = "24"` to `wgpu = "30"` (and `cosmic-text = "0.14"` or verified compatible minor) to match `eframe 0.38.1` / `egui-wgpu 0.38.1`. Add `GpuRenderer::from_shared_device(device: Arc<wgpu::Device>, queue: Arc<wgpu::Queue>, format: wgpu::TextureFormat, fonts: Vec<Vec<u8>>)` and `render_to_texture_view(&mut self, view: &wgpu::TextureView, width: u32, height: u32, cmds: &[DrawCmd], ...)` so the editor renders directly into an `egui`-registered texture with zero CPU readback. | `wgpu` version split & zero-copy viewport sharing |
| **P0.5** | `vn-runtime`, `vn-audio` | Add editor/debugger hooks to `vn_runtime::Engine` (`crates/vn-runtime/src/engine.rs`): `jump_to_node(NodeId)`, `hot_reload_program(Program)` (preserving compatible `GameState`), `set_var_override(VarId, Value)`, `clear_var_override`, and explicit `rollback_barrier` (`GAP-1`). Add `AudioMixer::sync_from_stage(&mut self, stage: &StageSnapshot, interner: &Interner)` in `crates/vn-audio/src/mixer.rs` to resync BGM/ambience cleanly on `Undo`/`Redo`/`Load`/`jump_to_node`. | Missing editor debug hooks & post-rollback audio desync |
| **P0.6** | `vn-tools` | Add `VirtualFs` trait (disk default + in-memory overlay map) to `validate_project`, `compile_project`, and `pack_assets` so unsaved editor buffers validate live without disk thrashing. Add deterministic round-trip JSON writers (`write_project`, `write_story`, `write_graph`, `write_catalogs`, `write_i18n`, `write_assets`, `write_ui_screen`, `write_ui_theme`) using `write_atomic_bytes`. | `vn-tools` read-only limitation |
| **P0.7** | `vn-app` (new bin crate), `examples/last-night-cafe-slice` | Build minimal standalone reference host shell `crates/vn-app` (`winit` + `vn-runtime` + `vn-ui` + `vn-gpu` + `vn-audio --features desktop` + `vn-media`) that boots `examples/last-night-cafe-slice` end-to-end. Replace the 16 dummy 30–40 byte stub files in `examples/last-night-cafe-slice/assets/` with small valid PNG/OGG test fixtures so decoded RAM > 0 bytes and audio/image loading are genuinely exercised. | Missing runnable reference host shell & dummy asset stubs |

**Exit Gate:** `cargo test --workspace`, `VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu`, `vn-app` runs `last-night-cafe-slice` at 60 FPS on Vega 11 with zero Arabic typewriter flicker, and `vn-tools` round-trip write→read preserves identical `Program::content_hash()`.

---

### Phase 1 — `vn-editor-core` (Headless Editor Backend)

**Goal:** Build the 100% UI-agnostic Rust editor document model, authoring undo/redo engine, live debounced diagnostics pipeline, and schema reflection layer.

- **Workspace & Document Model (`workspace.rs`, `document.rs`):** Loads a project folder into typed editable structures (`ProjectDoc`, `GraphDoc`, `StoryDoc`, `CatalogsDoc`, `I18nDoc`, `AssetsDoc`, `UiWorkspaceDoc`, `ScriptsDoc`), tracks dirty flags per file, and feeds unsaved JSON buffers into `vn_tools::VirtualFs`.
- **Command-Pattern Authoring Undo/Redo (`undo.rs`):** Reversible `EditorCommand` enum (`SetField`, `MoveGraphNode`, `ConnectEdge`, `DisconnectEdge`, `AddNode`, `DeleteNode`, `EditI18nCell`, `MoveUiWidget`, `ResizeUiWidget`, `ReparentUiWidget`, `EditRhaiScript`, etc.) with transaction coalescing (drag/typing merged into single step) and 200-step cap per document. Strictly isolated from `vn_runtime` gameplay rollback.
- **Live Validation Engine (`diagnostics.rs`):** Runs `vn_tools::validate_project_overlay` on a background worker thread (debounced 150 ms after last edit) and maps `vn_tools::Diagnostic` (`file`, `line`, `column`, `path`, `code`) to structured jump targets (`NodeId`, `WidgetId`, `I18nKey`, `CatalogEntityId`, `ScriptId`).
- **Schema Reflection (`schema_meta.rs`):** Exports typed field metadata (`IntRange`, `Bool`, `String`, `I18nKey`, `AssetRef(AssetKind)`, `IdRef(CatalogKind)`, `Expr`, `Color`, `Enum`) for all catalog entities (`Actor`, `Outfit`, `Location`, `Quest`, `Item`, `Shop`, `Recipe`, `Clue`, `Achievement`) and `vn-ui` widgets so Phase 6 inspectors are schema-driven rather than hand-coded per form.

**Exit Gate:** Headless integration tests open `examples/last-night-cafe-slice`, apply 50 mixed edits + undo/redo cycles, save cleanly via `vn-tools` atomic writers, and verify zero data loss and exact `Diagnostic` mapping.

---

### Phase 2 — `vn-editor-app` Shell, Docking & Zero-Copy `wgpu` Live Viewport

**Goal:** Stand up the native Windows desktop editor application using `eframe` + `egui_dock` with a shared `wgpu::Device` rendering the live `vn-ui`/`vn-gpu` viewport at 60 FPS.

- **Docking Workspace (`app.rs`, `dock.rs`):** `egui_dock::DockState<EditorTab>` with 4 one-click workspace presets (*Story Graph*, *UI Designer*, *Localization*, *Play & Debug*), persisted to `<project>/.vn-editor/layout.json`.
- **Shared `wgpu` Viewport (`viewport.rs`):** Extracts `Arc<wgpu::Device>` and `Arc<wgpu::Queue>` from `eframe::CreationContext::wgpu_render_state`, initializes `vn_gpu::GpuRenderer::from_shared_device`, allocates an offscreen `Rgba8UnormSrgb` `wgpu::Texture` sized to the preview aspect ratio (1920×1080, 1280×720, or 20:9 Android mobile frame), and registers it via `egui_wgpu::Renderer::register_native_texture`. On resize, reallocates texture and updates the `egui::TextureId`.
- **Arabic Font & RTL Chrome Foundation (`theme.rs`, `rtl.rs`):** Bundles `IBM Plex Sans Arabic` (Regular + Bold) into `egui::FontDefinitions` as primary fallback for Arabic glyphs; builds reusable `rtl_text_edit` / `rtl_label` helpers using `egui 0.38` `harfrust` shaping + explicit `Layout::right_to_left` alignment and BiDi isolate markers.
- **Native File Dialogs & Menu Bar (`menu.rs`):** `rfd 0.17` Open Project / New Project / Save All / Export dialogs, recent projects list, status bar showing live error/warning counts and `vn-gpu` frame time.

**Exit Gate:** Editor opens `last-night-cafe-slice` in < 2.0 s on Ryzen 5 3400G, renders live `vn-gpu` scene inside a docked tab at ≥ 60 FPS with zero CPU readback, and passes Arabic font/joining visual smoke check.

---

### Phase 3 — `egui-snarl` Blueprint Story Graph Editor

**Goal:** Full visual Blueprint-style node graph editor authoring `graph.json` with 1-to-1 parity to `vn-story::Instruction` and `vn-tools/src/graph.rs`.

- **Node Palette (All 15 `vn-story::Instruction` Variants + Editor Nodes):**
  - *Dialogue & Choice:* `Say` (speaker, face, voice, i18n key + inline Arabic/English preview, `args`), `Menu` (dynamic output `Option` pins with `label_key`, `vn_core::Expr` guard, and ordered effects).
  - *Flow Control:* `Label` (entry/jump anchor), `Jump`, `JumpIf` (True/False pins + `Expr`), `Switch` (dynamic case pins + default), `Call` (subroutine target + parameter bindings + `preserve_stage`), `Return`, `End`.
  - *State & Logic:* `Set`, `Let`, `AddVar`, `Host` (searchable dropdown of built-in `std.*` effects + `required_effects`), **`RhaiScript`** (wired in Phase 4).
  - *Stage & Presentation:* `Cue` (`Background`, `Scene`, `Show`, `Hide`, `HideAll`, `Audio`, `StopAudio`, `PushStage`, `PopStage`), `Screen`, `StartMinigame`.
  - *Editor-Only:* `CommentBox` (colored grouping frame) and `Reroute` pin (stored in editor metadata, stripped by `vn-tools` lowering).
- **Typed Pins & Connection Validation (`snarl_viewer.rs`):**
  - Color-coded pins: White `Exec` (linear `next`), Gold `Option` (`Menu` choices), Blue `Branch` (`JumpIf`/`Switch` target), Purple `Data` (for Rhai/expression nodes).
  - Real-time wire guardrails mirroring `vn-tools/src/graph.rs`: blocks invalid ports (`GRAPH_INVALID_PORT`), visually flags merge violations (`GRAPH_MERGE_REQUIRES_JUMP` with one-click *"Insert Jump to Label"* quick-fix), and highlights cycles (`GRAPH_CYCLE`).
- **UX Essentials:** Right-click searchable node creation palette, box multi-select, copy/paste subgraphs (remapping IDs cleanly), auto-layout (layered Sugiyama/BFS tidy), minimap, click-diagnostic-to-center-node, and live active-node glow during Play Mode.
- **Bidirectional `story.json` ↔ `graph.json` Import:** One-click import of linear `story.json` (like `examples/last-night-cafe-slice/story.json`) into a laid-out `graph.json` with verified identical `Program::content_hash()`.

**Exit Gate:** Importing `last-night-cafe-slice/story.json` into `egui-snarl`, editing a `Say` node and `Menu` edge, saving `graph.json`, and compiling via `vn-tools` produces zero errors and deterministic hash parity.

---

### Phase 4 — Sandboxed Deterministic Rhai Script Nodes (`vn-script` + Editor UI)

**Goal:** Enable visual-novel and management authors to write custom logic inside Blueprint **Rhai nodes** without violating `vn-core` determinism, `vn-save` rollback, or weak-Android security.

- **New Crate `crates/vn-script` (`#![forbid(unsafe_code)]`):**
  - Wraps `rhai 1.26.1` with `Engine::new_raw()` + deterministic safe packages only (`CorePackage`, `BasicMathPackage`, `LogicPackage`, `BasicArrayPackage`, `BasicMapPackage`, `BasicStringPackage`).
  - **Hard Sandbox Limits:** `set_max_operations(10_000)`, `set_max_call_levels(16)`, `set_max_expr_depths(32, 16)`, `set_max_string_size(4096)`, `set_max_array_size(256)`, `set_max_map_size(128)`, `no_float` (or integer-only `i64` arithmetic via `vn_core::Value` bridge so cross-CPU float drift cannot break `state_hash`!).
  - **Zero Ambient Authority:** No filesystem, no wall clock, no OS env, no network, no `rand`—randomness is exposed ONLY via `rng_range(min, max)` backed by `vn_core::Rng`!
  - **Transactional `GameState` Delta Bridge:** Scripts read variables/inventory/stats via a read-only snapshot API (`get_var`, `has_item`, `currency`, `actor_stat`, `day`, `time_slot`) and queue mutations (`set_var`, `add_var`, `add_currency`, `give_item`, `set_flag`) into a deterministic `Vec<ScriptMutation>` applied atomically by `vn-runtime`—so if a script hits an op-limit error, zero partial mutations leak, and `EngineCommand::Undo` rolls back the entire node cleanly.
  - **Runtime & Bundle Integration:** Executes via a dedicated deterministic `Host` effect (`std.run_rhai` with `script_id` + typed input bindings) or additive `Instruction::Host` payload, compiled and checksummed into `.vnbundle` (`vn-bundle` format bump or additive script table).
- **Editor Rhai Node UI (`rhai_node.rs`, `script_panel.rs`):**
  - `egui-snarl` **Rhai Script Node** with configurable typed input/output pins (`Int`, `Bool`, `String`) plus `Exec In` / `Exec Out` (and optional `OnError` / `Branch` outputs).
  - Dockable **Rhai Code Panel** (monospace editor with Rhai syntax highlighting, live AST compile check on every keystroke, inline error squiggles with line/col, and an *"Eval with Current Play-Mode State"* dry-run sandbox button showing returned outputs and op count).

**Exit Gate:** Hostile Rhai tests prove infinite loops (`loop {}`), huge allocations, deep recursion, and runtime errors terminate cleanly within budget with zero `GameState` corruption; cross-run `state_hash` and `Undo`/`Redo` parity pass 100%.

---

### Phase 5 — Drag-Drop Data-Driven UI Designer & Live Preview

**Goal:** Visual drag-and-drop authoring for `ui/screens/*.json`, `ui/prefabs/*.json`, and `ui/theme.json` backed directly by the real `vn-ui` layout engine and `vn-gpu` zero-copy preview.

- **Canvas Overlay Over Real `vn-gpu` Texture (`ui_designer.rs`):**
  - Renders the selected screen (`dialogue.json`, `hud.json`, `shop.json`, `map.json`, `title.json`, `save_load.json`) using real `vn-ui` + `vn-gpu` into the shared viewport texture.
  - Draws crisp `egui` vector gizmos directly over the texture using exact `vn-ui` resolved layout rects (`LayoutResult`): selection bounding box, 8-point resize handles, anchor/pivot pins, margin/padding overlays, and smart snap guides (edges, centerlines, 8 px grid).
- **Drag-Drop Widget Palette & Hierarchy Tree (`ui_palette.rs`, `ui_tree.rs`):**
  - Drag `Container`, `Panel`, `Label`, `Button`, `Slider`, `ScrollView`, `Rule`, `Icon`, `Image`, `TextInput`, or any user `Prefab` from the palette onto either the Hierarchy Tree or directly onto the Canvas (highlighting drop target container and insertion index).
  - Reorder/reparent widgets via drag-and-drop in the Hierarchy Tree (all routed through `EditorCommand` for full undo/redo).
- **Live Data-Driven Preview Controls (`ui_preview_bar.rs`):**
  - Instant toolbar toggles: **Locale (`ar` / `en`)**, **Direction (`RTL` / `LTR`)**, **Device Frame** (`1920×1080 Desktop`, `1280×720 Window`, `2400×1080 20:9 Android`, `1280×720 Safe-Area Notch`), **Mock Data Preset** (injects sample `GameState` values like `egp=500`, `pc_name="Marko"`, `stock=3` or binds to live Play-Mode state), and **Theme Override** (Day/Night palette preview).
  - Editing any property in the UI Inspector or dragging a widget updates `VirtualFs`, re-layouts `vn-ui`, and redraws `vn-gpu` within a single frame (< 4 ms on Vega 11).

**Exit Gate:** Authoring a new `hud.json` and editing `dialogue.json` via drag-and-drop + inspector works in both `RTL (ar)` and `LTR (en)`, saves clean deterministic JSON, passes `vn-tools validate`, and renders identically in standalone `vn-app`.

---

### Phase 6 — Arabic RTL Polish, Virtualized 64k-Row i18n Table & Catalog Editors

**Goal:** Make Arabic-first content authoring effortless at production scale (64,000+ lines) and eliminate hand-editing of `catalogs/*.json`.

- **Virtualized i18n Table (`i18n_table.rs`):**
  - Uses `egui_extras::TableBuilder` with virtual row windowing (`rows(row_height, total_rows)`) backed by indexed search in `vn-editor-core` so 64,000+ rows scroll at ≥ 60 FPS with < 50 ms filter latency.
  - Columns: `Key`, `Arabic (ar)` (right-aligned RTL), `English (en)`, `Plural Form` (`.zero`/`.one`/`.two`/`.few`/`.many`/`.other`), `Gender` (`masc`/`fem`/`neutral`), `Voice Cue`, and `Status` badge (`OK`, `Missing`, `Placeholder Mismatch`, `Unused`).
  - One-click *"Jump to Story Node"* and *"Preview in Dialogue Box"* (renders the active row through real `vn-gpu` + `cosmic-text` to verify line wrapping and tashkeel visually!).
- **Arabic RTL Input Verification & Fallback:**
  - Exercises `egui 0.38` (`harfrust`) on the 12-string Arabic/Egyptian/BiDi corpus (`T01`–`T12` from `docs/ui-editor-discussion/sequencing-plan.md`).
  - If `egui::TextEdit` exhibits caret-jump or wrapped-RTL selection glitches on multi-line Arabic strings, activate the Phase 6 contingency: a `cosmic-text` Editor-backed custom `egui` RTL text-input widget (`rtl_edit_widget.rs`) for Arabic dialogue/i18n cells, keeping `egui` native `TextEdit` for ASCII IDs/expressions.
- **Schema-Driven Catalog Inspectors (`catalog_editor.rs`):**
  - Auto-generated forms from `vn-editor-core::schema_meta` for `actors.json` (with live 6-layer paper-doll preview!), `world.json` (locations, exits, schedules, quests, clues), `sim.json` (currencies, items, shops, recipes, loot tables), and `achievements.json`.
  - Live autocomplete for `IdRef`, `AssetRef`, `I18nKey`, and `vn_core::Expr` with inline `vn-tools` diagnostic badges per field.

**Exit Gate:** Synthetic 64,000-row Arabic/English i18n benchmark scrolls at ≥ 60 FPS, filters in ≤ 50 ms, passes all 12 Arabic corpus tests (`T01`–`T12`), and edits all 4 catalog files in `last-night-cafe-slice` with zero validation errors.

---

### Phase 7 — Live Play Mode Debugger, Asset/Audio Browser & File Hot Reload

**Goal:** Turn the editor into a real interactive engine with instant Play-in-Editor, time-travel rollback debugging, and live asset/audio workflows.

- **Play-in-Editor Controller (`play_mode.rs`):**
  - Compiles `VirtualFs` via `vn_tools::compile_project_overlay` (< 50 ms) and boots a live `vn_runtime::Engine` + `vn_ui` + `vn_gpu` + `vn_audio::AudioMixer<RodioBackend>` inside the Viewport tab.
  - **Transport Bar:** Play, Pause, Step, **Jump to Selected Graph Node** (`Engine::jump_to_node`), **Rollback (`Undo`)**, **Redo**, Save Slot / Load Slot, Record Playthrough → export `playthrough.json` regression test.
  - **Live State & Event Inspector (`debugger_panel.rs`):** Searchable `GameState` table with live override edits (`Engine::set_var_override`), `WorldClock`, active `Actor` layers, `state_hash` display, ordered `EngineEvent`/`Cue` log, and live Rhai execution trace (op count + mutations).
  - **Hot Reload (`watcher.rs`):** `notify 9.0` watches project files on disk (ignoring self-writes). External edits to `assets/` or `i18n/` reload immediately; UI/i18n/Rhai edits inside the editor hot-reload live without resetting `GameState`; story graph edits offer one-click *"Recompile & Hot-Reload"* (`Engine::hot_reload_program`) or *"Replay to Current Step"*.
- **Asset & Audio Browser (`asset_browser.rs`):**
  - Thumbnail grid (`vn-media` background decode worker + `egui` texture cache) with drag-and-drop import into `<project>/assets/` (auto-updating `assets/assets.json` with path-containment validation).
  - Live decoded-RAM budget badge per asset (`w × h × 4`, flagging backgrounds > 1920×1080 or doll outfits > 6 layers) and one-click audio preview via `vn-audio` (`rodio`).

**Exit Gate:** Live Play Mode runs `last-night-cafe-slice` end-to-end with real audio, rollback resyncs audio (`AudioMixer::sync_from_stage`), jumping to any graph node works, and editing a UI screen or Arabic string updates the live running scene without losing `GameState`.

---

### Phase 8 — Export Pipeline, Weak-Device Budget Gate & Windows Packaging

**Goal:** Ship playable games directly from the editor with automated weak-Android budget enforcement and zero toolchain setup for end-user game authors.

- **Pre-Export Gate (`export.rs`):**
  - Hard-stops export on any `vn_tools::validate_project` error.
  - Runs `vn_tools::compile_project` (`.vnbundle`) + `vn_tools::pack_assets` (`.vnpak`) + `vn_script` AST pre-validation.
  - **Weak-Android Budget Audit:** Checks max background resolution (≤ 1920×1080), max paper-doll layers (≤ 6), peak single-scene decoded RGBA footprint (warn > 96 MiB, hard error > 128 MiB), and estimated total archive size.
- **Windows `.exe` Export:** Bundles prebuilt `vn-app.exe` release binary + `.vnbundle` + `.vnpak` + bundled Arabic/Latin fonts into `<out>/windows/<game_id>/` (ready to zip or wrap with Inno Setup / NSIS).
- **Android `.apk` Export (Phase 8b / Post-MVP Hook):** Injects `.vnbundle` + `.vnpak` into a prebuilt `arm64-v8a` player APK template, patches `AndroidManifest.xml` (app ID, title, icon), runs `zipalign` + `apksigner` via user-configured JDK/build-tools path.
- **Editor Release Packaging:** GitHub Actions workflow extending `.github/workflows/release-tools.yml` to build `vn-editor-app` + `vn-app` for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` with `.sha256` checksums.

**Exit Gate:** One-click Windows export from `vn-editor-app` produces a standalone folder whose `vn-app.exe` launches `last-night-cafe-slice` cleanly on a clean machine with zero Rust toolchain installed.

---

## 3. Workspace Crates & File Architecture

### 3.1 Existing Crates Modified in Phase 0

| Crate | Modified / Added Files | Purpose |
|---|---|---|
| `crates/vn-media` | `src/lib.rs`, `tests/security_limits.rs` | `image::Limits` decompression-bomb cap in `decode_image` |
| `crates/vn-audio` | `src/desktop.rs`, `src/mixer.rs`, `tests/phase10_hostile.rs` | `FileAssetLoader` path-traversal guard; `AudioMixer::sync_from_stage` |
| `crates/vn-ui` | `src/lib.rs`, `src/schema.rs` *(new)*, `src/measure.rs` *(new)*, `tests/phase8_hostile.rs` | Remove `slice_reveal_chars` pre-slice; add `reveal_clusters`, `TextMeasurer`, `scale_factor`, `Widget::TextInput`, JSON UI screen/prefab/theme loader |
| `crates/vn-gpu` | `Cargo.toml`, `src/lib.rs`, `tests/phase9_headless.rs` | Upgrade `wgpu 24 → 30`; grapheme-cluster reveal mask without cache thrashing; `from_shared_device` + `render_to_texture_view` |
| `crates/vn-runtime` | `src/engine.rs`, `src/types.rs`, `tests/editor_hooks.rs` *(new)* | `jump_to_node`, `hot_reload_program`, `set_var_override`, `rollback_barrier` (`GAP-1`) |
| `crates/vn-bundle` | `src/bundle.rs`, `src/wire.rs` | Optional additive compiled Rhai script table in `.vnbundle` (Phase 4) |
| `crates/vn-tools` | `src/vfs.rs` *(new)*, `src/writer.rs` *(new)*, `src/ui_schema.rs` *(new)*, `src/compile.rs`, `src/graph.rs` | `VirtualFs` in-memory overlay; atomic round-trip JSON writers; `ui/` validator; `story.json → graph.json` converter |

### 3.2 New Workspace Crates

```text
crates/
├── vn-app/                         # Phase 0 — Standalone reference game player (winit + vn-gpu + vn-audio)
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs                 # CLI/config entry, window loop, input -> EngineCommand
│       ├── host.rs                 # Wires vn-runtime + vn-ui + vn-gpu + vn-media + vn-audio
│       └── presentation.rs         # Typewriter clock, stage sync, toast notifications
│
├── vn-script/                      # Phase 4 — Sandboxed deterministic Rhai engine (pure Rust, no unsafe)
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs                  # Public API, ScriptRegistry, deterministic Engine builder
│   │   ├── sandbox.rs              # Op/depth/size limits, package allowlist, zero ambient authority
│   │   ├── bridge.rs               # Read-only GameState/Catalog view + transactional ScriptMutation buffer
│   │   └── error.rs                # Typed ScriptError (Compile, OpLimit, TypeMismatch, Runtime)
│   └── tests/
│       └── determinism_and_hostile.rs
│
├── vn-editor-core/                 # Phase 1 — Headless UI-agnostic editor backend (no egui/winit)
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── workspace.rs            # Open/save project, VirtualFs sync, dirty tracking
│   │   ├── document.rs             # Editable ProjectDoc, GraphDoc, CatalogsDoc, I18nDoc, UiDoc, ScriptsDoc
│   │   ├── undo.rs                 # EditorCommand trait/enum, coalescing undo/redo stack (cap 200)
│   │   ├── diagnostics.rs          # Debounced background vn-tools validation + jump-target resolver
│   │   ├── schema_meta.rs          # Field descriptors + live autocomplete providers
│   │   ├── graph_ops.rs            # Node/edge CRUD, story->graph import, auto-layout, quick-fixes
│   │   ├── ui_ops.rs               # Widget CRUD, reparent, drag/resize/anchor math, mock state presets
│   │   ├── i18n_index.rs           # Fast search/filter index for 64k+ rows, plural/gender helpers
│   │   ├── play_session.rs         # Play Mode vn-runtime + vn-audio controller, replay recorder
│   │   ├── watcher.rs              # notify 9.0 debounced filesystem watcher
│   │   └── export.rs               # Budget audit + Windows .exe / Android .apk packager
│   └── tests/
│       ├── roundtrip_and_undo.rs
│       ├── graph_parity.rs
│       ├── ui_designer_ops.rs
│       ├── i18n_64k_bench.rs
│       └── export_budget_gate.rs
│
└── vn-editor-app/                  # Phases 2–8 — Native egui/wgpu desktop editor binary
    ├── Cargo.toml
    ├── assets/fonts/               # Bundled IBM Plex Sans Arabic (Regular + Bold) + JetBrains Mono
    ├── src/
    │   ├── main.rs                 # eframe::run_native bootstrap (wgpu backend, DX12/Vulkan)
    │   ├── app.rs                  # EditorApp state, menu bar, shortcuts, status bar
    │   ├── dock.rs                 # egui_dock DockState + 4 workspace presets + layout persistence
    │   ├── theme.rs                # Dark/light editor theme, font registration, color tokens
    │   ├── rtl.rs                  # Arabic RTL layout helpers + cosmic-text TextEdit fallback
    │   ├── viewport.rs             # Zero-copy wgpu shared-device vn-gpu texture bridge
    │   ├── panels/
    │   │   ├── mod.rs
    │   │   ├── story_graph.rs      # egui-snarl SnarlViewer, typed pins, context menu, minimap
    │   │   ├── rhai_editor.rs      # Rhai script editor panel + dry-run evaluator
    │   │   ├── ui_designer.rs      # Drag-drop canvas gizmos, snap guides, palette, hierarchy tree
    │   │   ├── inspector.rs        # Schema-driven inspector for nodes, widgets, and catalogs
    │   │   ├── i18n_table.rs       # Virtualized 64k-row Arabic/English table
    │   │   ├── asset_browser.rs    # Thumbnails, import dropzone, RAM budget badges, audio preview
    │   │   ├── problems.rs         # Live vn-tools diagnostics panel with click-to-jump
    │   │   ├── debugger.rs         # Play Mode transport, GameState overrides, event/cue log
    │   │   └── export_dialog.rs    # Budget report + one-click Windows/Android export modal
    └── tests/
        └── kittest_smoke.rs        # Automated headless egui_kittest GUI interaction & snapshot tests
```

---

## 4. Verified Dependency Versions Matrix (As of 2026-12-26)

### 4.1 Primary Aligned Stack (`egui 0.38` + `wgpu 30`)

Every version below is verified against crates.io / docs.rs as of December 2026 and uses permissive **MIT / Apache-2.0** licensing (zero GPL/copyleft risk, compatible with Marko VN Engine's commercial/white-label licensing):

| Crate | Target Version | Used In | Role | License |
|---|---:|---|---|---|
| `wgpu` | `30.0` | `vn-gpu`, `vn-app`, `vn-editor-app` | Unified GPU backend (upgraded from `24` in `vn-gpu` for zero-copy sharing with `egui-wgpu 0.38`) | MIT OR Apache-2.0 |
| `egui` | `0.38.1` | `vn-editor-app` | Core immediate-mode GUI (includes `harfrust` Arabic shaping introduced in `0.35`) | MIT OR Apache-2.0 |
| `eframe` | `0.38.1` | `vn-editor-app` | Native desktop app shell (`features = ["wgpu", "persistence"]`, `default-features = false`) | MIT OR Apache-2.0 |
| `egui-wgpu` | `0.38.1` | `vn-editor-app` | Shared `wgpu::Device`/`Queue` + `register_native_texture` zero-copy viewport | MIT OR Apache-2.0 |
| `egui_extras` | `0.38.1` | `vn-editor-app` | Virtualized `TableBuilder` (64k-row i18n grid) + image loaders | MIT OR Apache-2.0 |
| `egui_dock` | `0.23.0` | `vn-editor-app` | Split/tabbed docking layout (`DockState` + `TabViewer`, targets `egui 0.38`) | MIT OR Apache-2.0 |
| `egui-snarl` | `0.14.0` | `vn-editor-app` | Blueprint node-graph widget (`Snarl`, `SnarlViewer`, multi-wires, context menus, serde) | MIT OR Apache-2.0 |
| `egui_kittest` | `0.38.1` | `vn-editor-app` (dev) | Automated headless GUI testing via AccessKit + snapshot diffing | MIT OR Apache-2.0 |
| `rhai` | `1.26.1` | `vn-script`, `vn-editor-core` | Sandboxed deterministic scripting (`features = ["sync", "serde", "no_float", "only_i64"]`) | MIT OR Apache-2.0 |
| `cosmic-text` | `0.14.2` *(or keep `0.12`)* | `vn-gpu`, `vn-editor-app` | Arabic/BiDi text shaping + optional `Editor` fallback widget for multi-line RTL input | MIT OR Apache-2.0 |
| `unicode-segmentation` | `1.13.2` | `vn-ui`, `vn-gpu` | UAX #29 grapheme cluster boundaries for Arabic tashkeel-safe typewriter reveal | MIT OR Apache-2.0 |
| `rfd` | `0.17.2` | `vn-editor-app` | Native Windows/Linux/macOS Open/Save/Folder dialogs | MIT |
| `notify` | `9.0.0` | `vn-editor-core` | Cross-platform filesystem watcher for asset/project hot-reload | CC0-1.0 / Artistic-2.0 |
| `serde` / `serde_json` | `1.0` | `vn-editor-core`, `vn-editor-app`, `vn-script` | Editor layout persistence, `egui-snarl` serialization, schema metadata | MIT OR Apache-2.0 |
| `winit` | `0.30.13` | `vn-app` | Lightweight standalone window loop for reference player (matches `egui-wgpu 0.38.1`) | Apache-2.0 |
| `rodio` | `0.20` | `vn-audio` (existing) | Desktop audio playback in `vn-app` and Editor Play Mode | MIT OR Apache-2.0 |
| `image` | `0.25` | `vn-media` (existing) | Image decoding with `image::Limits` bomb protection | MIT OR Apache-2.0 |
| `bytemuck` / `pollster` | `1.25` / `0.4` | `vn-gpu` (existing) | Shader uniform POD casting and sync GPU init | MIT OR Apache-2.0 |

### 4.2 Compatibility Notes & Fallback Pin

1. **Verify `egui-snarl 0.14.0` → `egui 0.38` on Day 1 of Phase 2:** `egui-snarl 0.14.0` was published 2026-12-25 (10 days after `egui 0.38.1`). If `cargo tree` shows `egui-snarl 0.14.0` still depends on `egui 0.37`, pin the entire editor stack cleanly to **`egui 0.37.0` + `eframe 0.37.0` + `egui-wgpu 0.37.0` + `egui_extras 0.37.0` + `egui_dock 0.22.0` + `egui-snarl 0.13.0`** (all verified compatible) rather than allowing duplicate `egui` versions in `Cargo.lock`.
2. **Vega 11 `wgpu 30` Fallback:** If `wgpu 30` hits a DX12/Vulkan driver regression on AMD Vega 11 during P0.4, force `wgpu::Backends::DX12` or `VULKAN` via `WgpuConfiguration`, or temporarily decouple `vn-gpu` (`wgpu 24`) via a 1280×720 offscreen RGBA8 copy (~3.6 MB/frame, ~1.5 ms) until resolved—keeping `vn-editor-core` completely unaffected.
3. **Core Crate Purity Preserved:** `vn-core`, `vn-state`, `vn-i18n`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle`, and `vn-tools` remain **100% `std`-only** (except optional `unicode-segmentation` in `vn-ui` if grapheme counting lives there, or keep `vn-ui` `std`-only and pass cluster counts via `vn-gpu`).

---

## 5. Verification & Test Plan Per Phase

Every phase must pass the workspace baseline gates (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p vn-audio --features android`, zero Arabic characters in `.rs` files) **plus** its phase-specific tests:

| Phase | Automated Tests & Benchmarks Required | Target Pass Criteria |
|---|---|---|
| **Phase 0** | • `vn-media`: hostile 10000×10000 PNG decompression-bomb test → returns `MediaError::Decode`<br>• `vn-audio`: hostile `../secret.ogg`, absolute path, symlink escape tests → rejected; `sync_from_stage` after `Undo`/`Load` trace test<br>• `vn-ui` + `vn-gpu` (`VN_GPU_REQUIRE_ADAPTER=1`): 12-string Arabic/Egyptian/BiDi corpus (`T01`–`T12`) rendered at 25%/50%/75%/100% reveal; assert `text_cache_len()` stays constant across typewriter ticks and tashkeel/Lam-Alef never split<br>• `vn-runtime`: `jump_to_node`, `hot_reload_program`, `set_var_override`, `rollback_barrier` tests<br>• `vn-tools`: `VirtualFs` overlay test + round-trip JSON write→parse→compile `content_hash()` parity<br>• `vn-app`: smoke boot on `examples/last-night-cafe-slice` with real PNG/OGG assets (`decoded_ram_bytes > 0`) | 0 security failures; 0 Arabic joining/line-jump regressions; `text_cache` entries invariant per line; `vn-app` runs at 60 FPS |
| **Phase 1** | • 25+ headless tests in `vn-editor-core`: 50-op undo/redo round-trip returns exact initial `DocumentSnapshot` hash<br>• Transaction coalescing test (100 drag deltas = 1 undo step)<br>• Live `Diagnostic` span → `NodeId` / `WidgetId` / `I18nKey` mapping test<br>• Schema metadata completeness test (every `vn-tools` catalog field covered) | 100% undo/redo symmetry; background validation < 50 ms on slice |
| **Phase 2** | • `egui_kittest` headless launch + dock preset switching test<br>• Zero-copy `wgpu` viewport test (`VN_GPU_REQUIRE_ADAPTER=1` on Lavapipe CI): assert non-blank rendered texture matches `vn-gpu::render_to_rgba` pixel hash<br>• Windows startup & memory benchmark on Ryzen 5 3400G | Cold start ≤ 2.0 s; idle RAM ≤ 120 MB; 60 FPS live viewport |
| **Phase 3** | • `graph_parity.rs`: convert `last-night-cafe-slice/story.json` → `graph.json` → compile → assert `Program::content_hash()` matches `0xf08197584eda9d7c` playthrough baseline<br>• Hostile graph tests: cycle creation, multi-`next` merge, dangling edge, invalid menu `next` port → exact `Diagnostic` code + quick-fix resolves it<br>• `egui_kittest`: create node, wire pins, copy/paste subgraph, undo/redo | 100% `content_hash` parity; 0 orphan edges after delete/undo |
| **Phase 4** | • `vn-script` hostile suite: infinite loop (`loop {}`), recursive stack overflow, oversized string/array, invalid syntax, division by zero → clean `ScriptError`, zero panics, zero partial `GameState` mutations<br>• Determinism suite: 100 repeated runs with seeded `vn_core::Rng` produce identical `state_hash`; `EngineCommand::Undo` + `Redo` across a Rhai node reproduces exact pre/post `state_hash`<br>• `.vnbundle` round-trip checksum test with embedded Rhai scripts | 0 panics; 100% rollback & cross-run `state_hash` parity; op-limit triggers in < 5 ms |
| **Phase 5** | • `ui_designer_ops.rs`: drag, resize, reparent, anchor/pivot, and prefab instantiation tests + undo/redo<br>• RTL/LTR mirror test: toggle `Direction::Rtl` ↔ `Direction::Ltr` on `dialogue.json` and `shop.json`, verify mirrored rects and `vn-tools validate` pass<br>• Parity test: `DrawCmd` list in editor preview == `DrawCmd` list in standalone `vn-app` for same screen + `GameState` | 0 pixel/layout divergence between editor preview and `vn-app` |
| **Phase 6** | • `i18n_64k_bench.rs`: load 64,000 synthetic Arabic/English rows, filter substring, edit cell, save atomic JSON<br>• Arabic 12-string corpus (`T01`–`T12`) interactive editing test (mixed AR/EN typing, backspace on tashkeel, copy/paste, BiDi digits `500 ج.م`, `١٧٥`)<br>• Catalog round-trip tests for all 4 `catalogs/*.json` files + 6-layer doll preview | 64k-row scroll ≥ 60 FPS; search ≤ 50 ms; RAM delta ≤ 100 MB; 12/12 Arabic corpus pass |
| **Phase 7** | • Play Mode integration test: step through all 17 steps of `last-night-cafe-slice/playthrough.json` inside `vn-editor-core::PlaySession`, verify final `state_hash = 0xf08197584eda9d7c`<br>• Hot-reload test: mutate `i18n/ar.json` and `ui/screens/dialogue.json` mid-session, verify updated render with unchanged `GameState`<br>• Rollback + audio sync test: step past BGM cue, `Undo`, verify `AudioMixer` stops/reverts track | Exact `state_hash` match; hot-reload preserves `GameState`; 0 audio leaks |
| **Phase 8** | • `export_budget_gate.rs`: inject 4096×4096 background & 7-layer doll → export hard-stops with clear budget diagnostic<br>• End-to-end Windows export test: export `last-night-cafe-slice` → launch exported `vn-app.exe` in isolated temp directory → headless/smoke pass | Budget gate catches all cap violations; exported build runs standalone |

---

## 6. Risk Register & Hard Kill / Pivot Criteria

| # | Risk | Likelihood | Impact | Mitigation | Hard Kill / Pivot Criterion |
|---|---|---:|---:|---|---|
| **R1** | **`egui::TextEdit` Multi-Line Arabic BiDi/Caret Bugs** (`harfrust` shapes Arabic, but wrapped-RTL caret & selection in `egui 0.38` may still misbehave) | High | High | Test `T01`–`T12` in Phase 2 early; isolate all Arabic text inputs behind `rtl::rtl_text_edit` wrapper | If wrapped-RTL caret sticks or reverses selection on `T06`/`T10` → **pivot `rtl_text_edit` immediately to `cosmic-text::Editor`** rendered into an `egui` texture/canvas widget. |
| **R2** | **`wgpu 24 → 30` Upgrade Friction or Vega 11 Driver Quirk** | Medium | High | Execute upgrade in P0.4 *before* editor work; test on both Lavapipe CI and Vega 11 DX12/Vulkan | If `wgpu 30` breaks Vega 11 shaders or blocks > 3 days → keep `vn-gpu` on `wgpu 24` with offscreen RGBA8 blit (3.6 MB/frame) into `eframe` until resolved. |
| **R3** | **`egui-snarl 0.14` / `egui_dock 0.23` Version Skew** | Medium | Medium | Lock exact compatible tuple via `cargo tree -d` on Day 1 of Phase 2 | If `egui-snarl 0.14` lags `egui 0.38` → pin entire editor workspace to `egui 0.37` + `egui-snarl 0.13` + `egui_dock 0.22`. |
| **R4** | **Rhai Scripting Breaking Determinism or Rollback** | Medium | Critical | `no_float` + `only_i64`, zero ambient authority, seeded `vn_core::Rng` only, transactional `ScriptMutation` buffer | Any Rhai feature that touches wall clock, OS I/O, floats, or unrecorded state is **permanently banned** from `vn-script`. |
| **R5** | **UI Designer Gizmo Complexity Scope Creep** (rebuilding Figma/Unity uGUI) | High | High | Constrain v0.1 designer to `vn-ui`'s actual widget/layout model (Container/Flex + Anchor/Pivot + Inspector + drag-drop reorder/resize) | Cut rotation gizmos, bezier curve editors, and custom shader graphs; any feature not needed by `last-night-cafe-slice` goes to v0.2. |
| **R6** | **`vn-ui` ↔ `vn-gpu` Arabic Typewriter Regression** | Medium | High | Fix in P0.2 with automated frame-diff tests on `T01`–`T12` before Phase 1 starts | Block Phase 1 merge if any Arabic ligature (`لا`) or tashkeel splits across reveal frames or `text_cache` grows per character. |
| **R7** | **64k-Row i18n Table RAM / Frame Drops** | Low | Medium | Virtualized `egui_extras::TableBuilder` + pre-indexed search in `vn-editor-core`; never clone all 64k strings per frame | If frame time > 16.6 ms during scroll on Ryzen 5 3400G → move search index to trigram/lowercase byte slices + paginate edits. |
| **R8** | **Large Project `VirtualFs` Re-Validation Lag** | Medium | Medium | 150 ms debounce + background worker thread; incremental single-file re-parse for `i18n`/`ui` edits | If live validation exceeds 150 ms on a 20k-line project → cache parsed unchanged JSON ASTs in `VirtualFs`. |
| **R9** | **Android APK Export Toolchain Friction on Windows** | Medium | Medium | Keep Windows `.exe` export as MVP gate; isolate Android APK signing behind configurable `apksigner`/`zipalign` paths | If JDK/build-tools detection proves brittle → ship `.vnbundle` + `.vnpak` pack export first and document 1-command APK pack script. |
| **R10** | **Compile-Time Bloat from `eframe` + `wgpu` + `rhai` in One Workspace** | Medium | Low | Keep `vn-editor-app` as an explicit workspace member (or `default-members` excluding heavy GUI when running core-only tests) | Configure `default-members` or cargo aliases (`cargo test-core` vs `cargo test-editor`) so core engine iteration stays < 3 s incremental. |

---

## 7. Ruthless MVP Cut (`v0.1` Shippable Editor vs Post-MVP)

To avoid a 6-month desktop-toolkit stall, lock **MVP `v0.1`** to the smallest complete vertical slice that lets a non-programmer author, test, and ship `examples/last-night-cafe-slice` end-to-end:

### 7.1 In Scope for MVP `v0.1` (Must Ship)
- **Phase 0 Complete:** All 7 engine prerequisites (`vn-media` limits, `vn-audio` traversal + `sync_from_stage`, Arabic typewriter + `text_cache` fix, `vn-ui` `TextMeasurer`/DPI/`TextInput`/JSON schema, `vn-gpu` `wgpu 30` shared device, `vn-runtime` debug hooks, `vn-tools` `VirtualFs` + atomic JSON writers, runnable `vn-app` with real slice assets).
- **Phase 1–2 (`vn-editor-core` + `vn-editor-app`):** Project open/save, undo/redo, docked workspace, live Problems Panel, zero-copy `wgpu` Live Viewport, bundled Arabic font.
- **Phase 3 (`egui-snarl` Story Graph):** All 15 `vn-story` nodes + `CommentBox`, typed pins, live cycle/merge guardrails, `story.json` import, `Program::content_hash()` parity.
- **Phase 4 (Sandboxed Rhai Nodes):** Deterministic `vn-script` crate (`no_float`, op-limited, transactional rollback-safe mutations) + Blueprint Rhai node + inline code panel with live compile check.
- **Phase 5 (Data-Driven UI Designer — Core):** Drag-drop widget palette onto Hierarchy & Live Canvas, selection box + resize/anchor handles, RTL/LTR & device-frame preview toggles, live `ui/screens/*.json` + `ui/theme.json` reload.
- **Phase 6 (Arabic RTL & Data Editors):** Virtualized i18n table (AR/EN + plural/gender + live dialogue preview) and schema-driven inspectors for Actors (with 6-layer doll preview), World, Sim, and Achievements.
- **Phase 7 (Live Play Mode & Assets):** Play/Pause/Step/Rollback/Jump-to-Node, live `GameState` inspector + overrides, Asset Browser with import/RAM-budget badges/audio preview, UI & i18n hot reload.
- **Phase 8a (Export):** Weak-Android budget gate + one-click **Windows `.exe` folder export** + `.vnbundle`/`.vnpak` pack export.

### 7.2 Explicitly Cut from MVP `v0.1` (Deferred to `v0.2` / `v1.0`)

| Cut Feature | Target Version | Why Cut from MVP `v0.1` |
|---|---|---|
| One-click signed Android `.apk` bundler inside GUI | `v0.2` | Requires JDK/Android build-tools discovery & keystore UI; `.vnbundle` + `.vnpak` export + budget gate already prepares Android builds cleanly. |
| Prefab visual sub-editor & nested prefab overrides | `v0.2` | Screen-level drag-drop + JSON prefab instantiation covers MVP; nested override diffing adds high complexity. |
| Visual multi-window OS tear-off (`egui` secondary viewports) | `v0.2` | Single main window with `egui_dock` splits + 4 presets avoids Windows multi-DPI focus bugs. |
| Playthrough visual recorder & timeline curve editor | `v0.2` | Named easing presets in `ui/theme.json` + existing `playthrough.json` runner cover MVP needs. |
| Rhai step-by-step breakpoint debugger (line stepping) | `v0.2` | Dry-run evaluator + op-count + mutation trace in Phase 4 already covers 95% of VN/sim script debugging. |
| Audio waveform trimmer / built-in image editor | Never (Out of Scope) | External tools (Audacity/Krita/Photoshop) are strictly superior; editor only imports, previews, and validates budgets. |
| Ren'Py importer, cloud collab, plugin marketplace, 3D/shaders | `v1.0+` / Out of Scope | Violates genre focus and weak-Android budgets. |

---

## 8. Recommended Execution Order & Effort Distribution

| Milestone | Phases Included | Est. New/Changed Rust LOC | Primary Deliverable |
|---|---|---:|---|
| **M0 — Engine Ready** | Phase 0 (P0.1–P0.7) | ~3,500–4,500 | Hardened 15 crates + runnable `vn-app` on `last-night-cafe-slice` |
| **M1 — Headless + Live Viewport** | Phase 1 + Phase 2 | ~4,500–5,500 | `vn-editor-core` + `vn-editor-app` booting zero-copy `vn-gpu` viewport |
| **M2 — Visual Authoring Core** | Phase 3 + Phase 4 | ~5,000–6,500 | `egui-snarl` Blueprint Story Graph + deterministic `vn-script` Rhai nodes |
| **M3 — UI Designer & Arabic Data** | Phase 5 + Phase 6 | ~5,500–7,000 | Drag-drop `vn-ui` live designer + 64k-row Arabic i18n + catalog editors |
| **M4 — Play, Debug & Ship (`v0.1` MVP)** | Phase 7 + Phase 8a | ~3,500–4,500 | Live Play Mode debugger + hot reload + budget-gated Windows export |
| **Total MVP `v0.1`** | **Phases 0–8a** | **~22,000–28,000** | **Complete native pure-Rust GUI editor (`~0.35×` current engine LOC)** |
