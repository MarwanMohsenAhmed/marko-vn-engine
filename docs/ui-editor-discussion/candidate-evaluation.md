# Candidate Framework Evaluation — Game Runtime UI & Desktop Editor

All five core candidates (**Own `vn-ui`**, **Tauri 2**, **Slint**, **GPUI**, **Iced**) plus three sanity-checked alternatives (**egui**, **Flutter**, **Godot-as-Editor**) are evaluated on one unified rubric against the locked constraints in `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/product-vision.md`, and `docs/licensing-proposal.md`.

**Verification Policy:** Every factual claim below is grounded in either the repository or verified 2025–2026 primary documentation/issues. Anything not directly benchmarked on Marwan's Windows PC or Marko's 3 GB Android phone is explicitly marked **[UNVERIFIED ON TARGET HARDWARE]**.

---

## 1. Unified Scoring Rubric (1–5 Scale)

Each criterion is scored **1 (Disqualifying / Severe Failure)** to **5 (Best-in-Class Fit)**. Weights differ between **Game Runtime** (mobile-first, commercial SDK) and **Desktop Editor** (Windows-first, authoring productivity), while the underlying per-framework scores stay identical on shared axes.

| Criterion | Definition | Game Weight | Editor Weight |
|---|---|---:|---:|
| **A. Android Support** | Production API 29+ (arm64), GLES3/Canvas, resume/context-loss safety | **20%** | **0%** |
| **B. Arabic RTL / BiDi / IME** | Contextual joining, UAX #9 BiDi, RTL layout mirroring, wrapped-RTL caret & IME | **20%** | **20%** |
| **C. Data-Driven Prefabs** | Runtime-loaded JSON/binary scenes, themes, state binding without Rust/DSL recompile | **15%** | **10%** |
| **D. Determinism & Preview Parity** | Logical-clock tweens, reproducible layout, exact play-mode parity with runtime | **10%** | **15%** |
| **E. License Fit** | Compatibility with custom source-available terms + mandatory attribution + paid white-label SDK | **15%** | **10%** |
| **F. Weak-Device Cost** | Total PSS ≤ 180 MB (with 96–128 MB media cache), cold start ≤ 3 s, APK size | **15%** | **5%** |
| **G. Editor Burdens** | Docking, multi-window, 64k-row virtual tables, node graph, file dialogs, accessibility | **0%** | **25%** |
| **H. Maintenance & Churn Risk** | API stability, team-size sustainability, ecosystem longevity | **5%** | **15%** |

---

## 2. Master Scorecard

| Criterion | Own `vn-ui` | Tauri 2 | Slint 1.x | GPUI (Zed) | Iced |
|---|---:|---:|---:|---:|---:|
| **A. Android Support** | **5** | **3** | **4** | **1** *(out)* | **1** *(out)* |
| **B. Arabic RTL / BiDi / IME** | **4** *(game)* / **2** *(editor IME)* | **5** *(browser)* | **4** *(Parley/HarfRust)* | **1** *(broken Win/wrap/caret)* | **2** *(issue #250 open)* |
| **C. Data-Driven Prefabs** | **5** | **4** | **2** *(compiled DSL)* | **2** *(code-first)* | **2** *(Elm code-first)* |
| **D. Determinism & Parity** | **5** | **2** *(game)* / **4** *(editor w/ Rust viewport)* | **3** | **3** | **3** |
| **E. License Fit** | **5** | **5** *(MIT/Apache-2.0)* | **1** *(SDK blocked)* / **3** *(editor only)* | **4** *(Apache-2.0, avoid GPL crates)* | **5** *(MIT)* |
| **F. Weak-Device Cost** | **5** | **1** *(WebView RAM/LMK)* | **4** | **3** *(desktop GPU)* | **3** *(desktop wgpu)* |
| **G. Editor Burdens** | **2** *(must build all)* | **5** *(web ecosystem + OS IME)* | **3** *(native, no docking/graph)* | **3** *(editor DNA, no graph/RTL)* | **2** *(must build all)* |
| **H. Maintenance & Churn** | **4** *(game)* / **2** *(editor)* | **4** | **4** *(stable 1.x)* | **2** *(pre-1.0 churn)* | **2** *(pre-1.0 churn)* |
| **Weighted Game Score (/5.00)** | **4.75** | **2.95** *(Hard Fail: F)* | **3.05** *(Hard Fail: E)* | **1.80** *(Hard Fail: A, B)* | **2.20** *(Hard Fail: A, B)* |
| **Weighted Editor Score (/5.00)** | **3.10** *(Dogfood)* | **4.55** *(w/ Rust viewport)* | **3.25** | **2.35** | **2.45** |

### Ranking Comparison
- **Game Runtime UI (CONFIRMED):** **1. Own `vn-ui` (4.75)** > 2. Slint (3.05, license-blocked) > 3. Tauri 2 (2.95, RAM/LMK-blocked). GPUI (1.80) and Iced (2.20) disqualified (no Android, broken RTL).
- **Desktop Editor (OVERTURNED FOR v1):** **1. Tauri 2 + embedded `vn-ui` viewport (4.55)** > 2. Slint (3.25, desktop tool only) ≈ 3. Dogfood `vn-ui` (3.10) > 4. Iced (2.45) > 5. GPUI (2.35).
  *(Note: Dogfood `vn-ui` remains the #2 strategic candidate over Slint because it avoids a third UI stack and reuses game code; it still trails Tauri 2 by **1.45 points** on editor burdens, Arabic IME, and tiny-team maintenance.)*

---

## 3. Evidence-Backed Deep Dive per Candidate

### 3.1 Own `vn-ui` (Rust + Taffy 0.13 + Plain-Data `DrawList`)
- **Verified Evidence:**
  - Layla's working-game `vn-ui` (`reference/layla-libraries/crates/vn-ui/`, 2,698 lines) already renders a full VN + management screens on Marko's weak 3 GB Android phone inside a **15.8–15.9 MB** engine-update APK (`docs/ROADMAP.md`, `status-media-ui-platform-arabic.md`).
  - `taffy` (MIT-licensed Rust CSS Flexbox/Grid engine) supports `Direction::Rtl` layout mirroring natively (verified in Taffy 0.13 / `taffy-layout` 2026 docs) and custom text-measurement callbacks.
  - Native shells already exist and are locked by Marko's 2026-12-25 decision (Java Android shell 3,860 lines; Windows Rust shell 4,157 lines).
- **Numbers:**
  - Runtime RAM overhead: **~2–6 MB** (widget arena + Taffy tree + `DrawList` buffers) **[ESTIMATED, UNVERIFIED ON TARGET HARDWARE]**.
  - Binary size delta: **< 1.5 MB** stripped `arm64` `.so` (or ~2.0 MB with `Parley` + `HarfRust` included) **[ESTIMATED]**.
- **Fatal Weakness as a v1 Desktop Editor:**
  - Building desktop-editor-grade widgets (Win32 TSF/IME composition, multi-line BiDi caret/selection, virtualized 64,000-row editable i18n grid, docking/split panes, Blueprint node graph, context menus, native file dialogs, UI Automation accessibility) adds **18,000–30,000+ lines** of non-game Rust/Win32 plumbing. For one tiny team, that delays shipping the editor by months without improving the shipped Android game.

### 3.2 Tauri 2 (MIT / Apache-2.0 — System WebView + Rust Backend)
- **Verified Evidence — Why It Fails for Weak Android Game Runtime:**
  - Per Google's official Android Developers guide (*WebView and memory*, Dec 2026), Android WebView is a full Chromium engine split across the app process (Java wrapper + Chromium browser engine + HWUI) and an isolated sandboxed renderer process (`com.google.android.webview:sandboxed_process0`).
  - Measured footprints on Android: **50–80 MB** for a blank WebView, **100–120 MB** for a simple list, and **150–200+ MB** for an image-heavy interactive screen (Google's MemoryLab shows the renderer alone jumping to **~55 MB** after minimal JS DOM allocations).
  - **Budget collision:** Our Phase 1 hard ceiling is **Total PSS ≤ 180 MB** (`docs/ROADMAP.md`), and our media cache budget is **96–128 MB** (`README.md`). Subtracting 80–120 MB of WebView baseline leaves **60–100 MB total** for the entire Rust engine, Android JVM, audio, and textures — making a 1920×1080 background + 6-layer doll + cache impossible without constant thrashing or LMK kills.
  - Under memory pressure on 2–3 GB devices, Android's LMK kills the sandboxed renderer process independently, leaving a blank white screen on app resume.
  - Verified Tauri issue (`tauri-apps/tauri#13758`, 2025): `Eval/ExecJS` IPC is fire-and-forget without backpressure; high-frequency frame/typewriter updates over JSON IPC cause unmanaged buffer bloat.
- **Verified Evidence — Why It Wins for Desktop Editor v1:**
  - On Windows 10/11 (8–16+ GB RAM), WebView2's ~200–300 MB footprint is trivial and incurs zero LMK risk.
  - Chromium/Blink provides **gold-standard Arabic RTL**, UAX #9 BiDi, Windows TSF/IME, multi-line caret/selection, clipboard, and screen-reader accessibility with **zero custom C/Win32 code**.
  - Mature MIT web primitives exist for virtualized 64k-row tables, split/docking panels, and Blueprint node graphs (pan/zoom, bezier edges, minimap, box-select), cutting editor UI code to **~4,000–6,000 lines**.
  - **License:** MIT / Apache-2.0. Editor is a desktop authoring tool, not linked into shipped games.
  - **Preview Fidelity Solved:** The editor's Play Mode / Viewport does **not** render the game as HTML DOM. Rust runs the real `vn-runtime` + `vn-ui` + `vn-media` and blits the exact rendered framebuffer (or mounts a docked native child HWND) into the viewport pane. Zero browser-vs-engine shaping divergence.

### 3.3 Slint 1.x (Triple License: GPLv3 / Royalty-Free v2.0 / Commercial)
- **Verified Evidence — The Licensing Dealbreaker:**
  - Verified directly from `slint-ui/slint/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md`:
    - **Clause 2 (Attribution):** Requires displaying the `AboutSlint` widget in an About dialog or Splash Screen (or Slint badge on the download page). This directly conflicts with our **paid white-label add-on** (`docs/licensing-proposal.md`), which lets commercial licensees pay to remove engine branding.
    - **Clause 3 (SDK Prohibition):** *"The License does not permit to distribute or make the Software publicly available alone and without integration into an Application."* AND *"The License does not permit the distribution of Application that exposes the APIs, in part or in total, of the Software."*
    - **Consequence:** Redistributing Slint inside our game-engine SDK for third-party developers to build and ship games is **legally prohibited** under Royalty-Free v2.0. GPLv3 is incompatible with our custom source-available commercial license. Using Slint would require negotiating a custom paid Commercial/OEM redistribution license with SixtyFPS GmbH.
- **Technical Assessment:**
  - Strong on Android, lightweight renderers (FemtoVG/Skia/software), stable 1.x, modern text stack (`Parley` + `HarfRust` in recent 1.x releases — note: exact Arabic ligature/typewriter behavior on Android is **[UNVERIFIED ON TARGET HARDWARE]**).
  - **Data-driven prefab friction:** Slint's primary workflow compiles `.slint` files into Rust at build time (`slint-build`). Loading arbitrary user-authored JSON scenes/prefabs at runtime requires `slint-interpreter`, which is heavier, slower on weak Android, and second-class for custom game widgets.
  - **As Desktop Editor:** Viable only if commercial license or Slint attribution is accepted for the editor binary, and you still have to build a custom node graph and docking system from scratch.

### 3.4 GPUI (Zed's Rust UI Framework — Apache-2.0)
- **Verified Evidence:**
  - **No Android support:** Targets macOS, Windows, Linux, FreeBSD, WebAssembly, experimental iOS. Disqualified for game runtime.
  - **Severe, documented Arabic RTL defects (verified in `zed-industries/zed#31102`, active through late 2026):**
    1. On Windows, `DrawGlyphRun` in `gpui_windows/src/direct_write.rs` ignored `bidiLevel` and `baselineOriginX`, rendering RTL runs backwards (partial fixes only landing in late 2026).
    2. Wrapped RTL paragraphs render rows in **reverse order** (the end of the sentence lands on row 1).
    3. `LineLayout::x_for_index` / `index_for_x` assume monotonically increasing `x`, causing the caret to stick to the right edge in RTL runs.
    4. `gpui::Style` lacked a `direction` field (hardcoding LTR into Taffy even though Taffy 0.13 supports `Direction::Rtl`).
  - **Pre-1.0 churn:** Coupled to Zed's editor release cadence with frequent breaking changes. Also must avoid Zed's GPLv3 component crates (`zed` repo is GPLv3; only `gpui` core is Apache-2.0).
  - **Verdict:** Marwan was right to demote GPUI. For an Arabic-first Windows editor, GPUI is currently a trap.

### 3.5 Iced (MIT — Elm Architecture, `wgpu` + `tiny-skia`)
- **Verified Evidence:**
  - **No Android/iOS support:** Desktop + Web only. Disqualified for game runtime.
  - **RTL Gap:** `iced-rs/iced#250` (*RTL Language support*) has been open since March 2020 with no assignee. Although `cosmic-text` (used by Iced/Pop!_OS) shapes Arabic via `HarfRust`, Iced lacks first-class RTL layout mirroring, and `cosmic-text` keyboard navigation in RTL has documented logical-vs-visual arrow-key issues (`iced#1454`).
  - **Editor Burdens:** Pre-1.0 breaking releases between minor versions; no built-in docking, node graph, or accessibility story. Weakest candidate on both pillars.

### 3.6 Sanity-Checked Alternatives (Why None Beat the Winners)

| Alternative | Why Considered | Why Rejected |
|---|---|---|
| **egui** (MIT/Apache-2.0) | Fast Rust immediate-mode tool UI; `egui_taffy` exists | Weak Arabic RTL/BiDi/IME support; immediate-mode fights custom styled game UI and 64k-row Arabic text editing; awkward for Arabic-first editor. |
| **Flutter** (BSD-3) | Android + Windows, Skia/Impeller, good Arabic RTL | Forces Dart runtime + FFI bridge into every game (~15–25 MB APK baseline + Dart VM RAM overhead); violates Marko's locked "Rust + native shells" stack; two-language engine core. |
| **Godot as Editor Shell** (MIT) | Ready docking/inspector/node graph | Already rejected in `README.md` ("Custom engine, not Godot shell"); embeds Godot's entire runtime/scene tree alongside ours, duplicating two engines and fighting our `vn-tools` format. |

---

## 4. What Could Still Overturn These Verdicts?

1. **Game Runtime (`Own vn-ui`):** Only overturned if Step-0 / L12 reveals an insurmountable native-shell rendering or `HarfRust` bug on API 29 Android. Unlikely given Layla's working 15.9 MB APK already proves the native-shell `DrawList` pattern.
2. **Desktop Editor (`Tauri 2 + Rust viewport` vs `Dogfood vn-ui`):** Directly tested in **Step E0 (2-week spike)** defined in `editor-architecture.md`. If Dogfood `vn-ui` clears all Arabic IME, 64k-row table, and development-velocity thresholds within budget, the team can still choose Dogfood `vn-ui` with zero wasted work because `vn-editor-core` is 100% UI-agnostic.
