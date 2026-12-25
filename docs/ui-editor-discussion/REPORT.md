# Architectural Audit Report — Assumptions, Disagreements & Questions Back

This report records what constrained our design in the repo, where Neon **explicitly disagrees** with `docs/product-vision.md` / `docs/ARCHITECTURE.md` / Layla's snapshot, what could not be verified without target hardware, and the concrete decisions needed from Marwan, Marko, Houda, and Layla before Step 0 starts.

---

## 1. Explicit Disagreements with Repo Docs & Prior Decisions

### 1.1 Disagreement #1: Editor Ranking (`product-vision.md` lines 121–178)
- **Repo position:** Dogfood `vn-ui` (#1) > Tauri (#2 fallback) > Slint/GPUI > Iced.
- **Neon's position (OVERTURNED for v1):** **Tauri 2 + embedded real `vn-ui` viewport (#1)** > Dogfood `vn-ui` (#2) > Slint > GPUI > Iced.
- **Evidence & Numbers:**
  - The 9 core crates are **43,731 lines**. Game-grade `vn-ui` is **~14,000 lines**. Dogfooding `vn-ui` as a full desktop editor forces building Win32 TSF/IME, multi-line BiDi caret/selection, a virtualized 64,000-row editable i18n grid (Layla's real game has 63,794 Arabic lines), docking/split panes, and a Blueprint node graph from scratch — an extra **18,000–30,000+ lines** of desktop-only code that never runs on Android.
  - Tauri 2 (MIT/Apache-2.0) eliminates that entire desktop-toolkit tax on Windows PCs while preserving **100% WYSIWYG preview fidelity** by rendering the Play Mode viewport via Rust (`vn-runtime` + `vn-ui` + Direct2D child HWND or offscreen `<canvas>` blit), **never** HTML DOM.
  - Because `vn-editor-core` is 100% headless and UI-agnostic, **Step E0 (2-week spike)** still gives Dogfood `vn-ui` a fair quantitative shot without risking architecture lock-in.

### 1.2 Disagreement #2: Text Shaping Contradiction Across Three Repo Docs
- **What the repo currently says (3 conflicting statements):**
  1. `docs/ARCHITECTURE.md` Principle 6: *"HarfBuzz shaping + BiDi, never hand-rolled."*
  2. `README.md` lines 19–28: *"native shells (Java Android, Rust Win32, OS text shaping per platform)... Windows GDI+ shaping/line-breaking divergence is still unproven."*
  3. `docs/product-vision.md` line 31: *"Android StaticLayout, Windows DirectWrite; HarfBuzz if divergence proves unacceptable."*
- **Neon's position:**
  - **Retire Windows GDI+ immediately.** GDI+ has known legacy Arabic shaping/kerning defects and poor DPI scaling; Windows must use **Direct2D + DirectWrite** (or unified `Parley`+`HarfRust`).
  - **Favor `Parley` + `HarfRust` (pure Rust, Apache-2.0/MIT) in Step 0** over OS shaping. OS shaping on Android forces JNI `measure_text` callbacks inside Taffy's layout loop and guarantees subtle line-break drift between Android (`Minikin`) and Windows (`DirectWrite`). `Parley`+`HarfRust` eliminates both problems for ~600 KB stripped `arm64` binary size — pending Step-0 verification on real hardware.

### 1.3 Disagreement #3: Layla's Prefix-Slicing Typewriter (`reference/layla-libraries/crates/vn-ui/src/text.rs`)
- **What Layla's code does:** `Typewriter::advance` slices `&self.text[..self.bounds[shown - 1]]` and sends the growing logical prefix to the shaper.
- **Why it must be replaced:** Prefix-slicing causes **mid-word line jumping** at wrap boundaries and **Arabic letter-joining / Lam-Alef ligature flicker** on every revealed character.
- **Required fix:** **Pre-shaped full-paragraph masking** — shape and line-wrap the entire string once at `t = 0`, then reveal glyphs by `cluster_index < revealed_clusters` (or `ForegroundColorSpan(TRANSPARENT)` on `StaticLayout`). Zero line jumps, zero ligature flicker, zero per-tick shaping cost.

### 1.4 Disagreement #4: Slint Licensing Assessment (`product-vision.md` line 154)
- **What `product-vision.md` said:** *"collides with our own attribution/white-label licensing model and needs legal review."*
- **Stronger verified finding:** It does not merely "need legal review" — **Slint Royalty-Free License v2.0 Clause 3 explicitly prohibits** distributing an application that exposes Slint's APIs or redistributing Slint as an SDK. For a commercial game engine with a paid white-label add-on, Slint Royalty-Free is a **hard legal blocker**, not a gray area.

---

## 2. Repo Constraints That Shaped This Spec

1. **Exact `vn-runtime` Bridge Contract (`crates/vn-runtime/src/types.rs`, `minigame.rs`):**
   - `Engine` is `Send` + `!Sync`, takes `&mut self`, and outputs plain-data `EngineOutput { frame, minigame_frame, cues, visited, events, mode, state_hash }`. This forced `vn-ui` to be a pure consumer of `EngineOutput` + read-only `&Engine` queries, emitting `EngineCommand`s, and forced `vn-i18n::Translations` to switch from Layla's `Rc` to `Arc` (`Send`).
   - **Minor Core Gaps Surfaced for Roast #1:**
     - `GAP-1` (`docs/reference-game/systems-mapping.md`): `vn-runtime` needs an explicit `rollback_barrier` command or `CheckpointPolicy` hook so `Undo` cannot save-scum committed `vn-sim` loot/shop RNG.
     - `vn-runtime` startup validation (`09-vn-tools-report.md` §1.2): `referenced_vars` still conflates story reads and writes; fix in Roast #1 so `vn-tools` doesn't need a parallel check.
     - `Cue::Show` (`crates/vn-story/src/program.rs`) carries `{ actor, asset, layer, x, y }` with no transition/fade or anchor metadata — `vn-ui-vn` will map default stage transitions per theme/screen unless `Cue` gains an optional transition ID later.
2. **Hard Weak-Android Caps (`README.md`, `docs/ROADMAP.md`):**
   - Android 10 / API 29, 2–3 GB RAM, GLES 3.0, **Total PSS ≤ 180 MB**, **media cache 96–128 MB**, **1920×1080 backgrounds**, **max 6 doll layers** (enforced at build time in `vn-actor`), **cold start ≤ 3 s**. These exact numbers mathematically disqualified Tauri/WebView for the game runtime and mandated `DrawCompositeDoll` offscreen caching + RGB565/ETC2/ASTC texture budgets.
3. **`vn-tools` Existing Strengths (`crates/vn-tools/src/lib.rs`, `09-vn-tools-report.md`):**
   - `vn-tools` already has a `std`-only span-tracking JSON parser, `graph.json` → `Program` compiler with `content_hash()` parity ignoring `x`/`y`/`comment`, 50+ stable diagnostic codes with `file:line:column:path`, and `run_playthrough`. `vn-editor-core` reuses all of it directly with one small addition: an in-memory `VirtualFs` overlay for unsaved editor buffers.
4. **Reference Game `GAP-6` (`docs/reference-game/systems-mapping.md` §2):**
   - Mandated CLDR 6-form Arabic pluralization, `pc_gender` (`masc`/`fem`/`neutral`), and `\u{2068}`/`\u{2066}` BiDi isolation inside `vn-i18n` and `vn-ui-vn` bindings.

---

## 3. Explicit Assumptions & Unverified Items

- **[UNVERIFIED ON TARGET HARDWARE]:** Exact `Parley` + `HarfRust` stripped `arm64` `.so` binary delta (~500–750 KB estimated) and frame-time cost on Marko's specific 3 GB Android phone — must be measured in Step 0.
- **[UNVERIFIED ON TARGET HARDWARE]:** Exact RAM/CPU overhead of `vn-ui-core` (estimated 2–6 MB) and Android Java `Canvas` vs GLES3 frame time on complex management screens (Shop + HUD + 6-layer doll) — measured in Step 0 / L14.
- **[UNVERIFIED ON TARGET HARDWARE]:** Tauri 2 native child `HWND` z-order behavior over WebView2 dropdown menus on Windows 11 (Option V1 vs Option V2 `<canvas>` blit) — measured in Step E0.
- **Assumed:** All crates in `crates/` continue using Rust edition 2021, `#![forbid(unsafe_code)]` (except `platform-bridge` FFI boundary), and `clippy -D warnings`. Third-party crates are strictly permitted in Pillar 2/3 (`taffy`, `parley`/`harfrust`, `windows`, `tauri`) only when MIT/Apache-2.0 licensed, while Pillars 1's 9 core crates remain `std`-only.

---

## 4. Questions Back to the Team (Marwan, Marko, Houda, Layla)

1. **For Marwan & Marko (Editor Decision):** Do you accept **Tauri 2 + embedded real `vn-ui` viewport** as the v1 editor default (still validated against Dogfood `vn-ui` in Step E0), given the +18k–30k line desktop-widget tax of dogfooding?
2. **For Marko & Layla (Shaping & Android Shell):** Are you comfortable running **Step 0** with `Parley` + `HarfRust` side-by-side against Android `StaticLayout` + Windows `DirectWrite`, and switching to `Parley` + `HarfRust` if OS shaping diverges by even 1 line break?
3. **For Layla (Current Windows Shell):** Is there any hard dependency on GDI+ in your current 4,157-line Windows shell, or can L14 move Windows cleanly to Direct2D + DirectWrite?
4. **For Marwan & Houda (Core Roast #1 Timing):** Should we fix `GAP-1` (`rollback_barrier` in `vn-runtime`) and the `referenced_vars` read/write split before L13 (`vn-ui-vn`), or batch them into Roast #1 right after L13?
5. **For Marwan & Marko (Project Format v2):** Should `ui/` schemas bump `project.json` to `format_version: 2` (with v1 still accepted when no `ui/` directory is present), or stay additive inside `format_version: 1`?
6. **For Marko (Target Test Device):** Can you share the exact model/SoC/Android version of your daily 3 GB test phone so Step 0's pass/fail report records the exact hardware baseline?
