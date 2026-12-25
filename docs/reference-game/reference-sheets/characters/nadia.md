# Character Reference Sheet — مدام نادية (Madame Nadia)

- **Character ID:** `nadia`
- **Tier:** Main Tier (2 Outfits, 6 Total Sprites)
- **Age / Role:** 61 — Retired 1980s Alexandria Radio & teahouse singer
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), hair crown at `y ≈ 225` (~81.7% canvas height; 166 cm graceful upright height)

---

## 1. Identity Lock (Verbatim Reusable)

> The same 61-year-old Egyptian woman from Alexandria: warm golden-olive skin, expressive almond-shaped dark eyes with subtle classic kohl liner, high cheekbones, refined warm smile lines, graceful silver-streaked dark brown shoulder-length wavy hair, upright poised dignified posture, medium height, delicate expressive hands.

*(Note: Skin tone, subtle kohl liner, and antique gold jewelry are `[PROPOSAL]` fills for `characters.md`.)*

---

## 2. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Warm Golden-Olive | `#C99974` | Face, neck, graceful hands |
| Skin Shadow | Soft Cinnamon Umber | `#996B4E` | Cheekbones, neck shadow |
| Hair | Silver-Streaked Espresso | `#453937` / `#B5B2AE` | Shoulder-length classic waves |
| Primary Shawl | Deep Velvet Burgundy | `#6E2635` | Signature fringed draped shawl |
| Primary Dress | Charcoal Plum | `#2F242C` | Modest long-sleeve inner dress |
| Secondary Kaftan | Midnight Sapphire Teal | `#1E445A` | Day 18 acoustic night kaftan |
| Gold Accent | Antique Gold | `#C9A04C` | Embroidery trim, small drop earrings, brooch |
| Prop Accent | Vintage Cassette Cream | `#D9CEBA` | 1991 «يا نور الفنار» tape |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **Height:** `166 cm` — taller and more upright than Salma and Hoda, carrying classic stage poise.
- **Build:** Graceful mature figure, erect spine, chin slightly elevated, theatrical yet natural hand placement.
- **Silhouette Anchor:** Sweeping silver-streaked waves + asymmetrical draped fringed burgundy shawl over a long flowing dress.

---

## 4. Outfits (2 — Main Tier)

1. **`burgundy_shawl` (Primary — Regular Visits Day 4+, Radio Tuning Q2, `clue_cassette` Q3):**
   - Rich deep-burgundy woven wool shawl with muted antique-gold fringe and subtle border embroidery draped elegantly over a dark charcoal-plum long-sleeved ankle-length dress, small antique gold drop earrings `[PROPOSAL]`, low dark leather heels.
2. **`friday_blue_kaftan` (Secondary — Day 18 Midnight Acoustic Return Q4, Dawn Epilogue):**
   - Flowing midnight-teal/sapphire embroidered Alexandrian kaftan with delicate antique-gold neckline and cuff embroidery, small gold drop earrings, low dark shoes.

---

## 5. Story-Needed Expressions (5 States across 6 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 4 entrance, standard café evenings | Poised, warm half-smile, attentive dark eyes |
| `warm` | Mint Tea orders (Q1), Q2 tuning the old café radio, teasing banter, Epilogue | Affectionate, radiant teasing smile, lifted cheeks |
| `guarded` | Day 4 sharp reaction when Nour asks about the dusty *oud* behind the counter | Chin angled slightly away, cool narrowed eyes, protective hand drawing shawl closer |
| `wistful` | Day 11–14 Q3 humming *«يا نور الفنار»* and entrusting `clue_cassette` to Nour | Soft nostalgic gaze, gentle melancholic smile, holding vintage cassette tape |
| `singing` | Day 18 Q4 «ليلة طرب» intimate midnight song at the café | Eyes gently half-closed in emotion, serene lifted chin, hand resting lightly near heart |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly left (`~15°`), poised balanced stance.
- **Props (Baked per Variant):**
  - `mint_tea_cup` — Small glass of steaming Mint Tea (`burgundy_shawl_warm`).
  - `cassette_tape` — Vintage 1991 audio cassette tape held gently (`burgundy_shawl_wistful`).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- **No separate mini-doll generation.**
- Auto-crop a `128×128` circular head-and-shoulders token from `char_nadia_burgundy_shawl_standing_neutral.png` (silver waves + burgundy shawl shoulder) for Trust UI and Quest badges.

---

## 8. Do / Don't List

- **DO** channel the quiet, dignified elegance of classic 1980s Egyptian radio vocalists.
- **DO** keep her age authentic (61) — silver streaks and fine smile lines add warmth and gravitas.
- **DON'T** dress her in gaudy sequins, nightclub tropes, or orientalist costumes.
- **DON'T** write readable Arabic or Latin text on the cassette tape label.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `nadia.burgundy_shawl.standing.neutral` | `char_nadia_burgundy_shawl_standing_neutral.png` *(Master)* | Batch 2 |
| 2 | `nadia.burgundy_shawl.standing.warm` | `char_nadia_burgundy_shawl_standing_warm.png` | Batch 9 |
| 3 | `nadia.burgundy_shawl.standing.guarded` | `char_nadia_burgundy_shawl_standing_guarded.png` | Batch 9 |
| 4 | `nadia.burgundy_shawl.standing.wistful` | `char_nadia_burgundy_shawl_standing_wistful.png` | Batch 10 |
| 5 | `nadia.friday_blue_kaftan.standing.singing` | `char_nadia_friday_blue_kaftan_standing_singing.png` | Batch 10 |
| 6 | `nadia.friday_blue_kaftan.standing.warm` | `char_nadia_friday_blue_kaftan_standing_warm.png` | Batch 10 |
