# Vertical Slice Specification — Day 1 & Night 1 («الباب المفتوح»)

This document specifies the **Vertical Slice (VS)** to production depth. It is designed to prove every Marko VN Engine crate end-to-end in a single **15-minute playable build** (and a **< 1 second headless CLI run**).

---

## 1. Vertical Slice Scope Checklist

- **Timeframe:** Day 1 (Saturday) — Day Prep → Night 1 Shift → Closing.
- **Locations (2):** `loc_cafe_floor` (Day & Night BGs), `loc_market` (Mansheya Market Day BG).
- **Characters (3):** `char_saber` (Amm Saber, Market), `char_hosny` (Amm Hosny, Night 1 Customer 1), `char_salma` (Salma, Night 1 Customer 2).
- **Quest (1):** `q_hosny_01` («أول كوباية» — *The First Cup*, 2 stages: accept order → serve Koshary Tea).
- **Shop Transaction (1+):** Buy `2x ing_coffee_dark` (`24 EGP`) and `1x ing_cardamom` (`18 EGP`) from Amm Saber (`42 EGP` total), testing stock decrement and cart undo.
- **Minigame Stub (1):** Deterministic **Kanaka Brewing** (`rec_koshary_tea` for Hosny, `rec_turkish_coffee` for Salma) via `vn-runtime` tick contract.
- **Achievement (1):** `ach_first_cup` («أول فنجان» — *First Cup Served*, rewards `+20 EGP` once per save + profile unlock).
- **Persistence:** Manual save to Slot 1 after Market, reload check, dialogue rollback check, and auto-save on Closing.
- **Word Count Budget:** **4,150 Arabic words outlined** across 6 scenes (within the 3,000–5,000 target), with **Scene 1 (`vs_d1_open`) written in full** below.

---

## 2. Scene & Node Outline (Stable Node IDs)

| Scene ID | Location / Phase | Stable Node IDs | Mechanical Purpose & Engine Proof | Est. AR Words |
| :--- | :--- | :--- | :--- | :---: |
| **`vs_d1_open`** | `loc_cafe_floor` (Day) | `vs_d1_open_001` .. `_028` | Intro narration, PC name/gender setup, inspect Table 4 brass plaque (`Call` sub-scene `sub_inspect_table4`), unlock Day map. *(Written in full in Section 7.)* | **950** |
| **`vs_d1_market`** | `loc_market` (Day) | `vs_d1_mkt_001` .. `_022` | Meet Amm Saber (`vn-actor` show/expressions), dialogue choice (ask about Soad vs. ask about prices), open `vn-sim` Shop, test **Undo** on cart, buy `coffee_dark` + `cardamom`, `rollback_barrier`. | **650** |
| **`vs_d1_prep`** | `loc_cafe_floor` (Day→Night) | `vs_d1_prep_001` .. `_012` | Return to café, optional save prompt (Slot 1), wipe down counter, `vn-world` phase transition `day -> night` + BG swap + Night Chill music cue. | **400** |
| **`vs_d1_night_hosny`** | `loc_cafe_floor` (Night) | `vs_d1_hos_001` .. `_030` | Amm Hosny enters (`outfit: work_tram_uniform`), starts `q_hosny_01`, `Call(sub_brew_serve)` for `rec_koshary_tea`, deterministic minigame run #1, awards `ach_first_cup` (`+20 EGP`), branching dialogue (ask about tram vs. ask about Table 4). | **950** |
| **`vs_d1_night_salma`** | `loc_cafe_floor` (Night) | `vs_d1_sal_001` .. `_026` | Salma enters (`outfit: work_denim_campus`), orders `rec_turkish_coffee`, `Call(sub_brew_serve)`, deterministic minigame run #2, meaningful choice (offer quiet corner `salma_trust +1` vs. offer extra power outlet `reputation +2`). | **750** |
| **`vs_d1_closing`** | `loc_cafe_floor` (Closing) | `vs_d1_cls_001` .. `_016` | Night Ledger (`HostCmd("show_ledger")`), zero overhead tutorial note, Soad's short note tucked under Table 4 coaster, auto-save Slot 0, end of Vertical Slice banner. | **450** |
| **Total** | **2 Locations** | **134 Stable Nodes** | **Exercises all 6 engine crates + i18n** | **4,150** |

---

## 3. Vertical Slice Variable List (Types & Owners)

| Variable | Type | Owner Crate | Initial Value | Mutated By |
| :--- | :--- | :--- | :---: | :--- |
| `pc_name` | `String` | `vn-state` | `"نور"` | `vs_d1_open_004` |
| `pc_gender` | `Enum` | `vn-state` | `masc` | `vs_d1_open_005` |
| `day_num` | `u16` | `vn-world` | `1` | `vs_d1_closing_016` |
| `phase` | `Enum` | `vn-world` | `day` | `vs_d1_prep_010` (`night`), `vs_d1_closing_001` (`closing`) |
| `current_loc` | `LocationId` | `vn-world` | `loc_cafe_floor` | `vs_d1_open_028` → `loc_market` → `loc_cafe_floor` |
| `egp` | `u16` (cap `9999`) | `vn-sim` | `250` | Shop (`-42`), Hosny Tea (`+25` Perfect), `ach_first_cup` (`+20`), Salma Coffee (`+32` Good) → **`285 EGP`** |
| `reputation` | `u8` (cap `100`) | `vn-sim` | `10` | Hosny Perfect (`+2`), Salma Good (`+1`), Choice (`+2` optional) |
| `energy` | `u8` (cap `100`) | `vn-actor` | `100` | Market trip (`-15`), 2 Night servings (`-30`) → **`55`** |
| `inv.ing_tea_leaf` | `u16` (cap `20`) | `vn-sim` | `4` | Hosny Tea (`-1`) → `3` |
| `inv.ing_coffee_dark` | `u16` (cap `20`) | `vn-sim` | `4` | Shop (`+2`), Salma Coffee (`-1`) → `5` |
| `inv.ing_cardamom` | `u16` (cap `20`) | `vn-sim` | `0` | Shop (`+1`) → `1` |
| `hosny_trust` | `u8` (cap `5`) | `vn-actor` | `0` | `q_hosny_01` complete (`+1`), Perfect tea (`+1`) → `2` |
| `salma_trust` | `u8` (cap `5`) | `vn-actor` | `0` | Good coffee (`+1`), Quiet corner choice (`+1`) → `2` |
| `q_hosny_01_stage` | `u8` | `vn-world` | `0` | `0` (locked) → `1` (active) → `2` (complete) |
| `table4_inspected` | `bool` | `vn-state` | `false` | `sub_inspect_table4` → `true` |
| `ach_first_cup` | `bool` | `vn-runtime` | `false` | First served cup → `true` (persisted in `profile.json`) |

---

## 4. Vertical Slice i18n Key Sample (Arabic + English Gloss)

*(Demonstrates key naming, `{pc_name}` interpolation, `pc_gender` variants, and `plural_ar` 6-form stock keys.)*

| i18n Key | Arabic Text (Source — Light Egyptian) | English Gloss (Day-1 Parity) | Special Rule |
| :--- | :--- | :--- | :--- |
| `ui.loc.cafe_floor` | مقهى آخر الليل — الصالة | Last Night Café — Main Floor | Location title |
| `ui.loc.market` | سوق المنشية — محمصة عم صابر | Mansheya Market — Amm Saber's Roastery | Location title |
| `ui.currency.egp` | `\u2066{amount}\u2069 ج.م` | `{amount} EGP` | BiDi LRI isolation |
| `ui.shop.stock.zero` | خلص النهارده | Out of stock today | `plural_ar` form 0 |
| `ui.shop.stock.one` | باقي علبة واحدة | 1 pack left | `plural_ar` form 1 |
| `ui.shop.stock.two` | باقي علبتين | 2 packs left | `plural_ar` form 2 |
| `ui.shop.stock.few` | باقي `\u2066{n}\u2069` علب | `{n}` packs left | `plural_ar` form 3–10 |
| `ui.shop.stock.many` | باقي `\u2066{n}\u2069` علبة | `{n}` packs left | `plural_ar` form 11–99 |
| `ach.first_cup.title` | أول فنجان | First Cup Served | Achievement toast |
| `ach.first_cup.desc` | قدمت أول مشروب في مقهى آخر الليل (+٢٠ ج.م) | Served your first drink at Last Night Café (+20 EGP) | Achievement reward |
| `vs.d1.open.001` | المفتاح القديم بيتك في القفل بصوت تقيل، كأن الباب بقاله شهرين مستني حد يرجع. | The old key clicks heavily in the lock, as if the door has been waiting two months for someone to return. | Narration |
| `vs.d1.open.012.masc` | ريحة البحر والبن المحوج لسه ماسكة في الحيطة.. إنت فعلاً بقيت صاحب المكان يا `{pc_name}`. | The scent of sea salt and roasted coffee still clings to the walls… you really own this place now, `{pc_name}`. | `pc_gender=masc` |
| `vs.d1.open.012.fem` | ريحة البحر والبن المحوج لسه ماسكة في الحيطة.. إنتِ فعلاً بقيتِ صاحبة المكان يا `{pc_name}`. | The scent of sea salt and roasted coffee still clings to the walls… you really own this place now, `{pc_name}`. | `pc_gender=fem` |
| `vs.d1.open.012.neutral` | ريحة البحر والبن المحوج لسه ماسكة في الحيطة.. المكان ده بقى أمانة في إيدك يا `{pc_name}`. | The scent of sea salt and roasted coffee still clings to the walls… this place is in your hands now, `{pc_name}`. | `pc_gender=neutral` |
| `vs.d1.mkt.003` | أهلاً يا `{pc_name}`! الله يرحمها تيتا سعاد، كانت بتشم البن من على أول الشارع. | Welcome, `{pc_name}`! God rest Grandma Soad—she could smell a fresh roast from the end of the street. | Amm Saber |
| `vs.d1.hos.004` | مساء الفل.. شاي كشري مظبوط لو سمحت، الترام النهارده كان زحمة على غير العادة. | Evening! A proper Koshary Tea please—the tram was unusually packed tonight. | Amm Hosny |
| `vs.d1.sal.005` | لو فيه قهوة تركي مظبوطة تنقذ مشروع التخرج بتاعي، هبقى مدينة لك بعمر بحاله! | If there's a Mazbout Turkish coffee that can save my thesis, I'll owe you for life! | Salma |

---

## 5. Deterministic Minigame Stub (Vertical Slice Verification)

In the Vertical Slice, `vn-runtime` runs the exact `KanakaBrew` state machine for both drinks using fixed 10 Hz logical ticks:
- **Hosny's Koshary Tea (`rec_koshary_tea`):**
  - Ingredients: `ing_tea_leaf` (40 pts) | Foam/Steep Lift target: `ticks 24..=30` (40 pts) | Pour tap: `ticks 36..=43` (20 pts).
  - Headless script sends `(tick=5, Select(ing_tea_leaf))`, `(tick=27, Lift)`, `(tick=39, Pour)` → Score = **`100` (Perfect)** → Revenue `25 EGP`, `hosny_trust +2`, `reputation +2`.
- **Salma's Turkish Coffee (`rec_turkish_coffee`):**
  - Ingredients: `ing_coffee_dark` (40 pts) | Foam Lift target: `ticks 24..=30` (40 pts) | Pour tap: `ticks 36..=43` (20 pts).
  - Headless script sends `(tick=5, Select(ing_coffee_dark))`, `(tick=21, Lift)` *(Good zone = 25 pts)*, `(tick=39, Pour)` *(20 pts)* → Score = **`85` (Good)** → Revenue `32 EGP`, `salma_trust +1`, `reputation +1`.

---

## 6. Headless Playthrough Script (Expected Outcomes for `vn-tools`)

This step list serves as the automated golden integration test for `vn-tools`:

1. **Boot New Game:** `seed = 20261015`, `pc_name = "نور"`, `pc_gender = masc`, `lang = ar`.
   - *Assert:* `day_num == 1`, `phase == day`, `egp == 250`, `reputation == 10`, `energy == 100`.
2. **Play `vs_d1_open`:** Advance to choice at `vs_d1_open_015`; pick Option 1 (*Inspect Table 4* → calls `sub_inspect_table4`).
   - *Assert:* `table4_inspected == true`, call stack returns cleanly to `vs_d1_open_020`.
3. **Travel to Market:** Choose exit `loc_market` at `vs_d1_open_028`.
   - *Assert:* `current_loc == loc_market`, `energy == 85`, `char_saber` visible.
4. **Shop Transaction + Undo Test (`vs_d1_mkt_014`):**
   - Stage `3x ing_coffee_dark` → call `undo` → assert staged cart resets to `0`.
   - Stage `2x ing_coffee_dark` (`24 EGP`) + `1x ing_cardamom` (`18 EGP`) → `commit`.
   - *Assert:* `egp == 208`, `inv.ing_coffee_dark == 6`, `inv.ing_cardamom == 1`, Saber's cardamom stock == `2`.
5. **Save & Reload Test (`vs_d1_prep_006`):**
   - Return to `loc_cafe_floor`; save to `slot_1`; mutate dummy local cursor; reload `slot_1`.
   - *Assert:* Restored state matches byte-for-byte (`egp == 208`, `energy == 85`, `table4_inspected == true`).
6. **Transition to Night 1 (`vs_d1_prep_010`):**
   - *Assert:* `phase == night`, BG == `bg_cafe_floor_night`.
7. **Serve Amm Hosny (`vs_d1_night_hosny`):**
   - Quest `q_hosny_01` starts (`stage == 1`).
   - Run `KanakaBrew(rec_koshary_tea)` with ticks `[(5, Tea), (27, Lift), (39, Pour)]` → Score `100` (Perfect).
   - Pick Choice 1 (*Ask about the Raml Tram*, flavor+warmth).
   - *Assert:* `inv.ing_tea_leaf == 3`, `energy == 70`, `ach_first_cup == true`, `egp == 208 + 25 + 20 = 253`, `reputation == 12`, `hosny_trust == 2`, `q_hosny_01_stage == 2`.
8. **Rollback Verification (`vs_d1_sal_008`):**
   - Advance 2 dialogue lines in Salma's intro; invoke `rollback(2)` → assert cursor returns to `vs_d1_sal_006` without altering `egp` (`253`).
9. **Serve Salma (`vs_d1_night_salma`):**
   - Run `KanakaBrew(rec_turkish_coffee)` with ticks `[(5, Coffee), (21, Lift), (39, Pour)]` → Score `85` (Good).
   - Pick Choice 1 (*Offer the quiet corner table*, `salma_trust +1`).
   - *Assert:* `inv.ing_coffee_dark == 5`, `energy == 55`, `egp == 253 + 32 = 285`, `reputation == 13`, `salma_trust == 2`.
10. **Closing & Auto-Save (`vs_d1_closing`):**
    - Show ledger (0 EGP Day 1 overhead), read Soad's note, write auto-save `slot_0`, advance to Day 2.
    - *Final Golden Assert:* `day_num == 2`, `phase == day`, `egp == 285`, `reputation == 13`, `ach_first_cup == true` in `profile.json`, `seen_nodes.len() >= 90`.

---

## 7. Writing Sample — Opening Scene Written in Full (`vs_d1_open`)

*Stage cues shown in `[brackets]`; dialogue written in light, warm Egyptian Arabic with natural Alexandria texture.*

`[BG: bg_cafe_floor_day]` `[AUDIO: sfx_key_turn, amb_alexandria_waves_soft]`

**الراوي:** المفتاح النحاس القديم بيتك في القفل بصوت تقيل، كأن الباب بقاله شهرين مستني حد يرجع يفتحه. لما الباب بيفتح، نسمة خريف جاية من ناحية بحري بتدخل قبل خطوتك، ومعاها ريحة ملح البحر، وريحة بن محوج لسه ماسكة في الحيطة الخشب.

**نور:** (بصوت واطي) ...لسه زي ما هي. نفس الست طرابيزات الرخام، نفس البلاط المربع، وحتى الراديو القديم اللي فوق الرف لسه متغطي بمفرش الكروشيه بتاع تيتا سعاد.

**الراوي:** النور الصبح داخل خفيف من الشباك اللي بيبص على طرف الكورنيش. بره، جرس الترام الأزرق بيرن رنة بعيدة، وبعدها الدنيا بترجع هادية. المقهى الصبح عامل زي واحد نايم بعد سهرة طويلة.

**نور:** من شهرين بس كنت قاعد قدام شاشة كمبيوتر في القاهرة بعدّ دقايق الشفت.. والنهارده واقف هنا ومعايا مفاتيح «مقهى آخر الليل». تيتا سعاد دايماً كانت تقول: «اللي يشتغل بالليل يعرف الناس على حقيقتها.. محدش بيبقى فاضي يمثّل بعد نص الليل.»

`[CHOICE: vs_d1_open_015]`
- **١. تقرب من طرابيزة رقم ٤ اللي جنب الشباك** *(Mechanical: Calls `sub_inspect_table4`, sets `table4_inspected = true`)*
- **٢. تبص الأول على ركن الكنكة والمطبخ** *(Flavor: Checks starter pantry early, then loops back to Table 4)*

*(Branch 1 — `sub_inspect_table4`):*

`[SFX: sfx_footsteps_tile]`

**الراوي:** في الركن اللي بيبص على الفنار، فيه طرابيزة رخام صغيرة متثبت على حرفها حتة نحاس قديمة محفور عليها كلمة واحدة بخط إيد واضح: **«محجوزة»**.

**نور:** دي أكتر حاجة غريبة في وصية تيتا.. «متحركش طرابيزة رقم ٤، ومتطلبش حساب من ضيف يوم الجمعة.» يعني إيه ضيف يوم الجمعة؟ ولحد دلوقتي محدش من الجيران راضي يحكيلي مين ده.

**الراوي:** تحت الكوستر الصفيح الممسوح، فيه ورقة صغيرة مطوية بخط تيتا سعاد المهزوز شوية: *«يا نور.. لو البن خلص، عم صابر في المنشية عارف التحويجة بتاعتي. وخلي بالك من الناس اللي بتيجي بعد الساعة ١٢.. دول مش زباين، دول أهل البيت.»*

`[RETURN from sub_inspect_table4 -> vs_d1_open_020]`

**نور:** (بيتنفس بعمق ويبتسم) طيب يا تيتا.. خلينا نبدأ صح. في الدرج فيه ٢٥٠ جنيه، وشوية شاي وبن في البرطمانات، بس محتاج أنزل سوق المنشية أجيب بن زيادة وحبهان قبل ما الليل يدخل.

`[UI_UNLOCK: loc_market | ENERGY: 100/100 | EGP: 250 ج.م]`
`[EXIT -> loc_market]`
