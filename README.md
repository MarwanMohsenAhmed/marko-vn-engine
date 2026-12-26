# Marko VN Engine

A deterministic visual-novel and management-simulation engine written in Rust,
built crate by crate with `#![forbid(unsafe_code)]`, strict downward
dependencies, hostile-input test suites, and Arabic-first RTL support.

Owner of the design: Marko. Build approved by Marwan on 2026-12-25.
Repository: `MarwanMohsenAhmed/marko-vn-engine` (engine-only workspace;
game content and host shells live in separate game repositories consuming
these crates).

## Core architectural decisions

- **Pure Rust, 15 workspace crates:** simulation core, binary bundling,
  media decoding, retained UI, `wgpu` GPU rendering, multi-channel audio,
  and headless CLI tooling all live in Rust with zero hand-rolled Arabic
  shaping and zero general event bus.
- **Cross-platform presentation without native-shell duplication:**
  `vn-ui` produces plain-data `DrawCmd` lists; `vn-gpu` rasterizes them
  on Windows (DX12/Vulkan), Linux (Vulkan/GLES3, Lavapipe in CI), macOS
  (Metal), and Android (Vulkan/GLES3) using `wgpu 24`, WGSL, and
  `cosmic-text` for Arabic RTL shaping and cluster-safe typewriter reveal.
- **Pluggable audio (`vn-audio`):** deterministic 4-channel mixer
  (`bgm`, `ambience`, `sfx`, `voice`) with automatic voice ducking and
  crossfade over a backend trait (`NullBackend` default, optional
  `desktop` `rodio` backend, optional `android` `AndroidSinkSurface`).
- **Weak-Android target:** Android 10 / API 29, 3 GB RAM, OpenGL ES 3.0 /
  Vulkan. Media assets are WebP/PNG/JPEG decoded to RGBA8 from filesystem
  or indexed `.vnpak` archives through a single-thread background decode
  queue with strict byte-budget LRU caches in `vn-media` and `vn-gpu`
  (64 MiB default image cache, 8 MiB default R8 text mask cache; up to
  6 doll layers per actor).
- **Deterministic simulation:** unified serializable `GameState` in
  `vn-state` plus a separate `PersistentProfile` (never rolled back).
  `vn-runtime` orchestrates domains in a fixed explicit order with atomic
  rollback and bit-exact `state_hash` parity across Linux, Windows, and
  Android.
- **Stable saves:** `vn-save` stores strict hand-rolled JSON with
  generation counters, FNV-1a64 integrity checksums, `Interner` name
  tables, atomic write + backup rotation, and chained migrations
  (v1 → v2). Saves reference stable anchor/label IDs, never line numbers
  or bytecode offsets.
- **No modding, no OTA updates, no video playback in v1** (still-image
  fallback). Ren'Py importer remains deferred unless existing content
  requires a narrow one-shot migration.

## Workspace crate map (15 crates)

| Layer | Crate | Workspace Deps | Role |
| --- | --- | --- | --- |
| Core | `vn-core` | none (`std`-only) | Values, `u32` interned IDs, clock, seeded RNG, pure expression AST/evaluator |
| Core | `vn-state` | `vn-core` | Unified `GameState`, `PersistentProfile`, stage/clues, atomic rollback ring, hashing |
| Core | `vn-i18n` | none (`std`-only) | Locale catalogs, Arabic 6-form CLDR plurals, gender variants, BiDi-safe interpolation |
| Domain | `vn-story` | `vn-core`, `vn-state` | Pure blocking story VM, parameterized `Call`/`Return`, `Switch`, `Let`, `AddVar`, cues |
| Domain | `vn-save` | `vn-core`, `vn-state`, `vn-story` | Strict JSON v2 saves, FNV-1a64 envelope, v1→v2 migration, atomic backup store |
| Domain | `vn-actor` | `vn-core`, `vn-state` | Actors, up-to-6-layer paper-doll appearance resolution, bounded stats |
| Domain | `vn-world` | `vn-core`, `vn-state` | Locations, timed exits, schedules, quest graphs, clues, condition triggers |
| Domain | `vn-sim` | `vn-core`, `vn-state` | Currencies, inventory, shops, carts, crafting recipes, weighted loot |
| Runtime | `vn-runtime` | `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim` | Headless deterministic orchestrator, `std.*` host builtins, voice cues, minigames, achievements |
| Packaging | `vn-bundle` | `vn-core`, `vn-i18n`, `vn-story`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime` | Deterministic checksummed `.vnbundle` binary packs and indexed `.vnpak` asset archives |
| Presentation | `vn-media` | `vn-bundle` | WebP/PNG/JPEG RGBA8 decode, asset manifest, `.vnpak` reader, byte-budget LRU, decode queue |
| Presentation | `vn-ui` | none (`std`-only) | Retained-tree UI, RTL/LTR layout, theme tokens, clipping, focus/hit-test, `DrawCmd` list |
| Presentation | `vn-gpu` | `vn-ui`, `vn-media` | `wgpu 24` + WGSL instanced renderer, scissor clip stack, cover UV crop, `cosmic-text` R8 cache, GPU LRU |
| Presentation | `vn-audio` | `vn-core`, `vn-story` | 4-channel deterministic mixer, voice ducking, crossfade, `desktop`/`android` backends |
| Tooling | `vn-tools` | `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle` | Validator, compiler (`.vnbundle`), asset packer (`.vnpak`), `voice-export` CSV, headless playthrough CLI |

See:
- `docs/ARCHITECTURE.md` — principles, exact 15-crate DAG, and invariants.
- `docs/ROADMAP.md` — phase history (Phases 1–11 complete) and next steps (UI editor).
- `docs/api/README.md` — per-crate public API and function summaries generated from the final code for all 15 crates (reference for the upcoming UI editor).
- `docs/product-vision.md` and `docs/extension-model.md` — product direction and extension model.

## Quick start

Run workspace checks and tests:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p vn-audio --features android
VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu
```

Run the showcase vertical slice (`examples/last-night-cafe-slice/`) through
`vn-tools` (`vars`, `call`, `recipe`, `clue`, `say args`, `voice`,
`.vnbundle`, `.vnpak`, `voice-export`, and deterministic `playthrough`):

```sh
cargo run -p vn-tools -- validate examples/last-night-cafe-slice
cargo run -p vn-tools -- compile examples/last-night-cafe-slice --out target/slice-report.json --bundle target/slice.vnbundle
cargo run -p vn-tools -- pack examples/last-night-cafe-slice --out target/slice-manifest.json --archive target/slice.vnpak
cargo run -p vn-tools -- voice-export examples/last-night-cafe-slice --out target/slice-voice-ar.csv
cargo run -p vn-tools -- play examples/last-night-cafe-slice --script examples/last-night-cafe-slice/playthrough.json
```

## CI & release workflows

- `.github/workflows/ci.yml`: Linux + Windows `fmt`/`clippy`/`test`,
  Mesa Lavapipe headless GPU tests (`VN_GPU_REQUIRE_ADAPTER=1`),
  `aarch64-linux-android` `cargo check`, and `examples/last-night-cafe-slice`
  CLI smoke checks (`validate`, `compile --bundle`, `pack --archive`,
  `voice-export`, `play`).
- `.github/workflows/release-tools.yml`: tag-triggered (`v*`) `vn-tools`
  release builds for Windows, Linux, and macOS (ARM64 + x86_64) with
  SHA-256 checksums (`SHA256SUMS.txt`).

## Completion status (Phases 1–11)

- **Foundation & domain crates (Libraries 1–9 + P0 fix round):**
  `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`,
  `vn-sim`, `vn-runtime`, `vn-tools` — complete and verified
  (`docs/reports/01-vn-core-report.md` through `09-vn-tools-report.md`,
  `p0-fix-round-report.md`).
- **Phases 1–5 (Core/State/Story/Save v2/Runtime):** `Value::Id`, stage
  state, clues, crafting recipes, parameterized `Call`/`Return`, `Switch`,
  `Let`, `AddVar`, save v2 migration, `std.*` runtime builtins, backlog
  ring, and transactional rollback (`docs/reports/phase4-vn-save-report.md`,
  `phase5-vn-runtime-report.md`, `phase5-fix-report.md`).
- **Phase 6 (`vn-i18n` + `vn-tools`):** Arabic 6-form CLDR plurals,
  gender dispatch, BiDi isolation, `vars` defaults, `pose_templates`,
  decoded RGBA RAM budgets, staging scanner, and `voice-export` CSV
  (`docs/reports/phase6-vn-i18n-vn-tools-report.md`).
- **Phase 7 (`vn-bundle` + `vn-media` + `vn-tools`):** binary `.vnbundle`
  and indexed `.vnpak` formats, single-thread background decode queue,
  and CLI `--bundle` / `--archive` flags
  (`docs/reports/phase7-vn-bundle-tools-media-report.md`).
- **Phase 8 (`vn-ui`):** retained layout tree, RTL/LTR mirroring,
  nested clip stack, scroll/hit-test, slider/toggle/progress widgets, and
  declarative themes (`docs/reports/phase8-vn-ui-report.md`).
- **Phase 9 (`vn-gpu`):** `wgpu 24` instanced WGSL renderer, `PushClip`
  scissor stack, cover UV crop, bounded GPU image & R8 text LRU caches,
  zero-OS-scan `new_*_with_fonts`, and cluster-safe Arabic RTL reveal
  verified under Lavapipe (`docs/reports/phase9-vn-gpu-report.md`).
- **Phase 10 (`vn-audio` + runtime voice cues):** 4-channel deterministic
  mixer, voice ducking, crossfade, `desktop` (`rodio`) and `android`
  (`AndroidSinkSurface`) backends, and `EngineConfig::stop_voice_on_continue`
  (`docs/reports/phase10-vn-audio-report.md`).
- **Phase 11 (CI, release automation, showcase slice & API docs):**
  cross-platform CI, `release-tools` workflow, expanded showcase slice,
  reconciled docs, and `docs/api/` per-crate function summaries for the
  upcoming UI editor (`docs/reports/phase11-report.md`).

## Reference snapshot, team & licensing

- `reference/layla-libraries/` preserves Layla's earlier six extracted
  crates as a read-only historical snapshot (not workspace members).
- One team, one repo, one API contract: Marwan and Marko share ownership;
  Houda, Neon, and Layla collaborate across code and reviews.
- Licensing direction agreed by Marwan and Marko: custom source-available
  terms (see `docs/licensing-proposal.md`). Until the final license text
  is published, all rights are reserved.
