# Character Reference Sheet — هدى (Hoda)

- **Character ID:** `hoda`
- **Tier:** Minor Tier (1 Outfit, 3 Total Sprites)
- **Age / Role:** 35 — Next-door night baker; supplies *qaraqeesh* biscuits, Thursday Table 4 reminders, and Emergency Loan
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), hijab crown at `y ≈ 240` (~80.7% canvas height; 164 cm sturdy approachable build)
- **Note:** `characters.md` left Hoda visually unspecified; all physical and clothing details below are **`[PROPOSAL]`** pending Marwan/Marko sign-off.

---

## 1. Identity Lock (Verbatim Reusable) `[PROPOSAL]`

> The same 35-year-old Egyptian woman and neighborhood baker from Bahary, Alexandria: warm medium-olive skin, bright kind dark brown eyes, warm rounded cheeks, neatly wrapped everyday terracotta-apricot cotton hijab covering her hair and neck cleanly, warm sturdy approachable build, capable lightly flour-dusted hands.

---

## 2. Color Palette (Hex Codes) `[PROPOSAL]`

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Warm Medium-Olive | `#C89874` | Face, hands |
| Skin Shadow | Soft Peach Umber | `#9C6E50` | Cheeks, under-chin |
| Hijab | Warm Terracotta Apricot | `#C97A4B` | Neatly pinned everyday cotton hijab |
| Dress | Deep Alley Teal | `#265359` | Modest long-sleeved cotton dress |
| Apron | Flour-Dusted Cream | `#EDE3D2` | Knee-length baker's linen apron |
| Tray Accent | Warm Brass & Baked Gold | `#C49A45` / `#D6A563` | Cloth-lined tray of *qaraqeesh* biscuits |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height `[PROPOSAL]`

- **Height:** `164 cm` — slightly taller and sturdier than Salma, shorter than Nadia and Hosny.
- **Silhouette Anchor:** Neatly wrapped terracotta cotton hijab + flared cream baker's apron + cloth-covered biscuit tray held warmly at waist level.

---

## 4. Outfit (1 — Minor Tier) `[PROPOSAL]`

1. **`baker_dress` (Alley / Kitchen Pass-Through):**
   - Modest deep-teal long-sleeved cotton everyday dress under a clean cream knee-length linen baker's apron with light flour dusting, neatly pinned terracotta-apricot cotton hijab, practical dark flat shoes, carrying a small cloth-lined brass tray of warm Egyptian *qaraqeesh* biscuits.

---

## 5. Story-Needed Expressions (3 States across 3 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 1 complimentary biscuit drop-by, routine kitchen pass-through | Friendly, grounded neighborly poise, gentle closed smile |
| `warm` | Encouraging Nour, offering the zero-interest `150 EGP` Emergency Loan | Big warm sisterly smile, bright eyes, holding tray forward generously |
| `knowing` | Day 6 Thursday reminder (*«بكرة الجمعة.. متنساش تمسح طرابيزة ٤»*) | Gentle knowing raised eyebrow, soft conspiratorial smile |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly right (`~15°`), warm welcoming posture.
- **Props:** Small cloth-lined tray of golden *qaraqeesh* biscuits held comfortably in front of her apron.

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- Auto-crop a `128×128` circular portrait from `char_hoda_baker_dress_standing_neutral.png` (terracotta hijab + warm gaze) for Alley/Kitchen map markers and loan/hint UI.

---

## 8. Do / Don't List

- **DO** depict her hijab as an authentic, neatly pinned modern Egyptian cotton wrap (everyday Bahary neighborhood wear).
- **DON'T** make her look old or matronly — she is 35, energetic, and the warm big-sister heartbeat of the alley.
- **DON'T** exaggerate flour smudges into cartoon messiness.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `hoda.baker_dress.standing.neutral` | `char_hoda_baker_dress_standing_neutral.png` *(Master)* | Batch 3 |
| 2 | `hoda.baker_dress.standing.warm` | `char_hoda_baker_dress_standing_warm.png` | Batch 13 |
| 3 | `hoda.baker_dress.standing.knowing` | `char_hoda_baker_dress_standing_knowing.png` | Batch 14 |
