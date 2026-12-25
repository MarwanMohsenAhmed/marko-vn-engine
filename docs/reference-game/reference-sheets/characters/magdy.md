# Character Reference Sheet — أستاذ مجدي (Ostaz Magdy)

- **Character ID:** `magdy`
- **Tier:** Minor Tier (1 Outfit, 3 Total Sprites)
- **Age / Role:** 47 — Real-estate broker; collects weekly `500 EGP` rent and delivers the `5,000 EGP` developer buyout offer
- **Canvas Spec:** `1024×1536` archival master PNG (transparent RGBA) → `640×960` Android shipping WebP
- **Target Vertical Framing:** Feet baseline at `y = 1480` (96%), head crown at `y ≈ 150` (~86.6% canvas height; 177 cm crisp upright build)
- **Note:** `characters.md` left Ostaz Magdy visually unspecified; all physical and clothing details below are **`[PROPOSAL]`** pending Marwan/Marko sign-off.

---

## 1. Identity Lock (Verbatim Reusable) `[PROPOSAL]`

> The same 47-year-old Egyptian businessman and real-estate broker from Alexandria: light-medium olive skin, sharp composed dark eyes behind thin dark-metal rectangular glasses, neatly combed dark brown hair with subtle silver at the temples, thin neatly trimmed moustache, trim upright posture, tall-average height, well-kept hands.

---

## 2. Color Palette (Hex Codes) `[PROPOSAL]`

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Skin Base | Light-Medium Olive | `#CCA07E` | Face, neck, hands |
| Skin Shadow | Cool Taupe Umber | `#997257` | Jawline, glasses shadow |
| Hair | Dark Brown w/ Silver Temples | `#2F2825` / `#9E9E9E` | Neatly combed professional cut |
| Suit | Tailored Stone Grey | `#5E646B` | Single-breasted jacket & trousers |
| Shirt | Crisp Off-White | `#EAE6DE` | Dress shirt |
| Tie | Muted Oxblood | `#66292E` | Understated conservative tie |
| Portfolio / Shoes | Polished Espresso Leather | `#3B261C` | Slim document portfolio, dress shoes |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height `[PROPOSAL]`

- **Height:** `177 cm` — tall-average, straight corporate posture contrasting sharply with the relaxed seaside locals.
- **Silhouette Anchor:** Structured suit shoulders + thin rectangular glasses + slim leather document portfolio tucked cleanly under left arm.

---

## 4. Outfit (1 — Minor Tier) `[PROPOSAL]`

1. **`business_suit` (Day 3 Intro, Fridays Day 7/14/21, Day 20 Final Paperwork):**
   - Tailored stone-grey single-breasted suit over a crisp off-white dress shirt and muted oxblood tie, thin dark-metal rectangular glasses, polished dark brown leather dress shoes, carrying a slim dark leather document portfolio.

---

## 5. Story-Needed Expressions (3 States across 3 Sprites)

| Expr ID | Story Beat / Scene Citation | Facial & Body Cue |
| :--- | :--- | :--- |
| `neutral` | Day 3 introduction, standard daytime entrance | Composed, professional courteous neutral expression |
| `polite_firm` | Collecting Friday `500 EGP` rent, Day 14 urgency (*«العرض صالح لآخر الجمعة الجاية»*), Day 20 final paperwork | Serious, businesslike set mouth, steady gaze, holding portfolio forward |
| `respectful` | Offering 1-week Grace Deferral, acknowledging Salma's Day 17 heritage protection, respecting Soad's legacy | Softened eyes, genuine courteous nod/half-smile, humanizing warmth |

---

## 6. Poses & Props

- **Default Pose (`standing`):** Full-body standing three-quarter view facing slightly left (`~15°`), crisp professional stance.
- **Props:** Slim dark-brown leather document portfolio held under arm or with both hands (no readable text on papers).

---

## 7. UI Portrait Token Spec (Replaces Mini-Doll)

- Auto-crop a `128×128` circular portrait from `char_magdy_business_suit_standing_neutral.png` (glasses + stone-grey collar) for Friday Rent Countdown notifications.

---

## 8. Do / Don't List

- **DO** portray him as a real, polite Alexandrian professional doing his job — *not* a cartoon villain.
- **DON'T** give him sinister sneers, flashy gold watches, or gangster tropes.
- **DON'T** put readable text or real estate logos on his portfolio.

---

## 9. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `magdy.business_suit.standing.neutral` | `char_magdy_business_suit_standing_neutral.png` *(Master)* | Batch 3 |
| 2 | `magdy.business_suit.standing.polite_firm` | `char_magdy_business_suit_standing_polite_firm.png` | Batch 14 |
| 3 | `magdy.business_suit.standing.respectful` | `char_magdy_business_suit_standing_respectful.png` | Batch 14 |
