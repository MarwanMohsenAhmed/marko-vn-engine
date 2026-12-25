# Engine Systems Mapping & Gap Analysis — مقهى آخر الليل

This document maps every design requirement of **Last Night Café** to the Marko VN Engine crates (`vn-story`, `vn-state`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-tools`, and `i18n`). Anything the headless core does **not** clearly guarantee today is flagged explicitly as a **GAP** with a proposed workaround or future-library note. **No silent assumptions.**

---

## 1. Master Feature-to-Crate Mapping Table

| Game Feature | Target Crate | Expected API / Contract | Status | Notes / Gap & Workaround |
| :--- | :--- | :--- | :---: | :--- |
| **Branching dialogue & conditional choices** | `vn-story` | Node graph with `Menu { options: Vec<Choice { cond, target }> }`, stable string `NodeId` | Ready | All choices with `cond` hide or gray-out cleanly; flavor choices tagged `impact: flavor` for validator audit. |
| **Call / Return sub-scenes** | `vn-story` | `Call(scene_id)` / `Return` call-stack frame | Ready | Used for reusable **Order → Brew → Serve** subroutine and **Table 4 Inspection** sub-scene without duplicating graph nodes. |
| **Host commands & stage cues** | `vn-story` | `Cue::Background`, `Cue::ShowActor`, `Cue::HideActor`, `Cue::Audio`, `HostCmd(...)` | Ready | Host commands trigger `vn-sim` shop UI, brewing minigame launch, and Day Ledger overlay. |
| **Seen-node tracking & Skip** | `vn-story` + `vn-save` | `seen_nodes: HashSet<NodeId>` stored in global profile | Ready | Skip halts on first unseen `NodeId`, `Menu`, or `HostCmd(Minigame)`. |
| **Dialogue Rollback (up to 30 steps)** | `vn-story` + `vn-state` | Snapshot ring buffer of `StoryCursor + StateDiff` | **GAP-1** | **Gap:** Rollback across committed `vn-sim` transactions (shop spend / loot RNG) enables save-scumming or desyncs RNG state. **Workaround:** Emit explicit `HostCmd("rollback_barrier")` after any shop/loot/minigame commit to clear or clamp the rollback floor. |
| **Paper-doll characters (max 6 layers)** | `vn-actor` | `ActorAppearance { outfit, eyes, mouth, hair, prop }` resolved to layer asset IDs | **GAP-2** | **Gap:** Headless `vn-actor` stores appearance keys, but layer Z-order compositing & atlas packing depend on the future UI/renderer crate. **Workaround:** Define a strict JSON/TOML layer manifest (`L1..L6`) validated by `vn-tools` now; renderer consumes it verbatim later. |
| **Actor stats (`trust`, `mood`, `energy`)** | `vn-actor` | Per-actor bounded integer stats (`min..=max` clamps) | Ready | `trust` (`0..=5`), `mood` (`0..=100`), `energy` (`0..=100` on PC), `farid_respect` (`0..=10`). |
| **Scheduled NPC presence** | `vn-actor` + `vn-world` | `ScheduleRule { day_of_week, phase, location, cond }` | Ready | Drives where Hosny, Salma, Karam, Nadia, Tarek, and Friday-only Farid appear. |
| **6 Locations + Timed Exits** | `vn-world` | `LocationId`, `Exit { target, allowed_phases, energy_cost }` | Ready | `loc_cafe_floor`, `loc_kitchen`, `loc_corniche`, `loc_market`, `loc_tram_station`, `loc_flat`. |
| **Day / Night / Closing phase clock** | `vn-world` | `WorldClock { day: u16, phase: Phase, hour_slot }` | Ready | Day 1 = Saturday; `day % 7 == 0` identifies Fridays (Days 7, 14, 21). |
| **Quest chains & Threshold triggers** | `vn-world` | `Quest { id, stage, triggers: [Time, Money, Trust, Item] }` | Ready | 6 main quest chains (4 stages each) + 1 central mystery tracker (`q_table4_mystery`). |
| **Currencies & Strict Caps** | `vn-sim` | `Wallet { egp: Clamp(0..=9999), reputation: Clamp(0..=100) }` | Ready | Caps enforced inside `vn-sim` mutations; UI never clamps on its own. |
| **Inventory & Item Stack Caps** | `vn-sim` | `Inventory { item_id -> u16, max_stack: 20 }` | Ready | Covers 8 ingredients + 5 clue items (cap `1`) + flavor trinkets. |
| **Shop with Price Overrides & Limited Stock** | `vn-sim` | `Shop { base_price, stock_limit, restock_rule, price_override(day_of_week) }` | Ready | Amm Saber's Mansheya shop: Friday Cardamom surge (`18 → 24 EGP`), limited stock (`3/day`), Hoda's Friday biscuit discount (`10 → 8 EGP`). |
| **Recipes as Item Bundles** | `vn-sim` | `Recipe { inputs: [(ItemId, u16)], output_drink_id }` | Ready | All 8 drinks defined as pure data bundles; atomic check-and-consume before brewing. |
| **Loot Tables (Deterministic RNG)** | `vn-sim` | `LootTable { weighted_entries, seeded_rng }` | Ready | `loot_market_crate` (`45 EGP`) and `loot_lost_found` (free) use the engine's deterministic PRNG seeded from `(save_seed, day_num, roll_index)`. |
| **Achievements with Rewards** | `vn-runtime` | `Achievement { id, cond, reward_cmd }` persisted in global profile | Ready | 12 achievements (e.g., `ach_first_cup` awards `+20 EGP` + journal badge; reward granted once per save, unlock persisted in profile). |
| **Host Built-ins** | `vn-runtime` | Built-in commands for audio, toast notifications, ledger display, clock advance | Ready | Used for achievement popups, rent countdown banner, and end-of-night ledger. |
| **Deterministic Brewing Minigame** | `vn-runtime` | `MinigameContract { init(seed, recipe), step(tick, input), finish() -> Grade }` | **GAP-3** | **Gap:** Real-time tick pacing (`10 Hz`) belongs to the future UI loop, whereas the headless core steps deterministically via fed `(tick, input)` events. **Workaround:** Keep `vn-runtime` purely event-driven (`step(tick_u32, Action)`); UI emits quantized ticks at 100 ms intervals, and headless tests feed scripted `(tick, Action)` vectors directly. |
| **Save Slots + Profile Persistence** | `vn-save` + `vn-runtime` | `save_slot(0..=6)` (0 = autosave) + `profile.json` | Ready | Deterministic serialization of `vn-state`, `vn-world`, `vn-actor`, `vn-sim`, and PRNG counter. |
| **Single-Step Undo (Shop / Tray)** | `vn-runtime` | Transaction preview / `undo_last_action()` | **GAP-4** | **Gap:** If `vn-runtime` undo operates globally, undoing a loot roll would violate anti-scum rules. **Workaround:** Scope `undo` strictly to **staged carts / recipe ingredient trays** before `commit`, or disable undo immediately after any RNG-bearing command. |
| **Data-driven content & Validator** | `vn-tools` | Schema validator for node IDs, unreachable nodes, missing i18n keys, broken item/actor refs | **GAP-5** | **Gap:** `vn-tools` is currently under construction. **Workaround:** Freeze strict ID naming conventions (`vs_d1_*`, `char_*`, `loc_*`, `ing_*`, `rec_*`, `q_*`, `ach_*`) in this spec so `vn-tools` can validate every reference automatically once built. |
| **Headless Playthrough Script** | `vn-tools` | CLI runner feeding choice indices + minigame ticks and asserting final state | **GAP-5** | Defined in full in `vertical-slice.md` (Section 6) as the first integration test target for `vn-tools`. |
| **Arabic-First i18n (Plural, Gender, RTL)** | `i18n` | Key-based lookup (`t(key, params)`) with AR + EN parity | **GAP-6** | **Gap:** Standard key-value maps fail Arabic's **6 plural categories** (`zero, one, two, few, many, other`), **grammatical gender agreement** (`pc_gender`), and **BiDi number/Latin isolation**. **Workaround / Spec below (Section 2).** |

---

## 2. Explicit i18n Requirements & Arabic Edge Cases (`GAP-6`)

Every player-visible string—dialogue, speaker names, recipe titles, shop labels, achievement toasts, UI buttons—MUST be an i18n key. Zero hardcoded Arabic or English literals in story scripts.

### 2.1 Arabic 6-Form Pluralization (CLDR Rules)
Egyptian Arabic UI strings involving counts (cups, EGP, days remaining, stock left) cannot use English `one / other` logic. Example key `ui.shop.stock_left`:
- `zero`: `خلص النهارده` *(Out of stock today)*
- `one`: `باقي علبة واحدة` *(1 pack left)*
- `two`: `باقي علبتين` *(2 packs left)*
- `few` (3–10): `باقي {n} علب` *({n} packs left)*
- `many` (11–99): `باقي {n} علبة` *({n} packs left)*
- `other`: `باقي {n} علبة`

**Workaround if ICU MessageFormat isn't in `i18n` yet:** Support a lightweight `plural_ar(n)` selector table in `vn-tools` that compiles 6-form keys into explicit suffixed keys (`.zero`, `.one`, `.two`, `.few`, `.many`, `.other`) and validates all 6 forms exist for every counted Arabic key.

### 2.2 Grammatical Gender Agreement (`pc_gender`)
Because the player character is nameable and can select `masc` (مذكر), `fem` (مؤنث), or `neutral` (محايد-رسمي — using respectful plural/impersonal Egyptian phrasing like *«حضرتك»* or neutral nouns), any line addressing the player with gendered verbs/vocatives uses a gender-suffixed key or inline selector:
- Example `d1.hosny.advice`:
  - `masc`: `القهوة زي السكة الحديد يا ابني، لو استعجلت عليها تفور.`
  - `fem`: `القهوة زي السكة الحديد يا بنتي، لو استعجلتِ عليها تفور.`
  - `neutral`: `القهوة زي السكة الحديد، لو استعجلنا عليها تفور.`
- **Writer Rule:** Keep 80%+ of lines naturally gender-neutral in Egyptian Arabic (using `{pc_name}` directly instead of `يا ابني/بنتي` when possible) so only ~15–20% of dialogue keys require 3 gender variants—saving translator time and keeping validator checks lean.

### 2.3 RTL / BiDi Interpolation Safety
When mixing Arabic RTL prose with numbers (`500 ج.م`), Latin player names (`Marko`), or star ratings (`4.5★`), wrap interpolated variables in Unicode **First-Strong Isolate** markers (`\u2068{var}\u2069`) or **Left-to-Right Isolate** (`\u2066{num}\u2069`) inside the `i18n` formatter so punctuation (`!`, `.`, `؟`) never jumps to the wrong side of the line.
- **Font Requirement (Future UI):** Bundle one clean Arabic+Latin variable/static pair (e.g., **Cairo** or **IBM Plex Sans Arabic**, ~450 KB WOFF2/TTF) with full HarfBuzz shaping so Arabic ligatures and Egyptian punctuation render identically on every cheap Android ROM.

---

## 3. Summary of Open Engine Gaps for Team Triage (Marwan & Marko)

1. **`GAP-1` (`vn-story`):** Add a `rollback_barrier` command so rollback never crosses committed `vn-sim` RNG/economy mutations.
2. **`GAP-2` (`vn-actor` / future UI):** Standardize the 6-layer paper-doll manifest schema in `vn-tools` now.
3. **`GAP-3` (`vn-runtime`):** Confirm the deterministic minigame trait accepts `(tick: u32, action: u8)` steps with zero wall-clock reads inside the core.
4. **`GAP-4` (`vn-runtime`):** Restrict `undo` to uncommitted transaction staging (shop cart / recipe tray).
5. **`GAP-5` (`vn-tools`):** Prioritize the reference validator + headless runner against `vertical-slice.md` as the very first integration test.
6. **`GAP-6` (`i18n`):** Implement `plural_ar` 6-form lookup, `pc_gender` fallback (`fem`/`masc` → `neutral`), and `\u2068...\u2069` BiDi isolation before Season 1 writing scales up.
