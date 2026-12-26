# Phase 11 — CI, Release Automation, Showcase Slice, Docs Reconciliation & Crate API Summaries Report

Base: `fb182e1` (Phases 9–10 complete).

## 1. Scope & Files Changed

Phase 11 only — zero engine logic changes in `crates/`, zero `Cargo.toml`/`Cargo.lock` modifications, zero Arabic characters in `.rs` files, and no tag/release published:

- **CI workflow**
  - `.github/workflows/ci.yml` — Expanded into 4 jobs:
    - `check-and-test` (`ubuntu-latest`, `windows-latest`): LF preservation on Windows, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo test -p vn-audio --features android`.
    - `gpu-lavapipe` (`ubuntu-latest`): installs `mesa-vulkan-drivers`/`libvulkan1`/`vulkan-tools` and executes `VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu`.
    - `android-check` (`ubuntu-latest`): installs `aarch64-linux-android` target and runs `cargo check --workspace --target aarch64-linux-android` + `cargo check -p vn-audio --features android --target aarch64-linux-android`.
    - `slice-smoke` (`ubuntu-latest`): builds `vn-tools` and runs `validate`, `compile --bundle`, `pack --archive`, `voice-export` (`ar` + `en`), and `play` against `examples/last-night-cafe-slice`, verifying non-empty outputs.
- **Release tools workflow**
  - `.github/workflows/release-tools.yml` — Tag-triggered (`v*`, plus `workflow_dispatch`) release pipeline building `vn-tools --release --locked` for `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`, and `x86_64-apple-darwin`, generating per-archive `.sha256` files and a verified combined `SHA256SUMS.txt`, and publishing via `gh release create` on tag pushes only (not triggered/published during Phase 11).
- **Expanded showcase slice (`examples/last-night-cafe-slice/`)**
  - `project.json` — Added typed `vars` defaults (`player_name`, `served_cups`, `market_packs_left`, `visited_market`).
  - `catalogs/sim.json` — Added `drink_plain_coffee` item and `brew_plain_coffee` crafting `recipe`.
  - `catalogs/world.json` — Added `clue_table_four_note` `clue` with tags `["cafe", "hosny"]`.
  - `story.json` — Showcases parameterized `call` (`sub_serve_cup(bonus_egp)` with `let`, `add_var`, `std.add_currency`, `preserve_stage: true`, `return`), `std.craft`, `std.discover_clue`, `say` `args` interpolation (`{player}`, `{count}`, `{cups}`), and `voice` cues (3 voiced lines + 1 unvoiced line).
  - `i18n/ar.json` & `i18n/en.json` — Added full Arabic/English parity strings for the crafted drink, clue, and subroutine/clue dialogue.
  - `assets/assets.json` + placeholder files (`vo_hosny_open.ogg`, `vo_saber_market.ogg`, `vo_hosny_brew.ogg`, `icon_plain_coffee.png`).
  - `playthrough.json` — 17-step deterministic playthrough asserting `AchievementUnlocked`, `CraftCompleted`, `ClueDiscovered`, subroutine `n_sub_say`, return to `n_clue_say`, save/undo/redo/load, and pinned final `state_hash` (`0xf08197584eda9d7c`).
  - `README.md` — Updated with full showcase feature summary and CLI commands (`validate`, `compile --bundle`, `pack --archive`, `voice-export`, `play`).
- **Reconciled core documentation**
  - `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md` — Reconciled to all **15 actual workspace crates** (`vn-core`, `vn-state`, `vn-i18n`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle`, `vn-media`, `vn-ui`, `vn-gpu`, `vn-audio`, `vn-tools`), documented Phases 1–11 completion, and removed outdated `JNI`, `KTX2`, and `12 crates` contradictions.
- **Per-crate API & function summaries (Marwan request for UI editor)**
  - `docs/api/README.md` + 15 per-crate files (`docs/api/vn-*.md`) generated directly from the final workspace source code, indexing **270 public types/traits**, **70 public free functions**, and **774 public methods** across all 15 crates.
- **Report**
  - `docs/reports/phase11-report.md` — This report.

## 2. Verification Results

Executed locally on `rustc 1.100.1`:

- `cargo fmt --all -- --check` — **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS**
- `cargo test --workspace` — **PASS** (**303 passed, 0 failed, 0 ignored** across all 15 crates)
- `cargo test -p vn-audio --features android` — **PASS** (**6 passed, 0 failed**)
- `VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu` — **PASS** (**12 passed, 0 failed**: 8 unit + 4 headless integration tests on Lavapipe)
- Slice CLI smoke (`examples/last-night-cafe-slice`):
  - `vn-tools validate` — `OK (0 error(s), 0 warning(s))`
  - `vn-tools compile --bundle` — `bundle_hash=0x63bdaab1ba7fcfa7`, `nodes=23`, `actors=2`, `locations=2`, `items=4`, `assets=16`, `0 warning(s)`, `vnbundle=8161 bytes` (`checksum=0xb38676e753497068`)
  - `vn-tools pack --archive` — `16 asset(s)`, `556 bytes`, `manifest_hash=0x31979a26b8cda993`, `vnpak=16 entry(s), 1692 bytes` (`checksum=0x74348c7a721823cf`)
  - `vn-tools voice-export` (`ar` and `en`) — `4 voice line(s)` (`3 voiced, 1 unvoiced`)
  - `vn-tools play --script playthrough.json` — `17 step(s), final_state_hash=0xf08197584eda9d7c` (pinned match)
- Workflow YAML validation (`.github/workflows/ci.yml`, `.github/workflows/release-tools.yml`) — **PASS**
- Arabic character audit across `crates/**/*.rs` — **0 hits**
- Contradiction audit (`JNI`, `KTX2`, `12 crates`) across `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md` — **0 hits**
- `target/` deleted prior to packaging; no tag or release published.
