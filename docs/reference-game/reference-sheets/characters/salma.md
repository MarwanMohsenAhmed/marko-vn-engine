# Character Reference Sheet — سلمى (Salma)

- **Character ID:** `salma`
- **Tier:** Core Tier (3 Outfits, 8 Total Sprites)
- **Age / Role:** 23 — Insomniac Architecture senior at Alexandria University (heritage café thesis)
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), hair bun crown at `y ≈ 260` (~79.4% canvas height; 162 cm petite height)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 23-year-old Egyptian woman from Alexandria: light-medium warm olive skin, expressive large dark brown eyes with faint all-nighter shadows underneath, thick natural dark eyebrows, subtle freckles across the nose bridge, dark brown wavy hair tied up in a loose high messy bun with stray wisps framing her face, petite slim build, expressive slender hands.

*(Note: Subtle freckles and exact olive skin tone are `[PROPOSAL]` fills for `characters.md`.)*

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Light-Medium Warm Olive | `#D4A784` | Face, neck, hands |
| Skin Shadow | Warm Rose Umber | `#AA7A5C` | Under-eye shadows, neck crease |
| Hair | Deep Espresso Brown | `#2F221C` | Loose high bun + framing wisps |
| Primary Outfit | Faded Denim Slate | `#46617A` | Oversized campus denim jacket |
| Primary Accent | Warm Terracotta | `#B85A3A` | Cotton tee under denim jacket |
| Secondary Outfit | Oatmeal Knit Cream | `#DDD3C0` | Cozy all-nighter/Corniche sweater |
| Tertiary Outfit | Heritage Olive Green | `#566549` | Friday long cardigan |
| Accessory Accent | Charcoal Drafting Black | `#2B2E33` | Drafting tube, spiral sketchbook, thin wire glasses |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `162 cm` — petite, shortest adult woman in the cast (visibly shorter than Hosny, Tarek, Karam, Farid).
- **Build:** Slim, energetic slightly forward-leaning posture, carrying bulky architecture gear that gives her a recognizable wide-prop silhouette.
- **Silhouette Anchor:** High loose messy bun (with a wooden pencil tucked into it) + black drafting tube or sketchbook clutched to her chest.

---

## 4. Outfits (3 — Core Tier)

1. **`denim_campus` (Primary — Night 1 Thesis Crunch, Q2 Floor Measurements, Day 9 Confession):**
   - Oversized faded denim jacket with rolled sleeves over a warm terracotta cotton crew-neck tee, dark charcoal wide-leg cotton trousers, worn canvas sneakers, holding a spiral sketchbook and pencil (or black drafting tube slung on back).
2. **`casual_sweater` (Secondary — Corniche Daytime Walks, Relaxed Café Nights, Gentle Romance):**
   - Soft oatmeal-cream knit crew-neck sweater with pushed-up sleeves, muted olive corduroy trousers, canvas sneakers, hair still in loose messy bun.
3. **`friday_olive_cardigan` (Tertiary — Day 17 Preservation Committee Stand Q4, Day 18 Nadia Night, Epilogue):**
   - Smart-casual long olive-green knit cardigan over a soft cream blouse, loosely draped cream-and-olive patterned pashmina shawl around her shoulders/neck `[PROPOSAL]`, dark tailored trousers, neat leather flats.

---

## 5. Story-Needed Expressions (6 States across 8 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Night 1 entrance (`vs_d1_night_salma`), daytime Corniche sketching | Alert, slightly curious closed smile, eyes bright |
| `excited` | Night 1 Mazbout coffee boost, Day 6 discovering Soad's 1991 floorplan | Wide sparkling eyes, open eager smile, animated hand gesture holding pencil |
| `tired` | Tuesday all-nighters, ordering French Coffee | Wearing thin round wire-frame glasses, heavy drooping eyelids, slight wry half-smile |
| `guilty` | Day 9 confession (*her father's firm is behind Magdy's buyout*) | Downcast anxious eyes, knit brows, hands clasped defensively around sketchbook |
| `warm` | Relaxed café nights, optional gentle romance beats, Dawn Epilogue | Soft unguarded affectionate smile, relaxed shoulders |
| `determined` | Day 17 Q4 «تراث بحري» filing the heritage listing against her father's deal | Chin raised, steady resolved gaze, holding thesis folder firmly |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly left (`~15°`), light energetic stance.
- **Props (Baked per Variant):**
  - `sketchbook_pencil` — Brown-covered spiral sketchbook & wooden pencil (`denim_campus_neutral`, `_excited`, `_guilty`, `casual_sweater_neutral`).
  - `glasses_tired` — Thin round wire-frame glasses (`denim_campus_tired`).
  - `thesis_folder` — Neat cream/olive heritage report folder (`friday_olive_cardigan_determined`).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_salma_denim_campus_standing_neutral.png` (framing face + messy bun silhouette) for Corniche Day-Prep map markers and Trust UI.

---

## 8. Do / Don't List

- **DO** keep her styling authentically Egyptian university-student casual (Alexandria University Fine Arts / Architecture vibe — practical, layered, lived-in).
- **DO** keep her petite scale consistent relative to the rest of the cast.
- **DON'T** exaggerate anime eye size or turn her into a manic-pixie caricature.
- **DON'T** put readable text or real logos on her sketchbook, folder, or denim jacket.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `salma.denim_campus.standing.neutral` | `char_salma_denim_campus_standing_neutral.png` *(Master)* | Batch 2 |
| 2 | `salma.denim_campus.standing.excited` | `char_salma_denim_campus_standing_excited.png` | Batch 6 |
| 3 | `salma.denim_campus.standing.tired` | `char_salma_denim_campus_standing_tired.png` | Batch 6 |
| 4 | `salma.denim_campus.standing.guilty` | `char_salma_denim_campus_standing_guilty.png` | Batch 6 |
| 5 | `salma.casual_sweater.standing.neutral` | `char_salma_casual_sweater_standing_neutral.png` | Batch 7 |
| 6 | `salma.casual_sweater.standing.warm` | `char_salma_casual_sweater_standing_warm.png` | Batch 7 |
| 7 | `salma.friday_olive_cardigan.standing.determined` | `char_salma_friday_olive_cardigan_standing_determined.png` | Batch 7 |
| 8 | `salma.friday_olive_cardigan.standing.warm` | `char_salma_friday_olive_cardigan_standing_warm.png` | Batch 7 |
