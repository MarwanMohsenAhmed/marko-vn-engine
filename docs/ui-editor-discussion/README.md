# Marko VN Engine — UI Framework & Editor Architecture Verdict

**Author:** Neon (Architecture Discussion — Post-Core Engine)  
**Date:** 2026-12-25  
**Repo Baseline:** `marko-vn-engine` HEAD — 9 verified headless crates (`vn-core` through `vn-tools`, 32,566 src lines + 11,165 test lines = 43,731 lines, 182/182 tests passing, `std`-only, `#![forbid(unsafe_code)]`), plus Layla's working-game reference snapshot (`reference/layla-libraries/`, 11,756 lines).  
**Scope:** Architecture decisions, candidate evaluation, technical specs, sequencing, and scope cuts. Zero code or build artifacts.

---

## 1. Executive Verdict

| Pillar | Team's Prior Ranking | Neon's Verdict | Winning Stack |
|---|---|---|---|
| **Pillar 2: Game Runtime UI** | Own `vn-ui` > Slint > Tauri *(GPUI/Iced out)* | **CONFIRMED** (margin is wider than `product-vision.md` recorded) | **Own `vn-ui`** (Rust retained widget tree + Taffy 0.13 Flexbox/Grid with `Direction::Rtl` + anchor/pivot pass + plain-data `DrawList`) rendered by native shells (Android Java Canvas/GLES3, Windows Rust Direct2D). |
| **Pillar 3: Desktop Editor** | Dogfood `vn-ui` > Tauri > Slint/GPUI > Iced | **OVERTURNED for v1** (subject to a 2-week spike gate) | **Tauri 2** (MIT/Apache-2.0 desktop chrome: inspector, 64k-row i18n table, node graph, docking, Windows IME/BiDi) **+ embedded real `vn-runtime` / `vn-ui` viewport** rendered by Rust (never HTML DOM) over a shared headless `vn-editor-core` crate. |
| **Text Shaping & RTL** | Native OS shaping (`StaticLayout` + `DirectWrite`), HarfBuzz fallback | **SPIKE-GATED — `Parley` + `HarfRust` favored over OS shaping** | Step-0 spike tests OS shaping vs pure-Rust `HarfRust` (`Parley`/`cosmic-text`). **Pre-shaped full-paragraph glyph/alpha masking** replaces prefix-slicing to eliminate Arabic ligature flicker and mid-word line jumps. |

---

## 2. Why the Game Runtime Ranking Is Confirmed

1. **Own `vn-ui` is the only option that satisfies all three hard constraints simultaneously:**
   - **Weak Android budget:** Target is Android 10 (API 29), 2–3 GB RAM, **≤ 180 MB Total PSS** (`docs/ROADMAP.md`), with **96–128 MB** reserved for decoded media (`vn-media`). Own `vn-ui` adds ~2–6 MB RAM and < 1.5 MB stripped `arm64` `.so` delta.
   - **Commercial licensing:** Custom source-available terms with mandatory attribution and a **paid white-label add-on** (`docs/licensing-proposal.md`). Taffy (`MIT`) and `Parley`/`HarfRust` (`Apache-2.0 OR MIT`) impose zero attribution or SDK-redistribution conflict.
   - **Data-driven prefabs + native-shell bridge:** Directly upgrades Layla's proven `DrawList` architecture (`reference/layla-libraries/crates/vn-ui/src/layout.rs`, already shipping in a 15.8–15.9 MB APK on a 3 GB phone) while eliminating her Ren'Py-specific coupling.
2. **Slint is legally blocked for an engine SDK (verified against Slint Royalty-Free License v2.0):**
   - Clause 2 requires displaying `AboutSlint` or a Slint badge, colliding with our paid white-label add-on.
   - **Clause 3 explicitly prohibits** distributing an application that exposes Slint's APIs or redistributing Slint standalone outside a single end-user app. Shipping Slint inside a game-engine SDK to third-party developers is forbidden under Royalty-Free v2.0, forcing either **GPLv3** (incompatible with our custom source-available license) or a negotiated paid Commercial/OEM agreement with SixtyFPS GmbH.
   - Technically, Slint's compile-time `.slint` DSL also fights fully data-driven runtime prefabs/scenes.
3. **Tauri 2 is physically disqualified on 2–3 GB Android:**
   - Official Android WebView memory documentation confirms WebView spins up a full Chromium engine plus an isolated sandboxed renderer process (`sandboxed_process0`). Measured overhead is **50–80 MB** for a blank page and **100–200+ MB** for an interactive image-heavy screen. Combined with our 96–128 MB media cache, Tauri blows the **180 MB Total PSS** ceiling before the first scene loads.
   - Android's Low Memory Killer (LMK) terminates the WebView renderer independently under memory pressure, producing white screens on resume and failing Phase 1 recovery acceptance criteria.
4. **GPUI and Iced remain out:** Neither ships production Android support; both carry severe RTL gaps (Zed GPUI issue #31102 documents broken Windows DirectWrite RTL, reversed wrapped-RTL rows, and broken RTL caret geometry; Iced issue #250 for RTL has been open since March 2020).

---

## 3. Why the Editor Ranking Is Overturned for v1

Marwan's instinct to dogfood `vn-ui` Godot-style is sound in principle (one stack, WYSIWYG preview, no framework split), **but the math fails for a single small team trying to ship v1:**

- **The hidden desktop-toolkit tax:** Game UI (`vn-ui`) needs dialogue boxes, choices, paper-doll stages, shop/map/inventory screens, HUD bars, and at most a single-line player-name input. A real desktop editor needs **multi-line BiDi text editing with Windows TSF/IME**, a **virtualized 64,000+ row editable i18n grid** (Layla's real game already has 63,794 Arabic lines), **docking/split panes**, **Blueprint-style pan/zoom node graphs**, **native file dialogs**, and **Windows UI Automation accessibility**.
- **Line-count reality:** The entire 9-crate headless engine is **32,566 source lines**. Game-grade `vn-ui` is **~10,000–14,000 lines**. Adding editor-grade desktop widgets on top of `vn-ui` adds **18,000–30,000+ lines** of Win32/IME/docking/table plumbing that **zero players ever see** and that **never runs on Android**.
- **Tauri 2 solves the editor cleanly without compromising WYSIWYG preview:**
  - Desktop PCs (Windows 10/11, 8–16+ GB RAM) absorb WebView2's 200–300 MB footprint effortlessly.
  - Tauri 2 is **MIT/Apache-2.0**, and the editor is a desktop tool (not linked into shipped games), so there is zero commercial or white-label license friction.
  - **Crucial architectural insight:** The editor's Live Viewport / Play Mode **never renders the game in HTML/CSS**. Rust executes the real `vn-runtime` + `vn-ui` + `vn-media` and renders the exact game stage into a shared RGBA/WebGL canvas (or docked native child HWND) inside the Tauri window. Preview fidelity is **100% engine-identical**, while Chromium handles Arabic RTL/IME/tables/node-graph chrome out of the box (~4,000–6,000 lines of UI instead of ~25,000+).
- **Zero lock-in insurance:** All editor logic (project document model, edit undo/redo, live `vn-tools` validation, play-mode controller, export pipeline) lives in a headless Rust crate **`vn-editor-core`**. A **2-week Editor Spike (Step E0)** tests Tauri+viewport against Dogfood `vn-ui` on quantitative pass/fail thresholds before locking `vn-editor-app`.

---

## 4. Sequencing at a Glance

| Step | Crate / Milestone | Method | Est. Size (src + tests) | Key Gate |
|---|---|---|---|---|
| **Step 0** | **Arabic RTL & Typewriter Spike** | Spike on weak Android (3 GB) + Windows | ~800 lines throwaway | 0 joining breaks, 0 line jumps, OS vs `HarfRust` divergence measured |
| **L10** | `vn-i18n` | Adapt Layla's arena + GAP-6 (plural/gender/BiDi) | ~2,500 lines | 6-form Arabic plural, `pc_gender`, `\u2068...\u2069`, `Arc` (`Send`) |
| **L11** | `vn-media` | Adapt Layla's cache/inflate/audio + manifest | ~3,200 lines | Byte-budget LRU (96–128 MB), 6-layer doll cache key, KTX2/WebP |
| **L12** | `vn-ui-core` | New (Taffy 0.13 + anchor/pivot + `DrawList`) | ~7,500 lines | Deterministic layout, RTL mirror, logical tweens, zero hot-loop allocs |
| **L13** | `vn-ui-vn` | New (genre components + `vn-runtime` adapter) | ~6,500 lines | Dialogue/typewriter, stage/doll, shop/map/quest/HUD, `vn-tools` UI schema |
| **L14** | `platform-bridge` + Android/Win shells | Upgrade Layla's shells (Direct2D replaces GDI+) | ~6,000 lines | Phase 1 weak-Android acceptance (≤ 3 s cold start, ≤ 180 MB PSS) |
| **Step E0** | **2-Week Editor Spike** | Tauri+viewport vs Dogfood `vn-ui` | ~1,500 lines throwaway | Arabic caret/IME, 64k-row table scroll, live preview parity, build time |
| **L15** | `vn-editor-core` | New headless Rust crate over `vn-tools`+`vn-runtime` | ~6,500 lines | Edit undo/redo, live diagnostics, play-mode host, APK/EXE exporter |
| **L16** | `vn-editor-app` | Tauri 2 shell (or `vn-ui` if E0 flips) | ~5,500 lines | Full MVP editor on `examples/last-night-cafe-slice/` |

*Total estimated UI + platform + editor footprint: ~38,000 lines (~0.87× the 9 core crates' 43,731 lines) with Tauri for L16, vs ~58,000–65,000 lines (~1.4×) if dogfooding `vn-ui` for L16.*

---

## 5. Package Map

- `candidate-evaluation.md` — Unified weighted rubric scoring Dogfood `vn-ui`, Tauri 2, Slint, GPUI, Iced (and why Flutter/egui/Godot-as-editor were ruled out), with verified evidence and unverified flags.
- `vn-ui-architecture.md` — Full technical specification of Pillar 2 (`vn-ui-core`, `vn-ui-vn`, draw list, layout, media/atlas budgets, deterministic tweens, input/focus, prefabs/schemas, `GAP-6` data binding, `vn-runtime` bridge) and Arabic RTL text shaping + pre-shaped typewriter.
- `editor-architecture.md` — Full technical specification of Pillar 3 (`vn-editor-core`, `vn-editor-app`, Step E0 spike criteria, `vn-tools` reuse, disk layout, MVP vs later).
- `sequencing-plan.md` — Step-0 Arabic spike spec (exact 12 test strings, devices, pass/fail thresholds), library-by-library build plan, Layla adapt-vs-rewrite audit, size estimates, top 5 risks & kill criteria.
- `scope-and-cuts.md` — Ruthless scope cuts (what NOT to build from Godot/Unity) and the smallest shippable UI + editor that still feels like a real engine.
- `REPORT.md` — Explicit assumptions, disagreements with `product-vision.md` / `ARCHITECTURE.md` / Layla's snapshot, repo constraints, and open questions back to Marwan, Marko, Houda, and Layla.

---

## 6. Open Decisions for Marwan & Marko

1. **Editor Strategy:** Approve **Tauri 2 + embedded real `vn-ui` viewport** as the default v1 editor target (pending Step E0 spike), or mandate dogfooding `vn-ui` despite the +18k–30k line desktop-widget tax?
2. **Text Shaping Default:** Approve running Step-0 spike with **`Parley` + `HarfRust`** as a first-class contender alongside OS shaping (`StaticLayout` / `DirectWrite`), and retiring Windows GDI+ immediately?
3. **Project Format Evolution:** Approve extending `vn-tools` Project Format v1 additively (`ui/` directory + optional `"ui_root"` in `project.json` under `format_version: 2`, or optional v1-compatible fields)?
4. **Rollback Barrier (`GAP-1`):** Approve adding an explicit rollback-barrier mechanism in `vn-runtime` before UI shop/loot/minigame screens wire up `Undo`?
5. **First-Party vs Third-Party Licensing Priority:** Confirm whether the paid white-label add-on is a hard day-one requirement (which permanently eliminates Slint Royalty-Free v2.0).
