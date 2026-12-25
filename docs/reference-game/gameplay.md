# Gameplay & Economy Design — مقهى آخر الليل

## 1. Core Loop (Minute-by-Minute)

One in-game day takes **12–18 minutes** on mobile and runs through three crisp phases managed by `vn-world`:

### Phase A: Day Prep (14:00–20:00) — ~3–4 Minutes
- Player starts with `100 Energy` in **Grandma Soad's Flat** or **Café Floor**.
- **Available Actions (15–20 Energy each):**
  1. **Visit Mansheya Market (`loc_market`, 15 Energy):** Buy ingredients from Amm Saber, check daily limited stock / Friday price overrides, optionally gamble `45 EGP` on a **Market Mystery Crate** (`vn-sim` loot table).
  2. **Visit One Neighborhood Spot (20 Energy):** Go to **Corniche (`loc_corniche`)** or **Tram Station (`loc_tram_station`)** to meet an off-duty regular, advance a daytime quest beat, or pick up a Lost-and-Found drop from Youssef.
  3. **Prep Kitchen (`loc_kitchen`, 10 Energy):** Check inventory, review recipes, or wipe down Table 4 on Thursdays (`farid_respect +1`).
- **Timed Exit:** Entering **Open Café for Night Shift** (or spending down to `<= 60 Energy` and choosing to open) transitions `phase` to `night`.

### Phase B: Night Shift (23:00–03:30) — ~7–10 Minutes
- **3–4 Customers per Night** (Day 1 tutorial has 3; Days 2–21 have 4: 2–3 scheduled regulars + 1 walk-in/regular combo).
- **Per-Customer Micro-Loop (~2 minutes each):**
  1. **Entrance & Banter:** Character enters (`vn-actor` show + pose/outfit), delivers mood-aware greeting, and states their order (explicitly on Days 1–3; occasionally via conversational hint like *"حاجة تدفي الزور"* → Mint Tea on Days 4+, with a free **Hint** button so nobody gets stuck).
  2. **Recipe Selection (`loc_kitchen`):** Player selects the drink from the 8-recipe menu (consuming the `vn-sim` ingredient bundle; cannot select drinks missing ingredients).
  3. **Deterministic Brewing Minigame (15–20 seconds):** Brew the drink via **Heat-Step Timing** (or **Cozy Mode** pure memory). Outputs grade: `Perfect`, `Good`, or `Okay`.
  4. **Serve & Dialogue Choice:** Deliver the drink. Player earns EGP + Reputation + Trust, then navigates 1–2 meaningful dialogue choices (affecting `trust`, quest flags, or clue unlocks).
- **Friday 01:00 AM Interrupt (Days 7, 14, 21):** Normal queue pauses automatically for the **Table 4 Milestone Scene** with Ostaz Farid.

### Phase C: Closing & Upstairs Reflection (03:30–05:00) — ~2–4 Minutes
- **Night Ledger Summary:** Displays Gross Sales, Ingredient Spend, Fixed Night Overhead (`15 EGP`, waived on Day 1), Net Profit, Reputation change, and Rent Countdown.
- **Upstairs Flat (`loc_flat`):** Optional 1–2 minute quiet beat—inspect collected clues on Soad's desk, open the locked spice tin (Week 3), save/journal, and sleep (`energy -> 100`, `day_num += 1`).

---

## 2. Economy Numbers & Arithmetic Proof

### 2.1 Currencies & Strict Caps (`vn-sim`)
| Currency / Stat | Starting Value | Strict Cap | Display Format | Notes |
| :--- | :---: | :---: | :--- | :--- |
| **Egyptian Pounds (`egp`)** | `250 EGP` | `9,999 EGP` | `250 ج.م` / `250 EGP` | Never goes below `0`. |
| **Café Reputation (`reputation`)** | `10` (`0.5★`) | `100` (`5.0★`) | `★` stars (`rep / 20.0`) | Every `+20` rep adds `+1.0★` and `+2 EGP` walk-in tip bonus. |
| **Player Energy (`energy`)** | `100` | `100` | `100/100` bar | Resets to `100` on sleep; Day actions 10–20, Night shifts 15/cup. |
| **Ingredient Stack Cap** | Starter pantry | `20` per item | `x/20` | Prevents hoarding exploits and keeps pantry readable. |

**Starter Pantry on Day 1:** `4x Tea Leaf`, `4x Dark Coffee`, `2x Fresh Mint`, `2x Milk` (retail value = `4×6 + 4×12 + 2×5 + 2×10 = 102 EGP`).

### 2.2 Ingredient Shop & Restock Rules (`loc_market` — Amm Saber)
| Item ID | Name (AR / EN) | Regular Price | Friday Override | Daily Stock Limit | Restock Rule |
| :--- | :--- | :---: | :---: | :---: | :--- |
| `ing_tea_leaf` | شاي كشري / Black Tea | `6 EGP` | `6 EGP` | `10` | Full restock daily |
| `ing_mint_fresh` | نعناع بلدي / Fresh Mint | `5 EGP` | `5 EGP` | `8` | Full restock daily |
| `ing_hibiscus` | كركديه أسواني / Hibiscus | `8 EGP` | `8 EGP` | `8` | Full restock daily |
| `ing_milk` | لبن طازج / Fresh Milk | `10 EGP` | `10 EGP` | `8` | Full restock daily |
| `ing_coffee_dark` | بن محوج غامق / Dark Coffee | `12 EGP` | `14 EGP` | `8` | Full restock daily |
| `ing_sahlab_mix` | خلطة سحلب / Sahlab Mix | `15 EGP` | `15 EGP` | `4` | Restocks every 2 days (odd days) |
| `ing_cardamom` | حبهان فاخر / Green Cardamom | `18 EGP` | `24 EGP` | `3` | Limited stock; restocks daily |
| `ing_biscuit_kaak` | قراقيش هدى / Hoda's Biscuits | `10 EGP` | `8 EGP` (neighbor discount) | `4` | Restocks Mon/Thu/Sat |

### 2.3 Recipe List (8 Drink Bundles)
| Recipe ID | Drink (AR / EN) | Ingredients (`vn-sim` Bundle) | Cost (EGP) | Base Price (Good 1.0×) | Gross Margin (Good) | Perfect Price (1.25×) | Okay Price (0.8×) |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| `rec_koshary_tea` | شاي كشري / Koshary Tea | `1x tea_leaf` | 6 | 20 | **+14** (70%) | 25 | 16 |
| `rec_mint_tea` | شاي بالنعناع / Mint Tea | `1x tea_leaf + 1x mint_fresh` | 11 | 28 | **+17** (61%) | 35 | 22 |
| `rec_karkadeh` | كركديه ساقع / Iced Karkadeh | `1x hibiscus` | 8 | 25 | **+17** (68%) | 31 | 20 |
| `rec_turkish_coffee` | قهوة تركي مظبوط / Turkish Coffee | `1x coffee_dark` | 12 | 32 | **+20** (63%) | 40 | 26 |
| `rec_tea_milk` | شاي بلبن / Tea with Milk | `1x tea_leaf + 1x milk` | 16 | 38 | **+22** (58%) | 48 | 30 |
| `rec_french_coffee` | قهوة فرنساوي / French Coffee | `1x coffee_dark + 1x milk` | 22 | 48 | **+26** (54%) | 60 | 38 |
| `rec_sahlab` | سحلب بالمكسرات / Warm Sahlab | `1x sahlab_mix + 1x milk` | 25 | 55 | **+30** (55%) | 69 | 44 |
| `rec_cardamom_coffee` | قهوة سادة بالحبهان / Cardamom Coffee | `1x coffee_dark + 1x cardamom` | 30 | 65 | **+35** (54%) | 81 | 52 |

*Optional Pairing:* Adding `1x ing_biscuit_kaak` (`10 EGP`) adds `+15 EGP` to the bill (`+5 EGP` net) and `+1 Trust` once per character per week.

### 2.4 Weekly Cash-Flow Arithmetic (Why `500 EGP/week` Rent Works)
- **Fixed Night Overhead:** `15 EGP/night` (electricity/gas; waived on Day 1 tutorial).
- **Rent Schedule:** `500 EGP` on **Day 7**, **Day 14**, and **Day 21** (`1,500 EGP` total).
- **Volume:** Week 1 = `27 cups` (3 on Day 1 + 4×6); Week 2 = `28 cups`; Week 3 = `28 cups`.
- **Average Mid-Tier Cup:** Avg cost `15 EGP`, Avg base price `40 EGP` → Avg gross margin = **`+25 EGP` (Good)**, **`+35 EGP` (Perfect)**, **`+17 EGP` (Okay)**.

| Player Skill Tier | Week 1 Net (27 cups − 90 overhead) | End W1 Cash (+250 start − 500 rent) | Week 2 Net (28 cups − 105 overhead) | End W2 Cash (− 500 rent) | Week 3 Net (28 cups − 105 overhead) | End W3 Cash (− 500 rent) | Outcome |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Perfect (`+35/cup`)** | `+855 EGP` | `605 EGP` | `+875 EGP` | `980 EGP` | `+875 EGP` | `1,355 EGP` | Thrives easily; affords all crates + Karam's `100 EGP` repair. |
| **Good (`+25/cup`)** | `+585 EGP` | `335 EGP` | `+595 EGP` | `430 EGP` | `+595 EGP` | `525 EGP` | Comfortably clears every rent with steady breathing room. |
| **Okay (`+17/cup`)** | `+369 EGP` | `119 EGP` | `+371 EGP` | `-10 EGP` *(Grace Deferral!)* | `+371 EGP` | `261 EGP` *(needs 1–2 Good nights or Crate to clear deferred rent)* | Felt tension, **never hard-blocked**; nudges player to use Cozy Mode, Crates, or Buyout. |

### 2.5 Loot Tables (`vn-sim` Deterministic Seeded RNG)
1. **Mansheya Market Crate (`loot_market_crate`, cost `45 EGP`, max 1/day):**
   - Expected value ≈ `54 EGP` (profitable small gamble):
   - 35%: `3x coffee_dark + 2x tea_leaf` (Value `48 EGP`)
   - 25%: `2x cardamom + 2x mint_fresh` (Value `46–58 EGP`)
   - 20%: `2x sahlab_mix + 2x milk` (Value `50 EGP`)
   - 15%: `2x cardamom + 1x sahlab_mix + 2x biscuit_kaak` (Jackpot! Value `71 EGP`)
   - 5%: `1x vintage_coaster` (Flavor collectible + `+5 Rep`) + `2x coffee_dark` (`24 EGP`)
2. **Youssef's Lost-and-Found (`loot_lost_found`, free, triggers 2×/week on Corniche/Market):**
   - 40%: `+20 EGP` spare change returned by a grateful customer
   - 30%: `2x mint_fresh + 1x hibiscus` (Value `18 EGP`)
   - 20%: `1x biscuit_kaak` + `+2 Rep`
   - 10%: Flavor trinket (old tram ticket / lighthouse postcard → unlocks 1 extra journal note)

---

## 3. Deterministic Brewing Minigame («الكنكة المظبوطة» — The Perfect Kanaka)

Designed specifically for the `vn-runtime` deterministic minigame contract and weak-Android touchscreens (zero frame-rate dependence):

- **Simulation Clock:** Fixed **10 Hz logical ticks** (`100 ms/tick`). Input events are `(tick_index, action_id)`. Replaying the same input stream produces the exact same integer score `0..=100` on every CPU/OS.
- **3-Step Flow (~15 seconds total):**
  1. **Step 1 — Recipe Assembly (40 pts):** Tap the 1–2 required ingredients (plus sugar level: *Sada / Mazbout / Ziyada* for coffee). Wrong ingredient can be cleared once (`-5 pts`); correct bundle = `40 pts`.
  2. **Step 2 — Sand-Pit Foam Rise (40 pts):** A rising foam indicator advances smoothly from `0` to `100` over `40 ticks` (4.0 seconds). Player taps **«ارفع الكنكة» (Lift!)** inside the golden sweet spot:
     - **Perfect zone (`ticks 24..=30`, 700 ms wide):** `40 pts`
     - **Good zone (`ticks 19..=23` or `31..=34`):** `25 pts`
     - **Early/Boiled over (`<19` or `>34`):** `10 pts`
  3. **Step 3 — Pour / Garnish Tap (20 pts):** One clean tap inside a generous `8-tick` (800 ms) finish window for `20 pts` (`10 pts` outside).
- **Deterministic Grading & Outcome Grants:**
  - `90..=100` → **Perfect (`ممتاز`)**: `1.25×` EGP, `+2 Trust`, `+2 Rep`, triggers "Golden Foam" SFX.
  - `60..=89` → **Good (`مظبوط`)**: `1.0×` EGP, `+1 Trust`, `+1 Rep`.
  - `0..=59` → **Okay (`ماشي حاله`)**: `0.8×` EGP, `+0 Trust`, `+0 Rep`, gentle humorous comment from customer (never hostile, never wasted stock).

---

## 4. Failure States That Never Hard-Block Story

- **Out of Ingredients mid-shift:** Player can always brew **«مياه ساقعة وضيافة» (Complimentary Ice Water)** for `0 EGP` cost, earning `0 EGP` but still advancing the customer's dialogue and story beat cleanly.
- **Short on Weekly Rent (Day 7 or Day 14):** Ostaz Magdy offers a **1-Week Grace Deferral** (`rent_deferred_count += 1`, adds `+50 EGP` late fee to next week) OR **Hoda's Emergency Loan** (`150 EGP`, zero interest, repaid at Day 21). Story continues uninterrupted.
- **Short on Final Rent (Day 21):** Automatically routes cleanly into **Ending 2 (*A New Key*)** if mystery is solved, or **Ending 4 (*The Last Cup*)** if unsolved—never a dead-end Game Over screen.
- **Missed a Clue:** Clues remain obtainable through Day 19 (not single-day missables). Even if `clue_letter` is never unlocked, **Ending 3 (*Table Four Still Waits*)** provides a complete, dignified ending.

---

## 5. Difficulty, Accessibility, Save, Undo & Skip

- **Cozy Mode (`cozy_mode = true`, toggleable anytime):** Replaces Steps 2 & 3 timing with a single calm "Steep & Pour" button, awarding `85–100` points based solely on Recipe Memory.
- **Generous Windows (`timing_assist = true`):** Expands timing windows by `+30%` (+2 ticks on each side) for players on laggy touchscreens.
- **Text & RTL Accessibility:** Scalable Arabic/Latin font sizes (`100% / 115% / 130%`), high-contrast dialogue box opacity slider, dyslexic-friendly sans fallback, and clear speaker-name color badges.
- **Save Slots & Profile Persistence (`vn-runtime`):**
  - `1` Auto-save slot (writes at every Phase transition & Night Shift start).
  - `6` Manual save slots (timestamp, Day/Phase, EGP, active BG thumbnail).
  - `1` Global Profile (`profile.json`): stores unlocked Achievements, Seen-node IDs (for Skip), CG gallery unlocks, and Accessibility settings across playthroughs.
- **Rollback & Undo (`vn-story` + `vn-runtime`):**
  - **Dialogue Rollback:** Up to `30` recent story steps inside the current scene; disabled automatically across committed shop purchases, loot-crate rolls, or finished minigames (prevents RNG save-scumming while keeping dialogue exploration painless).
  - **Undo (`vn-runtime`):** Single-step undo available in **Shop Cart** and **Recipe Ingredient Tray** before confirming.
- **Seen / Skip (`vn-story`):** Fast-forward skips only nodes present in `profile.seen_nodes`, stopping automatically at any unseen line, choice menu, or minigame entry.
