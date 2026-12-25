# مقهى آخر الليل — Last Night Café
**Reference & Integration-Proof Game Design Package for the Marko VN Engine**

- **Status:** Proposal for team review (Decision owners: Marwan & Marko)
- **Genre:** Cozy Mystery Visual Novel + Light Café Management Hybrid
- **Setting:** Bahary / Anfoushi, Alexandria, Egypt (present day, late autumn)
- **Languages:** Egyptian Arabic (source, light pan-Arab-readable dialect) + English (day-one localization parity)
- **Target Platform:** Weak Android first (2 GB RAM, 30 fps low-end SoC, offline-first, ≤ 150 MB install)
- **Rating:** All-ages (no explicit content; optional gentle romance never required for any ending)

---

## 1. One-Page Pitch

You inherit **«مقهى آخر الليل» (Last Night Café)**, your late grandmother Soad's six-table seaside *ahwa* tucked off the Alexandria Corniche, within earshot of the Raml Blue Tram bell. By day the alley sleeps; after midnight, it fills with night-shift workers, dawn fishermen, insomniac students, a retiring tram driver, and a former radio singer.

Each night you brew drinks, manage a tight Egyptian Pound (EGP) pantry, and listen. Serving the right drink with the right words at the right hour unlocks each regular's personal story—and gradually uncovers a 34-year-old mystery: **why did Grandma Soad keep Table 4 permanently reserved, and who is the polite stranger who sits there every Friday at 1:00 AM without ever ordering?**

This game is **not** a replacement for any existing Marko title. It is a purpose-built, shippable reference game designed to exercise every crate in the Marko VN Engine (`vn-story`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-tools`, and `i18n`) honestly, at a scope a tiny team of 2–4 people can finish without burning out.

### Audience & Session Length
- **Primary audience:** Arabic-speaking mobile/PC cozy-game and VN readers (ages 15–40) who love narrative management games (*Coffee Talk*, *VA-11 Hall-A*, *Good Pizza, Great Pizza*) and want a grounded, warm Egyptian setting rather than translated anime tropes.
- **Secondary audience:** English-speaking cozy indie players drawn to Mediterranean/Alexandrian atmosphere.
- **Session length:** **12–18 minutes per in-game day** (3–4 min Day prep + 7–10 min Night shift + 2–4 min Closing/Upstairs reflection). Designed for one-day-per-commute mobile sessions with instant save/resume.
- **Full Season 1 playthrough:** **4.5–6 hours** across 21 in-game days (plus ~1.5 hours of replay value via alternate branches and endings).

---

## 2. Pushing Back on the Brief — What We Changed and Why

The original brief is strong on tone, premise, and engine coverage, but **five specific brief assumptions would break a tiny-team, weak-Android reference project** if followed blindly. Below is where we argue against the brief and the better design adopted across all seven documents.

| Brief Assumption | Why It Fails for a Tiny Team / Weak Android | Better Design Adopted Here |
| :--- | :--- | :--- |
| **1. 30-day Season 1 arc** | 30 days = 4+ weeks. At ~1,500 Arabic words/day, that demands **45,000–60,000 words/language** (90k–120k AR+EN) and forces 9–12 filler nights where the mystery stalls and the brewing loop turns repetitive. | **21 days (3 full Egyptian weeks: Saturday Day 1 → Friday Day 21).** Each Friday is an exact Act climax (Friday 1: First Sighting; Friday 2: First Contact; Friday 3: Resolution). Cuts ~30% writing bloat, eliminates filler nights, and keeps Season 1 at **~32,000 Arabic words**. Days 22–30 move to Stretch ("Winter Nawa Epilogue"). |
| **2. Full 3 outfits (work/casual/Friday) across 6–8 main cast** | 8 main × 3 outfits = 24 outfit sets + 4 minor = 28 outfits. At 6 doll layers each, that balloons to **260–340 art layers**, blowing both the art budget and 2 GB Android texture memory. | **6 Main + 4 Minor (10 total)**, using tiered outfit budgets: **3 core characters** get all 3 outfits (proving `vn-actor` multi-outfit switching completely), **3 main characters** get 2 outfits, and **4 minor characters** get 1 outfit + expression swaps. Saves **~42% character art cost** with zero loss of engine test coverage. |
| **3. 6 locations × full day/night painted BGs** | Painting Day + Night + Dawn for 6 locations = 12–18 full illustrations, bloating both budget and APK size. | Keep **all 6 `vn-world` locations**, but paint **9 base backgrounds** (3 locations have Day+Night variants; 3 are time-locked to their natural phase—Market is Day/Evening, Tram Station is Night, Flat is Night/Dawn) plus lightweight engine color-grade tinting for dawn/dusk. Saves **~33% BG art cost** and ~35% texture RAM. |
| **4. Reflex-timing coffee minigame** | Millisecond reflex timing breaks under weak-Android frame drops (20–30 fps spikes), hurts accessibility, and complicates deterministic replay verification. | **Tick-quantized step brewing (10 Hz logical ticks)** combining **Recipe Memory + Heat-Step Timing** (wide 600–900 ms / 6–9 tick sweet spots) plus a built-in **Cozy Mode** (pure recipe memory, zero reflex penalty). Inputs are recorded as `(tick, action)`, making headless replay 100% deterministic. |
| **5. Ending 3 = "Stranger never approached"** | An ending triggered solely by failing to interact with Table 4 feels like an accidental soft-lock or missed tutorial, not an authored choice. | **4 intentional endings:** (1) *The Light Stays On* (Solved + Thrives), (2) *A New Key* (Solved + Sold with dignity), (3) *Table Four Still Waits* (Thrives + Player consciously respects Farid's silence or misses key proof—bittersweet, not broken), (4) *The Last Cup* (Debt unpaid + Unsolved—gentle winter closure with replay hook). |

We also add a **Weak-Android Technical Budget** (omitted from the brief) and concrete **Arabic RTL / 6-form plural / grammatical gender** rules so `vn-tools` and `i18n` are tested against real Arabic edge cases from Day 1.

---

## 3. Scope Tiers

| Tier | Playable Content | Purpose | Estimated Calendar Time (2–3 Devs + 1 Writer + 1 Freelance Artist) |
| :--- | :--- | :--- | :--- |
| **Tier 1: Vertical Slice (VS)** | Day 1 (Day prep + Night 1 shift + Closing), 2 locations (Café Floor, Mansheya Market), 3 characters (Hosny, Salma, Saber), 1 quest, 1 shop transaction, brewing minigame stub, 1 achievement, save/load/undo, headless script. | End-to-end proof of all 6 engine crates + validator + Arabic/English i18n pipeline. | **3–4 weeks** |
| **Tier 2: Season 1 (Shippable MVP)** | Full 21-day arc (3 Fridays), all 6 locations, 6 main + 4 minor cast, 6 full quest chains, 8 recipes, 2 loot tables, 12 achievements, 4 endings, full AR + EN localization. | Complete commercial/portfolio reference release on Android + PC. | **14–18 weeks** (post-VS) |
| **Tier 3: Stretch (Post-Launch / v1.1)** | Days 22–30 ("Winter *Nawa* Epilogue" week), 2 bonus recipes, Endless Cozy Night mode, ambient rain shader/SFX layer, optional light Arabic voice barks (short greetings only, ≤ 20 MB). | Retention, replayability, and showcase polish if Season 1 lands well. | **4–6 weeks** (optional) |

---

## 4. Production Budget Estimate (Justified with Arithmetic)

### 4.1 Asset Counts & Weak-Android Memory Budget
Target device ceiling: **2 GB RAM Android (Android 10+), 1280×720 logical canvas, WebP lossy/lossless textures, OGG Opus audio at 64–96 kbps**.

| Asset Category | Vertical Slice | Season 1 (21 Days) | Stretch (+9 Days) | Arithmetic & Weak-Android Justification |
| :--- | :---: | :---: | :---: | :--- |
| **Backgrounds (1280×720 WebP)** | 2 | 9 | 11 | Café Floor (Day, Night), Kitchen (Night), Corniche (Day, Night), Market (Day), Tram Station (Night), Flat (Night, Dawn) = **9 BGs**. At ~220 KB/WebP = **~2.0 MB** disk; 1 active BG in VRAM (RGBA8888 1280×720) = **3.7 MB**. |
| **Paper-Doll Character Layers (max 6 layers/char)** | 3 chars (~34 layers) | 10 chars (142 layers) | 10 chars (+12 winter layers) | Layer stack: (1) Base body, (2) Outfit, (3) Eyes/brows, (4) Mouth, (5) Hair/headwear, (6) Prop/overlay. **Math:** 3 core chars × (1 base + 3 outfits + 5 eyes + 5 mouths + 2 hair/hat + 2 props) = 3 × 18 = **54 layers**; 3 main chars × (1+2+5+4+1+2) = 3 × 15 = **45 layers**; 4 minor chars × (1+1+3+3+1+1) = 4 × 10 = **40 layers**; PC portrait bust (optional icon, 3 variants) = **3 layers**. Total = **142 layers**. Packed into 1024×1024 atlases (~14 sheets @ 350 KB WebP) = **~4.9 MB** disk; max 2 characters on screen = **≤ 8.4 MB VRAM**. |
| **Event CGs (Key Story Moments)** | 0 (1 title card) | 6 | 9 | 1 Title + 3 Friday Table-4 milestones + 1 Oud/Nadia duet + 1 Finale letter reveal = **6 CGs** (~280 KB WebP each = **1.7 MB**). |
| **UI / Drink Icons / Props** | 25 | 65 | 80 | 8 drinks, 8 ingredients, 12 achievement badges, 15 clues/items, 22 UI chrome/minigame sprites. Packed into 2 atlases = **~1.2 MB**. |
| **Music Loops (OGG Opus 96 kbps)** | 2 | 6 | 8 | Title/Corniche, Day Market, Night Café Chill, Brewing Loop, Mystery/Friday Oud, Epilogue. Avg 2.5 min × 96 kbps (~1.8 MB each) = **~10.8 MB**. |
| **SFX & Ambient Loops (OGG 64 kbps)** | 12 | 35 | 45 | Tram bell, sea waves, kanaka simmer, cup clink, door chime, coins, paper rustle, UI taps (~40–150 KB each) = **~3.5 MB**. |
| **Total Media Footprint** | **~6 MB** | **~24.1 MB** | **~32 MB** | Leaves huge headroom under our **150 MB APK ceiling** (even with Rust binary + Arabic/Latin fonts ~12 MB, total build ≈ **38–45 MB**). Peak RAM stays **≤ 95 MB** (well below 180 MB weak-Android budget). |

### 4.2 Word Count Budget (Per Language)
Target reading speed on mobile: ~150 Arabic words/minute (with choices and brewing pauses).

| Component | Vertical Slice (AR Words) | Season 1 (AR Words) | Arithmetic Breakdown |
| :--- | :---: | :---: | :--- |
| **Main Story & Friday Milestones** | 1,400 | 7,500 | Opening (1,400) + 3 Fridays (3 × 1,200 = 3,600) + 4 Endings (4 × 625 = 2,500). |
| **6 Main Character Quest Chains** | 1,200 (Hosny Q1 + Salma intro) | 15,600 | 6 characters × 4 quest chapters × 650 words/chapter = **15,600 words**. |
| **Daily Night-Shift Orders & Banter** | 800 | 5,400 | 6 main + 4 minor × ~9 short order/reaction variations × 60 words = **5,400 words**. |
| **Day Locations, Market & Flavor** | 400 | 2,100 | 6 locations × 350 words of rotating day/evening beats and market haggling. |
| **UI, Recipes, Clues, Achievements, Tutorial** | 350 | 1,400 | ~220 UI keys + 8 recipes + 15 clue descriptions + 12 achievements + help text. |
| **Total per Language (Arabic)** | **4,150 words** | **32,000 words** | Fits the VS target (3,000–5,000 AR words) and keeps Season 1 doable for 1 lead writer in 8–10 weeks (~550–650 words/day, 5 days/week). |
| **Total Both Languages (AR + EN)** | **~8,300 words** | **~64,000 words** | English runs ~1.05×–1.15× Arabic word count (~35,000 EN words). |

### 4.3 Tiny-Team Cash / Effort Estimate (Season 1)
Assuming Marwan + Marko handle engine/tools/integration in-house:
- **Writing & Arabic/English Localization:** 1 writer/translator (~10 weeks part-time or in-house).
- **2D Art (9 BGs + 142 doll layers + 6 CGs + 65 icons):** 1 freelance 2D generalist/illustrator (~8–10 weeks; estimated **$3,500–$6,000** at regional MENA indie rates, or sweat equity).
- **Audio (6 loops + 35 SFX):** 1 freelance composer/sound designer or curated CC0/royalty-free SFX + bespoke Oud/Alexandrian music (~**$800–$1,500**).
- **QA & Headless Validation:** Automated via `vn-tools` playthrough scripts + 2 weeks human mobile testing on a real 2 GB Android phone.
