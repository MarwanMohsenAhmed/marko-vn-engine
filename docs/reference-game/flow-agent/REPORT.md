# Flow Agent Conversion Report — Last Night Café («مقهى آخر الليل»)

**Prepared by:** Neon  
**Source of Truth:** `flow-prompt-pack.md`, `doll-system-decision.md`, `README.md`  
**Deliverable:** `flow-agent-instructions.md` (paste-ready Google Flow Agent run pack) + `REPORT.md`

---

## 1. Run Map & Count Reconciliation

All **74 base generations** from `flow-prompt-pack.md` (yielding **109 usable Season 1 assets**) have been converted into **6 dependency-aware Google Flow Agent runs**, each strictly at or below the 24-image per-run cap (maximum run size: **20 images**).

| Run | Scope | Images | Chars | BGs | Icon Sheets | Usable Assets | Attached Refs | Same-Run Chaining | Gate |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Run 1** | Hosny Sample Gate *(or 1a: 2 + 1b: 2 fallback)* | **4** | 3 | 1 | 0 | 4 | 0 *(1 in 1b)* | Yes (#1 -> #2, #3) *(None in 1a/1b)* | **HARD STOP** (Marwan & Marko sign-off) |
| **Run 2** | Remaining Character Masters (9 cast + Nour Light Bust) | **10** | 10 | 0 | 0 | 10 | 0 | None | **Approval Gate** (all 11 masters locked) |
| **Run 3** | Core Cast (Hosny, Salma, Karam) & Nour Depth-1 Variants | **16** | 16 | 0 | 0 | 16 | 5 | None | Approval Gate (locks 4 outfit seeds) |
| **Run 4** | Main (Nadia, Tarek, Farid) & Minor (Saber, Hoda, Magdy, Youssef) Depth-1 Variants | **20** | 20 | 0 | 0 | 20 | 7 | None | Approval Gate (locks 3 outfit seeds) |
| **Run 5** | Secondary-Outfit Variants (7) + Base Backgrounds (6) | **13** | 7 | 6 | 0 | 13 | 8 | None | Approval Gate (56/56 chars + base BGs) |
| **Run 6** | Time-Variant Backgrounds (2) + All Asset Icon Sheets (9) | **11** | 0 | 2 | 9 | 46 | 2 | None | **Final Pack Sign-Off** (74/74 gens) |
| **TOTAL** | **Complete Season 1 Base Prompt Pack** | **74** | **56** | **9** | **9** | **109** | — | — | **Reconciles 100%** |

- **Verification Summary:** 0 prompts dropped, 0 duplicated, 0 invented. No Mini Dolls added. All 56 character sprites/busts, 9 backgrounds, and 9 icon sheets (44 icons) reconcile exactly to `flow-prompt-pack.md` and `doll-system-decision.md`.
- **Expected Real Spend (w/ ~30% Reroll Buffer):** ~97 generations total (unchanged from source pack).

## 2. Dependency Logic

1. **Mandatory Sample Gate Isolation (Run 1 = 4 images):** Run 1 is never merged into a larger batch. It tests Hosny's master (`1.1`), expression swap (`1.2`), outfit swap (`1.3`), and Café Night plate (`1.4`), ending in a hard stop for alpha, halo, identity, baseline, phone readability, and credit audit. An explicit **Run 1a (2) + Run 1b (2)** fallback is included in case Flow Agent cannot chain a same-run output as a reference.
2. **Master-First Gate (Run 2 = 10 images):** Generates all remaining cast masters (`2.1`–`4.2`). Notice that `4.3` and `4.4` (Nour medium and deep busts) depend on `4.2` (`char_nour_apron_bust_warm_light.png`), so they were deliberately moved out of Run 2 into Run 3 — ensuring **zero variants in Run 2 depend on an unapproved master**.
3. **Topological Wave Grouping (Zero Same-Run Chaining in Runs 3–6):**
   - **Depth-1 character variants** (36 images depending only on approved Run 1 or Run 2 masters/Hosny cardigan) are split cleanly across **Run 3 (16)** and **Run 4 (20)**.
   - **Depth-2 secondary-outfit variants** (7 images: `6.1`, `7.2`, `7.4`, `9.2`, `10.3`, `11.4`, `13.1`, each referencing an outfit seed generated in Run 3 or Run 4) are placed in **Run 5** alongside the 6 standalone/Depth-1 base backgrounds (`15.2`, `15.3`, `15.4`, `16.1`, `16.3`, `16.4`).
   - **Depth-2 time-variant backgrounds** (`16.2` referencing `bg_corniche_day.png`, and `17.1` referencing `bg_flat_night.png`) are placed in **Run 6** alongside all 9 standalone icon sheets (`17.2`–`19.2`).
   - Result: **Every single variant in Runs 3–6 attaches an already-approved PNG from a prior run**, eliminating compound drift from unverified same-run chaining.

## 3. Changes vs. Source Pack (`flow-prompt-pack.md`) and Why

| Change | What Changed | Why |
| :--- | :--- | :--- |
| **Batch Repacking** | Reorganized 19 batches of 4 into 6 dependency-aware Flow Agent runs (`4, 10, 16, 20, 13, 11`). | Matches Google Flow Agent's 24-image single-run capability while preserving Run 1's 4-image hard stop and eliminating same-run chaining in Runs 2–6. |
| **Nour Variants Deferred to Run 3** | Moved `4.3` and `4.4` (medium/deep Nour busts) from source Batch 4 into Run 3. | Source `4.3` and `4.4` depend on `4.2` (Master A); deferring them ensures Run 2 contains strictly masters with zero unapproved-master variants. |
| **Run 1a / 1b Fallback Added** | Added explicit 2+2 split blocks (`Run 1a` + `Run 1b`) under Run 1. | Guarantees Run 1 works immediately even if Flow Agent cannot pass an in-run output (#1) as a reference to #2 and #3. |
| **Standalone Agent Wrappers** | Added Run Goal, Exact Output Count, Attach List, repeated Global Rules Block, per-image metadata headers, per-run checklists, 74-row Manifest Table, and Single-Image Reroll Template. | Makes each run block self-contained and copy-paste ready for Google Flow Agent without losing constraints. |
| **Prompt Text Preservation** | **Zero changes to any of the 74 prompt bodies.** All Style Locks, Identity Locks, canvas dimensions (`1024x1536` masters preserved), alpha rules, and negative constraints were copied character-for-character verbatim from `flow-prompt-pack.md`. | Brief requires preserving source prompts verbatim. *(Minor source quirk preserved verbatim: `4.4` reads `character sprite portrait bust icon` whereas `4.2`/`4.3` read `character portrait bust icon`.)* |

## 4. Open Questions Still Unresolved (Carried from `README.md` — Not Silently Decided)

All prompts remain exactly as specified in `flow-prompt-pack.md`. Confirm these 5 items with Marwan & Marko before locking the affected runs:

1. **Salma's Headwear (`characters/salma.md` — affects Run 3 #9 & Run 5 #3):** Source pack keeps Salma in an uncovered messy bun on campus/casual days and adds a loosely draped olive-cream pashmina shoulder shawl on Friday (`7.3`, `7.4`), while Hoda wears a wrapped Egyptian cotton hijab. Confirm whether `friday_scarf` stays a shoulder shawl or becomes a headscarf/hijab.
2. **Nour's Corner Bust Count (`characters/nour.md` — affects Run 2 #10 & Run 3 #15–#16):** Source pack ships **3 gender-flexible busts** (warm light/medium/deep) rather than 6 busts (3 skin tones × masc/fem, +3 gens). Confirm 3 vs. 6.
3. **Hosny Sample Gate Gen 2 Pose (`1.2` — affects Run 1 #2):** Source pack keeps torso/feet locked and right hand holding the pocket watch (pure expression test with only subtle natural left-hand gesture) rather than a full hand-wave pose shift. Confirm before running Run 1.
4. **Shipping Sprite Resolution (Media Export Phase):** Confirm **640×960** (2.46 MB VRAM/char) vs. **512×768** (1.57 MB VRAM/char) for Android export. Archival masters remain `1024x1536` in all Flow prompts either way.
5. **Tram Station & Kitchen Time Variants (`15.4`, `16.3` — affects Run 5 #10 & #12):** Source pack uses `bg_tram_station_dusk.png` and `bg_kitchen_warm.png` so total BGs stay at **9** instead of expanding to 11. Confirm before Run 5.

## 5. Open Production Risks & Mitigations

- **Same-Run Reference Chaining in Run 1:** If Flow Agent cannot reference Output #1 inside Run 1, immediately use the included **Run 1a + Run 1b** fallback blocks (no prompt editing required).
- **Multi-Attachment Confusion (Runs 3, 4, 5):** Runs 3, 4, and 5 attach 5, 7, and 8 reference PNGs respectively. Every prompt explicitly names its exact attached filename; if Flow Agent ever mixes attachments when >4 files are attached, split the run into smaller character-grouped sub-runs using the exact same prompts and 1–2 attachments per send.
- **Mixed Canvas Aspect Ratios in a Single Run (Runs 1, 2, 5, 6):** Run 1 mixes `1024x1536` and `1920x1080`; Run 2 mixes `1024x1536` and `512x512`; Run 5 mixes `1024x1536` and `1920x1080`; Run 6 mixes `1920x1080` and `1024x1024`. Each item explicitly states its canvas size; if Flow Agent enforces one canvas size per run, run the differing-canvas subset separately without altering any prompt text.
- **Fake Alpha / Halo Fringe / Baseline Drift:** Audited at Run 1 Hard Stop. If real RGBA alpha fails, trigger the `doll-system-decision.md` fallback (flat `#FF00FF` magenta / `#00FF00` chroma-key background + deterministic Python/PIL defringe). If baseline drifts >3%, apply the `vn-tools` feet/head normalizer (`y = 1480` on `1024x1536`).
- **Text Leakage on Props & Clues:** Watch Farid's newspaper (`3.1`, `12.1`–`12.2`), Magdy's portfolio (`3.4`, `14.2`–`14.3`), Tarek's badge (`2.4`, `10.4`–`11.2`), Nadia's cassette (`10.1`), Farid's airmail letter (`12.3`), and `sheet_clues_main.png` (`18.2`) for accidental pseudo-text; reroll individual failures using Section 5.
