# Character Reference Sheet — الأستاذ فريد (Ostaz Farid)

- **Character ID:** `farid`
- **Tier:** Main Tier (2 Outfits, 6 Total Sprites)
- **Age / Role:** 68 — Retired marine surveyor & amateur *oud* composer; the silent Friday 01:00 AM guest at Table 4
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), cap/head crown at `y ≈ 155` (~86.3% canvas height; 176 cm slender dignified height)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 68-year-old Egyptian gentleman from Alexandria: warm weathered olive-tan skin, deeply kind melancholic hazel-brown eyes under neat silver eyebrows, neatly trimmed silver-white moustache and close-cropped goatee, refined weathered features, slender upright dignified bearing, fine weathered hands.

*(Note: Silver-white moustache/goatee, muted paisley scarf, and linen blazer colors are `[PROPOSAL]` fills for `characters.md`.)*

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Weathered Olive-Tan | `#C29572` | Face, neck, fine weathered hands |
| Skin Shadow | Muted Umber | `#8F684D` | Cheek hollows, under-eye lines |
| Hair / Beard | Silver-White | `#CFD2D4` | Moustache, goatee, combed silver hair |
| Primary Coat | Charcoal Wool Brown | `#3A3634` | Long tailored Friday wool overcoat |
| Cap & Scarf | Tweed Grey / Muted Amber | `#6D6E70` / `#9E7848` | Flat cap + subtle woven scarf |
| Secondary Blazer | Warm Sand Linen | `#C4B093` | Epilogue daytime linen jacket |
| Secondary Shirt | Pale Sky Blue | `#A4BDCE` | Collared shirt in Epilogue |
| Metal Accent | Antique Brass | `#C9A04C` | Pocket watch held at Table 4 |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `176 cm` — tall-average, slender and notably upright compared to Hosny's stooped warmth.
- **Build:** Trim, composed old-school Alexandrian gentleman; every gesture economical and courteous.
- **Silhouette Anchor:** Long tailored wool overcoat + classic tweed flat cap + folded newspaper tucked neatly under one arm.

---

## 4. Outfits (2 — Main Tier)

1. **`friday_wool_coat` (Primary — Friday 1 Day 7, Friday 2 Day 14, Friday 3 Day 21 at Table 4):**
   - Tailored knee-length charcoal-brown wool overcoat over a cream collared shirt and muted amber-brown woven scarf `[PROPOSAL]`, grey tweed flat cap, pressed dark wool trousers, polished dark brown leather oxford shoes.
2. **`epilogue_linen_jacket` (Secondary — Dawn Epilogue Endings 1 & 2):**
   - Flat cap removed showing neatly combed silver hair; lighter warm-sand linen blazer over an open-collar pale sky-blue shirt, neat charcoal trousers, polished brown shoes. (Visually signals 34 years of weight lifted.)

---

## 5. Story-Needed Expressions (5 States across 6 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Friday 1 & Friday 2 quiet entrance to Table 4; Ending 2 gentle goodbye | Composed, polite quiet reserve, soft melancholic dignity |
| `guarded` | Friday 1 Option A (politely declining Nour's offer to order) | Gentle apologetic closed smile, slight courteous incline of head, reserved distance |
| `moved` | Friday 2 hearing *«يا نور الفنار»* cassette on the radio and speaking Soad's name | Stillness, eyes softly widened with sudden recognition, hand resting near pocket watch |
| `tearful_smile` | Friday 3 Climax reading Laila's 1993 letter & forgiving Soad | Quiet glistening eyes, deeply peaceful relieved smile, holding sealed/folded letter |
| `warm` | Ending 1 *The Light Stays On* Epilogue sitting at the café counter as a chatting regular | Genuine unburdened warm smile, relaxed shoulders, open approachable gaze |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly left (`~15°`), upright dignified stillness.
- **Props (Baked per Variant):**
  - `folded_newspaper` & `brass_watch` — Folded blank-print newspaper tucked neatly under left arm, small antique brass pocket watch in right hand (`friday_wool_coat_neutral`, `_guarded`, `_moved`).
  - `laila_letter` — Cream folded vintage envelope/letter held gently (`friday_wool_coat_tearful_smile`).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_farid_friday_wool_coat_standing_neutral.png` (flat cap + silver moustache) for Table 4 journal / Trust UI.

---

## 8. Do / Don't List

- **DO** give him classic mid-century Alexandrian maritime-gentleman dignity (restraint, quiet grace).
- **DO** make the visual contrast between `friday_wool_coat` (heavy dark autumn coat) and `epilogue_linen_jacket` (light breezy sand linen, cap off) immediately emotional.
- **DON'T** make him look eerie, ghostly, or sinister — he is a grieving, polite neighbor, not a horror phantom.
- **DON'T** put readable Arabic/English headlines on the folded newspaper.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `farid.friday_wool_coat.standing.neutral` | `char_farid_friday_wool_coat_standing_neutral.png` *(Master)* | Batch 3 |
| 2 | `farid.friday_wool_coat.standing.guarded` | `char_farid_friday_wool_coat_standing_guarded.png` | Batch 12 |
| 3 | `farid.friday_wool_coat.standing.moved` | `char_farid_friday_wool_coat_standing_moved.png` | Batch 12 |
| 4 | `farid.friday_wool_coat.standing.tearful_smile` | `char_farid_friday_wool_coat_standing_tearful_smile.png` | Batch 12 |
| 5 | `farid.epilogue_linen_jacket.standing.neutral` | `char_farid_epilogue_linen_jacket_standing_neutral.png` | Batch 12 |
| 6 | `farid.epilogue_linen_jacket.standing.warm` | `char_farid_epilogue_linen_jacket_standing_warm.png` | Batch 13 |
