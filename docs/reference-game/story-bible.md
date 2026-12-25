# Story Bible — مقهى آخر الليل (Last Night Café)

## 1. Premise & Setting

**Location:** An alley off the **Bahary / Anfoushi Corniche** in Alexandria, Egypt, late autumn (October–November, just before the winter *Nawa* storms). Across the street, the sea wall smells of brine and roasted lupini beans (*termis*); two blocks inland, the **Raml Blue Tram** rings its brass bell every twenty minutes.

**The Café:** **«مقهى آخر الليل»** — six marble-topped tables, checkered terrazzo tiles, a copper *kanaka* sand-pit stove, an old wall radio that only gets clear reception after midnight, and **Table 4 (طرابيزة رقم ٤)** by the harbor window. A small brass plaque bolted to Table 4 reads **«محجوزة» (Reserved)**.

**The Hook:** Two months ago, your grandmother **تيتا سعاد (Grandma Soad)** passed away at 78. Her will leaves you the café and the tiny flat above it, with two realities attached:
1. **The Practical Clock:** Three overdue municipal/rent installments totaling **1,500 EGP** (`500 EGP` due every Friday: Days 7, 14, and 21). If you'd rather walk away, real-estate broker **Ostaz Magdy** has a standing **5,000 EGP** buyout offer on behalf of a boutique-hotel developer.
2. **The Strange Clause:** *"Never move Table 4, never remove the plaque, and never ask the Friday guest to pay."*

Every **Friday at 01:00 AM**, a quiet older gentleman (**Ostaz Farid, 68**) sits at Table 4, places a folded newspaper and a brass pocket watch on the marble, watches the Ras El-Tin lighthouse sweep across the water for an hour, orders nothing, and leaves before dawn.

---

## 2. Core Themes

- **Unspoken things vs. gentle truth:** How people who love each other sometimes stay silent to "protect" one another—and how that silence calcifies into decades.
- **Third places in a changing city:** The quiet dignity of neighborhood cafés, blue trams, and night-shift workers in an Alexandria being reshaped by luxury real estate.
- **Earned intimacy without intrusion:** You cannot force a stranger to open up. Listening, remembering someone's drink, and respecting boundaries unlock more than interrogation ever could.
- **Inherited weight vs. chosen home:** Deciding whether to keep a grandmother's café because you love it—or let it go without guilt.

---

## 3. Central Mystery — Full Spoilers (Team Eyes Only)

### What Happened in 1992–1993
- **1991–1992:** **Farid**, then a 34-year-old marine surveyor and amateur *oud* composer, was engaged to Soad's younger sister, **ليلى (Laila)**. Every Friday at 1:00 AM, when Farid's coastal survey tugboat cleared the Ras El-Tin breakwater, he walked straight to Soad's café and sat at **Table 4** for a cup of **plain cardamom coffee (قهوة سادة بالحبهان)**. Madame Nadia (then a young Alexandria Radio singer) even recorded a private cassette demo of a love song Farid wrote for Laila: **«يا نور الفنار» (*O Light of the Lighthouse*)**.
- **October 1992 (*Nawat al-Saliba*):** A freak autumn gale disabled Farid's tugboat off the coast. **El-Rayes Karam** (then a 18-year-old deckhand) was aboard the harbor launch that helped tow the vessel, which was then diverted to Crete for emergency hull repairs and a two-week quarantine. Because of a clerical telegraph error at the port office, Farid's name appeared on a preliminary missing-at-sea bulletin.
- **Early 1993:** Devastated and pressured by a strict father, Laila agreed to join relatives in Marseille. On the night she left, **Amm Hosny** drove the late Raml Tram that carried her to the harbor gate; she dropped a small brass tram token and left a **sealed goodbye letter** with Soad to give to Farid "if the sea ever gives him back."
- **The Mistake:** Four weeks later, Farid walked back into Alexandria alive. Soad panicked. Laila had already sailed; the letter explained she was leaving for good and begged him not to wait for her. Believing the letter would shatter Farid after surviving the storm, Soad **hid the letter** inside a false-bottomed spice tin in her upstairs flat and told Farid only that Laila had "moved away and wanted a clean break."
- **The 34-Year Truce:** Farid suspected Soad was hiding something, but he loved Soad like an older sister and saw the guilt in her eyes. Instead of confronting her, he began coming every Friday at 1:00 AM and sitting at Table 4 in silence—giving her space to tell him whenever she was ready. Soad kept Table 4 reserved and always kept cardamom in stock, waiting for the courage that never came before she fell ill.
- **Before She Died:** In her final week at Ras El-Tin Hospital, Soad entrusted a **small brass key** to her night-shift nurse **Tarek**, asking him to give it to her grandchild *only* if they truly cared about the people of the café.

### How the Player Solves It (5 Evidence Clues)
The player cannot brute-force Table 4. To unlock the full truth by Friday 3 (Day 21), the player must gather **at least 4 of 5 core clues** (`clue_count >= 4`, with `clue_letter` mandatory for the full reveal):

| Clue ID | Item / Discovery | Source Character & Unlock Condition | What It Proves |
| :--- | :--- | :--- | :--- |
| `clue_token` | **Brass Tram Token (1993)** | **Amm Hosny** (`trust >= 3`, Quest Step 2) | A young woman matching Laila's description took the midnight tram to the port in early 1993 and left a letter with Soad. |
| `clue_logbook` | **Harbor Storm Ledger** | **El-Rayes Karam** (`trust >= 3`, Quest Step 2) | Farid's boat wasn't lost in 1992—it was towed and delayed in Crete; the missing notice was a mistake. |
| `clue_cassette` | **Cassette: «يا نور الفنار»** | **Madame Nadia** (`trust >= 3`, Quest Step 2) | Farid composed this song for "Laila of Table 4"; playing it on the café radio softens Farid on Friday 2. |
| `clue_key` | **Soad's Brass Tin Key** | **Tarek** (`trust >= 3`, Quest Step 2) | Opens the locked false-bottom spice tin in Grandma Soad's upstairs flat. |
| `clue_letter` | **Laila's 1993 Letter + Soad's Confession** | **Upstairs Flat** (requires `clue_key` + `clue_count >= 2`) | Reveals the full truth: Laila's Marseille address, her love for Farid, and Soad's final request to hand it over. |

---

## 4. 21-Day Season Arc (Beat by Beat)

*(Structured into 3 Egyptian weeks: Saturday = Day 1, Friday = Day 7, 14, 21. Every day follows Day Prep → Night Shift → Closing.)*

### Week 1: «الباب مفتوح» — The Door Opens (Days 1–7)
*Goal: Learn the café, meet the regulars, survive Rent #1 (500 EGP), witness Friday 1.*

- **Day 1 (Sat) [Vertical Slice]:** Nour unlocks the café for the first time. Afternoon trip to Mansheya Market to buy starter stock from **Amm Saber**. First Night Shift: **Amm Hosny** (tutorial drink: Koshary Tea), **Salma** (Turkish Coffee Mazbout), and **Hoda** drops by with complimentary biscuits. Closing: Nour notices the brass **«محجوزة»** plaque on Table 4 and finds Soad's brief note.
- **Day 2 (Sun):** **El-Rayes Karam** arrives before dawn asking for strong dark coffee; introduces his broken boat motor. **Youssef** brings the first Lost-and-Found trinket.
- **Day 3 (Mon):** **Tarek** stops in after an ER shift, recognizing Nour as Soad's grandchild; drops the first hint that Soad spoke about Nour in her last days. **Ostaz Magdy** visits during Day Prep to introduce the 500 EGP Friday rent schedule and casually mentions the 5,000 EGP buyout.
- **Day 4 (Tue):** **Madame Nadia** visits for Mint Tea; notices the dusty *oud* hanging behind the counter and reacts sharply when Nour asks about it.
- **Day 5 (Wed):** First character quest beats unlock (Hosny's retirement blues; Salma sketching the café floor). Market introduces limited-stock **Cardamom** and **Market Crates**.
- **Day 6 (Thu):** **Hoda** warns Nour: *"بكرة الجمعة.. متنساش تجهز طرابيزة ٤"* ("Tomorrow's Friday—don't forget to wipe down Table 4"). Player can prep cardamom or leave it bare.
- **Day 7 (Fri — Act I Climax, Friday 1):**
  - **Day:** Rent #1 (`500 EGP`) collected by Magdy (if short, triggers *Grace Deferral*—never game over).
  - **01:00 AM:** **Ostaz Farid** enters for the first time. Sits at Table 4. Player chooses: (A) Approach and ask what he'd like (he politely declines: *"تسلم إيدك يا ابني/بنتي.. أنا بس قاعد شوية"*), (B) Silently leave a glass of water (`farid_respect +1`), or (C) Leave him completely alone (`farid_boundary +1`). He leaves at 02:00 AM.

### Week 2: «صدى قديم» — Old Echoes (Days 8–14)
*Goal: Connect the 1992–1993 memories across regulars, navigate Salma's conflict, survive Rent #2 (500 EGP), reach Friday 2.*

- **Day 8 (Sat):** Regulars react to Farid's Friday visit. **Hosny** mentions he's seen that wool coat before—at the old harbor tram stop.
- **Day 9 (Sun):** **Salma** discovers her father's real-estate firm is behind Magdy's buyout offer. She panics and asks Nour not to tell the regulars yet (branching choice: keep her secret `salma_trust +2` or ask her to confront Magdy `salma_courage +1`).
- **Day 10 (Mon):** **Karam** opens up about the 1992 *Nawa* storm if served Sahlab or Dark Coffee at Good+; unlocks `clue_logbook` lead.
- **Day 11 (Tue):** **Nadia** hums a melody while the café radio plays static; unlocks `clue_cassette` quest (fetching her old tape from the Corniche bench / her bag).
- **Day 12 (Wed):** **Hosny** shares the story of the 1993 midnight tram passenger and gives Nour `clue_token` (if `hosny_trust >= 3`).
- **Day 13 (Thu):** **Tarek** sees how Nour has kept the café warm for the regulars; if `tarek_trust >= 3`, he hands over **Soad's Brass Key (`clue_key`)** at Closing.
- **Day 14 (Fri — Act II Climax, Friday 2):**
  - **Day:** Rent #2 (`500 EGP`) due. Magdy raises urgency: *"العرض بتاع الـ ٥٠٠٠ جنيه صالح لآخر الجمعة الجاية."* ("The 5,000 EGP offer stands until next Friday.")
  - **01:00 AM:** **Farid** returns to Table 4.
    - If player has `clue_cassette` and plays it on the café radio, Farid freezes, closes his eyes, and speaks his first real conversation with Nour (`farid_opened = true`).
    - If player serves him **Cardamom Plain Coffee** without charging, `farid_trust +2` and he mentions Soad's name for the first time.

### Week 3: «نور الفنار» — Light of the Lighthouse (Days 15–21)
*Goal: Unlock the upstairs spice tin, resolve character arcs, decide the café's future, reach Friday 3 Climax.*

- **Day 15 (Sat):** **Upstairs Flat Investigation:** If player holds `clue_key` + ≥ 2 other clues, Nour opens Soad's locked spice tin and finds **Laila's 1993 Letter + Soad's Confession (`clue_letter`)**. (If the player doesn't have the key yet, they can still earn `tarek_trust >= 3` up through Day 19.)
- **Day 16 (Sun):** **Karam's Boat Launch:** Karam repairs his felucca (player can optionally chip in `100 EGP` or rally the regulars for free labor -> `+10 Rep`, Karam's arc climax).
- **Day 17 (Mon):** **Salma's Thesis Stand:** Salma submits her heritage café report to the Alexandria preservation committee, standing up to her father; Magdy's hotel deal loses its demolition fast-track (gives player leverage if keeping the café).
- **Day 18 (Tue):** **Nadia's Return:** Small acoustic night at the café—Nadia sings *«يا نور الفنار»* softly for the regulars (`+15 Rep`, Nadia's arc climax).
- **Day 19 (Wed):** **Hosny's Last Shift:** Hosny retires from the Raml Tram and hands Nour his miniature tram bell for the café counter. Last chance to finish any missing clue quest.
- **Day 20 (Thu):** **The Decision Night:** Magdy arrives with final paperwork. Player locks in their intent for the café (though final payment is checked on Day 21): **Keep & Pay Final Rent (500 EGP)** OR **Accept Buyout (5,000 EGP)**—only available if player chooses to sell.
- **Day 21 (Fri — Act III Climax, Friday 3 & Endings):**
  - **Day:** Final Rent (`500 EGP`) settled OR Buyout signed.
  - **01:00 AM:** **Farid** arrives at Table 4 for the third Friday.
    - **If `clue_letter == true`:** Nour places a fresh cup of Cardamom Plain Coffee and Laila's sealed letter on Table 4. Full emotional reveal (CG #6). Farid reads the letter, plays a phrase on the *oud*, forgives Soad's silence, and leaves a vintage silver coin on the table—paying for his coffee for the first time in 34 years.
    - **If `clue_letter == false`:** Farid sits in quiet dignity, nods warmly to Nour, and leaves before dawn as Table 4 remains a gentle mystery.
  - **Dawn Epilogue:** Branches into one of the **4 Endings**.

---

## 5. Chapter List & Unlock Conditions

| Chapter ID | Title (AR / EN) | Trigger / Unlock Condition |
| :--- | :--- | :--- |
| `ch_01_opening` | **الباب المفتوح** / The Door Opens | Automatic on Day 1 start |
| `ch_02_first_friday` | **طرابيزة رقم ٤** / Table Four | Day 7, Night Phase (`time == 01:00`) |
| `ch_03_echoes` | **صدى قديم** / Old Echoes | Day 8 start |
| `ch_04_second_friday` | **يا نور الفنار** / Light of the Lighthouse | Day 14, Night Phase (`time == 01:00`) |
| `ch_05_spice_tin` | **علبة البهارات** / The Spice Tin | Days 15–20, Upstairs Flat, `has_item(clue_key) && clue_count >= 2` |
| `ch_06_community` | **أهل المقهى** / The Regulars | Days 16–19, triggers per-character finales when `char_trust >= 4` |
| `ch_07_final_friday` | **آخر فنجان في الخريف** / Last Cup of Autumn | Day 21, Night Phase (`time == 01:00`) |
| `ch_08_epilogue` | **فجر إسكندرية** / Alexandria Dawn | Day 21, Dawn (routes to Ending 1–4) |

---

## 6. Endings (4 Distinct Outcomes)

| Ending ID | Title (AR / EN) | Required Conditions | Summary & Emotional Payoff |
| :--- | :--- | :--- | :--- |
| `end_light_stays_on` | **النور لسه شغال** / The Light Stays On | `mystery_solved == true` AND `cafe_kept == true` (all 3 rents paid or cleared) | **True / Best Ending.** Farid writes to Laila's family in Marseille and becomes a real, chatting regular—moving from Table 4 to the counter. The brass plaque stays as a tribute to Soad. The regulars gather for dawn tea as the blue tram rings outside. |
| `end_new_key` | **مفتاح جديد** / A New Key | `mystery_solved == true` AND `cafe_sold == true` | **Bittersweet Closure.** Nour gives Farid the letter and closes Soad's chapter with grace, then signs the buyout (with Salma's heritage clause preserving the façade). Nour uses the 5,000 EGP to start a new life—carrying Hosny's tram bell and Soad's *kanaka* forward. |
| `end_table_waits` | **طرابيزة رقم ٤ لسه مستنية** / Table Four Still Waits | `mystery_solved == false` AND `cafe_kept == true` | **Quiet / Respectful Ending.** The café thrives and the regulars are happy, while Nour chose to honor Farid's privacy (or never unlocked the tin). Every Friday at 1:00 AM, the lamp above Table 4 stays warm. Never framed as failure—honors quiet coexistence. |
| `end_last_cup` | **آخر فنجان** / The Last Cup | `mystery_solved == false` AND `cafe_kept == false` (sold or defaulted on Day 21) | **Gentle Soft-Fail Ending.** The café closes for winter; the regulars share one last pot of mint tea on the Corniche. Unlocks **Chapter Select / New Game+ Pantry Bonus** so players can retry Week 2 or Week 3 without replaying Day 1. |

---

## 7. Branch & Core Variable Map

| Variable Name | Type | Owner Crate | Range / Values | Mechanical Impact |
| :--- | :--- | :--- | :--- | :--- |
| `pc_name` | `String` | `vn-state` | Default `"نور"` / `"Nour"` | Interpolated into dialogue via `{pc_name}`. |
| `pc_gender` | `Enum` | `vn-state` | `masc \| fem \| neutral` | Drives Arabic verb/adjective gender forms in `i18n`. |
| `day_num` | `Int` | `vn-world` | `1..=21` | Controls chapter gates, Fridays (7, 14, 21), and shop stock. |
| `phase` | `Enum` | `vn-world` | `day \| night \| closing` | Controls available locations, NPC schedules, and BGs. |
| `egp` | `Int` | `vn-sim` | `0..=9999` (cap) | Pays for ingredients, crates, Karam's motor, and weekly rent. |
| `reputation` | `Int` | `vn-sim` | `0..=100` (cap) | Displayed as `0.0–5.0` stars (`rep / 20.0`); gates walk-in tips and Ending flavor. |
| `energy` | `Int` | `vn-actor` (PC) | `0..=100` (cap) | Limits Day errands and Night servings; never hard-locks story. |
| `rent_deferred_count` | `Int` | `vn-state` | `0..=2` | Tracks grace deferrals on Days 7/14; forces Day 21 settlement. |
| `cafe_sold` | `Bool` | `vn-state` | `false \| true` | Set on Day 20–21 if accepting Magdy's 5,000 EGP buyout. |
| `clue_count` | `Int` | `vn-state` | `0..=5` | Computed/incremented as clues are found; `>= 2` + `clue_key` unlocks Spice Tin. |
| `mystery_solved` | `Bool` | `vn-state` | `false \| true` | Set `true` when `clue_letter` is presented to Farid on Day 21. |
| `farid_respect` | `Int` | `vn-actor` | `0..=10` | Unlocks warmer Friday 2 & 3 dialogue and Farid's oud moment. |
| `<char>_trust` | `Int` | `vn-actor` | `0..=5` per main NPC | Gates each character's 4 quest chapters (`1, 2, 3, 4`). |
| `salma_secret_kept` | `Bool` | `vn-state` | `false \| true` | Affects Day 17 Salma climax dialogue and Magdy's leverage. |
| `cozy_mode` | `Bool` | `vn-runtime` | `false \| true` | Switches brewing minigame from Heat-Step Timing to Pure Recipe Memory. |
