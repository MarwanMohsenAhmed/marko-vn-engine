# Architecture

This document defines the locked architecture of the **Marko VN Engine**
across all **20 workspace crates** (`crates/*`). Changes go through
design review first, then land here.

## Principles

1. **Game-agnostic engine:** the engine knows no specific game. Every
   game is a data pack (JSON sources compiled to `.vnbundle` + `.vnpak`)
   with a thin host shell in its own repository.
2. **Strict downward dependencies:** dependencies form an acyclic DAG
   with zero cycles. Core and domain crates are `std`-only and
   `#![forbid(unsafe_code)]`.
3. **Deterministic simulation:** identical inputs and seed produce the
   same `GameState` hash on Linux, Windows, macOS, and Android, headless
   or windowed.
4. **No general event bus:** `vn-runtime` calls domains in a fixed
   explicit order. Commands are validated by their owner and may be
   rejected atomically; events and cues are plain output data emitted
   after a step commits.
5. **Unified serializable state:** all mutable run state (variables,
   clock, RNG, story position, stage, clues, actor/world/sim values)
   lives in `GameState` (`vn-state`), separate from `PersistentProfile`
   (seen lines, achievements, profile vars). Sub-engines operate over
   `GameState` so rollback is atomic.
6. **Arabic-first text & RTL:** `vn-i18n` handles locale fallback,
   Arabic 6-form CLDR plurals, gender variants, and BiDi isolation;
   `vn-ui` mirrors layout for RTL/LTR; `vn-gpu` shapes text via
   `cosmic-text` (HarfBuzz/Rustybuzz + BiDi) into an R8 alpha-mask LRU
   cache with shaped-cluster-safe Arabic typewriter reveal (constant `text_cache` entries per paragraph).
7. **Weak-Android memory discipline:** WebP/PNG/JPEG assets are decoded
   to RGBA8 from filesystem or `.vnpak` archives via a single-thread
   background decode queue (`vn-media`), bounded by explicit byte-budget
   LRU caches in both CPU (`vn-media`) and GPU (`vn-gpu`: 64 MiB image
   cache, 8 MiB R8 text cache), with up to 6 doll layers per actor and
   persistent instanced vertex buffers (zero steady-state per-frame
   buffer churn).
8. **Authoring diagnostics first:** `vn-tools` validates every manifest,
   story graph, expression, catalog, i18n key, asset budget, and staging
   invariant with file/line/column spans before runtime.

## Workspace crates (20 crates, bottom to top)

### Layer 0 — `std`-only leaf crates
- **`vn-core`** — `Value` (including `Value::Id` and `FiniteF64`), `u32`
  interned `Id`/`Interner`, `GameClock`, deterministic seeded `Rng`,
  flat-arena pure expression AST/evaluator, and typed errors. Zero
  dependencies.
- **`vn-i18n`** — `Localizer`, locale catalogs, Arabic 6-form CLDR
  plural rules, `Gender` dispatch, BiDi-isolated placeholder
  interpolation, and RTL/LTR direction detection. Zero dependencies.
- **`vn-ui`** — retained widget tree, direction-aware `Column`/`Row`/
  `Stack` layout, `Theme` tokens, interactive widgets (buttons, sliders,
  toggles, progress bars, scroll regions), nested `PushClip`/`PopClip`,
  hit testing, keyboard focus order, and plain-data `DrawCmd` output.
  Zero dependencies.

### Layer 1 — Unified state
- **`vn-state`** (`vn-core`) — `GameState`, `StageState`, `ClueSet`,
  `PersistentProfile`, atomic `Rollback` ring buffer, deterministic
  state/profile hashing, and hostile-input-validated snapshot DTOs.

### Layer 2 — Domain engines & persistence
- **`vn-story`** (`vn-core`, `vn-state`) — pure blocking story VM over
  `GameState` with stable authoring-time node/label IDs, parameterized
  `Call`/`Return` with scoped `Let` locals, `Switch`, `AddVar`,
  `Menu` rendered-choice snapshots, `Cue` and `HostCommand` outputs,
  10,000-step cap, and canonical program content hash.
- **`vn-save`** (`vn-core`, `vn-state`, `vn-story`) — deterministic,
  hostile-input-safe strict JSON save format (v2) with generation
  header, FNV-1a64 integrity checksum, `Interner` name table remapping,
  chained migrations (`v1 → v2`), metadata-only slot listing, cross-
  instance locking, and atomic write + backup rotation.
- **`vn-actor`** (`vn-core`, `vn-state`) — character catalogs, up-to-6-
  layer paper-doll appearance resolution, pose templates, and bounded
  `i64` stats stored in `GameState` variables.
- **`vn-world`** (`vn-core`, `vn-state`) — locations with directed timed
  exits, time-of-day schedules, quest stage graphs, clue catalog and
  tag queries, and one-pass atomic condition triggers.
- **`vn-sim`** (`vn-core`, `vn-state`) — integer-only currencies,
  inventory stacks, shops with limited/unlimited stock, all-or-nothing
  buy/sell carts, crafting recipes, reward bundles, and weighted loot
  tables consuming only `GameState` RNG.

### Layer 3 — Orchestrator & audio
- **`vn-runtime`** (`vn-core`, `vn-state`, `vn-story`, `vn-save`,
  `vn-actor`, `vn-world`, `vn-sim`) — headless deterministic `Engine`
  orchestrating commands → story/domain updates → `std.*` host builtins
  → trigger pass → achievement evaluation → voice cues
  (`stop_voice_on_continue`) → backlog ring, paired undo/redo across
  call frames, deterministic minigame sessions, and save/load
  coordination. Does **not** depend on `vn-audio`, `vn-ui`, or `vn-gpu`.
- **`vn-audio`** (`vn-core`, `vn-story`; optional `rodio` under
  `feature = "desktop"`) — deterministic 4-channel `AudioMixer` (`Bgm`,
  `Ambience`, `Sfx`, `Voice`) with voice ducking, two-phase crossfade,
  pause/resume preservation, `vn-story` `Cue`/`Frame` application,
  `NullBackend` trace recorder, `desktop` `RodioBackend`, and `android`
  `AndroidSinkSurface` adapter.

### Layer 4 — Packaging, media & GPU presentation
- **`vn-bundle`** (`vn-core`, `vn-i18n`, `vn-story`, `vn-actor`,
  `vn-world`, `vn-sim`, `vn-runtime`) — versioned, FNV-1a64-checksummed,
  deterministic binary `.vnbundle` content bundles (format v2, backward-compatible with v1) and indexed `.vnpak`
  asset archives (memory-mapped or byte-slice reading).
- **`vn-media`** (`vn-bundle`, `image` for WebP/PNG/JPEG) — RGBA8 image
  decoding, asset manifest loading with path-traversal protection,
  `.vnpak` asset loading, byte-budget CPU LRU cache, and single-thread
  background `DecodeQueue`.
- **`vn-gpu`** (`vn-ui`, `vn-media`, `wgpu 30`, `bytemuck`,
  `cosmic-text`, `pollster`) — cross-platform hardware GPU renderer
  (DX12, Vulkan, Metal, GLES3, Lavapipe headless) with instanced WGSL
  quads, SDF rounded panels/borders, vector icons, `PushClip`/`PopClip`
  scissor stack, cover UV crop, bounded GPU image and R8 shaped-text LRU
  caches, and `new_*_with_fonts` zero-OS-scan constructors.

### Layer 5 — Content toolchain
- **`vn-tools`** (`vn-core`, `vn-i18n`, `vn-state`, `vn-story`,
  `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`,
  `vn-bundle`) — library + CLI binary (`validate`, `compile` +
  `--bundle`, `pack` + `--archive`, `voice-export`, `play` +
  `--update-hashes`), span-tracking JSON parser, CFG staging scanner,
  decoded RGBA RAM budget checker, and deterministic playthrough runner.


### Layer 5b — Sandboxed scripting & shared playback layer
- **`vn-script`** (`vn-core`, `rhai` integer-only sandbox) — deterministic,
  integer-only, OS/FS/clock-free Rhai script compiler and evaluator with
  operation-count limits and transactional mutation buffers.
- **`vn-player`** (`vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-sim`,
  `vn-runtime`, `vn-bundle`, `vn-tools`, `vn-ui`, `vn-script`) — headless
  shared playback engine (`PlaySession`), canonical `vn-ui` draw-list &
  menu hit-testing, canonical deterministic `std.run_rhai` host bridge,
  and path-jailed project/bundle asset loading. Zero GUI (`egui`/`winit`/
  `wgpu`) dependencies and `#![forbid(unsafe_code)]`.

### Layer 6 — Standalone player & desktop editor (strictly separated)
- **`vn-app`** (`vn-player`, `vn-gpu`, `vn-media`, `vn-audio`, `vn-story`,
  `vn-ui`, `winit`) — standalone desktop game player shell. Runs both
  source projects (`project.json`) and exported build packages
  (`.vnbundle` + `.vnpak`). **MUST NEVER depend on `vn-editor-core` or
  `vn-editor-app`.**
- **`vn-editor-core`** (`vn-player`, `vn-core`, `vn-i18n`, `vn-state`,
  `vn-story`, `vn-sim`, `vn-runtime`, `vn-bundle`, `vn-tools`, `vn-ui`,
  `vn-script`) — headless, UI-agnostic authoring backend: `Workspace`
  (`open`, `create`, `save_all`, undo/redo), multilingual `I18nDoc` with
  CSV/JSON round-trip, `GraphDoc`, `UiDoc`, `CatalogsDoc`, path-jailed
  asset import, weak-device budget gate, and Windows build packaging.
- **`vn-editor-app`** (`vn-editor-core`, `vn-player`, `vn-gpu`, `vn-media`,
  `vn-audio`, `vn-i18n`, `vn-script`, `vn-story`, `vn-tools`, `vn-ui`,
  `eframe`/`egui`) — native docked desktop GUI editor consuming
  `vn-editor-core` and sharing the exact same `vn-player` runtime/Rhai/
  draw-list path as standalone `vn-app`.

### Crate Dependency Direction (Godot/Unity-style separation)

```text
  vn-app (standalone player)          vn-editor-app (GUI editor)
         │                                     │
         │                                     ▼
         │                            vn-editor-core (headless authoring)
         │                                     │
         └──────────────► vn-player ◄──────────┘
                 (canonical PlaySession, Rhai host,
                  vn-ui draw-list & menu hit-test)
                              │
                              ▼
         vn-tools / vn-bundle / vn-runtime / vn-script / vn-ui / vn-i18n
                              │
                              ▼
              vn-story / vn-actor / vn-world / vn-sim / vn-state
                              │
                              ▼
                           vn-core
```

**Separation invariant:** `vn-app` has **zero** dependency edge (direct or
transitive) to `vn-editor-core` or `vn-editor-app`. Both standalone
playback (`vn-app`) and editor Play Mode preview (`vn-editor-app`) go
through `vn-player`, guaranteeing identical runtime, Rhai, and `vn-ui`
layout/draw behavior.

## Dependency rule

A crate may depend only on crates in lower layers above. No cycles are
permitted. Host game shells (`vn-app`) and the desktop GUI editor (`vn-editor-core` +
`vn-editor-app`) sit in Layer 6 above `vn-player` and consume the lower crates'
public Rust APIs (documented per crate in `docs/api/`).

## Save & rollback invariants

- Story position is stored as a stable authoring-time anchor/label ID,
  never a raw index or bytecode offset, so compatible content patches
  can load existing saves under `LoadPolicy::PatchCompatible`.
- `GameState` (variables, clock, RNG, stage, clues) and `StoryMachine`
  call frames are paired atomically on every `Rollback` checkpoint;
  `PersistentProfile` is never rolled back.
- Any error or panic inside a host handler or minigame rolls back the
  in-flight step transactionally, leaving the running engine untouched.
