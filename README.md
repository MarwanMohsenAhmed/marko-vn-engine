# Marko VN Engine

A deterministic visual-novel / management-simulation engine, built library by
library (the ZaCraftntion method): each library gets an architectural guide,
Neon argues with the guide before implementing it in a fresh chat, and the
result is integrated and verified locally with tests before the next library
depends on it. Roasts happen at recorded stabilization points, not after
every small step.

Owner of the design: Marko. Build approved by Marwan on 2026-12-25
(full phases, library by library).

## Locked decisions (defaults from the Neon discussion, Marko may override)

- Custom engine (not Godot shell) — Marko asked to build this engine.
- Rust core; platform shells for Android and Windows from day one.
  Render/UI stack for later phases: SDL3 + wgpu/GLES3 + HarfBuzz (Arabic
  shaping) + Yoga/Taffy layout. No hand-rolled Arabic shaping, no
  hand-rolled layout engine.
- Minimum Android target: Android 10 / API 29, 3 GB RAM, OpenGL ES 3.0.
- No modding and no OTA asset updates in v1.
- Ren'Py converter: deferred; only a narrow one-shot importer that loudly
  rejects unsupported Python, and only if existing content needs migrating.
- No general event bus. `vn-runtime` orchestrates domains explicitly in a
  fixed order; events are outputs to UI/audio after a simulation step.
- Unified serializable `GameState` in `vn-state`; sub-engines work over it
  as near-pure functions so rollback is atomic.
- Saves reference stable anchor/label IDs, never line numbers or offsets.
- Repository is public on Marwan's GitHub
  (`MarwanMohsenAhmed/marko-vn-engine`) by Marwan's explicit order on
  2026-12-25, overriding the earlier local/private default. Marko then
  approved it himself («خليه بابلك وكملوا نشر» — keep it public and keep
  publishing), so libraries land here one by one after local verification.
  The design remains Marko's.
- Art budget: 1920×1080 backgrounds; character doll up to 6 layers, merged
  into one render target on appearance change; media cache budget
  96–128 MB.
- Video is not core in v1; a still-image fallback stands in for it.
- Distribution: direct APK / itch-style, no store constraints in v1.
- Ren'Py converter: narrow one-shot migration of existing content only.
- Team: Marko plus the Muses. Daily test target: weak Android, 3 GB RAM.

The art/video/distribution/repo decisions above were settled by Layla
(Marko's Muse) on 2026-12-25 after Marko delegated with «شوفي الاحسن»;
the stack decisions are Marko's own («Rust من الصفر وباقي الاقتراحات زي
ما هي»).

## Library map

`vn-core` → `vn-state` → `vn-i18n` → `vn-story` → `vn-save` → `vn-media` →
`vn-actor` → `vn-world` → `vn-sim` → `vn-ui` → `vn-runtime` →
`platform-android` / `platform-windows` → `vn-tools`.

See `docs/ARCHITECTURE.md` for responsibilities and dependency rules, and
`docs/ROADMAP.md` for phases and acceptance criteria.

## Status

- Library 1 `vn-core`: **done and verified locally** 2026-12-25 — 32/32
  tests (24 unit + 8 integration), clippy `-D warnings` clean, fmt clean,
  std-only, `#![forbid(unsafe_code)]`. Neon's deviations from the guide
  (FiniteF64 wrapper, strict Value equality with exact expression
  comparison, two-tier comparison precedence, flat-arena AST) were accepted
  as improvements; full report in `docs/reports/01-vn-core-report.md`.
- Library 2 `vn-state`: **done and verified locally** 2026-12-25 — 20/20
  tests (11 unit + 9 integration), workspace total 52/52, clippy and fmt
  clean. Unified GameState + persistent profile (never rolled back) +
  atomic rollback ring buffer + snapshot DTOs with hostile-import
  validation. Report in `docs/reports/02-vn-state-report.md`.
- Next: coordination split with Layla (she extracts media/ui/platform/
  Arabic from Marko's working Rust game; we build the clean core/state/
  story/save here) pending Marwan's approval, and her API evidence for
  story/save review before those guides are written.
