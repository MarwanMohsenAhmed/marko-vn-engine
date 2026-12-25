# Location Reference Sheet — شقة تيتا سعاد (Grandma Soad's Upstairs Flat)

- **Location ID:** `loc_flat`
- **Role:** Closing/Upstairs reflection (03:30–05:00), clue inspection desk, Day 15+ **Locked Spice Tin** mystery reveal (`ch_05_spice_tin` → `clue_letter`), sleep/save transition, and Dawn wake-up.
- **Canvas Spec:** `1920×1080` archival master PNG (16:9) → `1280×720` Android shipping WebP

---

## 1. Spatial Layout (16:9 Composition)

- **Camera Angle:** Intimate eye-level view inside a tiny, lovingly kept old Alexandrian second-floor apartment directly above the café, looking toward a tall shuttered balcony window and Grandma Soad's wooden writing desk/sideboard.
- **Left Third (`x: 0–34%`):** Vintage dark-wood wardrobe/shelf with framed old sepia photographs, folded embroidered quilt on the edge of a cozy wrought-iron bed, and a handmade kilim rug on worn patterned floor tiles.
- **Center (`x: 34–68%`):** **Grandma Soad's wooden desk & sideboard** positioned cleanly in the mid-ground under a warm shaded table lamp — holding a small journal, a decorative **vintage brass-and-enamel spice tin** (the false-bottom clue tin!), and space for Nour's collected clues.
- **Right Third (`x: 68–100%`):** Tall louvered Alexandrian wooden balcony doors (*shish*) slightly ajar with sheer lace curtains catching the sea breeze, showing the dark night sky (Night) or pale rose-gold sunrise over Bahary rooftops and sea (Dawn).

---

## 2. Key Story Props

- **Vintage Spice Tin on Desk/Shelf:** Visual foreshadowing for Chapter 5 (`ch_05_spice_tin`) when Tarek's brass key unlocks Laila's 1993 letter.
- **Louvered *Shish* Balcony Doors w/ Lace Curtains:** Quintessential old Alexandrian apartment architecture.
- **Warm Table Lamp & Cozy Kilim Rug:** Emotional contrast to the tiring Cairo office life Nour left behind — feels like inherited home.

---

## 3. Color Palette (Hex Codes)

| Role | Night Variant Hex | Dawn Variant Hex | Usage |
| :--- | :---: | :---: | :--- |
| Window Sky | `#122636` | `#E8B48E` / `#9CB8CC` | Night sea sky vs. soft rose-gold Alexandria dawn |
| Interior Plaster | `#A89B87` | `#DFD4C2` | Aged cream plaster walls |
| Warm Wood | `#4A3022` | `#63422E` | Desk, wardrobe, louvered shutters |
| Lamp / Sun Glow | `#E5A44E` | `#F5D69E` | Intimate bedside/desk lamp vs. morning sunbeams |
| Textile Accents | `#7D3B3A` / `#3C6369` | `#994B49` / `#4E7E85` | Kilim rug, embroidered quilt, lace curtains |

---

## 4. Time Variants (2 BGs)

| File Name (`vn-tools`) | Phase Usage | Lighting Mood | Batch |
| :--- | :--- | :--- | :---: |
| `bg_flat_night.png` | Closing reflection (03:30–05:00), Clue Desk, Chapter 5 Spice Tin reveal | Quiet warm amber desk lamp in deep indigo-teal night; sea breeze gently lifting lace curtains | Batch 16 |
| `bg_flat_dawn.png` | Morning wake-up transitions, Day 21 Dawn Epilogue intro | Soft rose-gold and pale blue Alexandrian sunrise slanting through louvered *shish* shutters | Batch 17 |

---

## 5. Sprite Standing Zones & Floor Line

- **Primary Use:** Usually **character-free** (first-person Nour reflection, clue inspection overlay, sleep/save menu).
- **Floor Line (`y`):** Open tiled floor with flat woven kilim rug spans `y = 72–100%` in front of the desk so if an optional visitor or epilogue scene renders a sprite, feet ground cleanly at `y = 95–98%`.
- **What MUST Stay Empty:**
  - Lower-center foreground (`x = 18–82%`, `y = 68–100%`) kept uncluttered so the Closing Ledger card, Clue Inspector modal, and Save Slot UI sit cleanly without visual noise.

---

## 6. Do / Don't List

- **DO** evoke authentic nostalgic Alexandrian apartment warmth (louvered *shish* doors, vintage lace, patterned ceramic tiles, brass spice tin).
- **DON'T** make the flat look abandoned, dusty, or spooky — Grandma Soad kept it tidy and full of quiet love.
- **DON'T** paint readable handwriting on the desk papers or readable dates on photos.
