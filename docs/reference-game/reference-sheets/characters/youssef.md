# Character Reference Sheet — يوسف (Youssef)

- **Character ID:** `youssef`
- **Tier:** Minor Tier (1 Outfit, 3 Total Sprites)
- **Age / Role:** 19 — Neighborhood delivery kid & alley cat feeder; triggers `loot_lost_found` trinkets and market tips
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), curly hair crown at `y ≈ 205` (~83.0% canvas height; 169 cm lanky teen build)
- **Note:** `characters.md` left Youssef visually unspecified; all physical and clothing details below are **`[PROPOSAL]`** pending Marwan/Marko sign-off.

---

## 1. Identity Lock (Verbatim Reusable) `[PROPOSAL]`

> The same 19-year-old Egyptian young man from Alexandria: warm medium-brown skin, bright mischievous dark brown eyes, expressive youthful features, short tousled dark curly hair, lanky wiry teenage build, energetic slightly forward-leaning stance, nimble hands.

---

## 2. Color Palette (Hex Codes) `[PROPOSAL]`

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Warm Medium-Brown | `#B87F5A` | Face, neck, hands |
| Skin Shadow | Warm Chestnut | `#8A5A3E` | Jawline, brow |
| Hair | Deep Dark Curly Brown | `#261E1B` | Short tousled curls |
| Hoodie Main | Muted Seafoam Teal | `#3D7A72` | Unzipped lightweight windbreaker/hoodie |
| Hoodie Accent | Warm Mustard Ochre | `#C99A3B` | Shoulder/cuff color-block panel |
| Inner Tee / Pants | Faded Charcoal | `#33373B` | Everyday tee and slim joggers/jeans |
| Satchel | Weathered Khaki Canvas | `#A89578` | Crossbody delivery messenger bag |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height `[PROPOSAL]`

- **Height:** `169 cm` — lanky, youthful, visibly slimmer and younger than Tarek or Saber.
- **Silhouette Anchor:** Tousled curly hair + unzipped color-blocked hoodie + diagonal crossbody canvas delivery satchel strap.

---

## 4. Outfit (1 — Minor Tier) `[PROPOSAL]`

1. **`delivery_hoodie` (Mansheya Market Tue/Thu, Corniche Sun/Wed):**
   - Unzipped lightweight seafoam-teal zip hoodie/windbreaker with warm mustard-ochre shoulder accents worn over a faded charcoal crew-neck tee, dark slim cotton joggers/jeans, worn dark-and-cream sneakers, weathered khaki canvas delivery satchel slung across his chest.

---

## 5. Story-Needed Expressions (3 States across 3 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Routine arrival at Mansheya Market or Corniche | Easygoing youthful half-smile, alert bright eyes |
| `grin` | Showing off a Lost-and-Found trinket (`Day 2`, `loot_lost_found`) or feeding alley cats | Big beaming mischievous grin, eyes bright, holding up a small wrapped trinket/box |
| `eager` | Bartering a found item for a glass of tea or sharing a market sale tip | Animated, slightly leaned-in hopeful expression, eyebrows raised |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly right (`~15°`), lively balanced stance.
- **Props:** Crossbody khaki canvas delivery satchel (all variants); small vintage trinket box held in hand on `grin`.

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- Auto-crop a `128×128` circular portrait from `char_youssef_delivery_hoodie_standing_neutral.png` (curly hair + teal/mustard collar) for Lost-and-Found notification popups and Corniche/Market map markers.

---

## 8. Do / Don't List

- **DO** capture genuine Alexandrian working-teen energy (resourceful, upbeat, saving for a secondhand bike).
- **DON'T** dress him in rags or stereotype him as a Dickensian street urchin.
- **DON'T** add real delivery-app brand logos or readable text to his hoodie or satchel.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `youssef.delivery_hoodie.standing.neutral` | `char_youssef_delivery_hoodie_standing_neutral.png` *(Master)* | Batch 4 |
| 2 | `youssef.delivery_hoodie.standing.grin` | `char_youssef_delivery_hoodie_standing_grin.png` | Batch 14 |
| 3 | `youssef.delivery_hoodie.standing.eager` | `char_youssef_delivery_hoodie_standing_eager.png` | Batch 15 |
