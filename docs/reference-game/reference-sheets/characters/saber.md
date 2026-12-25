# Character Reference Sheet — عم صابر (Amm Saber)

- **Character ID:** `saber`
- **Tier:** Minor Tier (1 Outfit, 3 Total Sprites)
- **Age / Role:** 58 — Mansheya Spice & Coffee Roaster (`vn-sim` shopkeeper at `loc_market`)
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), head crown at `y ≈ 195` (~83.7% canvas height; 170 cm sturdy merchant build)
- **Note:** `characters.md` left Amm Saber visually unspecified; all physical and clothing details below are **`[PROPOSAL]`** pending Marwan/Marko sign-off.

---

## 1. Identity Lock (Verbatim Reusable) `[PROPOSAL]`

> The same 58-year-old Egyptian coffee roaster and spice merchant from Mansheya, Alexandria: rich warm brown skin, lively shrewd dark brown eyes with deep laugh creases, full neatly trimmed salt-and-pepper beard and moustache, balding crown with short grey hair at the sides, sturdy barrel-chested build, strong coffee-dusted hands.

---

## 2. Color Palette (Hex Codes) `[PROPOSAL]`

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Rich Warm Brown | `#A66E4C` | Face, forearms, strong hands |
| Skin Shadow | Roasted Umber | `#784930` | Laugh creases, brow |
| Hair / Beard | Salt-Pepper Grey | `#7D7F82` | Full neat beard, side hair |
| Primary Apron | Espresso Canvas | `#4A2E1F` | Heavy leather/canvas roaster apron |
| Shirt | Warm Cream Linen | `#E5D9C3` | Rolled-sleeve working shirt |
| Spice Accent | Saffron Gold | `#C88A2E` | Brass rivets, coffee scoop |
| Trousers | Dark Charcoal Brown | `#2D2623` | Sturdy shop trousers |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height `[PROPOSAL]`

- **Height:** `170 cm` — slightly shorter than Hosny, wider barrel-chested merchant frame.
- **Silhouette Anchor:** Heavy dark espresso apron with large front pocket + brass coffee scoop tucked at waist + full neat salt-and-pepper beard.

---

## 4. Outfit (1 — Minor Tier) `[PROPOSAL]`

1. **`roaster_apron` (Mansheya Market Daily):**
   - Heavy dark espresso-brown canvas roaster apron with brass rivets and a large front pocket (brass coffee scoop tucked inside) worn over a warm cream cotton shirt with sleeves rolled to the elbows, loose dark charcoal-brown trousers, worn brown leather loafers.

---

## 5. Story-Needed Expressions (3 States across 3 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 1 `vs_d1_market` shop default, daily restock visits | Steady, welcoming merchant poise, slight confident half-smile |
| `warm` | Greeting Soad's grandchild (`vs.d1.mkt.003`), recalling Soad's roast | Broad warm laugh, eyes crinkling generously, open welcoming hand |
| `shrewd` | Friday cardamom price hike (`18 → 24 EGP`), pitching the `45 EGP` Market Mystery Crate | One eyebrow playfully raised, knowing merchant smirk, hand near scoop |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly left (`~15°`), solid shopkeeper stance.
- **Props:** Brass coffee scoop tucked into apron pocket (all variants); subtle burlap coffee sack detail optional only in BG, not held.

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- Auto-crop a `128×128` circular portrait from `char_saber_roaster_apron_standing_neutral.png` for the Mansheya Market map icon and Shop header.

---

## 8. Do / Don't List

- **DO** convey genuine pride in his craft (old-school Mansheya *mahmasa* roaster).
- **DON'T** make him look greedy or sleazy on `shrewd` — he secretly gave Soad credit during lean winters; his bargaining is playful neighborhood banter.
- **DON'T** add readable Arabic/English brand logos to his apron.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `saber.roaster_apron.standing.neutral` | `char_saber_roaster_apron_standing_neutral.png` *(Master)* | Batch 3 |
| 2 | `saber.roaster_apron.standing.warm` | `char_saber_roaster_apron_standing_warm.png` | Batch 13 |
| 3 | `saber.roaster_apron.standing.shrewd` | `char_saber_roaster_apron_standing_shrewd.png` | Batch 13 |
