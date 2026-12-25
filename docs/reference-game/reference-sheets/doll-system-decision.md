# Sprite Architecture Decision — Paper Doll vs. Full Sprite vs. Mini Doll

**Decision Owner:** Neon (Proposal for Marwan & Marko)  
**Target Generator:** Google Flow / Nano Banana 3 (transparent PNG output)  
**Target Engine:** Marko VN Engine (`vn-actor` max 6 layers/char, `vn-tools` asset pipeline)  
**Target Hardware:** Weak Android (2–3 GB RAM, Android 10+, Mali-G52 / Adreno 610 class, 1280×720 logical canvas, ≤ 150 MB APK)

---

## 1. Precise Definitions

| System | Technical Definition | Runtime Compositing (`vn-actor`) |
| :--- | :--- | :--- |
| **Paper Doll (Generative Layered)** | Separate transparent PNGs per anatomical/clothing slot (`L1_base`, `L2_outfit`, `L3_eyes`, `L4_mouth`, `L5_hair_head`, `L6_prop`; max 6 layers) stacked dynamically at runtime. | Up to **6 alpha-blended quads per character** per frame (`12` quads for 2 chars on screen). |
| **Full Sprite (Sparse Script Matrix)** | One pre-composited transparent PNG per `outfit × expression` combination **actually invoked by the Season 1 script** (never the full Cartesian product). `vn-actor` logical IDs still exist in script, resolving to a single full-sprite asset. | **1 alpha-blended quad per character** per frame (`2` quads for 2 chars on screen). |
| **Mini Doll (Chibi / Miniature)** | A secondary stylized miniature/chibi character sprite set (typically 2–3 head-tall proportions) used for map tokens, UI icons, quest trackers, stickers, loading screens, or minigames. | Small 1-quad icon/token (64–256 px), requiring a **second art style lock** and second identity pass per character. |

---

## 2. Argument & Evaluation

### 2.1 Why Paper Doll Fails with Google Flow / Nano Banana 3
`characters.md` and `README.md` originally budgeted **142 paper-doll layers** assuming a traditional 2D illustrator working in PSD/Krita layers on a locked vector/skeleton rig. Switching art production to **Nano Banana 3** completely flips the engineering math:

1. **Generative Alignment Drift (Fatal Flaw):** Diffusion/image-generation models regenerate the entire pixel grid on every pass. Even with a reference image, head tilt, shoulder width, collar edge, and eye height shift by **4–16 pixels** on a 1024×1536 canvas. On a paper-doll stack, a 6 px drift causes detached mouths, floating eyebrows, double-chins, and jagged collar gaps. Fixing 142 misaligned layers manually in Photoshop defeats the entire point of using Flow.
2. **Isolated-Part Generation Failure:** Prompting Nano Banana 3 for *"only a pair of warm smiling eyes on a transparent background matching the exact coordinates of Reference Image 1"* has a very high failure rate (models hallucinate ghost faces, skin patches, or shift scale to fill the frame). Generating *"only an olive cardigan with an empty neck hole"* produces mismatched perspective and lighting seams against `L1_base`.
3. **6× Higher Weak-Android GPU Overdraw:** Weak 2 GB Android GPUs (Mali-G52, PowerVR GE8320, Adreno 610) are **fill-rate bound**, not triangle-bound. Rendering 2 characters × 6 full-canvas alpha-blended layers = **12 full-height transparent overdraw passes** every frame at 30 fps. Full-sprite cuts character overdraw by **6×** (2 passes total).
4. **Generation Count Paradox (Paper Doll Actually Costs MORE):**
   - `README.md` paper-doll spec = **142 layers** across 10 cast + 3 PC busts. With a conservative ~45% reroll/repair rate on isolated parts, that is **~205+ Flow generations** plus heavy manual Photoshop surgery.
   - A script-driven **Full-Sprite Sparse Matrix** covers every single story beat, outfit change, and expression in `story-bible.md` and `characters.md` in just **56 generations** (**60.6% fewer assets** than 142!).

### 2.2 Weak-Android Memory & Disk Proof (Full Sprite vs. Paper Doll)
*Disagreement with `README.md` / `flow-sample-pack.md`:* Generating archival masters at **1024×1536** (sprites) and **1920×1080** (BGs) is great for future-proofing, **but shipping raw 1024×1536 / 1920×1080 RGBA8888 textures directly to a 2 GB Android phone would blow VRAM** (`6.29 MB` per sprite + `8.29 MB` per BG = `20.9 MB` VRAM for 1 BG + 2 sprites). Downscaling during the media export phase to match the **1280×720 logical canvas** solves this completely:

| Asset Tier (Shipped to Android) | Resolution | Uncompressed VRAM (RGBA8888) | WebP Disk Size (Q85+Alpha) | Season 1 Total Disk |
| :--- | :---: | :---: | :---: | :---: |
| **Background (1 active)** | 1280×720 | **3.69 MB** | ~220 KB × 9 BGs | **~2.0 MB** |
| **Full Sprite — Option A (Recommended)** | 640×960 | **2.46 MB / char** (**4.92 MB** for 2 on screen) | ~110 KB × 53 sprites | **~5.8 MB** |
| **Full Sprite — Option B (Ultra-Low RAM)** | 512×768 | **1.57 MB / char** (**3.14 MB** for 2 on screen) | ~80 KB × 53 sprites | **~4.2 MB** |
| **PC Nour Busts (3)** + **Cropped Map/UI Tokens (10)** | 128×128 (atlased) | **< 0.5 MB** (1 shared 512×512 atlas) | ~180 KB atlas | **~0.2 MB** |
| **Asset Icons (44 icons in 2 atlases)** | 1024×1024 × 2 | **8.39 MB** (or 1 atlas on demand) | ~400 KB × 2 | **~0.8 MB** |
| **Peak Active Texture VRAM (1 BG + 2 Chars + UI)** | — | **~12.8 MB** (Option A) / **~11.0 MB** (Option B) | — | **~8.8 MB total art disk** |

**Verdict on RAM/Disk:** Full-Sprite at 640×960 uses **41% less character VRAM** than `README.md`'s 8.4 MB paper-doll budget (`4.92 MB` vs. `8.4 MB`), **6× less GPU overdraw**, and adds only **+0.9 MB** of WebP disk size inside a 150 MB APK ceiling.

### 2.3 Mini-Doll Evaluation: Does It Earn Its Place?
We evaluated every potential use case for a chibi/mini-doll system against its production cost:

| Potential Use Case | Mini-Doll Value | Cost / Risk | Better Zero-Gen Alternative |
| :--- | :--- | :--- | :--- |
| **Day-Prep Map Tokens** (who is at Corniche / Market / Tram) | Medium — cute visual signifier | +11–22 Flow gens + rerolls; tiny 64–80 px render size loses detail | **Circular 128×128 head-and-shoulders crop** from approved Master Sprite (0 gens, 100% identity lock) |
| **Trust / Relationship & Quest UI Icons** | Low — readability matters more than full tiny body | Style split with realistic storybook portraits right next to them | **Master Sprite portrait crop** with colored trust-ring border |
| **Brewing Minigame Order Bubble** | Low — players need to recognize the *drink* + *who ordered it* | Adds clutter to a 15-second mobile touch screen | **Drink icon + 64 px Master face badge** |
| **Loading Screen** | Low — game loads from local WebP in < 1.5s | Extra animation/asset work for a 1-second screen | Simple animated **copper kanaka steam icon** (already in `sheet_minigame_kanaka.png`) |
| **Social Media / WhatsApp Stickers / Store Promo** | **High** — shareable, charming Egyptian café mascots | Not needed to ship Season 1; breaks in-game style lock if mixed in | **Defer to Tier 3 (Post-Launch Promo Pack)** — 4–6 iconic cast members only |

**Mini-Doll Verdict:** **REJECTED for Season 1.** Zero-generation portrait crops from the Master Sprites solve every in-game UI/map need with **zero style split**, **zero identity drift**, and **zero credit burn**. Keep Mini-Dolls strictly as an optional **Post-Launch Marketing / Sticker Pack** (Tier 3).

### 2.4 Engine & `vn-tools` Asset ID Compatibility
Keeping `vn-actor` clean requires zero engine changes:
- Script commands remain semantic (e.g., `actor.show("hosny", outfit="casual_cardigan", pose="standing", expr="warm")`).
- `vn-tools` maps `(char_id, outfit, pose, expr)` directly to the single full-sprite file `char_<id>_<outfit>_<pose>_<expr>.png` on Layer 1 (`L1_base`), leaving `L2..L6` empty unless an optional runtime overlay (like a foreground tea steam effect or glow) is explicitly attached.
- This preserves full backward compatibility with `vn-actor`'s 6-layer schema while shipping zero-drift full sprites.

---

## 3. Final Decision & Fallback Strategy

- **Primary System:** **Full-Sprite-Per-Variant (Script-Driven Sparse Matrix)** — 53 full-body cast sprites + 3 PC Nour bust icons = **56 character generations**.
- **Mini-Doll System:** **Not adopted for Season 1** (replaced by automated 128×128 circular portrait crops from approved Master Sprites).
- **What the Hosny Sample Gate (Batch 1) MUST Prove Before Batch 2:**
  1. **True Alpha Channel:** Real 8-bit PNG alpha (RGBA), zero baked checkerboard, zero white matte box, and zero bright halo fringe when composited over `#0B151E` (deep night) and `#FFFFFF` (white).
  2. **Identity Lock:** Generations 1, 2, and 3 are unmistakably the same 64-year-old man (same nose, brow, moustache density, eye warmth, and build).
  3. **Scale & Baseline Stability:** Overlaying Gens 1–3 at 50% opacity keeps the feet baseline within **±12 px** and head-crown height within **±20 px** on 1024×1536 (minor uniform shift is trivially normalized by a 1-line trim/pad script in `vn-tools`, whereas wild scale/proportion jumps require regeneration).
  4. **Mobile Readability:** Downscaled to 640×960 and placed over `bg_cafe_floor_night.png` at a 360×640 phone preview, Hosny's silhouette, face, and expression read immediately without blending into the dark background.

### Fallback Decision Tree (If Sample Gate Fails)
| Failure Mode in Batch 1 | Immediate Fallback Action | Impact on Plan |
| :--- | :--- | :--- |
| **Fake alpha / baked checkerboard / white halo fringe** | Regenerate on a flat, unlit chroma key background (`#00FF00` bright green or `#FF00FF` magenta — use magenta for characters wearing green/olive like Salma/Hosny cardigan/Tarek!) and run deterministic chroma-key + 1 px edge defringe in Python/PIL. | +0 architectural change; adds ~2 min automated post-process per batch. |
| **Baseline / scale drift > 3% across variants** | Keep Full-Sprite system; add a simple `vn-tools` post-process normalizer that detects bottom opaque pixel (feet) and top opaque pixel (head), scales to each character's target pixel height from their reference sheet, and anchors feet at `y = 1480` on 1024×1536. | Zero manual Photoshop; locks pixel-perfect sprite swaps at runtime. |
| **Severe identity drift across outfits (Gen 3 doesn't look like Gen 1)** | Tighten reference workflow: pass Gen 1 as image reference, copy the exact verbatim Identity Lock paragraph, and reduce pose change to zero (exact same standing three-quarter silhouette). If still drifting after 2 retries, fall back to **bust-up (waist-up) sprites** (`1024×1024`), where Flow allocates 2× more pixel budget to the face. | Cuts full-body feet framing, but locks facial identity much tighter. |
| **Paper-doll surprise pass (pixel-stable registration)** | Even if Flow aligns well, **do NOT switch to 142-layer paper-doll** — Full-Sprite is already 60.6% fewer generations and 6× faster on weak Android. | Full-Sprite remains superior on cost, credits, and GPU performance. |

---

## 4. Exact Season 1 Generation Counts Table

| Tier / Category | Character / Group | Outfits | Sprites / Assets | Base Flow Gens | Notes |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **Core Tier (3)** | Amm Hosny (`hosny`) | 3 | 8 | **8** | 4 tram_uniform, 2 casual_cardigan, 2 friday_white_vest *(3 in Sample Gate)* |
| **Core Tier (3)** | Salma (`salma`) | 3 | 8 | **8** | 4 denim_campus, 2 casual_sweater, 2 friday_olive_cardigan |
| **Core Tier (3)** | El-Rayes Karam (`karam`) | 3 | 7 | **7** | 4 oilskin_vest, 1 casual_striped_shirt, 2 friday_navy_pullover |
| **Main Tier (3)** | Madame Nadia (`nadia`) | 2 | 6 | **6** | 4 burgundy_shawl, 2 friday_blue_kaftan |
| **Main Tier (3)** | Tarek (`tarek`) | 2 | 6 | **6** | 4 teal_scrubs, 2 casual_bomber |
| **Main Tier (3)** | Ostaz Farid (`farid`) | 2 | 6 | **6** | 4 friday_wool_coat, 2 epilogue_linen_jacket |
| **Minor Tier (4)** | Amm Saber (`saber`) | 1 | 3 | **3** | 3 roaster_apron (`neutral`, `warm`, `shrewd`) |
| **Minor Tier (4)** | Hoda (`hoda`) | 1 | 3 | **3** | 3 baker_dress (`neutral`, `warm`, `knowing`) |
| **Minor Tier (4)** | Ostaz Magdy (`magdy`) | 1 | 3 | **3** | 3 business_suit (`neutral`, `polite_firm`, `respectful`) |
| **Minor Tier (4)** | Youssef (`youssef`) | 1 | 3 | **3** | 3 delivery_hoodie (`neutral`, `grin`, `eager`) |
| **Player Char (1)** | Nour (`nour`) | 1 (bust) | 3 | **3** | 3 skin-tone corner bust portraits (no full-body) |
| **Subtotal: Characters** | **11 Characters** | **20** | **56** | **56** | **14 batches of 4** *(if grouped alone)* |
| **Locations (6)** | 6 Locations (3×2 + 3×1) | — | 9 BGs | **9** | Café (2), Corniche (2), Flat (2), Kitchen (1), Market (1), Tram (1) *(1 in Sample Gate)* |
| **Asset Sheets** | Drinks, Ingredients, Clues, Props, Badges, Minigame | — | 44 icons | **9** | 4–6 items per sheet (2 drink, 2 ing, 1 clue, 1 prop, 2 ach, 1 minigame) |
| **TOTAL (Prompt Pack)** | **All Sprites + BGs + Icons** | — | **109 assets** | **74** | **19 batches of 4** (18 full batches + Batch 19 with 2 gens) |
| **With 30% Reroll Buffer** | Expected real Flow spend | — | 109 assets | **~97** | **~25 batches of 4** (accounts for alpha/drift retries) |
| *Deferred: Season 1 CGs* | *6 Event CGs (`README.md`)* | — | *6 CGs* | *6 (+2 buffer)* | *Generate in Batches 20–21 after cast masters are locked* |
| *Vertical Slice Subset* | *Hosny (3) + Salma (2) + Saber (2) + Nour (1) + 3 BGs + 2 Sheets* | — | *13 assets* | **13** | *Only ~4 batches of 4 needed to unblock playable Vertical Slice!* |
