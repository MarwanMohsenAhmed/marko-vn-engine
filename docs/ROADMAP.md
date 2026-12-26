# Roadmap

Built crate by crate with architectural guides, hostile-input test
suites, and local verification at every stabilization point.

## Completed Engine Phases (Phases 1–11)

### Foundation & Domain Core (Libraries 1–9 + P0 Triage)
- **Libraries 1–9:** `vn-core`, `vn-state`, `vn-story`, `vn-save`,
  `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-tools` built and
  verified (`docs/reports/01-vn-core-report.md` through
  `09-vn-tools-report.md`).
- **P0 fix round (`p0-fix-round-report.md`):** fixed all 9 deep-review
  P0 items (implicit end persistence, load frame reconstruction,
  rendered menu choice snapshots, profile overwrite guard, generation-
  safe backup rotation, `StoryOnly` redo clearing, `SaveStore` locking,
  panic boundaries, and transactional `vn-story::advance`).

### Phases 1–5 — Simulation & Persistence Depth
- **Core & State:** `Value::Id`, `StageState`, `ClueSet`, scoped seen
  tracking, and canonical hashing.
- **World & Sim:** clue catalog + tag queries, crafting recipes with
  atomic pre-flight validation.
- **Story:** parameterized `Call`/`Return`, scoped `Let`, `AddVar`,
  `Switch`, `preserve_stage`, and `LoadPolicy::PatchCompatible`.
- **Save v2 (`phase4-vn-save-report.md`):** v1 → v2 migration over
  committed golden fixtures, metadata-only slot listing/deletion, and
  cross-instance lock registry.
- **Runtime (`phase5-vn-runtime-report.md`, `phase5-fix-report.md`):**
  13 `std.*` multi-arg builtins, owned-variable write protection,
  100-entry backlog ring synced with rollback, stage restore cues, and
  minigame `dt_ms`/max-duration enforcement.

### Phase 6 — Localization & Toolchain (`phase6-vn-i18n-vn-tools-report.md`)
- `vn-i18n`: Arabic 6-form CLDR plurals, gender variants, BiDi-isolated
  interpolation, configurable default locale.
- `vn-tools`: `project.json#vars` + `vars.json` defaults,
  `pose_templates`, decoded RGBA RAM budget checks, CFG staging
  presentation warnings, `play --update-hashes`, and `voice-export` CSV.

### Phase 7 — Binary Packaging & Media (`phase7-vn-bundle-tools-media-report.md`)
- `vn-bundle`: deterministic checksummed `.vnbundle` content bundles
  and indexed `.vnpak` asset archives.
- `vn-media`: WebP/PNG/JPEG RGBA8 decoding, `.vnpak` reader, byte-budget
  CPU LRU cache, and single-thread background `DecodeQueue`.
- `vn-tools`: `compile --bundle` and `pack --archive`.

### Phase 8 — Retained UI (`phase8-vn-ui-report.md`)
- `vn-ui`: direction-aware RTL/LTR layout, theme tokens, nested
  `PushClip`/`PopClip`, scroll clipping, interactive slider/toggle/
  progress widgets, hit testing, and keyboard focus order.

### Phase 9 — Hardware GPU Renderer (`phase9-vn-gpu-report.md`)
- `vn-gpu`: `wgpu 24` + WGSL instanced quad/SDF/icon/text pipeline,
  `PushClip` scissor stack, cover UV crop, bounded GPU RGBA image
  (64 MiB) and R8 shaped-text (8 MiB) LRU caches, `new_*_with_fonts`
  (zero OS font scan), and cluster-safe Arabic RTL reveal verified
  under Lavapipe (`VN_GPU_REQUIRE_ADAPTER=1`).

### Phase 10 — Multi-Channel Audio & Voice Cues (`phase10-vn-audio-report.md`)
- `vn-audio`: deterministic 4-channel `AudioMixer` (`Bgm`, `Ambience`,
  `Sfx`, `Voice`), automatic voice ducking, two-phase crossfade,
  pause/resume preservation, `desktop` (`rodio`) backend, and `android`
  (`AndroidSinkSurface`) adapter.
- `vn-runtime`: `"voice"` channel interning and automatic
  `Cue::StopAudio` on `EngineCommand::Continue` (`stop_voice_on_continue`).

### Phase 11 — CI, Release Automation, Showcase Slice & API Docs (`phase11-report.md`)
- Cross-platform GitHub Actions CI (Linux + Windows `fmt`/`clippy`/
  `test`, Lavapipe GPU tests, `aarch64-linux-android` `cargo check`,
  and `vn-tools` slice CLI smoke suite).
- Tag-triggered `release-tools` workflow building `vn-tools` binaries
  for Windows, Linux, and macOS with SHA-256 checksums.
- Expanded `examples/last-night-cafe-slice/` showcasing `vars`, `call`,
  `recipe`, `clue`, `say args`, `voice`, `.vnbundle`, `.vnpak`,
  `voice-export`, and pinned deterministic `playthrough.json`.
- Reconciled 15-crate documentation and generated `docs/api/` per-crate
  function summaries for all 15 crates to unblock the UI editor.

## Next Milestones

### Weak-Android Device Acceptance Gate
Measure on a real 3 GB RAM Android 10+ device (in the game shell repo):
- Cold start ≤ 3 s.
- Stable 60 FPS (or 30 FPS with no hitch > 33 ms during typewriter and
  expression changes).
- Total PSS ≤ 180 MB.
- Zero Arabic letter-joining errors, automatic right alignment, and
  cluster-stable typewriter reveal.
- Background/resume GPU surface re-attach without black screen or data
  loss; Windows/Linux/Android `state_hash` parity.

### UI Editor (Next Major Track)
- See `docs/ui-editor-discussion/` and `docs/api/README.md` for the
  editor architecture and complete 15-crate API reference.
- Build headless `vn-editor-core` + desktop editor shell with live
  embedded `vn-runtime`/`vn-ui`/`vn-gpu` viewport, schema inspector,
  node graph editor, virtualized Arabic/English i18n table, and
  one-click `.vnbundle`/`.vnpak` export.

### Post-v1 / Second Game
- Content-addressed OTA asset updates (signed manifest, range resume,
  atomic activation, rollback).
- Narrow one-shot Ren'Py importer only if existing content requires
  migration.

## Kill list (do not build in v1)

- General event bus.
- Full Ren'Py Python runtime or unrestricted scripting.
- Video playback codec stack (still-image fallback suffices).
- OTA partial updates and modding sandbox.
