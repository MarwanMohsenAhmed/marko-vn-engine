# Last Night Café («مقهى آخر الليل») — Character Analysis, Reference Sheets & Flow Prompt Pack

**Prepared by:** Neon (Design & Art Direction Package)  
**Target Engine:** Marko VN Engine (`vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-tools`)  
**Target Generator:** Google Flow — **Nano Banana 3** (transparent PNG output)  
**Target Platform:** Weak Android first (2–3 GB RAM, 1280×720 logical canvas, ≤ 150 MB install)  
**Status:** Marwan approved Full-Sprite system with no Mini Doll in Season 1 (2026-12-25 15:18 EET) and Marko approved Full Sprite (2026-12-25 15:19 EET). Ready for Hosny Sample Gate verification; no batch production before sample pass  

---

## 1. Executive Decision Summary

### Primary Sprite System: **Full-Sprite-Per-Variant (Script-Driven Sparse Matrix)**
We **reject** generative 6-layer paper-doll separation for Nano Banana 3 and adopt **Full-Sprite-Per-Variant** as the primary production system, keeping `vn-actor`'s logical layer/asset IDs intact for engine compatibility.

- **Why:** Generative image models do not hold sub-pixel registration across separately generated body/outfit/eyes/mouth/hair cutouts. Full sprites eliminate alignment drift, halo seams, and lighting mismatches while cutting weak-Android GPU alpha overdraw by **6×** (1 quad per character instead of 6).
- **Asset Reduction:** Cuts character art from **142 paper-doll layers** (`README.md`) down to **56 full-sprite / bust PNGs** (**60.6% fewer assets**) without dropping a single story-required outfit or expression.
- **Weak-Android Memory:** Shipping full sprites downscaled to **640×960** (from 1024×1536 archival masters) uses **2.46 MB RGBA8888 VRAM per character** (**4.92 MB** for 2 characters on screen — well under the 8.4 MB ceiling in `README.md`) and **~6.2 MB** total WebP disk footprint.

### Mini-Doll System: **REJECTED for Season 1 (Zero-Gen Portrait Crops Instead)**
We **reject** a separate chibi/mini-doll art tier for Season 1.
- Generating chibi mini-dolls contradicts the locked storybook realism style (*"no anime chibi proportions"*), introduces a second identity-drift surface across 11 characters, and burns **15–30 extra Flow generations** (including rerolls) for 64–96 px mobile UI tokens.
- **Better Solution:** Use deterministic **128×128 px circular head-and-shoulders crops** from the approved 1024×1536 Master Sprites for map tokens, trust icons, and dialogue badges (**0 extra Flow generations**, **100% identity lock**, **< 0.3 MB** atlas).
- **Only valid use of Mini-Dolls:** Optional Tier 3 post-launch social/sticker pack (4–6 iconic cast members) after Season 1 ships.

### Season 1 Exact Generation Counts (Batches of 4)

| Category | Assets Yielded | Base Flow Gens | Batches of 4 | Est. Real Gens (w/ 30% Reroll Buffer) | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **Core Cast (3 chars, 3 outfits)** | 23 sprites | 23 | 5.75 | ~30 | Hosny (8), Salma (8), Karam (7); 3 Hosny gens are in Sample Gate |
| **Main Cast (3 chars, 2 outfits)** | 18 sprites | 18 | 4.50 | ~23 | Nadia (6), Tarek (6), Farid (6) |
| **Minor Cast (4 chars, 1 outfit)** | 12 sprites | 12 | 3.00 | ~16 | Saber (3), Hoda (3), Magdy (3), Youssef (3) |
| **Player Character (Nour)** | 3 bust icons | 3 | 0.75 | ~4 | First-person VN framing; 3 skin-tone apron busts (no full-body) |
| **Locations (6 locations)** | 9 BGs | 9 | 2.25 | ~12 | 1920×1080 masters → downscaled to 1280×720 for Android |
| **Asset Icon Sheets** | 44 icons/props | 9 | 2.25 | ~12 | 4–6 items per sheet (safe multi-asset gens); UI chrome built in code |
| **Total in This Prompt Pack** | **109 assets** | **74** | **19 batches** *(18×4 + 1×2)* | **~97 gens** *(~25 batches)* | Covers 100% of Vertical Slice + Season 1 sprites, BGs, and icons |
| *Tracked Separately: Season 1 CGs* | *6 Event CGs* | *6* | *1.5* | *~8* | *Budgeted in `README.md`; prompt after all character masters lock* |

---

## 2. Package Contents & How to Use

| File | Purpose |
| :--- | :--- |
| `README.md` | This overview, decision summary, counts, workflow, and open questions. |
| `cast-analysis.md` | Task 1: Deep narrative, silhouette, palette, identity-lock, expression, outfit, diversity, and Alexandrian cultural authenticity analysis for all 11 characters (including flagged `[PROPOSAL]` fills for under-specified designs). |
| `doll-system-decision.md` | Task 2: Technical and economic evaluation of Paper Doll vs. Full Sprite vs. Mini Doll, exact VRAM/disk/credit math, Hosny Sample Gate pass/fail criteria, and fallback tree. |
| `characters/<id>.md` | Task 3: 11 standalone character reference sheets (`hosny`, `salma`, `karam`, `nadia`, `tarek`, `farid`, `saber`, `hoda`, `magdy`, `youssef`, `nour`) with verbatim identity locks, hex palettes, relative heights, outfits, expressions, poses, props, do/don't rules, and `vn-tools` file names. |
| `locations/<id>.md` | Task 3: 6 location reference sheets (`cafe_floor`, `kitchen`, `corniche`, `market`, `tram_station`, `flat`) with floor lines, sprite standing zones, empty-space rules, lighting, and time variants. |
| `assets.md` | Task 3: Complete item catalog for Drinks (8), Ingredients (8), Clues & Props (12), Achievements (12), Minigame Props (4), plus code-built UI chrome boundary and slicing specs. |
| `flow-prompt-pack.md` | Task 4: All **74 copy-paste-ready Flow / Nano Banana 3 prompts** organized into **19 production batches of 4**, starting with Batch 1 (Hosny Sample Gate), with per-batch verification checklists. |
| `REPORT.md` | Skill availability disclosure (no Nano Banana 3 skill present), design-doc disagreements with numbers, assumptions, production risks, and credit estimates. |

### Production Workflow
1. **Review & Sign Off Open Questions** (Section 3 below) — especially `[PROPOSAL]` items for the 4 minor characters, Salma's headscarf choice, and Nour's gender-flexible bust.
2. **Run Batch 1 (Hosny Sample Gate)** from `flow-prompt-pack.md` (4 generations). Do **not** run Batch 2 until Batch 1 passes the alpha, halo, identity, and baseline alignment audit.
3. **Lock All Character Masters First (Batches 2–4)** so cast proportions, line weight, and palette harmony are verified together before generating any outfit/expression variants.
4. **Generate Variants in Batches of 4 (Batches 5–14)**, always attaching each character's approved Master PNG as the Flow reference/ingredient image.
5. **Generate Backgrounds & Asset Sheets (Batches 15–19)**, verify readability by compositing character masters over the BGs at phone viewport size (360×640 / 720p), then archive masters and batch-downscale for Android WebP/KTX2 packing.

---

## 3. Open Questions for Marwan & Marko

1. **Salma's Headwear (`characters/salma.md`):** `characters.md` lists `L5_hair_head` as `loose_bun` and `friday_scarf`. Is `friday_scarf` a draped neck/shoulder shawl over her bun, or a loosely draped Egyptian headscarf/hijab for Friday/family formality? Our sheet proposes **uncovered messy bun** on campus/casual days and a **loosely draped olive-cream pashmina shawl around her shoulders/neck** on Friday (keeping hair silhouette consistent across sprites), while giving **Hoda** an authentic wrapped Egyptian cotton hijab/scarf so hijabi representation is warm and natural in the cast. Confirm or swap.
2. **Nour's Corner Busts (`characters/nour.md`):** `characters.md` specifies 3 skin-tone variants (light/medium/warm) while `pc_gender` supports `masc | fem | neutral`. Should Nour ship as **3 intentionally androgynous/gender-flexible busts** (recommended, 3 gens) or **6 busts** (3 skin tones × masc/fem, +3 gens)?
3. **Hosny Sample Gate Gen 2 Pose (`flow-sample-pack.md`):** Gen 2 currently asks for both an expression change AND a pose change (*"one hand raised in a friendly greeting"*). For pure baseline-stability testing, should Gen 2 keep the arm down (pure expression test) or keep the wave (testing whether Nano Banana 3 holds feet/head baseline across minor gesture shifts)? `flow-prompt-pack.md` notes the trade-off and recommends keeping feet/torso locked with only subtle hand/head motion.
4. **Shipping Sprite Resolution:** Confirm **640×960** (2.46 MB VRAM/char, sharper on 1080p phones) vs. **512×768** (1.57 MB VRAM/char, ultra-safe for 2 GB RAM devices) for the media-phase export pipeline. Masters stay 1024×1536 either way.
5. **Tram Station & Kitchen Time Variants:** `README.md` budgets 9 BGs (locking Tram Station and Kitchen to Night), whereas `characters.md` and `gameplay.md` visit both during Day Prep (14:00–20:00). Confirm our **Dusk Tram Station** (`bg_tram_station_dusk.png`) and **Warm Curtained Kitchen** (`bg_kitchen_warm.png`) solution so BG count stays at 9 instead of expanding to 11.
