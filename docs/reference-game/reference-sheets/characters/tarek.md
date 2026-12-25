# Character Reference Sheet — طارق (Tarek)

- **Character ID:** `tarek`
- **Tier:** Main Tier (2 Outfits, 6 Total Sprites)
- **Age / Role:** 29 — Night-shift ER nurse at Ras El-Tin Hospital; cared for Grandma Soad in her final week
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), hair crown at `y ≈ 140` (~87.2% canvas height; 179 cm tall lean build)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 29-year-old Egyptian man from Alexandria: warm medium-olive skin, calm observant dark brown eyes with faint shift-fatigue shadows underneath, short neatly trimmed dark brown hair, neat close-cropped dark stubble, gentle lean face, tall slender build, calm attentive posture, steady hands.

*(Note: Close-cropped dark stubble, undershirt layering, and bomber color are `[PROPOSAL]` fills for `characters.md`.)*

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Warm Medium-Olive | `#C49370` | Face, neck, forearms |
| Skin Shadow | Cool-Warm Umber | `#94694D` | Fatigue under-eye shadow, jawline |
| Hair / Stubble | Deep Dark Brown | `#2B2320` | Short neat hair, light stubble |
| Primary Scrubs | Clinical Muted Teal | `#2A6F77` | Hospital V-neck top & scrub pants |
| Primary Undershirt | Soft Slate Grey | `#68737A` | Long-sleeve thermal pushed to forearms |
| Secondary Bomber | Dark Olive-Charcoal | `#3B433E` | Off-duty zip bomber jacket |
| Secondary Shirt | Soft Cream Henley | `#E3DAC8` | Casual shirt under bomber |
| Key Prop | Antique Brass | `#C8A048` | Grandma Soad's spice-tin key (`clue_key`) |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `179 cm` — second tallest in the cast (just under Karam, slightly taller than Farid and Magdy).
- **Build:** Lean, slightly wiry from 12-hour ER shifts on his feet, calm quiet stance.
- **Silhouette Anchor:** V-neck teal hospital scrubs with pushed-up thermal sleeves and a dark hospital lanyard hanging at chest level.

---

## 4. Outfits (2 — Main Tier)

1. **`teal_scrubs` (Primary — Post-ER 02:00 AM Shifts, Day 3 Intro, Q1–Q3 `clue_key`):**
   - Muted teal hospital V-neck scrub top and matching scrub trousers over a soft slate-grey long-sleeve undershirt pushed up to mid-forearm `[PROPOSAL]`, simple dark lanyard with blank-face hospital ID badge (no readable text), practical dark running shoes.
2. **`casual_bomber` (Secondary — Day 18–20 Corniche Dawn Coffee Q4, Dawn Epilogue):**
   - Dark olive-charcoal zip bomber jacket `[PROPOSAL]` worn open over a soft cream henley tee, dark casual jeans, clean dark sneakers (no hospital lanyard).

---

## 5. Story-Needed Expressions (4 States across 6 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 3 arrival, routine 02:00 AM visits, off-duty Corniche arrival | Calm, quiet observant expression, soft relaxed mouth |
| `tired` | Day 7–10 Q2 «أخبار المستشفى» after a brutal ER shift | Heavy eyelids, slightly slumped shoulders, hand lightly touching back of neck |
| `warm` | Iced Karkadeh relief (Q1), optional slow-burn romance beats, Day 18–20 dawn release & Epilogue | Quiet dry affectionate smile, eyes softened and genuinely rested |
| `solemn` | Day 3 talking about Soad's final nights; Day 13 Q3 handing over Soad's brass key (`clue_key`) | Earnest, steady compassionate gaze, holding out the small brass key |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly right (`~15°`), relaxed weight on one foot.
- **Props (Baked per Variant):**
  - `hospital_lanyard` — Dark navy lanyard with blank badge (`teal_scrubs` variants).
  - `brass_key` — Small antique brass spice-tin key held carefully in right hand (`teal_scrubs_solemn`).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_tarek_teal_scrubs_standing_neutral.png` (V-neck teal collar + calm gaze) for Trust UI and Corniche Q4 map markers.

---

## 8. Do / Don't List

- **DO** keep his hospital scrubs understated, muted, and realistic (not neon turquoise).
- **DO** balance his exhaustion with quiet warmth so he feels approachable, not gloomy.
- **DON'T** add a doctor's white coat or stethoscope (he is specifically an ER nurse, not a physician).
- **DON'T** put readable text or real hospital logos on his ID badge.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `tarek.teal_scrubs.standing.neutral` | `char_tarek_teal_scrubs_standing_neutral.png` *(Master)* | Batch 2 |
| 2 | `tarek.teal_scrubs.standing.tired` | `char_tarek_teal_scrubs_standing_tired.png` | Batch 10 |
| 3 | `tarek.teal_scrubs.standing.warm` | `char_tarek_teal_scrubs_standing_warm.png` | Batch 11 |
| 4 | `tarek.teal_scrubs.standing.solemn` | `char_tarek_teal_scrubs_standing_solemn.png` | Batch 11 |
| 5 | `tarek.casual_bomber.standing.neutral` | `char_tarek_casual_bomber_standing_neutral.png` | Batch 11 |
| 6 | `tarek.casual_bomber.standing.warm` | `char_tarek_casual_bomber_standing_warm.png` | Batch 11 |
