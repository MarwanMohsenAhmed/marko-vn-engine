# Character Reference Sheet — الريس كرم (El-Rayes Karam)

- **Character ID:** `karam`
- **Tier:** Core Tier (3 Outfits, 7 Total Sprites)
- **Age / Role:** 52 — Dawn fisherman at Anfoushi Harbor; captain of the felucca *«نجمة بحري»*
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), beanie/head crown at `y ≈ 115` (~88.9% canvas height; 183 cm tallest in cast)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 52-year-old Egyptian fisherman from Anfoushi, Alexandria: deep sun-weathered bronze-brown skin, deep-set warm dark eyes with strong sun-squint laugh lines, trimmed short salt-and-pepper beard and moustache, broad square jaw, thick dark brows, tall broad-shouldered stocky build, thick calloused hands.

*(Note: Beard style, sun-weathered bronze skin, and 183 cm stocky build are `[PROPOSAL]` fills for `characters.md`.)*

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Sun-Weathered Bronze | `#9B6544` | Face, neck, thick calloused hands |
| Skin Shadow | Deep Harbor Umber | `#6E422B` | Deep laugh/squint creases, jaw |
| Hair / Beard | Salt-Pepper Charcoal | `#4D5054` | Trimmed beard, wavy hair (cap off) |
| Primary Vest | Weathered Oilskin Ochre | `#B98338` | Heavy fisherman's utility vest |
| Primary Base | Deep Sea Navy | `#1D3247` | Thermal henley, knit beanie, trousers |
| Secondary Accent | Natural Rope Hemp | `#C8B08A` | Coiled rope, striped shirt cream bands |
| Tertiary Outfit | Clean Harbor Navy | `#233A52` | Friday ribbed wool pullover |
| Ceramic Accent | Warm Sahlab Cream | `#ECE2CE` | Thick ceramic Sahlab mug |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `183 cm` — tallest and widest-shouldered character in the entire cast.
- **Build:** Broad chest, thick forearms, sturdy stance rooted like a boat deck.
- **Silhouette Anchor:** Close-fitting dark knit dock beanie + boxy ochre oilskin vest + coiled hemp rope over one forearm (work outfit).

---

## 4. Outfits (3 — Core Tier)

1. **`oilskin_vest` (Primary — Pre-Dawn Shifts, Day 2 Intro, Corniche Q2, Day 10 Storm Confession):**
   - Weathered ochre-brown waxed canvas/oilskin fisherman's vest with large pockets over a dark navy long-sleeve thermal henley, dark charcoal-navy knit beanie, heavy dark work trousers, sturdy dark rubberized harbor boots.
2. **`casual_striped_shirt` (Secondary — Relaxed Off-Duty Café Evenings, Warm Sahlab):**
   - Beanie removed showing short wavy salt-and-pepper hair; classic navy-and-cream horizontal striped heavy cotton pullover, dark canvas trousers, worn leather work shoes, holding a warm ceramic mug of Sahlab.
3. **`friday_navy_pullover` (Tertiary — Day 16 Felucca Launch Q4, Day 18 Nadia Night, Dawn Epilogue):**
   - Clean deep-navy ribbed wool fisherman's sweater over a crisp white collared shirt, bare neatly combed salt-and-pepper hair, clean dark trousers, polished brown boots.

---

## 5. Story-Needed Expressions (5 States across 7 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 2 pre-dawn arrival, routine dark coffee orders | Gruff, steady, dependable gaze, relaxed heavy brows |
| `laugh` | Good/Perfect Dark Coffee, friendly banter | Booming open-mouthed laugh, eyes squeezed warmly in crinkles |
| `frustrated` | Day 7–10 Q2 «صوت الموتور» inspecting his broken diesel motor on the Corniche | Furrowed brow, set jaw, tense weathered hand |
| `somber` | Day 10–13 Q3 recounting the 1992 *Nawat al-Saliba* storm & brother's boat, handing `clue_logbook` | Quiet lowered gaze, heavy shoulders, sincere vulnerability |
| `warm` / `proud` | `warm`: enjoying Sahlab (`casual_striped_shirt`) & Epilogue; `proud`: Day 16 Q4 launching repaired *«نجمة بحري»* | `warm`: soft affectionate grin; `proud`: chest-out triumphant beam |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly right (`~15°`), solid grounded weight distribution.
- **Props (Baked per Variant):**
  - `rope_coil` — Weathered hemp mooring rope coiled over left forearm (`oilskin_vest_neutral`, `_frustrated`).
  - `sahlab_mug` — Steaming cream ceramic mug of Sahlab (`casual_striped_shirt_warm`).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_karam_oilskin_vest_standing_neutral.png` (knit beanie + weathered beard silhouette) for Corniche Harbor Day-Prep map markers and Trust UI.

---

## 8. Do / Don't List

- **DO** render real Mediterranean harbor wear (sun-squint lines, sea-salt faded canvas, sturdy boots).
- **DO** make his laugh genuinely warm so his gruff exterior melts naturally.
- **DON'T** turn him into a cartoon pirate or 19th-century caricature.
- **DON'T** shrink his shoulder width or height to match Hosny or Tarek.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `karam.oilskin_vest.standing.neutral` | `char_karam_oilskin_vest_standing_neutral.png` *(Master)* | Batch 2 |
| 2 | `karam.oilskin_vest.standing.laugh` | `char_karam_oilskin_vest_standing_laugh.png` | Batch 8 |
| 3 | `karam.oilskin_vest.standing.frustrated` | `char_karam_oilskin_vest_standing_frustrated.png` | Batch 8 |
| 4 | `karam.oilskin_vest.standing.somber` | `char_karam_oilskin_vest_standing_somber.png` | Batch 8 |
| 5 | `karam.casual_striped_shirt.standing.warm` | `char_karam_casual_striped_shirt_standing_warm.png` | Batch 8 |
| 6 | `karam.friday_navy_pullover.standing.proud` | `char_karam_friday_navy_pullover_standing_proud.png` | Batch 9 |
| 7 | `karam.friday_navy_pullover.standing.warm` | `char_karam_friday_navy_pullover_standing_warm.png` | Batch 9 |
