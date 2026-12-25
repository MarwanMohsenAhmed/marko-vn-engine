# Risks, Mitigations & Cut Lines — مقهى آخر الليل

A tiny team proving a new Rust VN engine cannot afford silent scope creep. This document lists the seven highest-probability risks, concrete mitigations, and **explicit cut lines** (what gets cut first without breaking the story, the economy, or the engine integration proof).

---

## 1. Risk Register & Mitigations

| # | Risk Category | Likelihood / Impact | What Could Go Wrong | Concrete Mitigation |
| :--- | :--- | :---: | :--- | :--- |
| **R1** | **Writing Volume & Burnout** | High / High | Even at 21 days (~32,000 AR words + ~35,000 EN words), writing 6 full quest chains + daily banter can stall if banter is over-branched. | Lock **80% of daily banter as gender-neutral** Egyptian Arabic; cap quest chapters strictly at **600–700 words**; reuse the `sub_brew_serve` subroutine so night-shift dialogue focuses on character beats rather than repetitive order phrasing. |
| **R2** | **Arabic RTL, Gender & Plural Bugs (`i18n`)** | High / High | Broken Arabic shaping on cheap Android ROMs, punctuation jumping across `{pc_name}` or `{egp}`, or missing 6-form plural keys crashing runtime. | Bundle one verified Arabic+Latin font (Cairo or IBM Plex Sans Arabic); enforce Unicode BiDi isolation (`\u2068...\u2069`) in `i18n`; make `vn-tools` fail CI if any key is missing AR/EN parity, any gender fallback, or any of the 6 Arabic plural forms. |
| **R3** | **Economy Imbalance (Too Easy or Soft-Lock)** | Medium / High | Players either hoard thousands of EGP by Day 10 (killing rent tension) or fall behind on Day 14 and feel stuck. | Run a **headless economy fuzzer** in `vn-tools` simulating 3 player profiles (Perfect / Good / Okay) across all 21 days before content freeze. Hard guarantee: **Complimentary Ice Water** + **Grace Deferral** make hard-locking mathematically impossible. |
| **R4** | **2D Art Bottleneck (142 Doll Layers + 9 BGs)** | High / Medium | Freelance illustrator delays or inconsistent layer registration (eyes/mouths misaligned across poses) stalls UI integration. | Build a **single shared PSD/template rig** for all 6 doll layers (`1024×1024` anchor grid) during the Vertical Slice; ship the VS with only **3 characters (34 layers) + 2 BGs** before commissioning Season 1 art. |
| **R5** | **Weak-Android Memory / Frame Drops** | Medium / High | Uncompressed PNGs or holding 4+ character atlases in VRAM crashes 2 GB RAM Android phones; frame drops break brewing timing. | Strict **WebP compression**, max **2 characters loaded simultaneously** (`<= 8.4 MB` VRAM), `<= 150 MB` APK ceiling, and **10 Hz tick-quantized brewing** with generous 700 ms sweet spots + Cozy Mode toggle. |
| **R6** | **Engine / Tooling Slip (`vn-tools` & UI)** | Medium / High | `vn-tools` validator or UI renderer takes longer than expected, blocking content authors from testing scenes. | Keep all story/sim/actor data in human-readable **TOML/JSON** with frozen ID prefixes (`vs_d1_*`, `ing_*`, `rec_*`) so writing and headless validation proceed in parallel while the UI/editor is still being built. |
| **R7** | **Tone / Cultural Drift in English Localization** | Medium / Low | Translating Egyptian warmth literally sounds stiff in English, or over-localizing strips away Alexandria's identity. | Keep cultural anchor terms (*ahwa*, *kanaka*, *karkadeh*, *sahlab*, *Nawa*, *Corniche*) with natural context clues rather than footnotes; translate rhythm and warmth rather than word-for-word idioms. |

---

## 2. Explicit Cut Lines (What Cuts First Without Breaking the Game)

If schedule or budget tightens during Season 1, cut strictly in **Tier A → Tier B → Tier C** order. **Never** cut below Tier C (the Vertical Slice / Engine Proof floor).

### Tier A — Safe Polish Cuts (Saves ~20% Art & ~15% Writing; Zero Narrative or Engine Loss)
1. **Cut 4 of 6 Event CGs** → Keep only **2 CGs** (Title Card + Friday 3 Letter/Oud Finale); stage Friday 1, Friday 2, and Nadia's song using paper-doll actors + warm lighting overlays. *(Saves ~15% illustration cost.)*
2. **Cut Friday 3rd Outfit on the 3 Core Characters** → Drop everyone in the main cast to **2 outfits** (Work/Default + Friday/Casual). Still proves `vn-actor` outfit switching 100%, saves **9 outfit layers + 3 hair swaps**.
3. **Cut Optional Romance Sub-Flags (Salma & Tarek)** → Keep their arcs strictly warm friendship/mentorship. Saves ~1,500 words/language of branch dialogue with zero impact on endings.
4. **Cut 2 of 6 Music Loops** → Reuse Café Chill (pitch/tempo-neutral) for Closing and Corniche; keep **4 loops** (Title, Day Market, Night Café, Mystery Oud).

### Tier B — Medium Scope Cuts (Saves ~30% Writing & ~25% Art; Core Mystery & All 6 Engine Crates Still Intact)
5. **Drop from 6 Main + 4 Minor → 5 Main + 3 Minor:**
   - Merge **Youssef's** Lost-and-Found deliveries into **Hoda** (who already visits the alley).
   - Keep **Hosny, Salma, Karam, Nadia, Tarek, Farid**? If one main cast member must be trimmed to hit a hard deadline, fold **Karam's** 1992 storm clue into **Hosny's** harbor tram memory and make Karam a 1-outfit minor regular (saves 18 doll layers + ~2,600 words/language while preserving the 5-clue mystery via 4 clues).
6. **Compress 21 Days → 14 Days (2 Full Egyptian Weeks, 2 Fridays + Finale):**
   - Friday 1 (Day 7) = First Sighting + Cassette trigger; Friday 2 (Day 14) = Spice Tin + Letter Climax.
   - Rebalance Rent to `2 × 500 EGP = 1,000 EGP` (arithmetic stays identical per week). Cuts ~30% of daily banter and filler shifts.
7. **Cut 2 of 8 Recipes:** Drop `rec_sahlab` and `rec_french_coffee` (keep 6 core recipes: Koshary Tea, Mint Tea, Karkadeh, Turkish Coffee, Tea with Milk, Cardamom Coffee). Still exercises single- and multi-ingredient `vn-sim` bundles completely.

### Tier C — Hard Floor (NEVER Cut Below This Line)
To remain an honest end-to-end proof of the Marko VN Engine, the build **MUST** keep:
- All **6 engine crates exercised** (`vn-story` branching + call/return + rollback barrier, `vn-actor` multi-layer dolls + schedules + stats, `vn-world` locations + day/night + quests, `vn-sim` EGP/Rep caps + shop overrides + recipes + 1 loot table, `vn-runtime` deterministic minigame + achievements + save/profile/undo, `vn-tools` validator + headless playthrough).
- **Both Arabic (RTL + 6-form plural + gender) and English** running from the exact same i18n key set.
- **At least 3 endings** (Solved + Kept, Solved + Sold, Unsolved + Respectful/Quiet) so branching payoff is genuinely tested.
