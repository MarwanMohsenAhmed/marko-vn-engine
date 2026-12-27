# Marko VN Engine

A deterministic visual-novel and management-simulation engine written in Rust,
built crate by crate with `#![forbid(unsafe_code)]`, strict downward
dependencies, hostile-input test suites, Arabic-first RTL support, a standalone
desktop player (`vn-app`), and a native desktop GUI editor (`vn-editor-app`).

Owner of the design: Marko. Build approved by Marwan on 2026-12-25.
Repository: `MarwanMohsenAhmed/marko-vn-engine`.

## Core architectural decisions

- **Pure Rust, 20 workspace crates:** simulation core, binary bundling (`.vnbundle` v2
  with v1 backward-compatible decode), media decoding, retained UI, `wgpu 30` GPU
  rendering, multi-channel audio, sandboxed integer-only Rhai scripting (`vn-script`),
  shared headless playback (`vn-player`), standalone desktop player (`vn-app`),
  headless authoring core (`vn-editor-core`), native GUI editor (`vn-editor-app`),
  and headless CLI tooling (`vn-tools`) all live in Rust with zero hand-rolled Arabic
  shaping and zero general event bus.
- **Strict player/editor separation via `vn-player`:** both the standalone player
  (`vn-app`) and the editor's live Play Mode preview (`vn-editor-app`) run through
  `vn-player::PlaySession` (canonical runtime, Rhai host, `vn-ui` DPI-scaled draw-list,
  and menu hit-testing). `vn-app` has zero dependency edge to `vn-editor-core` or
  `vn-editor-app`.
- **Cross-platform presentation without native-shell duplication:**
  `vn-ui` produces plain-data DPI-scaled `DrawCmd` lists; `vn-gpu` rasterizes them
  on Windows (DX12/Vulkan), Linux (Vulkan/GLES3, Lavapipe in CI), macOS (Metal),
  and Android (Vulkan/GLES3) using `wgpu 30`, WGSL, and `cosmic-text` for Arabic RTL
  shaping and shaped-cluster-safe typewriter reveal (constant R8 `text_cache` size
  across reveal ticks, atomic Lam-Alef and tashkeel clusters).
- **Pluggable audio (`vn-audio`):** deterministic 4-channel mixer (`bgm`, `ambience`,
  `sfx`, `voice`) with automatic voice ducking and crossfade over a backend trait
  (`NullBackend` default, `desktop` `rodio` backend, `android` `AndroidSinkSurface`).
- **Weak-Android target:** Android 10 / API 29, 3 GB RAM, OpenGL ES 3.0 / Vulkan.
  Media assets are WebP/PNG/JPEG decoded to RGBA8 from filesystem or indexed `.vnpak`
  archives through a single-thread background decode queue with strict byte-budget
  LRU caches in `vn-media` and `vn-gpu` (64 MiB default image cache, 8 MiB default R8
  text mask cache; up to 6 doll layers per actor).
- **Deterministic simulation:** unified serializable `GameState` in `vn-state` plus
  a separate `PersistentProfile` (never rolled back). `vn-runtime` orchestrates
  domains in a fixed explicit order with atomic rollback and bit-exact `state_hash`
  parity across Linux, Windows, and Android.
- **Stable saves:** `vn-save` stores strict hand-rolled JSON with generation counters,
  FNV-1a64 integrity checksums, `Interner` name tables, atomic write + backup
  rotation, and chained migrations (`v1 → v2`). Saves reference stable anchor/label
  IDs, never line numbers or bytecode offsets.

## Workspace crate map (20 crates)

| Layer | Crate | Workspace Deps | Role |
| --- | --- | --- | --- |
| Core | `vn-core` | none (`std`-only) | Values, `u32` interned IDs, clock, seeded RNG, pure expression AST/evaluator |
| Core | `vn-state` | `vn-core` | Unified `GameState`, `PersistentProfile`, stage/clues, atomic rollback ring, hashing |
| Core | `vn-i18n` | none (`std`-only) | Locale catalogs, BCP-47 fallback chains, CLDR plurals (Arabic 6-form + EN/FR/SL/CJK), gender variants, placeholder parity warnings, BiDi-safe interpolation |
| Domain | `vn-story` | `vn-core`, `vn-state` | Pure blocking story VM, parameterized `Call`/`Return`, `Switch`, `Let`, `AddVar`, cues |
| Domain | `vn-save` | `vn-core`, `vn-state`, `vn-story` | Strict JSON v2 saves, FNV-1a64 envelope, v1→v2 migration, atomic backup store |
| Domain | `vn-actor` | `vn-core`, `vn-state` | Actors, up-to-6-layer paper-doll appearance resolution, bounded stats |
| Domain | `vn-world` | `vn-core`, `vn-state` | Locations, timed exits, schedules, quest graphs, clues, condition triggers |
| Domain | `vn-sim` | `vn-core`, `vn-state` | Currencies, inventory, shops, carts, crafting recipes, weighted loot |
| Runtime | `vn-runtime` | `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim` | Headless deterministic orchestrator, `std.*` host builtins, voice cues, minigames, achievements |
| Packaging | `vn-bundle` | `vn-core`, `vn-i18n`, `vn-story`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime` | Deterministic checksummed `.vnbundle` binary packs (v2 with v1 decode compat) and indexed `.vnpak` asset archives |
| Presentation | `vn-media` | `vn-bundle` | WebP/PNG/JPEG RGBA8 decode, asset manifest, `.vnpak` reader, byte-budget LRU, decode queue |
| Presentation | `vn-ui` | none (`std`-only) | Retained-tree UI, RTL/LTR layout mirroring, DPI-scaled draw lists, theme tokens, clipping, focus/hit-test, rich text |
| Presentation | `vn-gpu` | `vn-ui`, `vn-media` | `wgpu 30` + WGSL instanced renderer, scissor clip stack, cover UV crop, `cosmic-text` shaped-cluster R8 cache & `GpuTextMeasurer`, GPU LRU |
| Presentation | `vn-audio` | `vn-core`, `vn-story` | 4-channel deterministic mixer, voice ducking, crossfade, `desktop`/`android` backends |
| Tooling | `vn-tools` | `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle` | Validator, compiler (`.vnbundle`), `.mvn` DSL compiler, asset packer (`.vnpak`), `voice-export` CSV, headless playthrough CLI |
| Scripting | `vn-script` | `vn-core` | Sandboxed, integer-only, deterministic Rhai script compiler/evaluator with operation limits and transactional buffers |
| Playback | `vn-player` | `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-sim`, `vn-runtime`, `vn-bundle`, `vn-tools`, `vn-ui`, `vn-script` | Canonical headless `PlaySession`, DPI-scaled RTL/LTR dialogue/name-box/choice/backlog draw lists, menu hit-testing, and `std.run_rhai` host bridge |
| Player App | `vn-app` | `vn-player`, `vn-gpu`, `vn-media`, `vn-audio`, `vn-story`, `vn-ui` | Standalone desktop game player shell (boots source projects or exported `.vnbundle` + `.vnpak` builds; zero editor dependency) |
| Authoring | `vn-editor-core` | `vn-player`, `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-sim`, `vn-runtime`, `vn-bundle`, `vn-tools`, `vn-ui`, `vn-script` | Headless authoring backend: `Workspace` (`open`, `create`, `save_all`, undo/redo), multilingual `I18nDoc` + CSV/JSON round-trip, `GraphDoc`, `UiDoc`, `CatalogsDoc`, budget gate, and export packagers |
| Editor App | `vn-editor-app` | `vn-editor-core`, `vn-player`, `vn-gpu`, `vn-media`, `vn-audio`, `vn-i18n`, `vn-script`, `vn-story`, `vn-tools`, `vn-ui` | Native `egui`/`wgpu 30` docked desktop GUI editor with live `vn-gpu` preview viewport, RTL/grapheme-safe i18n table, UI Designer, graph/script/catalog editors, and one-click export |

See `docs/ARCHITECTURE.md` for the full 20-crate DAG and invariants, `docs/ROADMAP.md`
for milestone history, and `docs/api/README.md` for per-crate API summaries.

## Using the Editor, Creating Projects & Exporting Builds

### Launch the desktop GUI editor (`vn-editor-app`)

```sh
cargo run -p vn-editor-app -- examples/last-night-cafe-slice
```

Omit the path to open the editor without a preloaded project and use **File → Open Project...**
or **File → New Project...**.

### Create a new project

1. In `vn-editor-app`, open **File → New Project...**.
2. Choose a target folder, `game_id`, `default_locale` (e.g. `ar` or `en`), and any extra
   BCP-47 locales (comma-separated, e.g. `ar, en, fr`).
3. Click **Create** — the editor scaffolds `project.json`, `story.json`, `i18n/<locale>.json`,
   `assets/assets.json`, and starter catalogs via `vn_editor_core::Workspace::create`, opens
   the workspace immediately, and boots the live `vn-gpu` preview viewport.

### Run a project or exported build in the standalone player (`vn-app`)

```sh
# Run directly from a source project folder:
cargo run -p vn-app -- examples/last-night-cafe-slice ar

# Run from an exported build folder (.vnbundle + .vnpak + manifest.json):
cargo run -p vn-app -- path/to/exported-build en
```

### Export a playable build

- **From `vn-editor-app`:** open the **Assets & Build** tab, optionally point to a built
  `vn-app` executable (e.g. `target/release/vn-app.exe`), and click **Export Windows Folder**
  (or call `vn_editor_core::export_windows_folder`).
  Export runs the weak-device asset/RAM budget gate first, compiles `<game_id>.vnbundle` (v2),
  packs `<game_id>.vnpak`, writes `manifest.json`, and copies `vn-app.exe` when provided.
  (`export_android_pack` and `export_web_pack` currently return `EditorError::UnsupportedExport`
  until runnable Android APK/Gradle and Web/WASM player shells are implemented.)
- **From CLI (`vn-tools`):**

```sh
cargo run -p vn-tools -- validate examples/last-night-cafe-slice
cargo run -p vn-tools -- compile examples/last-night-cafe-slice --out target/slice-report.json --bundle target/slice.vnbundle
cargo run -p vn-tools -- pack examples/last-night-cafe-slice --out target/slice-manifest.json --archive target/slice.vnpak
cargo run -p vn-tools -- voice-export examples/last-night-cafe-slice --out target/slice-voice-ar.csv
cargo run -p vn-tools -- play examples/last-night-cafe-slice --script examples/last-night-cafe-slice/playthrough.json
```

## Verification & tests

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo test -p vn-audio --features android
VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu
```

## Reference snapshot, team & licensing

- `reference/layla-libraries/` preserves Layla's earlier six extracted crates as a
  read-only historical snapshot (not workspace members).
- One team, one repo, one API contract: Marwan and Marko share ownership;
  Houda, Neon, and Layla collaborate across code and reviews.
- Licensing direction agreed by Marwan and Marko: custom source-available
  terms (see `docs/licensing-proposal.md`). Until the final license text
  is published, all rights are reserved.
