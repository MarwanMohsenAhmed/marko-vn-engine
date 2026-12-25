# Location Reference Sheet — محطة ترام الرمل (Raml Blue Tram Station)

- **Location ID:** `loc_tram_station`
- **Role:** Amm Hosny's Day/Dusk visits (Mon/Wed/Fri), Q2 «صوت الجرس» route stories, emotional tie to Laila's 1993 midnight tram ride (`clue_token`), and Day 19 retirement transition.
- **Canvas Spec:** `1920×1080` archival master PNG (16:9) → `1280×720` Android shipping WebP
- **Design Resolution Note:** `README.md` locked Tram Station to Night, whereas `characters.md` schedules Hosny here during Day Phase (14:00–20:00) and Q2 explicitly says *"Visit the Tram Station at dusk"*. Painting **`bg_tram_station_dusk.png`** (rich golden-amber twilight meeting deep blue-hour sky) matches both late Day Prep and Night seamlessly while holding the total BG count at 9.

---

## 1. Spatial Layout (16:9 Composition)

- **Camera Angle:** Eye-level wide platform perspective looking down the twin steel tram rails under a classic weathered iron-and-wood Alexandria Raml Tram canopy.
- **Left Third (`x: 0–34%`):** Stationary iconic **vintage Alexandrian Blue & Cream double-car Raml Tram** parked along the left track with warm glowing interior windows, brass bell visible near the cab roof, and overhead catenary wires receding gently.
- **Center (`x: 34–70%`):** Open worn stone-paved waiting platform receding cleanly into twilight trees and classic Italianate-Alexandrian apartment balconies glowing softly in the distance.
- **Right Third (`x: 70–100%`):** Wrought-iron canopy pillar, wooden slat waiting bench, warm amber globe station lantern casting a gentle pool of light onto the platform.

---

## 2. Key Story Props

- **Vintage Raml Blue Tram (Left Mid-Ground):** Unmistakable Alexandrian blue-and-cream livery, warm interior light, iconic silhouette (zero readable route numbers/text).
- **Wrought-Iron Canopy & Globe Lanterns:** Nostalgic mid-century Alexandria transit charm.
- **Wooden Waiting Bench (Right):** Grounds quiet conversations with Hosny before his retirement.

---

## 3. Color Palette (Hex Codes)

| Role | Color Name | Hex | Usage |
| :--- | :--- | :---: | :--- |
| Twilight Sky | Blue-Hour Indigo | `#243D56` | Upper dusk sky |
| Horizon Sunset Glow | Muted Apricot Gold | `#D99352` | Low horizon sunset band |
| Tram Livery | Iconic Raml Blue | `#2A5E8A` | Vintage tram body |
| Tram Trim | Weathered Cream | `#E4D9C2` | Tram upper stripe & window frames |
| Platform Stone | Cool Twilight Slate | `#58616B` | Platform paving, rails |
| Lantern Glow | Warm Station Amber | `#F0BA63` | Globe lamps, tram interior windows |

---

## 4. Time Variants (1 BG)

| File Name (`vn-tools`) | Phase Usage | Lighting Mood | Batch |
| :--- | :--- | :--- | :---: |
| `bg_tram_station_dusk.png` | Day Prep late afternoon/dusk (14:00–20:00) & Night Q2/Q4 beats | Warm golden-hour horizon fading into deep blue twilight; station lanterns and tram windows newly lit | Batch 16 |

---

## 5. Sprite Standing Zones & Floor Line

- **Floor Line (`y`):** Open stone platform spans `y = 68–100%`. Character feet anchor at **`y = 95–98%`**.
- **Primary 1-Character Zone (Hosny):** Center-right (`x = 46–64%`) on the open platform, allowing the iconic Blue Tram on the left to remain clearly visible beside him!
- **2-Character Dialogue Zones:** Left `x = 30%`, Right `x = 70%`.
- **What MUST Stay Empty:**
  - Center platform (`x = 34–74%`, `y = 65–100%`) free of turnstiles, ticket kiosks, or trash bins blocking character legs.

---

## 6. Do / Don't List

- **DO** make the Raml Blue Tram authentic to Alexandria's classic blue-and-cream streetcars (curved front, overhead pantograph, warm wood-trimmed windows).
- **DON'T** paint a modern European bullet tram or Cairo metro train.
- **DON'T** add readable Arabic/English station nameboards, ads, or route numbers.
- **DON'T** paint waiting passengers or a driver inside the tram cab.
