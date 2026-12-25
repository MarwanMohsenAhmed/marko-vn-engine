# Architecture

Source: Marko's original design, revised by the عبد الحميد + Neon discussion
of 2026-12-25 (`synthesis-for-layla.md` in the proactivity workspace).
This file is the locked spec the library guides are written from. Changes
go through discussion first, then land here.

## Principles

1. The engine knows no specific game. A game is a data pack on top.
2. Dependencies point downward only. No cycles.
3. Deterministic simulation: same inputs + same seed = same state hash on
   Android and Windows, headless included.
4. No general event bus. `vn-runtime` calls domains in a fixed explicit
   order. Commands are validated by their owner and may be rejected; events
   are facts emitted to UI/audio only after a simulation step completes.
5. One unified serializable `GameState` (`vn-state`) plus a persistent
   profile. Sub-engines are near-pure functions over it, so rollback across
   story/time/place/clothes/money is atomic.
6. Arabic text is a first-class subsystem: HarfBuzz shaping + BiDi, never
   hand-rolled. Typewriter reveal must not break letter joining or jump
   lines.
7. Weak Android is the design target, not an afterthought: GPU-compressed
   textures (KTX2/Basis → ASTC/ETC2), byte-budget caches, background decode,
   merged doll layers, no per-frame allocations in the hot loop.
8. Content authoring friction is a bug: validator from the first scene,
   hot reload, diagnostics with file + line.

## Libraries (bottom to top)

- **vn-core** — values, u32 interned IDs, clock, deterministic seeded RNG,
  tiny pure expression evaluator (arithmetic/logic/comparison/variable
  reads; no loops, no side effects), error types. No event bus. Std-only.
- **vn-state** — unified `GameState`, `PersistentProfile`, rollback ring
  buffer (last 5–10 steps, light snapshots), state hashing.
- **vn-i18n** — string keys, interpolation variables, plural/gender rules,
  logical RTL direction metadata.
- **vn-story** — pure scene machine over `vn-state`; stable anchor/label
  IDs; seen-lines/summary; rich-text tag stream incl. inline tags (pause,
  expression change, SFX mid-line).
- **vn-save** — snapshot DTO (JSON in dev, CBOR/MessagePack compressed in
  production), atomic write + backup + checksum, pure migrations with a
  fixture per old version, profile separate from run slots. Never persist
  derived/cache data or full rollback history.
- **vn-media** — asset pack reading (single pack file, offset/mmap reads),
  byte-budget cache, background decode/prefetch, audio channels. No delta
  updates in v1; later content-addressed chunks + signed manifest.
- **vn-actor** — characters, logical doll slots, expression/clothes states;
  returns asset IDs, never textures. Appearance logic lives here, not in
  economy.
- **vn-world** — places, map, hotspots, scheduled events, quests.
- **vn-sim** — currencies, inventory, shop transactions, simulation
  economy only. (Replaces the original over-broad `vn-economy`.)
  Achievements are rules evaluated in `vn-runtime`, written to the profile.
- **vn-ui** — VN scene as a data-driven descriptive frame; management
  screens (shop/map/settings) as custom screens over a ready layout engine
  (Yoga/Taffy or host UI) + theme + RTL layout mirroring + tween ownership.
  No home-grown layout engine.
- **vn-runtime** — explicit orchestrator: commands → domains in fixed
  order → state update → scene frame → achievement evaluation → simple
  error screen in v1.
- **platform-android / platform-windows** — window, GPU lifecycle
  (context loss), Arabic shaping, input, audio, files. No game logic.
  Present from day one, not last.
- **vn-tools** — content validator (phase 1), asset packer, headless
  playthrough runner. Ren'Py importer only later if existing content
  requires it, narrow subset, loud rejection of Python side effects.

## Dependency rule

A library may depend only on libraries listed above it in this file.
`vn-core` depends on nothing. Platform shells depend on `vn-runtime` and
below; nothing depends on a platform shell.

## Save/rollback invariants

- Story position is a stable anchor ID, never a line number or bytecode
  offset, so content patches cannot corrupt existing saves.
- RNG state, story stack, clock, and asset-pack version are saved.
- Rollback restores variable/background/expression exactly (100% in the
  vertical-slice acceptance test).
