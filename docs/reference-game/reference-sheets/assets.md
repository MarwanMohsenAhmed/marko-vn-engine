# Asset Sheets Specification — Drinks, Ingredients, Clues, Props, Achievements & Minigame

This specification covers every non-character, non-background visual asset for **Last Night Café** Season 1, designed for **Google Flow / Nano Banana 3** icon-sheet generation.

---

## 1. Multi-Asset Generation Rule (Why Sheets Work Here, Unlike Sprites)

- **Safe for Sheets (9 Generations → 44 Illustrated Assets):** Static small icons (`128×128` to `256×256` shipping size) require zero cross-frame skeletal registration. Generating **4 to 6 distinct items per 1024×1024 transparent PNG sheet** with generous empty padding between cells yields crisp gouache detail and cuts Flow spend from 44 generations down to **9 generations** (`-79.5%`).
- **Hard Cap per Sheet:** **Never exceed 6 items per 1024×1024 sheet** (4 items in a `2×2` grid for high-detail drinks/ingredients/minigame props; 6 items in a `3×2` grid for clues/props/medallions). Packing 12–20 icons into one Nano Banana 3 pass smears linework and fuses silhouettes.
- **NOT Generated in Flow (UI Chrome Boundary):** `README.md` listed 22 UI chrome sprites (dialogue boxes, buttons, energy bars, star icons, 9-slice frames). **Do NOT generate UI chrome in Flow** — AI-generated 9-slice frames produce uneven corners and break Arabic RTL mirroring. Build UI chrome cleanly in engine code/vector (`vn-runtime` / `egui` / SVG-to-PNG primitives).

### Shared Icon Style Lock
> Warm hand-painted 2D visual-novel game item icon sheet, soft gouache and crisp ink outlines, cozy Mediterranean amber-and-teal color harmony, centered isolated icons with generous empty transparent spacing between each item, no overlapping edges, clean readable silhouettes for mobile UI, transparent background PNG with real alpha, no background, no grid lines, no drop shadows, no checkerboard, no text, no labels, no numbers, no watermark.

---

## 2. Drinks (8 Recipes — 2 Sheets, 2×2 Grid Each)

- **Master Sheet:** `1024×1024` RGBA PNG → sliced via `vn-tools` to `256×256` archival icons → packed at `128×128` into `atlas_items.webp`.

### Sheet 1: `sheet_drinks_01.png` (Batch 17 — 4 items, 2×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Top-Left | `rec_koshary_tea` | شاي كشري / Koshary Tea | Clear faceted Egyptian glass tumbler of deep amber-ruby loose-leaf tea with gentle curling steam |
| Top-Right | `rec_mint_tea` | شاي بالنعناع / Mint Tea | Clear glass tumbler of golden-amber tea with vibrant fresh green mint sprigs tucked inside |
| Bottom-Left | `rec_karkadeh` | كركديه ساقع / Iced Karkadeh | Tall clear glass of jewel-deep crimson hibiscus tea with glistening ice cubes and light condensation |
| Bottom-Right | `rec_turkish_coffee` | قهوة تركي مظبوط / Turkish Coffee | Classic small white-and-blue porcelain *fingan* cup and saucer with rich dark coffee and thick golden *wesh* foam |

### Sheet 2: `sheet_drinks_02.png` (Batch 17 — 4 items, 2×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Top-Left | `rec_tea_milk` | شاي بلبن / Tea with Milk | Classic glass mug of creamy caramel-beige tea with milk and soft warm steam |
| Top-Right | `rec_french_coffee` | قهوة فرنساوي / French Coffee | Medium warm ceramic café cup of frothy light-brown milk coffee with delicate foam swirl |
| Bottom-Left | `rec_sahlab` | سحلب بالمكسرات / Warm Sahlab | Sturdy cream ceramic mug of thick ivory Sahlab topped with cinnamon dust, crushed pistachios, and raisins |
| Bottom-Right | `rec_cardamom_coffee` | قهوة سادة بالحبهان / Cardamom Coffee | Ornate antique brass-rimmed *fingan* of dark plain coffee beside two whole green cardamom pods on the saucer |

---

## 3. Ingredients (8 Shop Items — 2 Sheets, 2×2 Grid Each)

- **Master Sheet:** `1024×1024` RGBA PNG → sliced to `256×256` → packed at `128×128` into `atlas_items.webp`.

### Sheet 3: `sheet_ingredients_01.png` (Batch 17 — 4 items, 2×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Top-Left | `ing_tea_leaf` | شاي كشري / Black Tea | Vintage painted metal tea caddy (no text) open slightly showing dark loose tea leaves |
| Top-Right | `ing_mint_fresh` | نعناع بلدي / Fresh Mint | Tied rustic bundle of crisp fresh green Alexandrian mint sprigs with twine |
| Bottom-Left | `ing_hibiscus` | كركديه أسواني / Hibiscus | Small open paper/cloth pouch spilling deep dried burgundy-crimson hibiscus flowers |
| Bottom-Right | `ing_milk` | لبن طازج / Fresh Milk | Old-fashioned clear glass milk bottle with cork/foil cap filled with creamy white milk |

### Sheet 4: `sheet_ingredients_02.png` (Batch 18 — 4 items, 2×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Top-Left | `ing_coffee_dark` | بن محوج غامق / Dark Coffee | Small folded brown kraft roastery bag tied with twine beside a tiny pile of roasted dark coffee beans |
| Top-Right | `ing_sahlab_mix` | خلطة سحلب / Sahlab Mix | Clear glass pantry jar filled with creamy white Sahlab powder, cinnamon stick, and nut topping |
| Bottom-Left | `ing_cardamom` | حبهان فاخر / Green Cardamom | Small hammered brass dish holding plump aromatic green cardamom pods |
| Bottom-Right | `ing_biscuit_kaak` | قراقيش هدى / Hoda's Biscuits | Small cloth-wrapped bundle of golden-baked sesame *qaraqeesh* Egyptian biscuits |

---

## 4. Clues & Story Props (12 Items — 2 Sheets, 3×2 Grid Each)

- **Master Sheet:** `1024×1024` RGBA PNG → sliced to `256×256` → packed at `128×128` (and `256×256` for Clue Inspector zoom).

### Sheet 5: `sheet_clues_main.png` (Batch 18 — 6 Core Mystery Items, 3×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Row 1 Col 1 | `clue_token` | تذكرة الترام النحاس / 1993 Brass Tram Token | Weathered round antique brass transit token with a tiny embossed tram silhouette (no readable numbers) |
| Row 1 Col 2 | `clue_logbook` | دفتر المينا / Harbor Storm Ledger | Salt-stained navy cloth-bound harbor logbook tied with frayed twine, slightly curled pages |
| Row 1 Col 3 | `clue_cassette` | شريط يا نور الفنار / 1991 Cassette Tape | Vintage cream-and-teal plastic audio cassette tape with blank aged paper label (no readable words) |
| Row 2 Col 1 | `clue_key` | مفتاح تيتا النحاس / Soad's Brass Tin Key | Tiny ornate antique brass skeleton key on a faded teal thread loop |
| Row 2 Col 2 | `clue_letter` | جواب ليلى ١٩٩٣ / Laila's Sealed 1993 Letter | Aged cream airmail envelope with faded red-and-blue edge stripes and a gently broken wax seal |
| Row 2 Col 3 | `prop_spice_tin` | علبة البهارات / Locked False-Bottom Spice Tin | Vintage ornate teal-and-brass rectangular spice tin with a tiny front keyhole |

### Sheet 6: `sheet_props_gifts.png` (Batch 18 — 6 Story & Loot Items, 3×2 grid)
| Cell | Item ID | Name (AR / EN) | Visual Spec |
| :---: | :--- | :--- | :--- |
| Row 1 Col 1 | `prop_tram_bell` | جرس الترام / Hosny's Miniature Tram Bell | Small gleaming brass Raml tram bell with dark wood handle (Day 19 gift) |
| Row 1 Col 2 | `prop_silver_coin` | عملة فضة قديمة / Farid's Vintage Silver Coin | Tarnished classic silver Egyptian coin with soft metallic sheen (Friday 3 climax) |
| Row 1 Col 3 | `loot_market_crate` | صندوق السوق / Market Mystery Crate | Small slatted wooden market crate bound with hemp rope, peeking burlap corner |
| Row 2 Col 1 | `prop_coaster` | كوستر قديم / Vintage Coaster | Worn painted tin café coaster with subtle Mediterranean tile motif |
| Row 2 Col 2 | `prop_postcard` | بطاقة الفنار / Lighthouse Postcard | Soft vintage gouache postcard showing the Ras El-Tin lighthouse at twilight (no text) |
| Row 2 Col 3 | `prop_ice_water` | مياه ساقعة / Complimentary Ice Water | Simple clear glass of chilled water with two ice cubes (0-cost fallback drink) |

---

## 5. Achievement Medallions (12 Badges — 2 Sheets, 3×2 Grid Each)

- **Master Sheet:** `1024×1024` RGBA PNG → sliced to `256×256` → packed at `96×96` into `atlas_ui.webp`.
- **Unified Medallion Style:** Circular aged-brass and Mediterranean-teal enamel pin badges with clear central symbolic emblems (no text).

### Sheet 7: `sheet_achievements_01.png` (Batch 18 — Core Gameplay Badges, 3×2 grid)
| Cell | Achievement ID | Emblem Motif |
| :---: | :--- | :--- |
| R1C1 | `ach_first_cup` | Steaming amber tea glass inside a brass laurel ring |
| R1C2 | `ach_rent_paid` | Neatly tied coin purse & brass café key |
| R1C3 | `ach_master_brewer` | Glowing copper *kanaka* with golden foam crown |
| R2C1 | `ach_market_bargainer` | Vintage brass balance scale tipped with cardamom pods |
| R2C2 | `ach_regulars_friend` | Two clinking tea glasses over a warm hearth |
| R2C3 | `ach_table4_keeper` | Small marble café table silhouette under a warm pendant lamp |

### Sheet 8: `sheet_achievements_02.png` (Batch 19 — Story & Character Climax Badges, 3×2 grid)
| Cell | Achievement ID | Emblem Motif |
| :---: | :--- | :--- |
| R1C1 | `ach_hosny_bell` | Miniature brass Raml tram bell |
| R1C2 | `ach_salma_heritage` | Architectural compass & arched seaside window |
| R1C3 | `ach_karam_felucca` | Wooden fishing boat (*felucca*) cresting a calm wave |
| R2C1 | `ach_nadia_encore` | Classic wooden *oud* & curling musical warmth motif |
| R2C2 | `ach_tarek_trust` | Small antique brass key crossed with a gentle crescent/lantern |
| R2C3 | `ach_light_stays_on` | Ras El-Tin lighthouse beaming golden light over dark sea |

---

## 6. Brewing Minigame Hero Props (4 Items — 1 Sheet, 2×2 Grid)

### Sheet 9: `sheet_minigame_kanaka.png` (Batch 19 — 4 items, 2×2 grid)
- **Master Sheet:** `1024×1024` RGBA PNG → sliced to `512×512` (downscaled to `256×256` for Android minigame overlay).
| Cell | Asset ID | Visual Spec |
| :---: | :--- | :--- |
| Top-Left | `mg_kanaka_pot` | Hammered copper Egyptian *kanaka* (long-handled coffee pot) viewed slightly from above-front |
| Top-Right | `mg_sand_pit` | Circular brass-rimmed hot sand-pit (*ramla*) bed glowing with warm amber embers underneath |
| Bottom-Left | `mg_foam_crown` | Rich golden-brown rising coffee foam swirl/ring (used to animate the Step 2 Lift sweet-spot) |
| Bottom-Right | `mg_sugar_spoons` | Three tidy brass coffee-sugar icons side by side: empty spoon (*Sada*), half-full spoon (*Mazbout*), heaped spoon (*Ziyada*) |

---

## 7. Code-Built UI Chrome (Zero Flow Generations)

Handled cleanly in `vn-runtime` / vector 9-slice primitives so Arabic RTL mirroring and high-contrast accessibility sliders (`gameplay.md` §5) work natively:
- Dialogue box container (semi-transparent `#101E28` @ 88% alpha, `1.5px` antique brass `#C49A45` border, adjustable opacity).
- Speaker name pill badge (color-coded to each character's primary hue anchor).
- Choice buttons, Energy bar, EGP counter pill, Reputation `0.0–5.0★` stars, Hint button, Cozy Mode toggle, Save/Load slot frames, and Night Ledger parchment card.
- Cast Map / Trust Tokens: Automated `128×128` circular head-and-shoulders crops from each character's approved Master Sprite PNG (zero extra Flow gens).
