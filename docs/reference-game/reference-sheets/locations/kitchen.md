# Location Reference Sheet — ركن الكنكة والمطبخ (Café Kitchen & Sand-Pit Stove)

- **Location ID:** `loc_kitchen`
- **Role:** Day Prep pantry check, Hoda's kitchen pass-through, and the backdrop behind the deterministic **Kanaka Brewing Minigame** (`gameplay.md`).
- **Canvas Spec:** `1920×1080` archival master PNG (16:9) → `1280×720` Android shipping WebP
- **Design Resolution Note:** `README.md` locked Kitchen to Night, while `gameplay.md` visits Kitchen in both Day Prep and Night Shift. Painting `bg_kitchen_warm.png` as a **curtained, warm amber-lit interior alcove** lets this single BG serve both Day Prep and Night Shift cleanly with zero extra BG cost.

---

## 1. Spatial Layout (16:9 Composition)

- **Camera Angle:** Slightly closer medium-wide interior looking across the weathered wooden preparation counter toward the recessed copper sand-pit stove (*ramla*) alcove.
- **Left Third (`x: 0–30%`):** Open timber pantry shelves stocked with glass jars of dark coffee, black tea tins, dried crimson hibiscus petals, green cardamom jars, and a bunch of fresh mint in a ceramic pitcher.
- **Center (`x: 30–70%`):** The iconic **brass-rimmed copper sand-pit stove (*kanaka* burner)** set into a worn white-and-teal tiled counter, glowing softly with warm under-lit embers, with hanging hammered copper *kanakas* on a brass rail above.
- **Right Third (`x: 70–100%`):** Small curtained wooden pass-through window to the alley (where Hoda drops off warm *qaraqeesh* biscuits) and a clean stack of Egyptian faceted tea glasses and ceramic demitasse cups.

---

## 2. Key Story Props

- **Copper Sand-Pit Stove (*Ramla*):** Central visual anchor of the brewing minigame.
- **Row of Hanging Hammered Copper *Kanakas*:** Distinct silhouette along the upper-center wall.
- **Labeled-Free Glass Spice & Coffee Jars:** Visually communicate the 8 ingredients without readable text.
- **Alley Pass-Through Window w/ Cotton Curtain:** Warm neighborhood connection to Hoda's bakery.

---

## 3. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Stove / Ember Glow | Warm Kanaka Amber | `#E0913A` | Sand-pit heat glow, warm counter rim light |
| Copper & Brass | Burnished Copper | `#B86B3B` | Hanging *kanakas*, stove trim |
| Wall Tile Accent | Faded Alexandrian Teal | `#345E66` | Vintage ceramic backsplash tiles |
| Tile Cream | Aged Plaster Cream | `#DDD3BF` | Upper walls, checkered backsplash |
| Timber Counter | Deep Walnut Wood | `#3D261B` | Pantry shelves, counter base |
| Shadow Depth | Warm Espresso | `#1E1716` | Deep under-shelf shadows |

---

## 4. Time Variants (1 BG)

| File Name (`vn-tools`) | Phase Usage | Lighting Mood | Batch |
| :--- | :--- | :--- | :---: |
| `bg_kitchen_warm.png` | Day Prep (14:00–20:00) & Night Shift Brewing (23:00–03:30) | Cozy, window-curtained amber-and-copper interior glow; timeless across day and night | Batch 15 |

*(Engine maps both `loc_kitchen` Day and Night phases to `bg_kitchen_warm.png`, optionally applying a subtle +8% brightness lift during Day Prep.)*

---

## 5. Sprite Standing Zones & Floor Line

- **Primary Use:** Usually **character-free** during the Kanaka Brewing Minigame (minigame UI overlays center-lower `x = 15–85%`, `y = 45–95%`).
- **Hoda Pass-Through Zone:** When Hoda visits during `loc_kitchen`, her sprite stands at **`x = 68–76%`**, framed cleanly against the calm upper-right tiled wall.
- **What MUST Stay Empty:**
  - Lower-center foreground (`x = 20–80%`, `y = 58–100%`) must stay clear and softly darkened/calm so the interactive brewing minigame controls (ingredient tray, foam gauge, «ارفع الكنكة» button) read with ≥ 4.5:1 contrast on mobile.

---

## 6. Do / Don't List

- **DO** showcase authentic Egyptian *ahwa* craft (sand-pit stove, hammered copper *kanakas*, glass tea tumblers, ceramic demitasse cups).
- **DON'T** include modern commercial stainless-steel espresso machines or readable jar labels.
- **DON'T** clutter the lower foreground with busy pots that fight the brewing minigame UI.
