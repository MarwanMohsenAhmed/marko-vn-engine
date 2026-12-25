# Production Report & Audit — Last Night Café Reference Sheets

**Author:** Neon  
**Date:** 2026-12-25  
**Deliverable:** `reference-sheets.zip` (23 Markdown files — zero code, zero generated images, zero build artifacts)

---

## 1. Nano Banana 3 Skill Disclosure

**No Nano Banana 3 skill is available in this environment.**  
All 74 prompts in `flow-prompt-pack.md` were authored directly from the explicit prompt engineering rules in `neon-reference-sheets-brief.md`, `flow-sample-pack.md`, and `reference-game-art-pipeline.md`:
- Verbatim Style Lock prepended to every character prompt (and matching Background / Icon Sheet style locks for locations and assets).
- One subject per character sprite generation; verbatim Identity Lock repeated in every variant.
- Explicit reference/ingredient image instruction (`Use <master_file> as reference image`) on every variant after the Master.
- Explicit transparent PNG + real alpha + no checkerboard / no white matte / no floor / no shadow constraints on all sprites and icon sheets.
- Explicit canvas size (`1024x1536` sprites, `512x512` Nour busts, `1920x1080` BGs, `1024x1024` icon sheets), feet baseline (`~96%` canvas height), and head margin (`10–14%` empty top space).
- Negative constraints on every prompt (`no text, no watermark, no logo, no photorealism, no anime chibi proportions`).

---

## 2. Disagreements with the Brief & Design Docs (With Numbers)

We pushed back on **6 concrete issues** across the attached docs rather than silently carrying them into production:

1. **142-Layer Paper Doll (`README.md` / `characters.md`) vs. 56 Full Sprites (Here):**
   - *Problem:* `characters.md` specifies 142 separate paper-doll layers (max 6/char). Generative models cannot hold sub-pixel registration across isolated eyes/mouths/outfits, and 6-layer compositing causes **6× GPU alpha overdraw** (12 full-height passes for 2 characters) on weak 2 GB Android phones.
   - *Fix:* **Full-Sprite-Per-Variant (sparse script matrix)** drops character generations from **142 to 56** (**−60.6%**), keeps 2-character VRAM at **4.92 MB** (at 640×960) or **3.14 MB** (at 512×768) vs. `README.md`'s 8.4 MB budget, and adds only ~0.9 MB WebP disk.
2. **Master Resolution vs. Android Shipping Resolution (`flow-sample-pack.md` vs. `README.md`):**
   - *Problem:* `flow-sample-pack.md` generates `1920×1080` BGs and `1024×1536` sprites, while `README.md` budgets a `1280×720` logical canvas. Shipping raw `1920×1080` and `1024×1536` RGBA8888 textures to Android would burn **8.29 MB** (BG) + **12.58 MB** (2 sprites) = **20.87 MB VRAM** just for the scene — more than double the budget.
   - *Fix:* Generate and archive at `1920×1080` / `1024×1536`, then **batch-downscale** in `vn-tools` during the media phase to `1280×720` BGs (**3.69 MB VRAM**) and `640×960` sprites (**2.46 MB VRAM/char**).
3. **Tram Station & Kitchen Phase-Lock Contradiction (`README.md` vs. `characters.md` / `gameplay.md`):**
   - *Problem:* `README.md` locks `loc_tram_station` and `loc_kitchen` to Night-only BGs (9 BGs total), but `characters.md` schedules Hosny at the Tram Station during **Day Phase (14:00–20:00)** and `gameplay.md` lets Nour prep in `loc_kitchen` during **Day Prep (14:00–20:00)**.
   - *Fix:* Paint `bg_tram_station_dusk.png` (golden-blue twilight, natural for 18:00–20:00 dusk visits and night) and `bg_kitchen_warm.png` (curtained amber-lit interior with sand-pit stove glow, works seamlessly for both Day Prep and Night Shift). Keeps BG count strictly at **9** instead of inflating to 11.
4. **Mini-Doll System (`neon-reference-sheets-brief.md` Task 2):**
   - *Problem:* Generating chibi/mini-doll sprites for 11 characters breaks the *"no anime chibi proportions"* style lock and spends **15–30 extra Flow generations** (with rerolls) for 64–96 px mobile icons.
   - *Fix:* Rejected for Season 1. Use automated **128×128 circular head-and-shoulders crops** from approved Master Sprites (0 gens, 100% identity lock). Defer chibi stickers to an optional Tier 3 post-launch promo pack.
5. **UI Chrome Should Not Be AI-Generated (`README.md`):**
   - *Problem:* `README.md` bundles 22 UI chrome sprites with icons (65 total). AI-generated buttons, dialogue boxes, and bars produce blurry 9-slice corners and break Arabic RTL mirroring.
   - *Fix:* Restrict Flow to **9 illustrated icon/prop sheets** (44 bespoke items: 8 drinks, 8 ingredients, 6 clues, 6 props, 12 achievement medallions, 4 minigame kanaka props) and build the remaining ~21 UI chrome elements cleanly as code/vector 9-slices.
6. **Hosny Sample Gate Gen 2 Pose-Shift Risk (`flow-sample-pack.md`):**
   - *Problem:* Gen 2 (`char_hosny_tram_uniform_standing_warm.png`) says *"same full-body pose"* but also adds *"head tilted slightly, one hand raised in a friendly greeting"* — which risks shifting the head anchor and dropping the pocket watch from Gen 1.
   - *Fix:* Flagged in Batch 1 of `flow-prompt-pack.md`. Keep the raised hand gentle and torso/feet strictly locked; if Gen 2 drifts on overlay, tighten to pure facial expression change without raising the arm.
7. **Missing Season 1 Event CGs in Brief Scope:**
   - *Note:* `README.md` budgets **6 Event CGs** (Title + 3 Fridays + Nadia/Oud + Finale Letter). These are outside the brief's Task 3/4 list, so they are excluded from the 74-gen pack and tracked separately (+6 base gens = 2 extra batches once all character masters are locked).

---

## 3. Key Assumptions Made

1. **Under-Specified Character Designs (`[PROPOSAL]` tags):** `characters.md` left the 4 minor characters (Saber, Hoda, Magdy, Youssef) and PC Nour almost completely un-described visually, and omitted secondary details for Salma, Karam, Nadia, Tarek, and Farid. All proposed specifics (skin tones, hair, clothing colors, props, hijab/shawl choices) are clearly marked `[PROPOSAL]` in `cast-analysis.md` and each character sheet for Marwan/Marko approval.
2. **Nour Gender-Flexible Busts:** Assumed 3 skin-tone variants with an intentionally gender-flexible 26-year-old silhouette (`3 gens`) rather than 6 masc/fem busts.
3. **Vertical Slice Priority Ordering:** Ordered `flow-prompt-pack.md` so **all 11 Character Masters** lock first (Batches 1–4), followed immediately by **Vertical Slice variants & BGs** so a playable Vertical Slice can be assembled after just ~6–7 batches without waiting for all 19 batches to finish.
4. **Slicing Tooling:** Assumed a tiny `vn-tools` Python/PIL script will handle (a) alpha/halo verification, (b) feet-baseline normalization on 1024×1536 sprites, (c) automated 128×128 circular portrait crops from Masters, and (d) grid slicing of the 9 icon sheets.

---

## 4. What the Hosny Sample Gate (Batch 1) Must Prove

Before spending credits on Batch 2+, Batch 1 (`char_hosny_tram_uniform_standing_neutral.png`, `_warm.png`, `char_hosny_casual_cardigan_standing_neutral.png`, `bg_cafe_floor_night.png`) must pass **all 6 gates**:
1. **Real 8-bit Alpha:** `RGBA` PNG, zero baked checkerboard, zero matte box when composited on `#000000` and `#FFFFFF`.
2. **Clean Dark-BG Edges:** Zero white/grey halo fringe around Hosny's navy cap, grey moustache, and hands over `#0B151E`.
3. **Identity Consistency:** All 3 Hosny sprites unmistakably depict the same 64-year-old man.
4. **Baseline & Scale Stability:** 50% opacity overlay shows feet baseline within ±12 px and head height within ±20 px (or clean uniform scale correctable by `vn-tools`).
5. **Phone-Scale Readability:** Hosny downscaled to 640×960 over `bg_cafe_floor_night.png` reads cleanly at 360×640 viewport width (feet grounded in the lower-third clear floor zone, face clear of busy shelves/lamps).
6. **Credit Accounting:** Log exact Flow account and credit burn for the 4 generations so Season 1 total spend can be projected accurately before Batch 2.

---

## 5. Production Risks & Mitigations

| Risk | Likelihood | Impact | Mitigation |
| :--- | :---: | :---: | :--- |
| **Fake transparency / matte halo in Flow PNGs** | Medium | High | Test in Batch 1; if failed, switch immediately to flat chroma background (`#FF00FF` magenta for green-wearing chars, `#00FF00` green for others) + automated chroma-key & 1 px defringe. |
| **Identity drift on outfit swaps (e.g., cap off, jacket change)** | Medium | High | Always attach the approved Master PNG as Flow reference; keep verbatim Identity Lock; reject near-misses rather than accepting drift. |
| **Accidental text / gibberish Arabic in BGs or icons** | High | Medium | Every BG and icon prompt explicitly bans readable text/signs/logos (`no text, no letters, no Arabic script, no signage`). Any plaques (like Table 4's «محجوزة») are painted as tiny abstract brass sheen or overlaid cleanly by the engine. |
| **Multi-item icon sheet overlap or uneven grid** | Medium | Low | Capped sheets at **4–6 items max** (never 12–20) with explicit *"generous empty transparent spacing between each item, arranged in a clean 2x2 / 3x2 grid, no overlapping edges"*. |
| **Weak-Android VRAM spike from un-downscaled masters** | High (if skipped) | High | Enforce `vn-tools` export step: `1920×1080 → 1280×720` BGs, `1024×1536 → 640×960` sprites, WebP Q85+alpha. |

---

## 6. Generation & Credit Estimate Summary

- **Base Prompt Pack Total:** **74 generations** = **19 batches of 4** (18 full batches of 4 + Batch 19 with 2 remaining icon sheets).
  - Characters: `56` (Core 23 + Main 18 + Minor 12 + Nour 3)
  - Locations: `9` BGs
  - Asset Icon Sheets: `9` sheets (yielding 44 illustrated icons/props)
- **Expected Real Spend (with 30% Reroll/Drift Buffer):** **~97 generations** (~25 batches of 4).
- **Vertical Slice Minimum Spend:** **13 base generations** (~17 with rerolls = ~4–5 batches of 4) to unblock Day 1 playable build.
- **Deferred Season 1 Event CGs:** **+6 base generations** (~8 with rerolls = +2 batches) after all character masters lock.
- **Exact Credit Cost:** Google Flow credit pricing varies by active plan/tier and model mode; record exact credits per 4-gen batch during **Batch 1 (Hosny Sample Gate)** and multiply by **~25 batches** (Season 1 pack) or **~27 batches** (with 6 Event CGs) to lock the exact credit budget before Batch 2.
