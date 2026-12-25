# Google Flow Agent Instructions — Last Night Café («مقهى آخر الليل»)

- **Source of Truth:** `flow-prompt-pack.md` (74 base generations -> 109 usable Season 1 assets)
- **Approved Architecture:** Full-Sprite-Per-Variant (no Mini Doll / chibi in Season 1; approved by Marwan & Marko)
- **Execution Structure:** **6 dependency-aware runs** (max 20 images/run, within Flow Agent's 24-image cap; Run 1 is a mandatory 4-image Hosny Sample Gate hard stop)
- **Expected Credit Budget (w/ ~30% Reroll Buffer):** ~97 total generations

## 1. How to Use This Pack

1. **Paste ONE run block at a time** into Google Flow Agent (copy everything inside the run's fenced code block).
2. **Attach the exact listed reference PNGs** before sending the run (Runs 1, 1a, and 2 require no attachments; Runs 1b and 3–6 list the exact approved PNG filenames to attach).
3. **Stop at every approval gate** — especially the **mandatory Hard STOP after Run 1** (Hosny Sample Gate) and the **Cast Lock Gate after Run 2**. Never generate variants from an unapproved master.
4. **Download in exact output order** and rename every file immediately using the run's Target Filenames and the Manifest Table in Section 4.
5. **Report Flow credits consumed** after every run and log any failed images into the Reroll Template (Section 5) rather than rerunning the whole batch.

## 2. Global Rules Block (Repeated Standalone Inside Every Run)

Every run block below already includes these rules verbatim so each run can be pasted standalone into Flow Agent.

```text
GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.
```

## 3. Production Runs (Runs 1–6)

### Run 1 — Hosny Sample Gate (HARD STOP) (4 Images)

**Attach before sending:** None

```text
=== GOOGLE FLOW AGENT RUN 1: HOSNY SAMPLE GATE (HARD STOP) ===
RUN GOAL: Prove Google Flow / Nano Banana 3 real PNG alpha, zero dark-background halo fringe, identity consistency across expression and outfit swaps, baseline alignment, and mobile readability over the Café Night background plate.
EXACT OUTPUT COUNT: 4 images (generate in exact order 1 to 4; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING: None

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 4 [Source 1.1] ---
Target Filename: char_hosny_tram_uniform_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. He wears a faded navy-blue Raml tram driver uniform jacket with aged brass buttons, a matching peaked tram cap with no badge text, cream collared shirt, dark navy trousers, worn brown leather shoes, holding a small antique brass pocket watch in his right hand. Neutral warm closed-mouth expression, looking slightly toward the viewer. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 4 [Source 1.2] ---
Target Filename: char_hosny_tram_uniform_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Use Output #1 from this run (char_hosny_tram_uniform_standing_neutral.png) — generate Output #1 first and pass that exact image as the reference.
Production Note: Note: Keeps torso/feet locked and right hand holding pocket watch to avoid baseline drift; only left hand gestures slightly if natural.
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same navy Raml tram uniform and peaked cap, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the expression to a warm laughing smile, eyes crinkled with joy, welcoming warmth, holding his brass pocket watch comfortably. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 3 of 4 [Source 1.3] ---
Target Filename: char_hosny_casual_cardigan_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Use Output #1 from this run (char_hosny_tram_uniform_standing_neutral.png) — generate Output #1 first and pass that exact image as the reference.
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the clothes and prop: remove the tram cap showing short grey hair receding slightly at the temples, replace the uniform with a worn olive knitted button cardigan over a cream collarless galabeya-style cotton shirt, dark trousers, worn brown leather shoes, holding a small clear faceted Egyptian glass of hot koshary tea. Neutral warm expression. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 4 of 4 [Source 1.4] ---
Target Filename: bg_cafe_floor_night.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Interior of a tiny six-table Alexandrian seaside ahwa cafe at 1 AM: checkered cream-and-charcoal terrazzo floor tiles, worn marble-topped tables and bentwood chairs pushed to the mid-ground, a dark wooden service counter on the left with shelves of glass tea tumblers, spice tins, an old wall radio covered with a crochet doily, a dusty wooden oud hanging on the timber wall, and framed black-and-white photos of old blue Raml trams; on the right by a tall open arched harbor window sits an empty marble table with a tiny plain brass plaque glinting on its rim under a single warm amber pendant lamp; through the open window stretches the dark Bahary Corniche, the deep teal Mediterranean Sea, and a distant Ras El-Tin lighthouse glow. Warm amber lamplight against deep teal night, clear unobstructed tiled floor space across the lower third (y 70%–100%) for character sprites, no people, no readable text.

HARD STOP AFTER RUN 1: Do NOT proceed to Run 2 until Marwan and Marko inspect and approve all 4 images:
  - Real 8-bit PNG RGBA alpha channel on #1–#3 (zero checkerboard, zero white matte, zero halo over #000000 and #FFFFFF).
  - Identity lock across #1, #2, and #3 (same 64-year-old man, moustache, eyes, build).
  - Baseline stability: overlay #1–#3 at 50% opacity (feet baseline within +/-12 px, head crown within +/-20 px).
  - Mobile readability: preview #1 downscaled to 640x960 over #4 at 360x640 phone viewport.
  - Exact Flow credits consumed logged and reported.
```

#### Run 1 Fallback (If Flow Agent Cannot Chain a Same-Run Output as Reference)

If Google Flow Agent does not support passing Output #1 directly as a reference for Outputs #2 and #3 inside the same run, execute Run 1 in two sequential 2-image steps (**Run 1a**, then **Run 1b** with Output #1 attached). Total images remain **4**.

**Run 1a — Master + Background (2 Images, No Attachments):**

```text
=== GOOGLE FLOW AGENT RUN 1a (FALLBACK PART 1 OF 2): HOSNY MASTER + CAFÉ NIGHT BG ===
RUN GOAL: Fallback for Run 1 when Google Flow Agent cannot chain a same-run output as a reference. Generate Hosny's Master sprite and the Café Night background first.
EXACT OUTPUT COUNT: 2 images (generate in exact order 1 to 2; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING: None

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 2 [Source 1.1] ---
Target Filename: char_hosny_tram_uniform_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. He wears a faded navy-blue Raml tram driver uniform jacket with aged brass buttons, a matching peaked tram cap with no badge text, cream collared shirt, dark navy trousers, worn brown leather shoes, holding a small antique brass pocket watch in his right hand. Neutral warm closed-mouth expression, looking slightly toward the viewer. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 2 [Source 1.4] ---
Target Filename: bg_cafe_floor_night.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Interior of a tiny six-table Alexandrian seaside ahwa cafe at 1 AM: checkered cream-and-charcoal terrazzo floor tiles, worn marble-topped tables and bentwood chairs pushed to the mid-ground, a dark wooden service counter on the left with shelves of glass tea tumblers, spice tins, an old wall radio covered with a crochet doily, a dusty wooden oud hanging on the timber wall, and framed black-and-white photos of old blue Raml trams; on the right by a tall open arched harbor window sits an empty marble table with a tiny plain brass plaque glinting on its rim under a single warm amber pendant lamp; through the open window stretches the dark Bahary Corniche, the deep teal Mediterranean Sea, and a distant Ras El-Tin lighthouse glow. Warm amber lamplight against deep teal night, clear unobstructed tiled floor space across the lower third (y 70%–100%) for character sprites, no people, no readable text.

STOP AFTER RUN 1a: Download and rename Output #1 to char_hosny_tram_uniform_standing_neutral.png and Output #2 to bg_cafe_floor_night.png. Verify Output #1 has real transparent alpha and clean identity, then attach char_hosny_tram_uniform_standing_neutral.png to run Run 1b.
```

**Run 1b — Two Hosny Variants (2 Images, Attach `char_hosny_tram_uniform_standing_neutral.png`):**

```text
=== GOOGLE FLOW AGENT RUN 1b (FALLBACK PART 2 OF 2): HOSNY SAMPLE GATE VARIANTS ===
RUN GOAL: Fallback Part 2 of Run 1. Generate Hosny's warm expression variant and casual cardigan outfit variant using the downloaded Run 1a Master attached as the reference.
EXACT OUTPUT COUNT: 2 images (generate in exact order 1 to 2; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING:
  - char_hosny_tram_uniform_standing_neutral.png

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 2 [Source 1.2] ---
Target Filename: char_hosny_tram_uniform_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_tram_uniform_standing_neutral.png
Production Note: Note: Keeps torso/feet locked and right hand holding pocket watch to avoid baseline drift; only left hand gestures slightly if natural.
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same navy Raml tram uniform and peaked cap, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the expression to a warm laughing smile, eyes crinkled with joy, welcoming warmth, holding his brass pocket watch comfortably. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 2 [Source 1.3] ---
Target Filename: char_hosny_casual_cardigan_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_tram_uniform_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the clothes and prop: remove the tram cap showing short grey hair receding slightly at the temples, replace the uniform with a worn olive knitted button cardigan over a cream collarless galabeya-style cotton shirt, dark trousers, worn brown leather shoes, holding a small clear faceted Egyptian glass of hot koshary tea. Neutral warm expression. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

HARD STOP AFTER RUN 1: Do NOT proceed to Run 2 until Marwan and Marko inspect and approve all 4 images:
  - Real 8-bit PNG RGBA alpha channel on #1–#3 (zero checkerboard, zero white matte, zero halo over #000000 and #FFFFFF).
  - Identity lock across #1, #2, and #3 (same 64-year-old man, moustache, eyes, build).
  - Baseline stability: overlay #1–#3 at 50% opacity (feet baseline within +/-12 px, head crown within +/-20 px).
  - Mobile readability: preview #1 downscaled to 640x960 over #4 at 360x640 phone viewport.
  - Exact Flow credits consumed logged and reported.
```

#### Run 1 Post-Run Checklist

- [ ] **Output count:** Exactly **4** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 4 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** Composited #1–#3 over `#000000` and `#FFFFFF` — zero checkerboard, zero white matte, zero dark-BG halo fringe.
- [ ] **Gate-specific check:** Overlaid #1–#3 at 50% opacity — feet baseline within ±12 px, head crown within ±20 px.
- [ ] **Gate-specific check:** Previewed #1 at 640×960 over `bg_cafe_floor_night.png` at phone viewport (360×640) — silhouette and face read clearly.
- [ ] **Gate-specific check:** Marwan and Marko explicitly signed off on Sample Gate before unlocking Run 2.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

### Run 2 — Remaining Character Masters (Cast Lock Gate) (10 Images)

**Attach before sending:** None

```text
=== GOOGLE FLOW AGENT RUN 2: REMAINING CHARACTER MASTERS (CAST LOCK GATE) ===
RUN GOAL: Generate all 10 remaining Character Master references (9 cast full-body masters + PC Nour Light Bust master) with zero dependencies on unapproved masters.
EXACT OUTPUT COUNT: 10 images (generate in exact order 1 to 10; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING: None

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 10 [Source 2.1] ---
Target Filename: char_salma_denim_campus_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly left of the same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with a wooden pencil tucked into it and stray wisps framing her face, petite slim build, expressive slender hands. She wears an oversized faded slate-blue denim jacket with rolled sleeves over a warm terracotta cotton crew-neck tee, dark charcoal wide-leg trousers, worn canvas sneakers, holding a plain brown spiral sketchbook and pencil against her side. Alert curious neutral closed-mouth smile. Entire character centered, petite height scaling with feet at the bottom edge baseline (96% height) and generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 10 [Source 2.2] ---
Target Filename: char_karam_oilskin_vest_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. He wears a weathered ochre-brown waxed canvas oilskin utility vest over a dark sea-navy long-sleeve thermal henley, a close-fitting dark charcoal-navy knit wool dock beanie, heavy dark work trousers, sturdy dark rubberized harbor boots, with a neat coil of hemp mooring rope resting over his left forearm. Gruff steady dependable neutral expression. Entire character centered, tall commanding scale with feet at the bottom edge baseline (96% height) and clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 3 of 10 [Source 2.3] ---
Target Filename: char_nadia_burgundy_shawl_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly left of the same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. She wears a rich deep-burgundy woven wool shawl with muted antique-gold fringe and subtle border trim draped gracefully over a modest dark charcoal-plum long-sleeved ankle-length dress, small antique gold drop earrings, low dark leather heels. Poised warm neutral half-smile. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 4 of 10 [Source 2.4] ---
Target Filename: char_tarek_teal_scrubs_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. He wears muted clinical teal hospital V-neck scrubs and matching scrub trousers over a soft slate-grey long-sleeve undershirt pushed up to mid-forearm, a simple dark lanyard around his neck with a blank-face plastic ID badge (no readable text or logo), and practical dark running shoes. Calm quiet observant neutral expression. Entire character centered, tall lean scale with feet at the bottom edge baseline (96% height) and empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 5 of 10 [Source 3.1] ---
Target Filename: char_farid_friday_wool_coat_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly left of the same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. He wears a tailored knee-length charcoal-brown wool overcoat over a cream collared shirt and muted amber-brown woven scarf, a classic grey tweed flat cap, pressed dark wool trousers, polished dark brown leather oxford shoes, with a neatly folded plain newspaper (no readable print) tucked under his left arm and a small antique brass pocket watch held in his right hand. Composed polite melancholic neutral expression. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 6 of 10 [Source 3.2] ---
Target Filename: char_saber_roaster_apron_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly left of the same 58-year-old Egyptian coffee roaster and spice merchant from Mansheya, Alexandria: rich warm brown skin, lively shrewd dark brown eyes with deep laugh creases, full neatly trimmed salt-and-pepper beard and moustache, balding crown with short grey hair at the sides, sturdy barrel-chested build, strong coffee-dusted hands. He wears a heavy dark espresso-brown canvas roaster apron with brass rivets and a brass coffee scoop tucked into the front pocket over a warm cream cotton shirt with sleeves rolled to the elbows, loose dark charcoal-brown trousers, worn brown leather loafers. Welcoming confident merchant neutral half-smile. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 7 of 10 [Source 3.3] ---
Target Filename: char_hoda_baker_dress_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 35-year-old Egyptian woman and neighborhood baker from Bahary, Alexandria: warm medium-olive skin, bright kind dark brown eyes, warm rounded cheeks, neatly wrapped everyday terracotta-apricot cotton hijab covering her hair and neck cleanly, warm sturdy approachable build, capable lightly flour-dusted hands. She wears a modest deep-teal long-sleeved cotton dress under a clean cream knee-length linen baker's apron lightly dusted with flour, practical dark flat shoes, carrying a small cloth-lined brass tray of golden baked sesame qaraqeesh biscuits comfortably at waist level. Friendly grounded neutral closed smile. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (16% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 8 of 10 [Source 3.4] ---
Target Filename: char_magdy_business_suit_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly left of the same 47-year-old Egyptian businessman and real-estate broker from Alexandria: light-medium olive skin, sharp composed dark eyes behind thin dark-metal rectangular glasses, neatly combed dark brown hair with subtle silver at the temples, thin neatly trimmed moustache, trim upright posture, tall-average height, well-kept hands. He wears a tailored stone-grey single-breasted business suit over a crisp off-white dress shirt and muted oxblood tie, polished dark brown leather dress shoes, carrying a slim plain dark-brown leather document portfolio tucked neatly under his left arm. Composed courteous professional neutral expression. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 9 of 10 [Source 4.1] ---
Target Filename: char_youssef_delivery_hoodie_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Full body standing three-quarter view facing slightly right of the same 19-year-old Egyptian young man from Alexandria: warm medium-brown skin, bright mischievous dark brown eyes, expressive youthful features, short tousled dark curly hair, lanky wiry teenage build, energetic slightly forward-leaning stance, nimble hands. He wears an unzipped lightweight muted seafoam-teal zip hoodie with warm mustard-ochre shoulder panels over a faded charcoal crew-neck tee, dark slim cotton joggers, worn dark-and-cream sneakers, and a weathered khaki canvas delivery satchel slung diagonally across his chest (no brand logos). Easygoing youthful neutral half-smile. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 10 of 10 [Source 4.2] ---
Target Filename: char_nour_apron_bust_warm_light.png
Canvas: Square `512x512`, transparent PNG (head-and-shoulders bust icon ONLY)
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel character portrait bust icon, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile UI, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Three-quarter head-and-shoulders portrait bust facing slightly right of a 26-year-old Egyptian café owner with light warm olive skin and an intentionally gender-flexible everyday look: calm observant dark brown eyes, gentle understated smile, soft wavy dark brown hair cut to a neat collar-length style with light natural volume, wearing a dark teal-brown canvas café apron with a tiny antique brass coffee-bean pin on the strap over a dark charcoal crew-neck shirt. Clean gently curved chest crop at the bottom edge, centered with 12% empty margin above the head, transparent background PNG with real alpha, no background, no frame, no border, no shadow, no checkerboard pattern, no white matte.

STOP AFTER RUN 2 (APPROVAL GATE): Do NOT proceed to Run 3 until Marwan and Marko approve all 11 Character Masters (Hosny from Run 1 + 10 Masters from Run 2):
  - Line up all 10 full-body cast masters side-by-side at target heights (Salma 162 cm, Nadia 166 cm, Hosny 172 cm, Tarek 179 cm, Karam 183 cm, etc.) over bg_cafe_floor_night.png.
  - Verify consistent gouache-and-ink line weight, skin-tone diversity, age authenticity, respectful everyday hijab on Hoda, zero readable text on props (Magdy portfolio, Farid newspaper, Tarek badge), and clean alpha on every master.
  - Reroll any weak master BEFORE running variants in Runs 3–5.
```

#### Run 2 Post-Run Checklist

- [ ] **Output count:** Exactly **10** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 10 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** Full 10-character cast height lineup verified over `bg_cafe_floor_night.png` — zero silhouette collisions, consistent gouache ink weight.
- [ ] **Gate-specific check:** Zero readable text on Tarek's ID badge, Farid's newspaper, or Magdy's portfolio; Hoda's hijab and Nour's gender-flexible bust approved.
- [ ] **Gate-specific check:** All 11 Character Masters approved and saved locally before starting Run 3.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

### Run 3 — Core Cast & PC Nour Primary / Outfit-Seed Variants (16 Images)

**Attach before sending:** `char_hosny_tram_uniform_standing_neutral.png`, `char_hosny_casual_cardigan_standing_neutral.png`, `char_salma_denim_campus_standing_neutral.png`, `char_karam_oilskin_vest_standing_neutral.png`, `char_nour_apron_bust_warm_light.png`

```text
=== GOOGLE FLOW AGENT RUN 3: CORE CAST & PC NOUR PRIMARY / OUTFIT-SEED VARIANTS ===
RUN GOAL: Generate all Depth-1 variants for Core Cast (Hosny, Salma, Karam) and PC Nour (medium and deep busts) using approved Run 1 & Run 2 reference PNGs attached before sending.
EXACT OUTPUT COUNT: 16 images (generate in exact order 1 to 16; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING:
  - char_hosny_tram_uniform_standing_neutral.png
  - char_hosny_casual_cardigan_standing_neutral.png
  - char_salma_denim_campus_standing_neutral.png
  - char_karam_oilskin_vest_standing_neutral.png
  - char_nour_apron_bust_warm_light.png

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 16 [Source 5.1] ---
Target Filename: char_hosny_tram_uniform_standing_nostalgic.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_tram_uniform_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same navy Raml tram uniform and peaked cap, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the expression: soft wistful nostalgic gaze, slightly lowered tired brows, quiet contemplative closed mouth, looking gently off to the side as if recalling 1993, holding his antique brass pocket watch. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 16 [Source 5.2] ---
Target Filename: char_hosny_tram_uniform_standing_proud.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_tram_uniform_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same navy Raml tram uniform and peaked cap, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change the expression and held prop: deeply moved proud warm smile, bright emotional eyes, chest gently lifted, holding a small gleaming antique brass miniature tram bell with a dark wooden handle in his hand instead of the pocket watch. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 3 of 16 [Source 5.3] ---
Target Filename: char_hosny_casual_cardigan_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_casual_cardigan_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same bare short grey hair, same worn olive knitted cardigan over cream collarless cotton shirt, dark trousers, worn brown shoes, same small glass of koshary tea, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the expression to a hearty joyful laughing smile with eyes crinkled warmly. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 4 of 16 [Source 5.4] ---
Target Filename: char_hosny_friday_white_vest_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_tram_uniform_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the outfit and expression: cap removed showing neatly combed short grey hair, wearing a crisp cream-white cotton buttoned vest over a pressed sky-blue collared shirt, neat dark trousers, clean brown leather shoes, hands relaxed. Warm festive grandfatherly smile, eyes crinkled with affection. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 5 of 16 [Source 6.2] ---
Target Filename: char_salma_denim_campus_standing_excited.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_denim_campus_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun with pencil, same oversized faded denim jacket over terracotta tee, dark wide-leg trousers, sneakers, spiral sketchbook, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change only the expression: wide sparkling caffeinated eyes, eager bright open smile, enthusiastic energy holding her sketchbook and pencil. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 6 of 16 [Source 6.3] ---
Target Filename: char_salma_denim_campus_standing_tired.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_denim_campus_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun with pencil, same oversized faded denim jacket over terracotta tee, dark wide-leg trousers, sneakers, spiral sketchbook, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Add thin round dark wire-frame glasses and change the expression to exhausted all-nighter fatigue: heavy drooping eyelids, slightly deeper under-eye shadows, wry tired half-smile. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 7 of 16 [Source 6.4] ---
Target Filename: char_salma_denim_campus_standing_guilty.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_denim_campus_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun with pencil, same oversized faded denim jacket over terracotta tee, dark wide-leg trousers, sneakers, spiral sketchbook, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change only the expression and hand posture: anxious downcast eyes, knit worried eyebrows, apologetic pressed lips, hugging her spiral sketchbook defensively close to her chest. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 8 of 16 [Source 7.1] ---
Target Filename: char_salma_casual_sweater_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_denim_campus_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose high messy bun with stray wisps, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change only the outfit: replace the denim jacket with a soft cozy oatmeal-cream knit crew-neck sweater with pushed-up sleeves, muted olive corduroy trousers, worn canvas sneakers, holding her small spiral sketchbook casually. Relaxed neutral soft smile. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 9 of 16 [Source 7.3] ---
Target Filename: char_salma_friday_olive_cardigan_standing_determined.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_denim_campus_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change the outfit and expression: smart-casual long olive-green knit cardigan over a soft cream blouse with a loosely draped cream-and-olive patterned pashmina shawl around her shoulders and neck, dark tailored trousers, neat leather flats, holding a neat plain cream-and-olive thesis folder firmly. Chin raised, steady resolved determined expression. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 10 of 16 [Source 8.1] ---
Target Filename: char_karam_oilskin_vest_standing_laugh.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_oilskin_vest_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same knit dock beanie, same weathered ochre oilskin vest over dark navy thermal henley, dark work trousers, harbor boots, coiled hemp rope, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change only the expression to a booming open-hearted laugh, eyes squeezed warmly in deep laugh crinkles, jovial warmth. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 11 of 16 [Source 8.2] ---
Target Filename: char_karam_oilskin_vest_standing_frustrated.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_oilskin_vest_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same knit dock beanie, same weathered ochre oilskin vest over dark navy thermal henley, dark work trousers, harbor boots, coiled hemp rope, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change only the expression to worried frustration: furrowed heavy brow, set jaw, tense expression thinking about his broken boat motor. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 12 of 16 [Source 8.3] ---
Target Filename: char_karam_oilskin_vest_standing_somber.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_oilskin_vest_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same knit dock beanie, same weathered ochre oilskin vest over dark navy thermal henley, dark work trousers, harbor boots, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change only the expression and prop: remove the rope coil, quiet somber lowered gaze carrying old memory of the 1992 storm, heavy heartfelt sincerity, hands resting quietly. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 13 of 16 [Source 8.4] ---
Target Filename: char_karam_casual_striped_shirt_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_oilskin_vest_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change the outfit and expression: knit beanie removed showing short wavy salt-and-pepper hair, replace the oilskin vest with a classic navy-and-cream horizontal striped heavy cotton fisherman's pullover, dark canvas trousers, worn leather work shoes, holding a steaming warm cream ceramic mug of Sahlab. Soft warm appreciative grin. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 14 of 16 [Source 9.1] ---
Target Filename: char_karam_friday_navy_pullover_standing_proud.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_oilskin_vest_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change the outfit and expression: knit beanie removed showing neatly combed short wavy salt-and-pepper hair, wearing a clean deep-navy ribbed wool fisherman's sweater over a crisp white collared shirt, clean dark trousers, polished brown boots, no rope. Triumphant chest-out proud smile celebrating his repaired boat. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 15 of 16 [Source 4.3] ---
Target Filename: char_nour_apron_bust_warm_medium.png
Canvas: Square `512x512`, transparent PNG
Reference: Attach file: char_nour_apron_bust_warm_light.png
Prompt: Warm hand-painted 2D visual-novel character portrait bust icon, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile UI, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same gender-flexible face, same neat collar-length wavy dark brown hair, same dark teal-brown canvas café apron with brass coffee-bean pin, same framing and gentle curved chest crop as the reference image. Change only the skin tone to medium warm golden-brown Egyptian skin. Calm observant dark brown eyes, gentle understated smile. Centered with 12% empty margin above the head, transparent background PNG with real alpha, no background, no frame, no border, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 16 of 16 [Source 4.4] ---
Target Filename: char_nour_apron_bust_warm_deep.png
Canvas: Square `512x512`, transparent PNG
Reference: Attach file: char_nour_apron_bust_warm_light.png
Prompt: Warm hand-painted 2D visual-novel character sprite portrait bust icon, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile UI, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same gender-flexible face, same neat collar-length wavy dark brown hair, same dark teal-brown canvas café apron with brass coffee-bean pin, same framing and gentle curved chest crop as the reference image. Change only the skin tone to rich warm deep-brown Egyptian skin. Calm observant dark brown eyes, gentle understated smile. Centered with 12% empty margin above the head, transparent background PNG with real alpha, no background, no frame, no border, no shadow, no checkerboard pattern, no white matte.

STOP AFTER RUN 3: Verify all 16 outputs before Run 4/Run 5. Pay special attention to the 4 outfit-seed outputs that Run 5 will attach as references:
  - char_hosny_friday_white_vest_standing_warm.png (#4)
  - char_salma_casual_sweater_standing_neutral.png (#8)
  - char_salma_friday_olive_cardigan_standing_determined.png (#9)
  - char_karam_friday_navy_pullover_standing_proud.png (#14)
Reroll any drifted outfit seed before using it as a Run 5 reference.
```

#### Run 3 Post-Run Checklist

- [ ] **Output count:** Exactly **16** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 16 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** All 4 Hosny variants match `char_hosny_tram_uniform_standing_neutral.png` (and #3 matches `char_hosny_casual_cardigan_standing_neutral.png`); brass tram bell reads clearly in #2.
- [ ] **Gate-specific check:** All 5 Salma variants keep freckles, messy bun, and petite height (17% top margin); wire-frame glasses look natural in #6; draped shoulder shawl in #9 matches spec.
- [ ] **Gate-specific check:** All 5 Karam variants keep tall broad-shouldered 183 cm scale (8% top margin); bare salt-and-pepper hair looks natural in #13 and #14.
- [ ] **Gate-specific check:** Nour busts (#15, #16) match #10 from Run 2 in framing, hair, and apron with only skin tone changed.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

### Run 4 — Main & Minor Cast Primary / Outfit-Seed Variants (20 Images)

**Attach before sending:** `char_nadia_burgundy_shawl_standing_neutral.png`, `char_tarek_teal_scrubs_standing_neutral.png`, `char_farid_friday_wool_coat_standing_neutral.png`, `char_saber_roaster_apron_standing_neutral.png`, `char_hoda_baker_dress_standing_neutral.png`, `char_magdy_business_suit_standing_neutral.png`, `char_youssef_delivery_hoodie_standing_neutral.png`

```text
=== GOOGLE FLOW AGENT RUN 4: MAIN & MINOR CAST PRIMARY / OUTFIT-SEED VARIANTS ===
RUN GOAL: Generate all Depth-1 variants for Main Cast (Nadia, Tarek, Farid) and all remaining Minor Cast variants (Saber, Hoda, Magdy, Youssef) using approved Run 2 Master PNGs attached before sending.
EXACT OUTPUT COUNT: 20 images (generate in exact order 1 to 20; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING:
  - char_nadia_burgundy_shawl_standing_neutral.png
  - char_tarek_teal_scrubs_standing_neutral.png
  - char_farid_friday_wool_coat_standing_neutral.png
  - char_saber_roaster_apron_standing_neutral.png
  - char_hoda_baker_dress_standing_neutral.png
  - char_magdy_business_suit_standing_neutral.png
  - char_youssef_delivery_hoodie_standing_neutral.png

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 20 [Source 9.3] ---
Target Filename: char_nadia_burgundy_shawl_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_nadia_burgundy_shawl_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same silver-streaked dark wavy hair, same deep-burgundy fringed shawl over dark charcoal-plum long dress, antique gold drop earrings, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. Change only the expression and add a small clear glass of steaming green mint tea held gracefully in one hand: radiant affectionate slightly teasing smile, warm sparkling eyes. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 20 [Source 9.4] ---
Target Filename: char_nadia_burgundy_shawl_standing_guarded.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_nadia_burgundy_shawl_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same silver-streaked dark wavy hair, same deep-burgundy fringed shawl over dark charcoal-plum long dress, antique gold drop earrings, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. Change only the expression and hand posture: chin angled slightly away, cool guarded narrowed eyes, closed firm lips, one hand drawing her burgundy shawl protectively closer at her shoulder. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 3 of 20 [Source 10.1] ---
Target Filename: char_nadia_burgundy_shawl_standing_wistful.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_nadia_burgundy_shawl_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same silver-streaked dark wavy hair, same deep-burgundy fringed shawl over dark charcoal-plum long dress, antique gold drop earrings, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. Change the expression and add a prop: soft faraway nostalgic gaze, tender melancholic half-smile, holding a vintage cream-and-teal audio cassette tape (blank paper label, no text) gently in her hand. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 4 of 20 [Source 10.2] ---
Target Filename: char_nadia_friday_blue_kaftan_standing_singing.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_nadia_burgundy_shawl_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same silver-streaked dark shoulder-length wavy hair, same antique gold drop earrings, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. Change the outfit and expression: replace the shawl and dress with a flowing midnight sapphire-teal Alexandrian kaftan with delicate antique-gold embroidery along the neckline and cuffs, low dark shoes; eyes gently half-closed in heartfelt song, serene slightly lifted chin, lips softly parted singing, one graceful hand resting lightly near her heart. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 5 of 20 [Source 10.4] ---
Target Filename: char_tarek_teal_scrubs_standing_tired.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_tarek_teal_scrubs_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same short neat dark hair and stubble, same muted clinical teal hospital scrubs over slate-grey pushed-up sleeves, blank ID lanyard, dark running shoes, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. Change only the expression and slight gesture: deeply exhausted after a 12-hour ER shift, heavy half-lidded eyes, slightly slumped shoulders, one hand lightly resting at the back of his neck. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 6 of 20 [Source 11.1] ---
Target Filename: char_tarek_teal_scrubs_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_tarek_teal_scrubs_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same short neat dark hair and stubble, same muted clinical teal hospital scrubs over slate-grey pushed-up sleeves, blank ID lanyard, dark running shoes, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. Change only the expression: quiet dry affectionate smile, eyes softened with genuine relief and warmth. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 7 of 20 [Source 11.2] ---
Target Filename: char_tarek_teal_scrubs_standing_solemn.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_tarek_teal_scrubs_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same short neat dark hair and stubble, same muted clinical teal hospital scrubs over slate-grey pushed-up sleeves, blank ID lanyard, dark running shoes, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. Change the expression and add a prop: earnest solemn compassionate gaze, gently offering a tiny antique brass spice-tin key on a faded teal thread in his right hand. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 8 of 20 [Source 11.3] ---
Target Filename: char_tarek_casual_bomber_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_tarek_teal_scrubs_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same short neat dark hair and stubble, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. Change only the outfit: remove hospital scrubs and lanyard, wearing an open dark olive-charcoal zip bomber jacket over a soft cream cotton henley tee, dark casual jeans, clean dark sneakers. Calm quiet relaxed neutral expression. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 9 of 20 [Source 12.1] ---
Target Filename: char_farid_friday_wool_coat_standing_guarded.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_farid_friday_wool_coat_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same tweed flat cap, same charcoal-brown wool overcoat over cream shirt and muted amber scarf, folded plain newspaper under left arm, brass pocket watch in right hand, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. Change only the expression: gentle polite apologetic closed smile, slight courteous bow of the head, quiet reserved boundary. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 10 of 20 [Source 12.2] ---
Target Filename: char_farid_friday_wool_coat_standing_moved.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_farid_friday_wool_coat_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same tweed flat cap, same charcoal-brown wool overcoat over cream shirt and muted amber scarf, folded plain newspaper under left arm, brass pocket watch in right hand, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. Change only the expression: quiet stunned recognition, eyes softly widened and glistening slightly as if hearing a 34-year-old melody, lips barely parted in gentle wonder. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 11 of 20 [Source 12.3] ---
Target Filename: char_farid_friday_wool_coat_standing_tearful_smile.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_farid_friday_wool_coat_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same tweed flat cap, same charcoal-brown wool overcoat over cream shirt and muted amber scarf, dark wool trousers, brown oxfords, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. Change the expression and held prop: replace the newspaper and pocket watch with an aged cream folded airmail letter held tenderly in his hand (no readable text); quiet glistening eyes filled with peace and forgiveness, deeply relieved gentle tearful smile. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 12 of 20 [Source 12.4] ---
Target Filename: char_farid_epilogue_linen_jacket_standing_neutral.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_farid_friday_wool_coat_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. Change only the outfit: flat cap removed showing neatly combed silver-white hair, replace the heavy wool coat and scarf with a lighter warm-sand linen blazer over an open-collar pale sky-blue shirt, neat charcoal trousers, polished brown leather oxford shoes, no newspaper. Peaceful composed neutral expression. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 13 of 20 [Source 13.2] ---
Target Filename: char_saber_roaster_apron_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_saber_roaster_apron_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full salt-and-pepper beard, same espresso canvas roaster apron with brass scoop over rolled-sleeve cream shirt, dark trousers, brown loafers, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 58-year-old Egyptian coffee roaster and spice merchant from Mansheya, Alexandria: rich warm brown skin, lively shrewd dark brown eyes with deep laugh creases, full neatly trimmed salt-and-pepper beard and moustache, balding crown with short grey hair at the sides, sturdy barrel-chested build, strong coffee-dusted hands. Change only the expression: broad hearty welcoming laugh, eyes crinkling generously as he remembers Grandma Soad. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 14 of 20 [Source 13.3] ---
Target Filename: char_saber_roaster_apron_standing_shrewd.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_saber_roaster_apron_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same full salt-and-pepper beard, same espresso canvas roaster apron with brass scoop over rolled-sleeve cream shirt, dark trousers, brown loafers, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 58-year-old Egyptian coffee roaster and spice merchant from Mansheya, Alexandria: rich warm brown skin, lively shrewd dark brown eyes with deep laugh creases, full neatly trimmed salt-and-pepper beard and moustache, balding crown with short grey hair at the sides, sturdy barrel-chested build, strong coffee-dusted hands. Change only the expression: playful shrewd merchant smirk, one eyebrow raised knowingly in good-humored market bargaining. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 15 of 20 [Source 13.4] ---
Target Filename: char_hoda_baker_dress_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hoda_baker_dress_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same neatly wrapped terracotta-apricot cotton hijab, same deep-teal modest long-sleeve dress under flour-dusted cream linen baker's apron, dark flat shoes, cloth-lined brass tray of golden qaraqeesh biscuits, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 35-year-old Egyptian woman and neighborhood baker from Bahary, Alexandria: warm medium-olive skin, bright kind dark brown eyes, warm rounded cheeks, neatly wrapped everyday terracotta-apricot cotton hijab covering her hair and neck cleanly, warm sturdy approachable build, capable lightly flour-dusted hands. Change only the expression: big warm sisterly smile, bright encouraging eyes, generous neighborhood warmth. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (16% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 16 of 20 [Source 14.1] ---
Target Filename: char_hoda_baker_dress_standing_knowing.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hoda_baker_dress_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same neatly wrapped terracotta-apricot cotton hijab, same deep-teal modest long-sleeve dress under flour-dusted cream linen baker's apron, dark flat shoes, cloth-lined brass tray of golden qaraqeesh biscuits, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 35-year-old Egyptian woman and neighborhood baker from Bahary, Alexandria: warm medium-olive skin, bright kind dark brown eyes, warm rounded cheeks, neatly wrapped everyday terracotta-apricot cotton hijab covering her hair and neck cleanly, warm sturdy approachable build, capable lightly flour-dusted hands. Change only the expression: gentle knowing raised eyebrow, soft conspiratorial smile as if giving a thoughtful Thursday reminder about Table 4. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (16% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 17 of 20 [Source 14.2] ---
Target Filename: char_magdy_business_suit_standing_polite_firm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_magdy_business_suit_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same rectangular dark-metal glasses, same tailored stone-grey suit over off-white shirt and muted oxblood tie, dark brown leather shoes, slim leather document portfolio, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 47-year-old Egyptian businessman and real-estate broker from Alexandria: light-medium olive skin, sharp composed dark eyes behind thin dark-metal rectangular glasses, neatly combed dark brown hair with subtle silver at the temples, thin neatly trimmed moustache, trim upright posture, tall-average height, well-kept hands. Change only the expression: serious, polite-yet-firm businesslike gaze, set straight mouth, professional deadline gravity. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 18 of 20 [Source 14.3] ---
Target Filename: char_magdy_business_suit_standing_respectful.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_magdy_business_suit_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same rectangular dark-metal glasses, same tailored stone-grey suit over off-white shirt and muted oxblood tie, dark brown leather shoes, slim leather document portfolio, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 47-year-old Egyptian businessman and real-estate broker from Alexandria: light-medium olive skin, sharp composed dark eyes behind thin dark-metal rectangular glasses, neatly combed dark brown hair with subtle silver at the temples, thin neatly trimmed moustache, trim upright posture, tall-average height, well-kept hands. Change only the expression: softened eyes behind glasses, genuine courteous respectful half-smile acknowledging Grandma Soad's legacy. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 19 of 20 [Source 14.4] ---
Target Filename: char_youssef_delivery_hoodie_standing_grin.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_youssef_delivery_hoodie_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same tousled dark curly hair, same unzipped seafoam-teal and mustard-accent zip hoodie over charcoal tee, dark joggers, sneakers, khaki canvas crossbody delivery satchel, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 19-year-old Egyptian young man from Alexandria: warm medium-brown skin, bright mischievous dark brown eyes, expressive youthful features, short tousled dark curly hair, lanky wiry teenage build, energetic slightly forward-leaning stance, nimble hands. Change the expression and add a small prop: big beaming mischievous grin, bright sparkling eyes, holding up a tiny plain vintage wooden trinket box proudly in one hand. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 20 of 20 [Source 15.1] ---
Target Filename: char_youssef_delivery_hoodie_standing_eager.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_youssef_delivery_hoodie_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same tousled dark curly hair, same unzipped seafoam-teal and mustard-accent zip hoodie over charcoal tee, dark joggers, sneakers, khaki canvas crossbody delivery satchel, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 19-year-old Egyptian young man from Alexandria: warm medium-brown skin, bright mischievous dark brown eyes, expressive youthful features, short tousled dark curly hair, lanky wiry teenage build, energetic slightly forward-leaning stance, nimble hands. Change only the expression: animated eager hopeful grin, eyebrows lifted enthusiastically as if asking for a glass of tea in trade. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (13% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

STOP AFTER RUN 4: Verify all 20 outputs (Saber, Hoda, Magdy, and Youssef are now 100% complete). Pay special attention to the 3 outfit-seed outputs that Run 5 will attach as references:
  - char_nadia_friday_blue_kaftan_standing_singing.png (#4)
  - char_tarek_casual_bomber_standing_neutral.png (#8)
  - char_farid_epilogue_linen_jacket_standing_neutral.png (#12)
Reroll any drifted outfit seed before using it as a Run 5 reference.
```

#### Run 4 Post-Run Checklist

- [ ] **Output count:** Exactly **20** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 20 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** Nadia's cassette tape (#3) has zero readable text; sapphire-teal kaftan (#4) reads as dignified Alexandrian stage wear.
- [ ] **Gate-specific check:** Tarek's brass key (#7) reads clearly; hospital lanyard is cleanly removed in #8.
- [ ] **Gate-specific check:** Farid's emotional arc (#9 guarded -> #10 moved -> #11 tearful smile with blank airmail letter) lands cleanly; cap-off silver hair (#12) matches moustache/goatee.
- [ ] **Gate-specific check:** Saber's shrewd smirk (#14) reads playful (not sleazy); Hoda's hijab/tray (#15–#16) match master; Magdy (#17–#18) stays courteous; Youssef's wooden trinket box (#19) reads clearly.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

### Run 5 — Secondary-Outfit Variants & Base Backgrounds (13 Images)

**Attach before sending:** `char_hosny_friday_white_vest_standing_warm.png`, `char_salma_casual_sweater_standing_neutral.png`, `char_salma_friday_olive_cardigan_standing_determined.png`, `char_karam_friday_navy_pullover_standing_proud.png`, `char_nadia_friday_blue_kaftan_standing_singing.png`, `char_tarek_casual_bomber_standing_neutral.png`, `char_farid_epilogue_linen_jacket_standing_neutral.png`, `bg_cafe_floor_night.png`

```text
=== GOOGLE FLOW AGENT RUN 5: SECONDARY-OUTFIT VARIANTS & BASE BACKGROUNDS ===
RUN GOAL: Complete all remaining 7 secondary-outfit character variants (finishing 56/56 characters) and generate 6 background plates (Café Day + 5 standalone base backgrounds) using approved references from Runs 1, 3, and 4.
EXACT OUTPUT COUNT: 13 images (generate in exact order 1 to 13; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING:
  - char_hosny_friday_white_vest_standing_warm.png
  - char_salma_casual_sweater_standing_neutral.png
  - char_salma_friday_olive_cardigan_standing_determined.png
  - char_karam_friday_navy_pullover_standing_proud.png
  - char_nadia_friday_blue_kaftan_standing_singing.png
  - char_tarek_casual_bomber_standing_neutral.png
  - char_farid_epilogue_linen_jacket_standing_neutral.png
  - bg_cafe_floor_night.png

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 13 [Source 6.1] ---
Target Filename: char_hosny_friday_white_vest_standing_nostalgic.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_hosny_friday_white_vest_standing_warm.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same neatly combed bare grey hair, same crisp cream-white cotton vest over sky-blue collared shirt, dark trousers, clean brown shoes, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands. Change only the expression to a quiet wistful nostalgic expression, soft contemplative gaze, closed mouth. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (12% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 2 of 13 [Source 7.2] ---
Target Filename: char_salma_casual_sweater_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_casual_sweater_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun, same soft oatmeal-cream knit sweater, olive corduroy trousers, sneakers, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change only the expression to a soft, unguarded, genuinely affectionate warm smile, relaxed shoulders, hands resting naturally without sketchbook. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 3 of 13 [Source 7.4] ---
Target Filename: char_salma_friday_olive_cardigan_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_salma_friday_olive_cardigan_standing_determined.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same loose messy bun, same long olive-green cardigan over cream blouse with draped cream-and-olive shoulder shawl, dark tailored trousers, leather flats, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands. Change only the expression to a radiant relieved warm smile, hands relaxed without folder. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (17% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 4 of 13 [Source 9.2] ---
Target Filename: char_karam_friday_navy_pullover_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_karam_friday_navy_pullover_standing_proud.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same neatly combed salt-and-pepper hair, same deep-navy ribbed wool pullover over crisp white collar, clean dark trousers, polished brown boots, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands. Change only the expression to a relaxed, gentle warm dawn smile. Entire character centered, feet at the bottom edge baseline (96% height), clean empty margin above the head (8% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 5 of 13 [Source 10.3] ---
Target Filename: char_nadia_friday_blue_kaftan_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_nadia_friday_blue_kaftan_standing_singing.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same silver-streaked dark wavy hair, same flowing midnight sapphire-teal embroidered Alexandrian kaftan, gold drop earrings, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands. Change only the expression to a radiant, warm, unguarded affectionate smile looking toward the viewer, hands relaxed naturally. Entire character centered, feet at the bottom edge baseline (96% height), generous empty margin above the head (15% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 6 of 13 [Source 11.4] ---
Target Filename: char_tarek_casual_bomber_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_tarek_casual_bomber_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same short neat dark hair and stubble, same open dark olive-charcoal zip bomber jacket over cream henley tee, dark jeans, sneakers, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands. Change only the expression: genuinely rested, unburdened warm smile, soft relieved eyes as if letting go of old guilt at dawn. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (9% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 7 of 13 [Source 13.1] ---
Target Filename: char_farid_epilogue_linen_jacket_standing_warm.png
Canvas: Portrait `1024x1536`, transparent PNG
Reference: Attach file: char_farid_epilogue_linen_jacket_standing_neutral.png
Prompt: Warm hand-painted 2D visual-novel character sprite, soft gouache and ink outlines, cozy Mediterranean night palette (deep teal, warm amber, muted cream), gentle storybook realism, clean readable silhouette for mobile, no photorealism, no anime chibi proportions, no text, no watermark, no logo. Same character, same face, same neatly combed silver hair, same warm-sand linen blazer over pale sky-blue open-collar shirt, charcoal trousers, brown oxfords, same full-body standing three-quarter pose, same canvas framing, same feet baseline as the reference image. The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands. Change only the expression: unburdened, radiant, gentle conversational warm smile, relaxed shoulders, open eyes shining with quiet joy. Entire character centered, feet at the bottom edge baseline (96% height), empty margin above the head (10% top margin), transparent background PNG with real alpha, no background, no floor, no shadow, no checkerboard pattern, no white matte.

--- IMAGE 8 of 13 [Source 15.2] ---
Target Filename: bg_cafe_floor_day.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: Attach file: bg_cafe_floor_night.png
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Exact same Alexandrian seaside ahwa cafe interior, same layout, same checkered terrazzo floor, same marble tables, same wooden counter, shelves, wall radio with crochet doily, hanging dusty oud, and right-side Table 4 by the arched harbor window as the reference image. Change only the lighting to peaceful late-autumn afternoon daylight: pendant lamps switched off, soft pale golden afternoon sunlight slanting diagonally through the open harbor window onto the marble tables and terrazzo tiles, bright blue-teal Mediterranean Sea and clear autumn sky outside the window. Clear unobstructed tiled floor space across the lower third (y 70%–100%) for character sprites, empty of people, no readable text.

--- IMAGE 9 of 13 [Source 15.3] ---
Target Filename: bg_market_day.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Shaded Mansheya market alley in Alexandria during warm late-afternoon daylight, facing the cozy open wooden storefront of a traditional Egyptian coffee roastery and spice shop: on the left, neat rolled burlap sacks filled with roasted dark coffee beans, green cardamom pods, and dried crimson hibiscus beside stacked wooden market crates; in the mid-ground, a vintage brass balance scale and warm hanging brass lanterns inside the timber doorway; on the right, weathered cream limestone arches, hanging bundles of fresh green mint, and striped canvas sun awnings filtering warm golden sunlight onto shaded cobblestones. Clear unobstructed shaded cobblestone foreground across the lower third (y 70%–100%) for character sprites, empty of shoppers or vendors, no price tags, no readable text.

--- IMAGE 10 of 13 [Source 15.4] ---
Target Filename: bg_kitchen_warm.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Intimate interior view of a traditional Alexandrian ahwa cafe brewing kitchen and preparation counter: on the left, dark walnut pantry shelves holding unlabeled glass jars of dark coffee, tea tins, dried crimson hibiscus, green cardamom, and fresh mint in a ceramic pitcher; in the center, a recessed brass-rimmed copper sand-pit coffee stove glowing warmly with soft amber embers set into faded teal-and-cream vintage ceramic backsplash tiles, with hammered copper kanaka coffee pots hanging on a brass rail above; on the right, a small wooden pass-through window with a drawn cream cotton curtain and neat stacks of faceted tea glasses. Calm, softly shaded uncluttered lower-center foreground (y 58%–100%) reserved for brewing minigame UI, empty of people, no readable labels or text.

--- IMAGE 11 of 13 [Source 16.1] ---
Target Filename: bg_corniche_day.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Wide view along the limestone Bahary and Anfoushi Corniche promenade in Alexandria during crisp golden-hour late-autumn afternoon: on the left, a low weathered limestone seawall, a curved vintage cast-iron streetlamp, an empty wooden seaside bench, and colorful weathered blue-and-cream wooden fishing feluccas moored in the harbor below; across the center, a wide open limestone walkway beside the breezy blue-teal Mediterranean Sea; on the right horizon, the stone breakwater and the distant Ras El-Tin lighthouse under soft autumn clouds and warm golden afternoon sun. Clear unobstructed promenade pavement across the lower third (y 66%–100%) for character sprites, no people, no cars, no readable signs.

--- IMAGE 12 of 13 [Source 16.3] ---
Target Filename: bg_tram_station_dusk.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Nostalgic Alexandria Raml Blue Tram station platform at golden-blue autumn dusk: on the left track, a classic vintage Alexandrian blue-and-cream double-car streetcar tram resting peacefully with warm glowing wooden-trimmed interior windows and overhead wires (no route numbers or readable signs); across the center, a wide weathered stone platform receding toward twilight trees and warm glowing balconies of old Alexandrian apartment buildings; on the right, a wrought-iron canopy pillar, an empty wooden slat waiting bench, and warm amber globe station lanterns against an apricot-gold sunset fading into blue-hour indigo sky. Clear unobstructed stone platform across the lower third (y 68%–100%) for character sprites, empty of passengers or drivers, no readable text.

--- IMAGE 13 of 13 [Source 16.4] ---
Target Filename: bg_flat_night.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Intimate cozy interior of an old Alexandrian second-floor apartment directly above a seaside cafe at 3 AM: on the left, a dark-wood vintage wardrobe with blank-faced sepia framed photos, a neatly folded embroidered quilt on a wrought-iron bed edge, and a woven burgundy-and-teal kilim rug on patterned floor tiles; in the center mid-ground, a tidy wooden writing desk lit by a warm shaded table lamp holding a closed leather journal and a decorative vintage teal-and-brass rectangular spice tin; on the right, tall louvered wooden Alexandrian balcony shutters slightly ajar with sheer lace curtains gently billowing in the sea breeze against a deep indigo-teal night sky. Clean uncluttered lower foreground (y 68%–100%) for UI modals and sprites, empty of people, no readable text.

STOP AFTER RUN 5: Verify all 13 outputs (all 56/56 character sprites & busts are now complete!). Pay special attention to the 2 base backgrounds that Run 6 will attach as references:
  - bg_corniche_day.png (#11)
  - bg_flat_night.png (#13)
Confirm zero people, zero readable text, and clear lower-third standing zones on all 6 backgrounds before Run 6.
```

#### Run 5 Post-Run Checklist

- [ ] **Output count:** Exactly **13** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 13 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** All 7 secondary-outfit character variants (#1–#7) match their attached outfit seeds with zero outfit/prop drift (56/56 characters complete).
- [ ] **Gate-specific check:** Composited Saber over `bg_market_day.png`, Hosny over `bg_cafe_floor_day.png`, and Hoda over `bg_kitchen_warm.png` at 1280×720 — clear lower-third standing zones.
- [ ] **Gate-specific check:** Raml Tram in `bg_tram_station_dusk.png` is blue-and-cream with zero route numbers; `bg_flat_night.png` shows the vintage teal-and-brass spice tin on the desk.
- [ ] **Gate-specific check:** `bg_corniche_day.png` and `bg_flat_night.png` approved as references for Run 6.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

### Run 6 — Time-Variant Backgrounds & All 9 Asset Icon Sheets (11 Images)

**Attach before sending:** `bg_corniche_day.png`, `bg_flat_night.png`

```text
=== GOOGLE FLOW AGENT RUN 6: TIME-VARIANT BACKGROUNDS & ALL 9 ASSET ICON SHEETS ===
RUN GOAL: Complete the final 2 time-variant backgrounds (finishing 9/9 BGs) using approved Run 5 base plates, and generate all 9 multi-icon transparent asset sheets (44 icons) to finish all 74 base Season 1 generations (109 usable assets).
EXACT OUTPUT COUNT: 11 images (generate in exact order 1 to 11; no extra images)
ATTACH THESE REFERENCE FILES BEFORE SENDING:
  - bg_corniche_day.png
  - bg_flat_night.png

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

ORDERED GENERATION LIST:

--- IMAGE 1 of 11 [Source 16.2] ---
Target Filename: bg_corniche_night.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: Attach file: bg_corniche_day.png
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Exact same Bahary and Anfoushi Corniche promenade, same seawall, curved cast-iron streetlamp, seaside bench, moored wooden fishing boats, and distant Ras El-Tin lighthouse as the reference image. Change only the lighting to peaceful Mediterranean night: deep indigo-teal night sky, warm amber glow from the curved streetlamps reflecting softly on the damp limestone promenade, dark rippling harbor water, and a gentle warm golden lighthouse beam sweeping from the distant Ras El-Tin lighthouse. Clear unobstructed promenade pavement across the lower third (y 66%–100%) for character sprites, no people, no cars, no readable text.

--- IMAGE 2 of 11 [Source 17.1] ---
Target Filename: bg_flat_dawn.png
Canvas: Landscape `1920x1080`, opaque PNG
Reference: Attach file: bg_flat_night.png
Prompt: Warm hand-painted 2D visual-novel background plate, soft gouache and ink outlines, cozy Mediterranean palette, gentle storybook realism, empty of people, no characters, no text, no signs with readable words, no watermark, no logo, wide 16:9 composition. Exact same cozy old Alexandrian second-floor apartment interior, same wooden desk with vintage teal-and-brass spice tin, wardrobe, kilim rug, and right-side louvered balcony shutters with lace curtains as the reference image. Change only the lighting to peaceful Alexandria dawn: desk lamp turned off, soft rose-gold and pale blue early sunrise light slanting gently through the ajar louvered shutters across the warm plaster walls and patterned floor tiles. Clean uncluttered lower foreground (y 68%–100%), empty of people, no readable text.

--- IMAGE 3 of 11 [Source 17.2] ---
Target Filename: sheet_drinks_01.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 4 Egyptian cafe drink icons arranged neatly in a clean 2x2 grid: top-left is a clear faceted Egyptian glass tumbler of deep amber-ruby koshary tea with gentle curling steam; top-right is a clear glass tumbler of golden-amber tea with vibrant fresh green mint sprigs tucked inside; bottom-left is a tall clear glass of jewel-deep crimson iced karkadeh hibiscus tea with glistening ice cubes; bottom-right is a small classic white-and-blue porcelain Turkish coffee fingan cup and saucer with rich dark coffee and thick golden foam.

--- IMAGE 4 of 11 [Source 17.3] ---
Target Filename: sheet_drinks_02.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 4 Egyptian cafe drink icons arranged neatly in a clean 2x2 grid: top-left is a classic clear glass mug of creamy caramel-beige tea with milk and soft steam; top-right is a medium warm ceramic cafe cup of frothy light-brown French milk coffee; bottom-left is a sturdy cream ceramic mug of thick ivory warm sahlab topped with cinnamon dust, crushed green pistachios, and raisins; bottom-right is an ornate antique brass-rimmed porcelain fingan of dark plain coffee beside two whole green cardamom pods resting on the saucer.

--- IMAGE 5 of 11 [Source 17.4] ---
Target Filename: sheet_ingredients_01.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 4 Egyptian cafe pantry ingredient icons arranged neatly in a clean 2x2 grid: top-left is a vintage painted teal-and-brass metal tea caddy slightly open showing dark loose black tea leaves (no text); top-right is a rustic twine-tied bundle of crisp fresh green Alexandrian mint sprigs; bottom-left is a small open cloth pouch spilling deep burgundy-crimson dried hibiscus petals; bottom-right is an old-fashioned clear glass milk bottle with a cork cap filled with fresh white milk.

--- IMAGE 6 of 11 [Source 18.1] ---
Target Filename: sheet_ingredients_02.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 4 Egyptian cafe pantry ingredient icons arranged neatly in a clean 2x2 grid: top-left is a folded plain brown kraft roastery bag tied with twine beside a tiny pile of roasted dark coffee beans; top-right is a clear glass pantry jar filled with creamy white sahlab powder, a cinnamon stick, and chopped nuts; bottom-left is a small hammered brass dish holding plump green cardamom pods; bottom-right is a small cloth-wrapped bundle of golden-baked Egyptian sesame qaraqeesh biscuits.

--- IMAGE 7 of 11 [Source 18.2] ---
Target Filename: sheet_clues_main.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 6 cozy mystery clue item icons arranged neatly in a clean 3 columns by 2 rows grid: row 1 left is a weathered round antique brass tram token with a tiny embossed streetcar silhouette; row 1 center is a salt-stained navy cloth-bound harbor logbook tied with frayed twine; row 1 right is a vintage cream-and-teal audio cassette tape with a blank aged paper label; row 2 left is a tiny ornate antique brass skeleton key on a faded teal thread loop; row 2 center is an aged cream vintage airmail envelope with faded red-and-blue border stripes and a gently broken wax seal; row 2 right is a vintage ornate teal-and-brass rectangular spice tin with a tiny front keyhole.

--- IMAGE 8 of 11 [Source 18.3] ---
Target Filename: sheet_props_gifts.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 6 cozy cafe story and loot item icons arranged neatly in a clean 3 columns by 2 rows grid: row 1 left is a small gleaming miniature brass tram bell with a dark wood handle; row 1 center is a tarnished classic silver vintage coin; row 1 right is a small slatted wooden market crate bound with hemp rope and a peeking burlap corner; row 2 left is a worn painted tin cafe coaster with a subtle Mediterranean geometric tile motif; row 2 center is a soft vintage gouache postcard showing a seaside lighthouse at twilight; row 2 right is a simple clear glass of chilled water with two ice cubes.

--- IMAGE 9 of 11 [Source 18.4] ---
Target Filename: sheet_achievements_01.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 6 circular antique-brass and deep-teal enamel achievement medallion badges arranged neatly in a clean 3 columns by 2 rows grid, each with a simple bold golden emblem in the center: row 1 left shows a steaming tea glass; row 1 center shows a neat coin purse and brass key; row 1 right shows a copper coffee kanaka with rising foam; row 2 left shows a vintage brass balance scale; row 2 center shows two clinking tea glasses; row 2 right shows a small round cafe table beneath a warm pendant lamp.

--- IMAGE 10 of 11 [Source 19.1] ---
Target Filename: sheet_achievements_02.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 6 circular antique-brass and deep-teal enamel achievement medallion badges arranged neatly in a clean 3 columns by 2 rows grid, each with a simple bold golden emblem in the center: row 1 left shows a miniature tram bell; row 1 center shows an architectural drafting compass inside an arched window; row 1 right shows a wooden fishing boat cresting a gentle wave; row 2 left shows a classic wooden oud instrument; row 2 center shows an antique brass key beneath a warm lantern; row 2 right shows a seaside lighthouse beaming golden light over dark waves.

--- IMAGE 11 of 11 [Source 19.2] ---
Target Filename: sheet_minigame_kanaka.png
Canvas: Square `1024x1024`, transparent PNG
Reference: None (generate from text prompt alone)
Prompt: Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark, no logo. Exactly 4 Egyptian coffee brewing minigame prop sprites arranged neatly in a clean 2x2 grid: top-left is a hammered copper Egyptian kanaka long-handled coffee pot viewed slightly from above-front; top-right is a circular brass-rimmed hot sand-pit ramla bed glowing softly with warm amber embers underneath; bottom-left is a rich golden-brown frothy rising coffee foam crown swirl; bottom-right is a tidy horizontal trio of three small brass coffee spoons showing empty, half-full of white sugar, and heaped with white sugar.

FINAL SIGN-OFF AFTER RUN 6:
  - Verify bg_corniche_night.png (#1) matches bg_corniche_day.png layout (Ras El-Tin lighthouse consistent) and bg_flat_dawn.png (#2) matches bg_flat_night.png layout.
  - Verify all 9 icon sheets (#3–#11) have real transparent alpha, zero grid lines, zero text/labels/numbers, and generous empty spacing for vn-tools slicing.
  - Slice all 9 sheets via vn-tools, verify all 109 assets (56 chars + 9 BGs + 44 icons), run automated 128x128 circular portrait crops from the 10 cast masters, and log final Season 1 Flow credit burn.
```

#### Run 6 Post-Run Checklist

- [ ] **Output count:** Exactly **11** images generated (zero extra or missing outputs).
- [ ] **Filename & order mapping:** All 11 files downloaded in output order and renamed to their exact target filenames.
- [ ] **Alpha check:** All `char_*.png` and `sheet_*.png` files verified as real RGBA transparent PNGs over `#000000` and `#FFFFFF` (zero checkerboard, zero white matte, zero halo); all `bg_*.png` files verified as opaque 16:9 PNGs.
- [ ] **Identity check:** Every variant matches its attached/referenced master in face, age, skin tone, hair, build, and gouache-and-ink line weight.
- [ ] **Baseline & framing check:** Full-body sprites align to 96% feet baseline and specified top head margin; backgrounds keep the lower third unobstructed; icon sheets have clean transparent spacing.
- [ ] **Gate-specific check:** `bg_corniche_night.png` matches `bg_corniche_day.png` layout; `bg_flat_dawn.png` matches `bg_flat_night.png` layout (9/9 BGs complete).
- [ ] **Gate-specific check:** All 9 icon sheets (`1024x1024`, transparent PNG) have clean whitespace separation between every cell (2×2 or 3×2), zero grid lines, zero drop shadows, and zero readable text (especially on `sheet_clues_main.png`).
- [ ] **Gate-specific check:** Sliced all 9 sheets via `vn-tools` — confirmed all 109 Season 1 assets exist with exact target filenames and logged total Flow credits consumed across Runs 1–6.
- [ ] **Credits consumed:** `_____` Flow credits logged (cumulative total: `_____`).
- [ ] **Reroll list:** List only failed filenames below (regenerate individually using Section 5 with the approved reference attached): `None / [list filenames]`.

## 4. Complete 74-Generation Manifest Table

### Per-Run Reconciliation

| Run | Description | Images | Character Gens | BG Gens | Icon Sheet Gens | Usable Assets Yielded | Gate |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **Run 1** | Hosny Sample Gate (HARD STOP) | **4** | 3 | 1 | 0 | 4 | HARD STOP — SAMPLE GATE |
| **Run 2** | Remaining Character Masters (Cast Lock Gate) | **10** | 10 | 0 | 0 | 10 | APPROVAL GATE — ALL 11 CHARACTER MASTERS LOCKED |
| **Run 3** | Core Cast & PC Nour Primary / Outfit-Seed Variants | **16** | 16 | 0 | 0 | 16 | APPROVAL GATE — CORE CAST & OUTFIT SEEDS |
| **Run 4** | Main & Minor Cast Primary / Outfit-Seed Variants | **20** | 20 | 0 | 0 | 20 | APPROVAL GATE — MAIN & MINOR CAST + OUTFIT SEEDS |
| **Run 5** | Secondary-Outfit Variants & Base Backgrounds | **13** | 7 | 6 | 0 | 13 | APPROVAL GATE — ALL 56 CHARACTERS COMPLETE + BASE BACKGROUNDS |
| **Run 6** | Time-Variant Backgrounds & All 9 Asset Icon Sheets | **11** | 0 | 2 | 9 | 46 | FINAL PACK SIGN-OFF — 74/74 BASE GENERATIONS COMPLETE |
| **TOTAL** | **All 6 Runs (Season 1 Base Pack)** | **74** | **56** | **9** | **9** | **109** | **Reconciles to 74 / 109** |

*(Note: Using the Run 1a + Run 1b fallback splits Run 1 into 2 + 2 = 4 images; grand total remains 74.)*

### Item-by-Item Manifest (All 74 Generations)

| # | Source ID | Run | Pos | Target Filename | Canvas | Reference Source |
| :---: | :---: | :---: | :---: | :--- | :--- | :--- |
| 1 | 1.1 | Run 1 | 1 | `char_hosny_tram_uniform_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 2 | 1.2 | Run 1 | 2 | `char_hosny_tram_uniform_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Output #1 in Run 1 (`char_hosny_tram_uniform_standing_neutral.png`) *(or Attach in Run 1b)* |
| 3 | 1.3 | Run 1 | 3 | `char_hosny_casual_cardigan_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | Output #1 in Run 1 (`char_hosny_tram_uniform_standing_neutral.png`) *(or Attach in Run 1b)* |
| 4 | 1.4 | Run 1 | 4 | `bg_cafe_floor_night.png` | Landscape `1920x1080`, opaque PNG | None |
| 5 | 2.1 | Run 2 | 1 | `char_salma_denim_campus_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 6 | 2.2 | Run 2 | 2 | `char_karam_oilskin_vest_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 7 | 2.3 | Run 2 | 3 | `char_nadia_burgundy_shawl_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 8 | 2.4 | Run 2 | 4 | `char_tarek_teal_scrubs_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 9 | 3.1 | Run 2 | 5 | `char_farid_friday_wool_coat_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 10 | 3.2 | Run 2 | 6 | `char_saber_roaster_apron_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 11 | 3.3 | Run 2 | 7 | `char_hoda_baker_dress_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 12 | 3.4 | Run 2 | 8 | `char_magdy_business_suit_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 13 | 4.1 | Run 2 | 9 | `char_youssef_delivery_hoodie_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | None |
| 14 | 4.2 | Run 2 | 10 | `char_nour_apron_bust_warm_light.png` | Square `512x512`, transparent PNG (head-and-shoulders bust icon ONLY) | None |
| 15 | 5.1 | Run 3 | 1 | `char_hosny_tram_uniform_standing_nostalgic.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hosny_tram_uniform_standing_neutral.png` |
| 16 | 5.2 | Run 3 | 2 | `char_hosny_tram_uniform_standing_proud.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hosny_tram_uniform_standing_neutral.png` |
| 17 | 5.3 | Run 3 | 3 | `char_hosny_casual_cardigan_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hosny_casual_cardigan_standing_neutral.png` |
| 18 | 5.4 | Run 3 | 4 | `char_hosny_friday_white_vest_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hosny_tram_uniform_standing_neutral.png` |
| 19 | 6.2 | Run 3 | 5 | `char_salma_denim_campus_standing_excited.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_denim_campus_standing_neutral.png` |
| 20 | 6.3 | Run 3 | 6 | `char_salma_denim_campus_standing_tired.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_denim_campus_standing_neutral.png` |
| 21 | 6.4 | Run 3 | 7 | `char_salma_denim_campus_standing_guilty.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_denim_campus_standing_neutral.png` |
| 22 | 7.1 | Run 3 | 8 | `char_salma_casual_sweater_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_denim_campus_standing_neutral.png` |
| 23 | 7.3 | Run 3 | 9 | `char_salma_friday_olive_cardigan_standing_determined.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_denim_campus_standing_neutral.png` |
| 24 | 8.1 | Run 3 | 10 | `char_karam_oilskin_vest_standing_laugh.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_oilskin_vest_standing_neutral.png` |
| 25 | 8.2 | Run 3 | 11 | `char_karam_oilskin_vest_standing_frustrated.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_oilskin_vest_standing_neutral.png` |
| 26 | 8.3 | Run 3 | 12 | `char_karam_oilskin_vest_standing_somber.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_oilskin_vest_standing_neutral.png` |
| 27 | 8.4 | Run 3 | 13 | `char_karam_casual_striped_shirt_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_oilskin_vest_standing_neutral.png` |
| 28 | 9.1 | Run 3 | 14 | `char_karam_friday_navy_pullover_standing_proud.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_oilskin_vest_standing_neutral.png` |
| 29 | 4.3 | Run 3 | 15 | `char_nour_apron_bust_warm_medium.png` | Square `512x512`, transparent PNG | Attach `char_nour_apron_bust_warm_light.png` |
| 30 | 4.4 | Run 3 | 16 | `char_nour_apron_bust_warm_deep.png` | Square `512x512`, transparent PNG | Attach `char_nour_apron_bust_warm_light.png` |
| 31 | 9.3 | Run 4 | 1 | `char_nadia_burgundy_shawl_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_nadia_burgundy_shawl_standing_neutral.png` |
| 32 | 9.4 | Run 4 | 2 | `char_nadia_burgundy_shawl_standing_guarded.png` | Portrait `1024x1536`, transparent PNG | Attach `char_nadia_burgundy_shawl_standing_neutral.png` |
| 33 | 10.1 | Run 4 | 3 | `char_nadia_burgundy_shawl_standing_wistful.png` | Portrait `1024x1536`, transparent PNG | Attach `char_nadia_burgundy_shawl_standing_neutral.png` |
| 34 | 10.2 | Run 4 | 4 | `char_nadia_friday_blue_kaftan_standing_singing.png` | Portrait `1024x1536`, transparent PNG | Attach `char_nadia_burgundy_shawl_standing_neutral.png` |
| 35 | 10.4 | Run 4 | 5 | `char_tarek_teal_scrubs_standing_tired.png` | Portrait `1024x1536`, transparent PNG | Attach `char_tarek_teal_scrubs_standing_neutral.png` |
| 36 | 11.1 | Run 4 | 6 | `char_tarek_teal_scrubs_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_tarek_teal_scrubs_standing_neutral.png` |
| 37 | 11.2 | Run 4 | 7 | `char_tarek_teal_scrubs_standing_solemn.png` | Portrait `1024x1536`, transparent PNG | Attach `char_tarek_teal_scrubs_standing_neutral.png` |
| 38 | 11.3 | Run 4 | 8 | `char_tarek_casual_bomber_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | Attach `char_tarek_teal_scrubs_standing_neutral.png` |
| 39 | 12.1 | Run 4 | 9 | `char_farid_friday_wool_coat_standing_guarded.png` | Portrait `1024x1536`, transparent PNG | Attach `char_farid_friday_wool_coat_standing_neutral.png` |
| 40 | 12.2 | Run 4 | 10 | `char_farid_friday_wool_coat_standing_moved.png` | Portrait `1024x1536`, transparent PNG | Attach `char_farid_friday_wool_coat_standing_neutral.png` |
| 41 | 12.3 | Run 4 | 11 | `char_farid_friday_wool_coat_standing_tearful_smile.png` | Portrait `1024x1536`, transparent PNG | Attach `char_farid_friday_wool_coat_standing_neutral.png` |
| 42 | 12.4 | Run 4 | 12 | `char_farid_epilogue_linen_jacket_standing_neutral.png` | Portrait `1024x1536`, transparent PNG | Attach `char_farid_friday_wool_coat_standing_neutral.png` |
| 43 | 13.2 | Run 4 | 13 | `char_saber_roaster_apron_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_saber_roaster_apron_standing_neutral.png` |
| 44 | 13.3 | Run 4 | 14 | `char_saber_roaster_apron_standing_shrewd.png` | Portrait `1024x1536`, transparent PNG | Attach `char_saber_roaster_apron_standing_neutral.png` |
| 45 | 13.4 | Run 4 | 15 | `char_hoda_baker_dress_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hoda_baker_dress_standing_neutral.png` |
| 46 | 14.1 | Run 4 | 16 | `char_hoda_baker_dress_standing_knowing.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hoda_baker_dress_standing_neutral.png` |
| 47 | 14.2 | Run 4 | 17 | `char_magdy_business_suit_standing_polite_firm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_magdy_business_suit_standing_neutral.png` |
| 48 | 14.3 | Run 4 | 18 | `char_magdy_business_suit_standing_respectful.png` | Portrait `1024x1536`, transparent PNG | Attach `char_magdy_business_suit_standing_neutral.png` |
| 49 | 14.4 | Run 4 | 19 | `char_youssef_delivery_hoodie_standing_grin.png` | Portrait `1024x1536`, transparent PNG | Attach `char_youssef_delivery_hoodie_standing_neutral.png` |
| 50 | 15.1 | Run 4 | 20 | `char_youssef_delivery_hoodie_standing_eager.png` | Portrait `1024x1536`, transparent PNG | Attach `char_youssef_delivery_hoodie_standing_neutral.png` |
| 51 | 6.1 | Run 5 | 1 | `char_hosny_friday_white_vest_standing_nostalgic.png` | Portrait `1024x1536`, transparent PNG | Attach `char_hosny_friday_white_vest_standing_warm.png` |
| 52 | 7.2 | Run 5 | 2 | `char_salma_casual_sweater_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_casual_sweater_standing_neutral.png` |
| 53 | 7.4 | Run 5 | 3 | `char_salma_friday_olive_cardigan_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_salma_friday_olive_cardigan_standing_determined.png` |
| 54 | 9.2 | Run 5 | 4 | `char_karam_friday_navy_pullover_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_karam_friday_navy_pullover_standing_proud.png` |
| 55 | 10.3 | Run 5 | 5 | `char_nadia_friday_blue_kaftan_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_nadia_friday_blue_kaftan_standing_singing.png` |
| 56 | 11.4 | Run 5 | 6 | `char_tarek_casual_bomber_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_tarek_casual_bomber_standing_neutral.png` |
| 57 | 13.1 | Run 5 | 7 | `char_farid_epilogue_linen_jacket_standing_warm.png` | Portrait `1024x1536`, transparent PNG | Attach `char_farid_epilogue_linen_jacket_standing_neutral.png` |
| 58 | 15.2 | Run 5 | 8 | `bg_cafe_floor_day.png` | Landscape `1920x1080`, opaque PNG | Attach `bg_cafe_floor_night.png` |
| 59 | 15.3 | Run 5 | 9 | `bg_market_day.png` | Landscape `1920x1080`, opaque PNG | None |
| 60 | 15.4 | Run 5 | 10 | `bg_kitchen_warm.png` | Landscape `1920x1080`, opaque PNG | None |
| 61 | 16.1 | Run 5 | 11 | `bg_corniche_day.png` | Landscape `1920x1080`, opaque PNG | None |
| 62 | 16.3 | Run 5 | 12 | `bg_tram_station_dusk.png` | Landscape `1920x1080`, opaque PNG | None |
| 63 | 16.4 | Run 5 | 13 | `bg_flat_night.png` | Landscape `1920x1080`, opaque PNG | None |
| 64 | 16.2 | Run 6 | 1 | `bg_corniche_night.png` | Landscape `1920x1080`, opaque PNG | Attach `bg_corniche_day.png` |
| 65 | 17.1 | Run 6 | 2 | `bg_flat_dawn.png` | Landscape `1920x1080`, opaque PNG | Attach `bg_flat_night.png` |
| 66 | 17.2 | Run 6 | 3 | `sheet_drinks_01.png` | Square `1024x1024`, transparent PNG | None |
| 67 | 17.3 | Run 6 | 4 | `sheet_drinks_02.png` | Square `1024x1024`, transparent PNG | None |
| 68 | 17.4 | Run 6 | 5 | `sheet_ingredients_01.png` | Square `1024x1024`, transparent PNG | None |
| 69 | 18.1 | Run 6 | 6 | `sheet_ingredients_02.png` | Square `1024x1024`, transparent PNG | None |
| 70 | 18.2 | Run 6 | 7 | `sheet_clues_main.png` | Square `1024x1024`, transparent PNG | None |
| 71 | 18.3 | Run 6 | 8 | `sheet_props_gifts.png` | Square `1024x1024`, transparent PNG | None |
| 72 | 18.4 | Run 6 | 9 | `sheet_achievements_01.png` | Square `1024x1024`, transparent PNG | None |
| 73 | 19.1 | Run 6 | 10 | `sheet_achievements_02.png` | Square `1024x1024`, transparent PNG | None |
| 74 | 19.2 | Run 6 | 11 | `sheet_minigame_kanaka.png` | Square `1024x1024`, transparent PNG | None |

## 5. Single-Image Reroll Instruction Template

Use this template to regenerate **one failed image** without redoing its entire run. Attach ONLY the single approved reference PNG listed in the Manifest Table (or none for a standalone Master/BG/Sheet), copy the exact original prompt from Section 3, and state the specific defect to fix.

```text
=== GOOGLE FLOW AGENT — SINGLE-IMAGE REROLL ===
EXACT OUTPUT COUNT: 1 image only (no extra variations)
ATTACH REFERENCE FILE BEFORE SENDING: [exact_reference_filename.png — or 'None' if Master/BG/Icon Sheet]

REROLL FIX TARGET (WHAT FAILED ON PREVIOUS ATTEMPT):
- Fix: [e.g., remove dark-edge halo / restore real transparent alpha / lock feet baseline to 96% height / fix facial identity drift vs. attached reference / remove accidental text on prop]
- Keep everything else strictly faithful to the attached reference and prompt below.

GLOBAL RULES (MANDATORY — APPLY TO EVERY IMAGE IN THIS RUN):
1. Exact Count & Order: Generate ONLY the exact number of images listed below, in the exact numbered order. Do NOT generate extra variations, bonus images, or skipped outputs.
2. One Subject Per Character Image: Every character sprite and portrait bust (char_*.png) MUST contain strictly ONE character per image. NO collages, NO expression sheets, NO turnaround grids, NO split panels.
3. Icon Sheets Format: Asset icon sheets (sheet_*.png) MUST keep their specified 2x2 (4 icons) or 3x2 (6 icons) grid layout with generous empty transparent spacing between isolated items, no overlapping edges, and no drawn grid lines.
4. Real Alpha Transparency: Every character sprite, PC bust, and icon sheet MUST be output as a transparent PNG with real 8-bit alpha (RGBA) — NO background, NO floor, NO drop shadow, NO white matte, NO baked checkerboard pattern. Background plates (bg_*.png) are opaque 16:9 PNGs.
5. Exact Canvas Sizes (Do Not Downscale Masters):
   - Full-body character sprites: Portrait 1024x1536, transparent PNG.
   - PC Nour portrait busts: Square 512x512, transparent PNG.
   - Background plates: Landscape 1920x1080, opaque PNG (wide 16:9).
   - Asset icon sheets: Square 1024x1024, transparent PNG.
6. Framing & Baseline Lock: All full-body character sprites MUST be centered with feet resting on the bottom-edge baseline (96% height) and the exact top head margin stated in each prompt. Background plates MUST keep the lower third unobstructed for character sprites.
7. Verbatim Style & Identity Locks: Follow each prompt's prepended Style Lock and Identity Lock verbatim. Do NOT drift facial structure, age, skin tone, hair, build, or gouache-and-ink line weight away from the referenced master.
8. Strict Negative Constraints: No text, no readable words or signs, no numbers, no labels, no watermark, no logo, no photorealism, no anime chibi proportions.
9. Reference Binding: Use ONLY the exact reference image specified for each item (either an attached file or the named earlier output in this run). If Reference is "None", generate from text alone.

--- IMAGE 1 of 1 [Source X.Y] ---
Target Filename: [exact_target_filename.png]
Canvas: [Portrait 1024x1536, transparent PNG | Square 512x512, transparent PNG | Landscape 1920x1080, opaque PNG | Square 1024x1024, transparent PNG]
Reference: [Attach file: exact_reference_filename.png | None]
Prompt: [Paste the COMPLETE verbatim prompt from Section 3 — do NOT abbreviate]
```
