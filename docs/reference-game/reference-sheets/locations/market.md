# Location Reference Sheet — سوق المنشية: محمصة عم صابر (Mansheya Market & Roastery)

- **Location ID:** `loc_market`
- **Role:** Day Prep ingredient shopping (`vn-sim` Shop), Amm Saber's daily stock & Friday cardamom overrides, Market Mystery Crates, Youssef's Tue/Thu tips (`vs_d1_market` in Vertical Slice).
- **Canvas Spec:** `1920×1080` archival master PNG (16:9) → `1280×720` Android shipping WebP

---

## 1. Spatial Layout (16:9 Composition)

- **Camera Angle:** Warm eye-level view standing in a sun-dappled shaded Mansheya market alley directly facing the open wooden storefront of **Amm Saber's Coffee Roastery & Spice Shop (*Mahmasa*)**.
- **Left Third (`x: 0–32%`):** Open burlap sacks rolled down to reveal roasted dark coffee beans, green cardamom pods, crimson dried hibiscus, and golden spice mounds; wooden crates stacked neatly along the storefront base (visual cue for the `45 EGP` Market Mystery Crate).
- **Center (`x: 32–68%`):** Shaded stone alley threshold opening into the warm shop interior — vintage brass balance scale on a low timber counter in the mid-ground, warm hanging brass lanterns, soft shaded cobblestone foreground.
- **Right Third (`x: 68–100%`):** Arched weathered cream-plaster Mansheya colonnade wall, hanging dried mint bundles, wooden shutters, and a glimpse of sunlit afternoon market fabric awnings overhead.

---

## 2. Key Story Props

- **Rolled Burlap Sacks (Coffee, Cardamom, Hibiscus):** Instantly grounds the ingredient shop visually.
- **Wooden Market Crates (Left-Low):** Echoes `loot_market_crate`.
- **Vintage Brass Roaster & Scale (Mid-Back):** Establishes Amm Saber's craft pride.
- **Striped Canvas Sun Awnings (Upper Edge):** Classic Alexandrian Mansheya daytime warmth.

---

## 3. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Sunlit Awning / Warmth | Saffron Ochre | `#D99B43` | Filtered afternoon sunbeams, spice warmth |
| Burlap & Stone | Warm Sand Limestone | `#CBB89A` | Cobblestones, burlap sacks, plaster arches |
| Roasted Coffee Depth | Deep Espresso | `#3E2419` | Coffee beans, timber shelving, shop interior |
| Spice Accents | Crimson Hibiscus / Mint | `#8C2D36` / `#4E7A58` | Dried hibiscus petals, hanging fresh mint |
| Shade / Cool Contrast | Mediterranean Slate Teal | `#355360` | Shaded alley depths, weathered shutters |

---

## 4. Time Variants (1 BG)

| File Name (`vn-tools`) | Phase Usage | Lighting Mood | Batch |
| :--- | :--- | :--- | :---: |
| `bg_market_day.png` | Day Prep (14:00–20:00) — Vertical Slice `vs_d1_market` + daily shopping | Warm dappled afternoon Alexandrian sunlight filtering under canvas awnings into a cozy shaded spice storefront | Batch 15 |

---

## 5. Sprite Standing Zones & Floor Line

- **Floor Line (`y`):** Shaded cobblestone market floor spans `y = 70–100%`. Character feet anchor at **`y = 95–98%`**.
- **Primary Shopkeeper Zone (Amm Saber):** Left-center (`x = 28–42%`) when the `vn-sim` Shop panel opens on the right (or mirrored cleanly for RTL Arabic where the shop list sits on the left and Saber stands at `x = 64–74%`).
- **2-Character Zone (Saber + Youssef):** Left `x = 26%`, Right `x = 72%`.
- **What MUST Stay Empty:**
  - Center-foreground cobblestones (`x = 25–75%`, `y = 66–100%`) must remain clear of low sacks or baskets so sprites stand naturally and shop UI panels don't clash with noisy textures.

---

## 6. Do / Don't List

- **DO** depict a grounded, cozy Alexandrian Mansheya neighborhood *mahmasa* (warm limestone arches, neat burlap sacks, brass scales).
- **DON'T** turn it into a chaotic tourist souvenir souk with Aladdin lamps, carpets, or camels.
- **DON'T** paint readable Arabic/English price tags, chalkboards, or shop signs (zero gibberish text).
- **DON'T** paint any background shoppers or vendors.
