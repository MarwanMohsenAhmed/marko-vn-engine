# Desktop Editor Architecture Specification (Pillar 3)

This document specifies the desktop editor for the Marko VN Engine: the **Tauri 2 + embedded real `vn-ui` viewport** architecture, the **Step E0 2-week spike gate** against Dogfood `vn-ui`, editor-only systems, strict reuse of `vn-tools`, disk layout, and MVP vs post-MVP staging.

---

## 1. Core Architectural Split: `vn-editor-core` vs `vn-editor-app`

To ensure the editor's UI shell choice (Tauri 2 vs Dogfood `vn-ui`) can never trap or invalidate our authoring logic, split Pillar 3 into two strictly separated crates:

1. **`vn-editor-core` (Headless Rust Library — 100% UI-Agnostic):**
   - Owns the open project workspace, in-memory editable AST/document models, **Authoring Undo/Redo Command Stack**, live debounced validation via `vn-tools`, schema descriptors for inspector generation, Play Mode `vn-runtime` + `vn-ui` session host, state/replay debugger, and the one-click export orchestrator (Android APK + Windows `.exe`).
   - Depends on: `vn-core`..`vn-tools`, `vn-i18n`, `vn-media`, `vn-ui-core`, `vn-ui-vn`. Zero Tauri, zero Win32, zero WebView dependencies.
2. **`vn-editor-app` (Desktop Shell — Default: Tauri 2 + Embedded Native/Canvas `vn-ui` Viewport):**
   - Thin desktop UI layer (TypeScript + lightweight reactive UI + MIT node-graph & virtual-table libraries inside Tauri 2 WebView2 on Windows).
   - Talks to `vn-editor-core` via typed Tauri IPC commands (state snapshots/diffs, never bulk re-serialization of 64k i18n rows—rows are fetched by virtual window `[offset..offset+50]`).
   - **Live Viewport / Play Mode Rendering (Zero HTML Game Mock):** Rust renders the real `vn-ui` `DrawList` via Direct2D (or software/GLES3 offscreen surface) into either:
     - **Option V1 (Preferred):** A docked native Win32 Direct2D child `HWND` positioned over the viewport rect (zero copy, 60 FPS native Direct2D, 100% identical to Windows game shell).
     - **Option V2 (Fallback if HWND z-order over menus is awkward):** Offscreen RGBA8/BGRA8 texture rendered by Rust and blitted to a `<canvas>` via Tauri custom protocol / shared memory at 30–60 FPS (at 1280×720 preview = 3.6 MB/frame, ~1–2 ms copy on desktop).

---

## 2. Step E0: 2-Week Editor Spike (Tauri 2 vs Dogfood `vn-ui`)

Before committing to `vn-editor-app`, build the exact same **1-screen vertical slice** in both stacks on Marwan's Windows PC over **10 working days** (5 days per prototype, both calling the same `vn-editor-core` stub):
- **Screen under test:** 3-pane workspace — (Left) Scene/Actor Hierarchy Tree; (Center) Live `vn-ui` Preview Viewport running `examples/last-night-cafe-slice/`; (Right) Arabic-enabled Inspector + Virtualized 64,000-row Arabic/English i18n Table tab.

### Quantitative Pass / Fail Thresholds

| Metric | Pass Threshold (Must Hit to Win) | Fail / Disqualify Trigger |
|---|---|---|
| **Arabic RTL Text Input & Caret** | 100% pass on 8 editing tests: mixed Arabic/English insertion, visual arrow-key navigation, shift-selection across BiDi boundary, backspace on tashkeel, Windows Arabic IME + copy/paste | Any stuck caret, reversed wrapped row, or broken IME candidate window |
| **64k-Row i18n Table Performance** | Smooth scroll **≥ 55 FPS**, filter search latency **≤ 50 ms**, RAM delta **≤ 150 MB** | Frame drops < 30 FPS or search > 200 ms |
| **Live Viewport Parity** | **0 pixel/line-break divergence** vs standalone Windows player on the 12-string Arabic test scene | Any layout or shaping mismatch between editor preview and standalone player |
| **Prototype Effort / Code Size** | ≤ 2,500 lines of UI glue for the 3-pane slice | > 5,000 lines or unfinished core widget (e.g., missing scrollbar/selection/IME) after 5 days |
| **Startup & Incremental Rebuild** | Cold launch **≤ 2.5 s** on Windows PC; incremental edit-rebuild **≤ 5 s** | Cold launch > 5 s or rebuild > 15 s |

**Decision Rule:**
- If **Tauri 2 + Rust viewport** passes all 5 thresholds and **Dogfood `vn-ui`** fails *Arabic IME/caret* or *Effort/Code Size*, lock **Tauri 2** for v1.
- Dogfood `vn-ui` wins **only** if it passes all 5 thresholds *including* Windows Arabic IME + 64k-row table within the 5-day budget.

---

## 3. Editor-Only Systems (`vn-editor-core` + `vn-editor-app`)

### 3.1 Selection & Authoring Undo/Redo (Distinct from Gameplay Rollback!)
- **Authoring Undo/Redo:** Command pattern (`EditorCommand::SetProperty`, `MoveGraphNode`, `ConnectEdge`, `EditI18nCell`, `AddWidget`, `ReorderNode`) with inverse ops and transaction coalescing (e.g., dragging a node or typing a word merges into one undo entry). Capped at 200 undo steps per open file.
- **Strict Separation:** Authoring Undo edits project JSON files on disk; **Gameplay Rollback** (`EngineCommand::Undo`) lives exclusively inside the Play Mode `vn_runtime::Engine` instance and never touches project files.

### 3.2 Docking, Multi-Window & Native File Dialogs
- **Docking:** Preset layouts (*Story Graph*, *UI Designer*, *Localization*, *Play & Debug*) with resizable split panes and detachable tabs. Avoid arbitrary floating OS multi-window tear-off in MVP (single main window + modal dialogs; pop-out Play Mode window in v1.1).
- **File Dialogs:** Native Windows Open/Save/Folder pickers (`rfd` / Tauri dialog plugin) for project open, asset import, and APK/EXE export target.

### 3.3 Blueprint-Style Visual Node Graph (`graph.json`)
- **Direct `vn-tools` Parity:** `vn-tools` (`crates/vn-tools/src/graph.rs`) **already defines and validates `graph.json`** and proves `Program::content_hash()` parity with `story.json` while ignoring editor-only `x`, `y`, and `comment` fields (`09-vn-tools-report.md` §1.4)!
- **Node Types (1-to-1 with `vn-story`):** `Label`, `Say` (speaker, face, i18n key + inline preview), `Menu` (dynamic option ports with `vn_core::Expr` conditions + ordered `Set`/`Host` effects), `Jump`, `JumpIf`, `Call`, `Return`, `Set`, `Host` (auto-populated from `required_effects` + 28 built-ins), `Cue` (`Background`, `Show`, `Hide`, `Audio`), `Screen`, `Minigame`, `End`, plus editor-only `CommentBox`.
- **Live Graph Guardrails:** Visually highlights `GRAPH_CYCLE` and `GRAPH_MERGE_REQUIRES_JUMP` diagnostics directly on offending nodes/edges in real time as the author wires ports.

### 3.4 Schema-Driven Inspector Generation
- Never hand-code 15 bespoke inspector forms. `vn-editor-core` exports a compact JSON schema descriptor for each entity type (`ActorDef`, `Outfit`, `LocationDef`, `QuestDef`, `ItemDef`, `ShopDef`, `TriggerDef`, `AchievementDef`, `WidgetNode`, `ThemeToken`) including:
  - Field type (`IdRef(CatalogKind)`, `I18nKey`, `AssetRef(AssetKind)`, `Expr`, `IntRange(min..max)`, `Enum`, `Color`, `Bool`).
  - Live autocomplete from the project's `Interner` / catalogs / assets so typos are prevented before validation even runs.
  - Inline validation badge per field mapped from `vn_tools::Diagnostic.path` (JSON path!).

### 3.5 Virtualized i18n Table Editor
- Handles **64,000+ rows** cleanly via paged/windowed queries to `vn-editor-core`.
- Columns: `Key`, `Default Locale (ar)` (RTL right-aligned), `Target Locale(s) (en, ...)`, `Plural Group (zero/one/two/few/many/other)`, `Gender (masc/fem/neutral)`, `Status` (`OK`, `I18N_MISSING_TRANSLATION`, `I18N_PLACEHOLDER_MISMATCH`, `I18N_UNUSED_KEY`).
- One-click filter to "Errors Only", "Missing Translations", or "Jump to Story Node referencing this key".

### 3.6 Asset Browser & Import/Pack Pipeline
- Copies imported images/audio into `<project_dir>/assets/` (enforcing `vn-tools` path-containment rules — no symlinks or `..` escapes), registers logical `AssetId` + `AssetKind` (`background`, `doll_layer`, `audio`, `ui_sprite`, `font`, `other`) in `assets/assets.json`.
- Shows live decoded-memory estimate per asset (`w × h × bpp`) and flags assets that violate weak-Android caps (e.g., background > 1920×1080, doll outfit > 6 layers, total pack exceeding budget).

### 3.7 Live Play Mode & Deterministic Replay / State Debugger
- Clicking **Play** compiles the in-memory workspace via `vn_tools::compile_project` (typically < 50 ms for slice-sized projects) and boots a **real `vn_runtime::Engine` + `vn-ui`** inside the Viewport pane.
- **Debugger Controls:** Play / Pause / Step / Rollback (`Undo`) / Redo / Load Playthrough Script (`playthrough.json`) / Save Current Session as Regression Test!
- **Live State Inspector:** Displays current `Mode`, active `NodeId`, `GameState` variables (searchable, with live edit override for testing branches), `WorldClock`, `ActorPresence`, `state_hash`, and the ordered `EngineEvent` / `Cue` log per step.
- **Hot Reload:** Editing `ui/**/*.json`, `i18n/*.json`, or `theme.json` reloads UI/strings live without resetting `GameState`; editing `story`/`graph`/`catalogs` offers one-click "Recompile & Replay to Current Step" using the recorded command log!

### 3.8 One-Click Export Pipeline & Weak-Device Budget Gate
- **Pre-Export Gate (Hard Stop on Errors):** Runs `vn_tools::validate_project`, `vn_tools::compile_project`, `vn_tools::pack_assets`, and weak-device budget checks:
  - Background resolution ≤ 1920×1080; doll layers ≤ 6 per outfit (`vn-actor` enforced).
  - Peak single-scene decoded footprint ≤ **112 MB** (warn > 96 MB, error > 128 MB).
  - Uncompressed RGBA8 vs ETC2/ASTC/WebP size report + estimated APK size.
- **Windows Export:** Packages prebuilt signed/unsigned `vn-player-windows.exe` template + compiled Game Pack + bundled fonts into `<out>/windows/<game_id>/`. Zero Rust compiler required on the game developer's machine!
- **Android APK Export:** Packages prebuilt `vn-player-android.apk` (arm64-v8a JNI `.so` + Java shell) with the Game Pack injected into `assets/gamepack/`, updates `AndroidManifest.xml` (app ID, label, icon), zipaligns, and signs with debug or user keystore via bundled JDK/Android build-tools CLI. Zero Android Studio or Rust toolchain required for pure-data games!

---

## 4. Strict Reuse of `vn-tools` (Zero Duplicated Logic)

`vn-editor-core` calls `vn-tools` **as a Rust library dependency**, never shelling out to the CLI and never re-implementing parsing, validation, or compilation:

| Editor Feature | Exact `vn-tools` API Reused |
|---|---|
| Problems Panel (file:line:col + JSON path) | `vn_tools::validate_project(&dir)` → `Diagnostics` |
| Play Mode & Export Compilation | `vn_tools::compile_project(&dir)` → `CompiledProject` + `BundleReport` |
| Asset Hashing, Budgets & Duplicate Detection | `vn_tools::pack_assets(&dir)` → `PackOutput` + `AssetManifest` |
| Regression Test Runner in Debugger | `vn_tools::run_playthrough_compiled(...)` → `PlayTrace` |
| Safe Atomic File Saves | `vn_tools::write_atomic_bytes(...)` |
| Strict JSON Span Parsing (for UI schemas too) | `vn_tools::json` (extended with `ui/` schema validation) |

**Small Additive Improvement Needed in `vn-tools`:** Add an in-memory overlay (`VirtualFs` trait or `validate_project_from_overlay`) so the editor can validate unsaved buffers live on every edit without thrashing disk writes!

---

## 5. Project File Layout on Disk

Cleanly extends `vn-tools` Project Format (`09-vn-tools-report.md` §2) without breaking headless CLI workflows:

```text
<project_dir>/
├── project.json                 # format_version: 2 (adds optional "ui" & "export" blocks; v1 still loads)
├── story.json | graph.json      # Story source (graph.json stores x/y/comment ignored by content_hash)
├── catalogs/
│   ├── actors.json              # Actors, outfits (≤ 6 layers), poses, stats
│   ├── world.json               # Locations, exits, schedules, quests, triggers
│   ├── sim.json                 # Currencies, items, shops, loot tables
│   └── achievements.json        # Achievements + reward grants
├── i18n/
│   └── <locale>.json            # UTF-8 string tables (incl. .zero/.one/.two/.few/.many/.other & gender)
├── ui/                          # NEW (Pillar 2 + 3)
│   ├── theme.json               # Tokens, fonts, RTL direction, palette overrides
│   ├── prefabs/                 # Reusable parameterized UI components (*.json)
│   └── screens/                 # dialogue.json, hud.json, shop.json, map.json, save_load.json, ...
├── assets/
│   ├── assets.json              # Logical AssetId -> relative path + AssetKind + budget metadata
│   └── ...                      # PNG/WebP/KTX2, OGG, TTF fonts (strictly inside project_dir)
├── tests/                       # Playthrough regression scripts (*.json)
└── .vn-editor/                  # Gitignored local editor state (window layout, recent files, cache)
```

---

## 6. MVP Editor (Phase E1) vs Later (Phase E2 / E3)

| Phase | Included Capabilities | Deliberately Deferred |
|---|---|---|
| **MVP (E1)** | Project open/save, Asset Browser + budget checks, Schema-driven Inspector (actors/world/sim/quests/achievements/UI), **Visual Node Graph** (`graph.json`), **Virtualized i18n Table** (AR/EN + plural/gender), **Live Problems Panel** (click to jump to node/field), **Embedded Play Mode** (real `vn-runtime` + `vn-ui` + live `GameState` inspector + Undo/Redo), **One-click Windows `.exe` + Android `.apk` export** | Drag-and-drop WYSIWYG UI canvas authoring (edit UI JSON/inspector + live preview first!), timeline animation curve editor, multi-window tear-off, visual theme picker, Ren'Py importer UI, audio waveform trimmer |
| **E2 (Polish)** | Visual drag/resize/anchor handles inside UI Designer viewport, Prefab visual editor, Playthrough recorder (record Play Mode clicks → export `playthrough.json`), Theme palette live switcher, Git-friendly diff/merge helper | Multi-user live collab, plugin marketplace |
| **E3 (Scale)** | Minigame preview harness, OTA/delta pack builder, automated Android device deploy (`adb install` + PSS profiler HUD inside editor) | General 3D/shader/scripting IDE |
