# Character Reference Sheet — عم حسني (Amm Hosny)

- **Character ID:** `hosny`
- **Tier:** Core Tier (3 Outfits, 8 Total Sprites — 3 in Hosny Sample Gate)
- **Age / Role:** 64 — Veteran Raml Blue Tram driver & night-depot supervisor (retiring Day 19)
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), head/cap crown at `y ≈ 180` (~84.6% canvas height; 172 cm average height)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 64-year-old Egyptian man from Alexandria: warm medium-brown skin, kind tired eyes with soft crow's feet, thick grey moustache, short grey hair at the sides, slightly stooped shoulders, gentle nostalgic smile lines, average height, soft belly, large work-worn hands.

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Warm Medium-Brown | `#B57C58` | Face, neck, work-worn hands |
| Skin Shadow | Terracotta Umber | `#8A563B` | Cheek/brow folds, under-chin |
| Hair / Moustache | Salt-Pepper Silver | `#9AA0A6` | Thick moustache, side hair |
| Primary Outfit | Faded Tram Navy | `#283C54` | APTA jacket, peaked cap, trousers |
| Secondary Accent | Warm Cream | `#E8DEC8` | Under-shirt, casual collarless tunic |
| Tertiary Outfit | Worn Olive Knit | `#5A6648` | Off-duty knitted cardigan |
| Friday Accent | Sky Linen Blue | `#8AA6BE` | Pressed shirt under Friday white vest |
| Metal Accent | Aged Brass | `#C49A45` | Uniform buttons, pocket watch, tram bell |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `172 cm` — medium baseline of the cast (taller than Salma/Hoda/Nadia, shorter than Karam/Tarek/Farid/Magdy).
- **Build:** Soft grandfatherly belly, slightly rounded/stooped shoulders from decades in a tram cab, sturdy square wrists and large work-worn hands.
- **Silhouette Anchor:** Peaked navy tram cap (work outfit) and thick, slightly drooping grey moustache.

---

## 4. Outfits (3 — Core Tier)

1. **`tram_uniform` (Primary — Work Shifts, Night 1, Q2 Tram Station, Q4 Last Shift):**
   - Faded navy-blue Raml tram driver uniform jacket with aged brass buttons, matching peaked tram cap (no readable badge text), cream collared shirt, dark navy trousers, worn brown leather shoes.
2. **`casual_cardigan` (Secondary — Off-Duty Nights, Day 12 Q3 `clue_token`):**
   - Tram cap removed showing short grey hair receding slightly at the temples; worn olive knitted button cardigan over a cream collarless galabeya-style cotton shirt (*qamis*), dark trousers, worn brown shoes.
3. **`friday_white_vest` (Tertiary — Friday Evenings, Day 18 Nadia Night, Dawn Epilogue):**
   - Crisp cream-white cotton buttoned vest over a pressed sky-blue collared shirt `[PROPOSAL]`, neatly combed bare grey hair, dark pressed trousers, clean brown shoes.

---

## 5. Story-Needed Expressions (4 States across 8 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 1 Night Shift arrival (`vs_d1_night_hosny`), routine orders, off-duty arrival | Gentle closed-mouth warm expression, relaxed tired eyes, looking slightly toward viewer |
| `warm` | Day 1 Perfect Koshary Tea (`q_hosny_01`), Day 12 sharing Hoda's biscuits & gifting `clue_token`, Epilogue | Warm laughing smile, eyes crinkled with joy, welcoming warmth |
| `nostalgic` | Day 5 retirement blues, Day 8 recognizing Farid's wool coat, Day 12 recounting Laila's 1993 midnight tram | Soft wistful gaze, slightly lowered brows, quiet closed mouth, contemplative stillness |
| `proud` | Day 19 Q4 «آخر وردية» retirement night gifting his miniature tram bell | Deeply moved warm smile, eyes bright, chest slightly lifted, holding miniature brass tram bell |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly right (`~15°`), relaxed weight shift, grounded stance.
- **Props (Baked per Variant):**
  - `pocket_watch` — Small antique brass pocket watch held in right hand (`tram_uniform_neutral`, `_nostalgic`).
  - `tea_glass` — Clear faceted Egyptian glass of hot koshary tea held comfortably (`casual_cardigan_neutral`, `_warm`).
  - `mini_tram_bell` — Small polished brass Raml tram bell held with both/one hand (`tram_uniform_proud`, Day 19).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_hosny_tram_uniform_standing_neutral.png` (centered on face/moustache + cap brim) for Day-Prep Tram Station map markers and Trust UI badges.

---

## 8. Do / Don't List

- **DO** keep his tram uniform authentically worn and practical (Alexandria Raml APTA utility feel).
- **DO** preserve the exact moustache thickness and soft crow's feet across all 3 outfits.
- **DON'T** dress him like a theatrical European bellhop or add readable Arabic/English text to his cap badge.
- **DON'T** make him look frail or sickly; he is tired from night shifts, not infirm.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `hosny.tram_uniform.standing.neutral` | `char_hosny_tram_uniform_standing_neutral.png` *(Master)* | Batch 1 |
| 2 | `hosny.tram_uniform.standing.warm` | `char_hosny_tram_uniform_standing_warm.png` | Batch 1 |
| 3 | `hosny.casual_cardigan.standing.neutral` | `char_hosny_casual_cardigan_standing_neutral.png` | Batch 1 |
| 4 | `hosny.tram_uniform.standing.nostalgic` | `char_hosny_tram_uniform_standing_nostalgic.png` | Batch 5 |
| 5 | `hosny.tram_uniform.standing.proud` | `char_hosny_tram_uniform_standing_proud.png` | Batch 5 |
| 6 | `hosny.casual_cardigan.standing.warm` | `char_hosny_casual_cardigan_standing_warm.png` | Batch 5 |
| 7 | `hosny.friday_white_vest.standing.warm` | `char_hosny_friday_white_vest_standing_warm.png` | Batch 5 |
| 8 | `hosny.friday_white_vest.standing.nostalgic` | `char_hosny_friday_white_vest_standing_nostalgic.png` | Batch 6 |
