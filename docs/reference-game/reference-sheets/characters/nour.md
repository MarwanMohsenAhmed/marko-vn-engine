# Character Reference Sheet — نور (Nour — Player Character)

- **Character ID:** `nour`
- **Tier:** Player Character (Corner Portrait Busts ONLY — 3 Skin-Tone Variants, NO Full-Body Sprites)
- **Age / Role:** 26 — Grandchild of Grandma Soad; left a Cairo office job to run Last Night Café for one autumn season
- **Canvas Spec:** `512×512` archival master PNG (transparent RGBA, head-and-shoulders bust) → `128×128` Android shipping UI atlas
- **Framing:** Centered shoulder-to-chest portrait bust, 12% empty margin above head, clean soft vignette/curved bottom trim at chest level (no abrupt severed neck).
- **Note:** `characters.md` specifies first-person VN framing (no full-body PC doll) and *"optional 3-variant small corner portrait icon (light/medium/warm skin-tone silhouette with café apron)"*. Exact gender-flexible bust styling below is **`[PROPOSAL]`**.

---

## 1. Identity Lock (Verbatim Reusable) `[PROPOSAL]`

> A 26-year-old Egyptian café owner with an intentionally gender-flexible, warm everyday look: calm observant dark brown eyes, gentle understated smile, soft wavy dark brown hair cut to a neat collar-length style with light natural volume, wearing Grandma Soad's dark teal-brown canvas café apron with a tiny antique brass coffee-bean pin over a dark charcoal crew-neck shirt.

*(Skin tone is the ONLY parameter swapped across the 3 variants below so the player's chosen appearance matches `pc_gender = masc | fem | neutral` cleanly without multiplying into 9 portraits.)*

---

## 2. Color Palette (Hex Codes) `[PROPOSAL]`

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Variant A Skin | Light Warm Olive | `#D6AA86` | `warm_light` variant |
| Variant B Skin | Medium Golden-Brown | `#B9825C` | `warm_medium` variant |
| Variant C Skin | Warm Deep Brown | `#8B573A` | `warm_deep` variant |
| Hair | Deep Espresso Brown | `#2B201C` | Neat collar-length wavy hair |
| Apron | Café Teal-Brown Canvas | `#2F4A4D` | Grandma Soad's inherited café apron |
| Inner Shirt | Soft Charcoal | `#2E3136` | Practical crew-neck shirt |
| Pin Accent | Antique Brass | `#C49A45` | Small coffee-bean lapel pin on apron strap |
| Outline Ink | Deep Warm Espresso | `#2A1F1D` | Soft gouache-ink contour lines |

---

## 3. Proportions & Relative Height

- **N/A (First-Person Framing):** Nour never stands beside NPCs on the VN stage; appears solely as a small corner portrait badge beside dialogue/HUD (`128×128` logical px) and in the New Game customization picker.

---

## 4. Outfits & Expressions

- **Outfit (1 — Corner Bust):** Grandma Soad's dark teal-brown canvas apron over a dark charcoal crew-neck shirt, with a tiny brass coffee-bean pin on the strap.
- **Expression (1 — `warm`):** Calm, observant, approachable understated smile that works seamlessly across thoughtful, humorous, and emotional dialogue lines.

---

## 5. Poses & Props

- **Pose (`bust`):** Three-quarter head-and-shoulders bust facing slightly right (mirrored cleanly by `vn-runtime` if needed for RTL Arabic dialogue box anchoring).
- **Props:** Small brass coffee-bean pin on apron strap (no held items so the 128×128 icon stays ultra-readable).

---

## 6. Mini-Doll Spec

- **Not applicable.** Nour's 3 corner busts *are* already Nour's UI/map tokens.

---

## 7. Do / Don't List

- **DO** keep facial structure gently androgynous so players selecting `masc`, `fem`, or `neutral` Arabic grammar all feel represented.
- **DO** ensure the 3 skin-tone variants share identical hair, apron, framing, and lighting so switching in New Game feels like a cohesive selector.
- **DON'T** generate full-body sprites for Nour (explicitly excluded by `characters.md` to save budget and preserve first-person VN intimacy).
- **DON'T** add heavy makeup, facial hair, or strongly gendered jewelry to the 3 shared busts (unless Marwan/Marko opt into 6 masc/fem busts per Open Question #2).

---

## 8. Asset IDs & File Names (`vn-tools`)

| # | Logical Asset ID | File Name | Batch |
| :---: | :--- | :--- | :---: |
| 1 | `nour.apron.bust.warm_light` | `char_nour_apron_bust_warm_light.png` *(PC Master A)* | Batch 4 |
| 2 | `nour.apron.bust.warm_medium` | `char_nour_apron_bust_warm_medium.png` | Batch 4 |
| 3 | `nour.apron.bust.warm_deep` | `char_nour_apron_bust_warm_deep.png` | Batch 4 |
