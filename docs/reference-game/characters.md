# Characters — شخصيات مقهى آخر الليل

## 1. Paper-Doll Architecture (Weak-Android Cap: Max 6 Layers)

Every character uses the exact same `vn-actor` 6-layer stack so the renderer composites cleanly in a single pass:
1. **`L1_base`**: Body/head silhouette + skin tone.
2. **`L2_outfit`**: Clothing set (tiered: 3 outfits for Core 3, 2 for Main 3, 1 for Minor 4).
3. **`L3_eyes`**: Eye/eyebrow expression (`neutral`, `warm`, `tired`, `surprised`, `sad`).
4. **`L4_mouth`**: Mouth expression (`closed`, `smile`, `talk`, `frown`, `laugh`).
5. **`L5_hair_head`**: Hair, hijab/scarf, cap, or beanie (swapped when outfit changes).
6. **`L6_prop`**: Held item or overlay (cup, tram cap, drafting tube, oud, glasses, shawl).

---

## 2. Player Character (PC)

- **Default Name:** **نور (Nour)** — player-nameable at New Game (max 16 chars, validated for RTL/LTR safety).
- **Age:** 26.
- **Customization (Minimal by design):** Name + Arabic grammatical gender (`مذكر` / `مؤنث` / `محايد-رسمي`) + optional 3-variant small corner portrait icon (light/medium/warm skin-tone silhouette with café apron). No full-body PC doll needed (first-person VN framing saves ~18 layers).
- **Role:** Grandchild of Grandma Soad; left an exhausting Cairo call-center/office job to run Last Night Café for one autumn season.
- **Voice:** Grounded, gently dry humor, observant, respectful of elders without being stiff.
- **Stats (`vn-actor`):** `energy` (0–100, resets daily), `mood` (0–100, cosmetic/dialogue flavor).

---

## 3. Main Cast (6 Characters)

### 3.1 عم حسني — Amm Hosny (Core Tier: 3 Outfits)
- **Age / Role:** 64 — Veteran Raml Blue Tram driver & night-depot supervisor.
- **Want:** Pass down the living memory of Alexandria's old tram lines before retiring on Day 19.
- **Wound:** Feels invisible as the city modernizes; his only son moved to Canada and calls only on holidays.
- **Secret:** Drove the midnight tram that took Laila to the port in 1993 and kept the brass tram token she dropped (`clue_token`).
- **Relationship to Mystery:** Eye-witness to Laila's departure; bridges the harbor and the café.
- **Favorite Drinks:** Koshary Tea (Day 1–7), Tea with Milk (late shifts).
- **Voice Guide:** Warm, rhythmic, nostalgic; sprinkles old Alexandrian tram-stop names (Raml, Bolkly, Victoria) and gentle dad-jokes.
  - *Sample 1 (Arrival):* «مساء الفل يا {pc_name}.. الترام نام في الجراج، وأنا جيت آخد آخر كوباية شاي قبل ما الدنيا تطلع.»
  - *Sample 2 (Advice):* «القهوة زي السكة الحديد يا ابني، لو استعجلت عليها تفور وتضيع منك.» *(feminine variant uses «يا بنتي»)*
  - *Sample 3 (Mystery Hint):* «البالطو الصوف ده أنا شوفته قبل كده.. سنة تلاتة وتسعين، ليلة ما البنت اللي كانت قاعدة هنا نسيت التذكرة النحاس.»
- **Doll Layers (18):** `L1_base` (1) | `L2_outfit` (3: `work_tram_uniform`, `casual_cardigan`, `friday_white_vest`) | `L3_eyes` (5) | `L4_mouth` (5) | `L5_hair_head` (2: `tram_cap`, `grey_hair_bare`) | `L6_prop` (2: `pocket_watch`, `tea_glass`).
- **Trust & Quest Chain (`hosny_trust` 0→5):**
  - *Q1 (Trust 1, Day 1):* «أول كوباية» — Serve Hosny a proper Koshary Tea on Night 1.
  - *Q2 (Trust 2, Day 5–8):* «صوت الجرس» — Visit the Tram Station at dusk to hear his route story.
  - *Q3 (Trust 3, Day 12):* «تذكرة ٩٣» — Share Tea with Milk + Hoda's biscuits; Hosny gifts `clue_token`.
  - *Q4 (Trust 4, Day 19):* «آخر وردية» — Attend his retirement night; he gifts the miniature tram bell (`+10 Rep`).

### 3.2 سلمى — Salma (Core Tier: 3 Outfits)
- **Age / Role:** 23 — Insomniac Architecture senior at Alexandria University.
- **Want:** Finish her thesis documenting Bahary's vanishing heritage cafés so they gain municipal protection.
- **Wound:** Terrified of disappointing her father, a commercial developer who calls her thesis "sentimentality."
- **Secret:** Her father's company is the silent buyer behind Magdy's 5,000 EGP offer for Last Night Café.
- **Relationship to Mystery:** Uncovers old 1990s café floorplans showing Table 4 was originally a two-seat window booth built by Soad.
- **Favorite Drinks:** Turkish Coffee Mazbout, French Coffee (all-nighters).
- **Voice Guide:** Fast-talking when caffeinated, self-deprecating, mixes light architectural terms with everyday Egyptian slang.
- **Optional Romance:** Gentle, mutual crush path if player supports her thesis and chooses optional warm dialogue tags (never required).
  - *Sample 1 (Arrival):* «مساء الخير! لو فيه قهوة مظبوطة تلحقني قبل ما أقع على اللوحة، هكتبلك اسمك في شكر المشروع.»
  - *Sample 2 (Confession):* «أنا مكنتش أعرف إن مكتب بابا هو اللي باعت أستاذ مجدي.. والله ما كنت أعرف، أنا حاسة إني بخون المكان.»
  - *Sample 3 (Warmth):* «عارف أحلى حاجة في المقهى ده إيه؟ إن مفيش حد هنا بيسألك خلصت إيه النهارده.»
- **Doll Layers (18):** `L1_base` (1) | `L2_outfit` (3: `work_denim_campus`, `casual_sweater`, `friday_olive_cardigan`) | `L3_eyes` (5) | `L4_mouth` (5) | `L5_hair_head` (2: `loose_bun`, `friday_scarf`) | `L6_prop` (2: `sketchbook_pencil`, `glasses_tired`).
- **Trust & Quest Chain (`salma_trust` 0→5):**
  - *Q1 (Trust 1, Day 1):* «سهر المشروع» — Serve Salma Turkish Coffee Mazbout on Night 1.
  - *Q2 (Trust 2, Day 6–9):* «رسمة الطرابيزة» — Let her measure the café floor; she finds Soad's 1991 renovation sketch.
  - *Q3 (Trust 3, Day 9–13):* «سر العقد» — Navigate her father's buyout conflict (keep secret vs. confront).
  - *Q4 (Trust 4, Day 17):* «تراث بحري» — She files the heritage listing, blocking forced demolition (`+10 Rep`).

### 3.3 الريس كرم — El-Rayes Karam (Core Tier: 3 Outfits)
- **Age / Role:** 52 — Dawn fisherman at Anfoushi Harbor; captain of the small felucca *«نجمة بحري»*.
- **Want:** Fix his boat's sputtering diesel motor before the heavy winter *Nawa* storms arrive.
- **Wound:** Survived the 1992 *Nawat al-Saliba* storm that sank his older brother's boat; still carries survivor's guilt.
- **Secret:** Helped tow Farid's disabled tugboat in 1992 and knows the "missing at sea" telegraph was an error (`clue_logbook`).
- **Relationship to Mystery:** Provides the factual proof that Farid never abandoned Laila—he was stranded in Crete.
- **Favorite Drinks:** Spiced Dark Coffee, Warm Sahlab (cold dawns).
- **Voice Guide:** Gruff exterior, booming laugh, sea metaphors, deeply loyal once trust is earned.
  - *Sample 1 (Arrival):* «يا فتاح يا عليم.. الفجر قرب يطلع والبحر لسه عالي. اديني فنجان بن تقيل يفوق العضم.»
  - *Sample 2 (Pride):* «المركب دي عمرها أطول من نص العمارات اللي على الكورنيش.. مش هسيبها تتكسر عشان موتور.»
  - *Sample 3 (Mystery Hint):* «نوة الصليبة سنة ٩٢؟ فاكِرها زي امبارح.. إحنا سحبنا القاطرة بتاعة الأستاذ فريد لحد ما اتحجزت في كريت. الراجل عمره ما غرق.»
- **Doll Layers (18):** `L1_base` (1) | `L2_outfit` (3: `work_oilskin_vest`, `casual_striped_shirt`, `friday_navy_pullover`) | `L3_eyes` (5) | `L4_mouth` (5) | `L5_hair_head` (2: `knit_beanie`, `salt_pepper_hair`) | `L6_prop` (2: `rope_coil`, `sahlab_mug`).
- **Trust & Quest Chain (`karam_trust` 0→5):**
  - *Q1 (Trust 1, Day 2–4):* «قبل الفجر» — Serve Karam dark coffee before closing.
  - *Q2 (Trust 2, Day 7–10):* «صوت الموتور» — Meet him on the Corniche by day to inspect the felucca.
  - *Q3 (Trust 3, Day 10–13):* «دفتر المينا» — Serve Warm Sahlab; he opens up about 1992 and hands over `clue_logbook`.
  - *Q4 (Trust 4, Day 16):* «نجمة بحري» — Help fund (`100 EGP`) or rally regulars to repair his motor (`+10 Rep`).

### 3.4 مدام نادية — Madame Nadia (Main Tier: 2 Outfits)
- **Age / Role:** 61 — Retired 1980s Alexandria Radio & cabaret-teahouse singer.
- **Want:** Overcome stage fright and sing one honest song again among friends.
- **Wound:** Quit performing five years ago after a harsh review and her husband's passing.
- **Secret:** Recorded Farid's 1991 song for Laila (*«يا نور الفنار»*) on a private cassette tape (`clue_cassette`).
- **Relationship to Mystery:** Holds the emotional key that makes Farid finally speak on Friday 2.
- **Favorite Drinks:** Mint Tea (protects her throat), Iced Karkadeh.
- **Voice Guide:** Poetic, theatrical yet grounded, uses affectionate terms (*«يا روحي»*, *«يا قمر»*), quick to tease.
  - *Sample 1 (Arrival):* «مساء الورد على أحلى مكان في بحري.. كوباية شاي بالنعناع دافية، عشان الجو النهارده بيهزر معانا.»
  - *Sample 2 (Guarded):* «العود اللي متعلق وراك ده؟ لأ يا روحي، ده صوته مبيطلعش غير لما يلاقي اللي يسمعه بقلبه.»
  - *Sample 3 (Mystery Hint):* «الشريط ده سجلناه سنة ٩١.. فريد كتب اللحن لليلى، وكان بيقول إن طرابيزة ٤ هي المينا بتاعهم.»
- **Doll Layers (15):** `L1_base` (1) | `L2_outfit` (2: `default_burgundy_shawl`, `friday_blue_kaftan`) | `L3_eyes` (5) | `L4_mouth` (4) | `L5_hair_head` (1: `silver_waves`) | `L6_prop` (2: `cassette_tape`, `mint_tea_cup`).
- **Trust & Quest Chain (`nadia_trust` 0→5):**
  - *Q1 (Trust 1, Day 4–6):* «دفا الصوت» — Serve Nadia Mint Tea at Good+.
  - *Q2 (Trust 2, Day 8–11):* «الراديو القديم» — Tune the café radio with her after midnight.
  - *Q3 (Trust 3, Day 11–14):* «شريط يا نور الفنار» — She entrusts you with `clue_cassette` before Friday 2.
  - *Q4 (Trust 4, Day 18):* «ليلة طرب» — Host her intimate midnight song at the café (`+15 Rep`).

### 3.5 طارق — Tarek (Main Tier: 2 Outfits)
- **Age / Role:** 29 — Night-shift ER nurse at Ras El-Tin Hospital.
- **Want:** Keep his compassion intact through brutal 12-hour shifts.
- **Wound:** Cared for Grandma Soad in her final days and feels guilty he couldn't save her.
- **Secret:** Holds Soad's brass key (`clue_key`), sworn to give it to Nour only once Nour proves they truly care about the café's people.
- **Relationship to Mystery:** Gatekeeper of the upstairs spice tin where Laila's letter is hidden.
- **Favorite Drinks:** Iced Karkadeh, French Coffee.
- **Voice Guide:** Quiet, observant, dry gallows humor, instantly attentive if someone looks tired.
- **Optional Romance:** Gentle, slow-burn bond if player checks on his wellbeing across Week 2–3 (never required).
  - *Sample 1 (Arrival):* «الوردية خلصت.. لو فيه كركديه ساقع يرجعني للدنيا، يبقى كتر خيرك.»
  - *Sample 2 (About Soad):* «تيتا سعاد كانت بتسألني كل ليلة لو الطرابيزة اللي جنب الشباك لسه في مكانها.. مكنتش بتخاف من التعب قد ما كانت خايفة تنسى حاجة.»
  - *Sample 3 (Handing Key):* «المفتاح النحاس ده أمانة.. هي قالتلي اديه لـ{pc_name} لما تشوف إن المقهى لسه بيت مش مجرد محل.»
- **Doll Layers (15):** `L1_base` (1) | `L2_outfit` (2: `work_teal_scrubs`, `casual_bomber_jacket`) | `L3_eyes` (5) | `L4_mouth` (4) | `L5_hair_head` (1: `short_dark_hair`) | `L6_prop` (2: `hospital_lanyard`, `brass_key`).
- **Trust & Quest Chain (`tarek_trust` 0→5):**
  - *Q1 (Trust 1, Day 3–5):* «بعد النبطشية» — Serve Tarek Iced Karkadeh without rushing him.
  - *Q2 (Trust 2, Day 7–10):* «أخبار المستشفى» — Listen to his tough shift and offer Hoda's biscuits.
  - *Q3 (Trust 3, Day 13–19):* «أمانة تيتا» — Prove community care (any 2 other regulars at Trust ≥ 2); Tarek hands over `clue_key`.
  - *Q4 (Trust 4, Day 18–20):* «إجازة قصيرة» — Share dawn coffee on the Corniche; he lets go of his guilt over Soad.

### 3.6 الأستاذ فريد — Ostaz Farid (Main Tier: 2 Outfits)
- **Age / Role:** 68 — Retired marine surveyor; the Friday Stranger of Table 4.
- **Want:** Peace and quiet closure; refuses to burden Soad's grandchild with old grief.
- **Wound:** Thirty-four years of silence after losing Laila to a storm and a missed letter.
- **Secret:** Table 4 was his weekly promise with Laila and Soad; he stayed silent out of kindness to Soad.
- **Relationship to Mystery:** The heart of the central mystery.
- **Favorite Drink:** Cardamom Plain Coffee (*قهوة سادة بالحبهان*) — never orders it himself, only accepts if offered freely on Friday 2/3.
- **Voice Guide:** Formal yet gentle, economical with words, old-school Alexandrian courtesy (*«تسلم إيدك»*, *«كتر خيرك»*).
  - *Sample 1 (Friday 1):* «تسلم إيدك يا {pc_name}.. أنا مش محتاج حاجة، هقعد بس ساعة أبص على الفنار وأمشي.»
  - *Sample 2 (Friday 2, hearing cassette):* «اللحن ده.. بقاله أربعة وتلاتين سنة مسكتش في دماغي. سعاد لسه محتفظة بيه؟»
  - *Sample 3 (Friday 3, reading letter):* «سعاد كانت خايفة تكسرني.. بس اللي بيكسر بجد هو السكوت. هات الفنجان، النهارده أنا اللي هحاسب.»
- **Doll Layers (15):** `L1_base` (1) | `L2_outfit` (2: `friday_wool_coat`, `epilogue_linen_jacket`) | `L3_eyes` (5) | `L4_mouth` (4) | `L5_hair_head` (1: `flat_cap_silver`) | `L6_prop` (2: `folded_newspaper`, `brass_watch`).
- **Trust & Quest Chain (`farid_respect` 0→10):** Progresses exclusively across **Friday 1 (Day 7)**, **Friday 2 (Day 14)**, and **Friday 3 (Day 21)** based on player respect, radio cassette, cardamom coffee, and `clue_letter`.

---

## 4. Minor Cast (4 Characters — 1 Outfit Each, 10 Layers Each)

| Character | Age & Role | Want / Secret | Sample Egyptian Arabic Line | Engine Role |
| :--- | :--- | :--- | :--- | :--- |
| **عم صابر (Amm Saber)** | 58 — Mansheya Spice & Coffee Roaster | Proud of his roast; secretly gave Soad credit during lean winters. | «البن المحوج ده لسه طالع من المحمصة.. والحبهان النهارده غالي شوية عشان الجمعة!» | Runs `vn-sim` Shop (limited stock, Friday price overrides, Market Crates). |
| **هدى (Hoda)** | 35 — Next-door Night Baker | Keeps the alley fed; remembers Soad wiping Table 4 every Thursday. | «خد طبق القراقيش ده سخن.. وبكرة الجمعة، متنساش تمسح طرابيزة ٤!» | Supplies biscuit pairing item + delivers neighborhood hints. |
| **أستاذ مجدي (Ostaz Magdy)** | 47 — Real-Estate Broker | Just doing his job; genuinely respects Soad's legacy despite representing the buyer. | «أنا مجرد وسيط يا {pc_name}.. الإيجار ٥٠٠ جنيه يوم الجمعة، وعرض الشرا لسه مفتوح.» | Collects weekly `500 EGP` rent; delivers `5,000 EGP` buyout option. |
| **يوسف (Youssef)** | 19 — Delivery Kid & Cat Feeder | Saves up for a secondhand bike; finds odd trinkets along the Corniche. | «بص لقيت إيه جنب الرصيف! صندوق صغير وقطتين جعانين.. تشربني شاي وأديهولك؟» | Triggers `vn-sim` Lost-and-Found loot table + market sale tips. |

---

## 5. Master Schedule Table (`vn-actor` + `vn-world`)

| Character | Day Phase (14:00–20:00) | Night Shift (23:00–03:30) | Closing / Dawn (03:30–05:00) |
| :--- | :--- | :--- | :--- |
| **Amm Hosny** | Tram Station (Mon/Wed/Fri) | Café Floor (Sat, Mon, Wed, Fri) | Off-map (asleep) |
| **Salma** | Corniche (Sun/Tue/Thu) | Café Floor (Sat, Sun, Tue, Thu) | Café Floor (all-nighters Tue) |
| **El-Rayes Karam** | Corniche Harbor (Mon/Wed/Sat) | Café Floor (Sun, Tue, Thu — late) | Corniche (dawn launch) |
| **Madame Nadia** | Off-map | Café Floor (Tue, Thu, Sat — early) | Off-map |
| **Tarek** | Off-map (sleeping) | Café Floor (Mon, Wed, Fri — 02:00+) | Corniche (Day 18–20 quest) |
| **Ostaz Farid** | Off-map | **Café Floor Table 4 (Fri 01:00–02:00 ONLY)** | Off-map |
| **Amm Saber** | **Mansheya Market (Daily)** | Off-map | Off-map |
| **Hoda** | Alley / Café Door (Thu/Sat) | Café Kitchen pass-through (Mon/Thu) | Off-map |
| **Ostaz Magdy** | Café Floor (Mon Day 3; **Fridays Day 7, 14, 21**) | Off-map | Off-map |
| **Youssef** | Mansheya Market (Tue/Thu) | Corniche (Sun/Wed) | Off-map |
