# Location Reference Sheet — مقهى آخر الليل: الصالة (Café Floor)

- **Location ID:** `loc_cafe_floor`
- **Role:** Primary stage (~65% of Season 1 playtime); Night Shift serving floor, Table 4 Friday milestone scenes, Day Prep opening, Closing ledger.
- **Canvas Spec:** `1920×1080` archival master PNG (16:9) → `1280×720` Android shipping WebP (~220 KB, 3.69 MB VRAM)

---

## 1. Spatial Layout (16:9 Composition)

- **Camera Angle:** Eye-level wide interior looking slightly diagonally from behind/beside the service counter toward the marble tables and the open harbor-facing window.
- **Left Third (`x: 0–32%`):** Warm dark-wood service counter edge, shelves of glass tea tumblers, stacked spice tins, old vintage wall radio draped with Grandma Soad's crochet doily, dusty *oud* hanging high on the timber wall, framed black-and-white photos of old Raml blue trams.
- **Center (`x: 32–68%`):** Open checkered terrazzo tile floor (black-and-cream diamond/square tiles) with **two foreground marble-topped tables** pushed back into the mid-ground so the lower third remains open for character sprites.
- **Right Third (`x: 68–100%`):** **Table 4 (طرابيزة رقم ٤)** tucked beside the tall arched harbor window — small brass plaque glinting on its marble rim, single warm pendant lamp overhead, open wooden shutters looking out across the dark Bahary Corniche to the sea and the distant sweep of the **Ras El-Tin lighthouse**.

---

## 2. Key Story Props

- **Table 4 + Brass Plaque:** Must be visibly distinct by the right harbor window (no readable Arabic letters painted — just warm brass gleam).
- **Dusty *Oud* on Wall:** Hanging on left-mid wall behind the counter (triggers Madame Nadia's Day 4 guarded beat and Friday 3 climax).
- **Old Wall Radio w/ Crochet Doily:** On upper-left shelf (plays *«يا نور الفنار»* cassette on Friday 2).
- **Checkered Terrazzo Tiles & Bentwood Chairs:** Signature Alexandrian *ahwa* texture.
- **Framed B&W Raml Tram Photos:** Subtle background storytelling tying to Amm Hosny.

---

## 3. Color Palette (Hex Codes)

| Role | Night Variant Hex | Day Variant Hex | Usage |
| :--- | :---: | :---: | :--- |
| Deep Shadow / Night Sea | `#0E222E` | `#4A748C` | Harbor window exterior, deep corners |
| Warm Interior Amber | `#D99342` | `#E8C284` | Pendant lamp glow, morning window light |
| Aged Wood Counter | `#4A2E20` | `#5E3C2A` | Counter, wall paneling, bentwood chairs |
| Terrazzo Cream / Marble | `#D8CEBC` | `#EAE2D2` | Marble tabletops, checkered tiles |
| Terrazzo Charcoal | `#2F353B` | `#464D54` | Checkered tile contrast |
| Lighthouse / Brass Glow | `#F2C96B` | `#D4AA58` | Distant lighthouse beam, brass plaque/kanaka |

---

## 4. Time Variants (2 BGs)

| File Name (`vn-tools`) | Phase Usage | Lighting Mood | Batch |
| :--- | :--- | :--- | :---: |
| `bg_cafe_floor_night.png` | Night Shift (23:00–03:30), Closing, Fridays 1–3 | Warm amber pendant lamps against deep teal Mediterranean night; glowing lighthouse beam through right window | Batch 1 |
| `bg_cafe_floor_day.png` | Day 1 Opening (`vs_d1_open`), Day Prep (14:00–20:00) | Soft pale autumn morning/afternoon sunlight streaming through right harbor window; lamps off; peaceful sleeping café | Batch 15 |

*(Note: Closing/Dawn scenes reuse `bg_cafe_floor_night.png` with a lightweight engine blue-gold dawn tint overlay.)*

---

## 5. Sprite Standing Zones & Floor Line

- **Floor Line (`y`):** Clear tiled floor spans `y = 70%–100%` (`y = 756–1080` on 1920×1080). Character feet anchor at **`y = 95–98%`** (behind the bottom VN dialogue box, which occupies `y = 74–98%`).
- **Primary 1-Character Zone:** Center-left to center (`x = 35–60%`), leaving Table 4 visible on the right.
- **2-Character Dialogue Zones:** Left slot `x = 24%`, Right slot `x = 72%`.
- **What MUST Stay Empty:**
  - Lower-center foreground (`x = 20–80%`, `y = 65–100%`) must have **zero tall chairs, table legs, or foreground clutter** that would clip awkwardly in front of or behind character waists/legs.
  - Upper-center eye-level band (`x = 25–75%`, `y = 18–48%`) should avoid bright blinding lamp bulbs directly behind character heads so faces retain strong contrast on mobile.

---

## 6. Do / Don't List

- **DO** keep the café intimate (6 tables max, cozy lived-in Alexandrian *ahwa*, never a giant Starbucks or tourist bazaar).
- **DO** keep Table 4 visually clear on the right side so Friday scenes feel anchored.
- **DON'T** paint any people, silhouettes, or readable Arabic/English signs/menus on the walls.
- **DON'T** add neon LED strips or modern espresso machines (this is a traditional copper *kanaka* café).
