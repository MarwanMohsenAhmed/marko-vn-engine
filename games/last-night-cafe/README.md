# Last Night Café («مقهى آخر الليل») — Day 1 & Night 1 Vertical Slice Pack

Playable, headless-verified **Project Format v1** content pack implementing the full Day 1 + Night 1 Vertical Slice («الباب المفتوح») specified in `docs/reference-game/vertical-slice.md`, built with **zero engine code changes**.

## Quickstart Commands (`vn-tools`)

Run from the repository root:

```bash
# 1. Validate schema, i18n parity, expressions, catalogs, and assets
cargo run -p vn-tools -- validate games/last-night-cafe

# 2. Compile content bundle and verify deterministic bundle hash
cargo run -p vn-tools -- compile games/last-night-cafe

# 3. Pack deterministic asset manifest
cargo run -p vn-tools -- pack games/last-night-cafe --out /tmp/lnc_assets_manifest.json

# 4. Run Golden Path headless playthrough (seed=20261015, 93 steps)
cargo run -p vn-tools -- play games/last-night-cafe --script games/last-night-cafe/playthrough_golden.json

# 5. Run Branch Variant headless playthrough (seed=20261015, 85 steps)
cargo run -p vn-tools -- play games/last-night-cafe --script games/last-night-cafe/playthrough_branch.json
```

## Content Inventory

| Category | Count / Details |
| :--- | :--- |
| **Spec Stable Story Nodes** | **134** exact specced IDs: `vs_d1_open_001..028` (28), `vs_d1_mkt_001..022` (22), `vs_d1_prep_001..012` (12), `vs_d1_hos_001..030` (30), `vs_d1_sal_001..026` (26), `vs_d1_cls_001..016` (16) |
| **Sub-Scene & Init Nodes** | **55** (`sub_init_001..011`, `sub_open_012_gender`, `sub_inspect_table4`, `sub_brew_serve`, `sub_vs_end_banner`) → **189 total nodes** |
| **i18n Keys (`ar.json` / `en.json`)** | **149 / 149** (100% key and `{placeholder}` parity, BiDi `\u2066...\u2069` & `\u2068...\u2069` isolation in Arabic) |
| **Arabic Word Count** | **3,481** story words / **3,708** total i18n words (within 3,000–5,000 target; Scene 1 verbatim from `vertical-slice.md` §7) |
| **English Word Count** | **4,262** story words / **4,509** total i18n words (natural, non-literal parity) |
| **Actors (`catalogs/actors.json`)** | **4** (`nour`, `char_saber`, `char_hosny`, `char_salma`) with outfits/poses mapped to real Flow manifest filenames and bounded stats (`energy`, `mood`, `trust`) |
| **World (`catalogs/world.json`)** | **3** locations (`loc_cafe_floor`, `loc_market`, `loc_kitchen`), 3 NPC schedules, 1 quest (`q_hosny_01`: `locked -> active -> complete`), 1 world trigger (`t_hosny_quest_complete_trust`) |
| **Sim (`catalogs/sim.json`)** | **2** currencies (`egp` start 250 / cap 9999; `reputation` start 10 / cap 100), **9** items (ingredients, known recipes, clues/props), **1** shop (`saber_stall`: `ing_coffee_dark` 12 EGP × stock 8, `ing_cardamom` 18 EGP × stock 3, `ing_tea_leaf` 6 EGP × stock 10), **1** loot table (`loot_market_crate`) |
| **Achievements** | **1** (`ach_first_cup`: `cups_served >= 1` → `+20 EGP` once + profile unlock) |
| **Assets (`assets/assets.json`)** | **33** entries: 4 backgrounds, 15 character sprites/busts, 7 icon sheets (exact real Flow manifest filenames), 7 audio cues |

> **Asset Note:** The 26 image assets are the real production Flow art as shipping WebP derivatives (640x960 sprites, 1280x720 backgrounds, 1024 icon sheets; 2.4 MB total for this slice). The 74 master PNGs (~630 MB) live outside this repository on the owner's Drive. The 7 audio cues are still placeholder Ogg headers until sound production.

## Playthrough End-State Verification

| Metric | Golden Path (`playthrough_golden.json`) | Branch Variant (`playthrough_branch.json`) |
| :--- | :---: | :---: |
| **Seed / Steps** | `20261015` / `93` steps | `20261015` / `85` steps |
| **Final State Hash** | `0x86919e03d0e756d1` | `0xe1bdbba9e07ec709` |
| **`pc_gender` Branch** | `masc` (`vs_d1_open_012`) | `fem` (`sub_g12_004` via `sub_open_012_gender`) |
| **`egp`** | **`285`** (`250 - 42 + 25 + 20 + 32`) | **`288`** (`250 - 42 + 20 + 20 + 40`) |
| **`reputation`** | **`13`** (`10 + 2 + 1`) | **`15`** (`10 + 1 + 2 + 2`) |
| **`energy`** | **`55`** (`100 - 15 - 15 - 15`) | **`55`** (`100 - 15 - 15 - 15`) |
| **`hosny_trust`** | **`2`** (`+1` Perfect tea + `+1` quest trigger) | **`1`** (`+0` Good tea + `+1` quest trigger) |
| **`salma_trust`** | **`2`** (`+1` Good coffee + `+1` quiet corner) | **`2`** (`+2` Perfect coffee + `+0` outlet) |
| **Inventory** | `tea=3`, `coffee=5`, `cardamom=1` | `tea=3`, `coffee=5`, `cardamom=1` |
| **Saber Cardamom Stock** | `2` (`3 - 1`) | `2` (`3 - 1`) |
| **`q_hosny_01_stage`** | `complete` (`locked -> active -> complete`) | `complete` |
| **`ach_first_cup`** | Unlocked (`AchievementUnlocked`, `+20 EGP`) | Unlocked (`AchievementUnlocked`, `+20 EGP`) |
| **`day_num` / `phase`** | `2` / `"day"` | `2` / `"day"` |
| **Undo / Save / Rollback** | Cart `buy -> undo` exact hash match (`0xff49db9b3a8b8d9b`), Slot 1 `save -> load` exact hash match (`0xf840fbd9caeea5fb`), Salma `undo ×2` exact hash match (`0x2dfd26864fad671f`), Closing auto-save Slot 0 | Closing auto-save Slot 0 |

## Biggest Difficulties & Engine Gaps Hit (Ranked)

1. **No declarative minigame format or `vn-tools play` minigame support (`KanakaBrew` cannot execute headless via CLI)**
   - **What could not be expressed:** `vn-runtime` defines a Rust `Minigame` trait and `MinigameRegistry`, but Project Format v1 has no schema to declare minigames, and `vn-tools play` always constructs an empty `MinigameRegistry::new()` with no `start_minigame` or `minigame_input` commands.
   - **Workaround used:** Modeled brewing via a deterministic `menu` timing choice (`perfect` 100 pts vs `good` 85 pts) calling `sub_brew_serve`, which executes the exact `vn-sim` / `vn-actor` built-in host effects.
   - **Cost:** All economy, energy, trust, and achievement numbers are proven end-to-end, but `vn-runtime`'s `Mode::Minigame` 10 Hz tick loop is not exercised by the content pack.

2. **Custom host effects cannot run in `vn-tools play` CLI, and `rollback_barrier` does not exist**
   - **What could not be expressed:** `vn-tools play` rejects any `required_effects` entry lacking a `builtin` mapping (`custom host effect X has no built-in mapping and no handler supplied in PlayOptions`). Presentation effects like `HostCmd("show_ledger")` cannot be declared and tested via CLI. Additionally, neither `vn-story` nor `vn-runtime` implements `rollback_barrier` (confirming `GAP-1`).
   - **Workaround used:** Replaced `HostCmd("show_ledger")` with a native `screen` node (`vs_d1_cls_004` → `screen: "night_ledger"`), and kept all host effects mapped to `vn-runtime` built-ins.
   - **Cost:** Content packs cannot declare shell-only presentation effects (toasts, overlays, SFX triggers) without breaking CLI `play`, and nothing prevents players from rolling back across committed shop purchases or loot rolls.

3. **No static story-variable initializer block (validator passes, Step 0 crashes at runtime)**
   - **What could not be expressed:** Story-owned variables (`hosny_served`, `cups_served`, `day_num`, `phase`) cannot be declared with initial defaults in `project.json` or `story.json`. Because `vn-runtime` evaluates all world triggers and achievements after Step 0, any trigger/achievement referencing a variable `set` after the first resting frame passes `vn-tools validate` with 0 errors and then fails at Step 0 with `UnknownVariable`.
   - **Workaround used:** Added an 11-node `sub_init_001..011` `set` preamble at `labels["vs_d1_open"]` before `vs_d1_open_001`.
   - **Cost:** 11 boilerplate init nodes in `story.json` and a validator blind spot for def-before-first-frame on trigger/achievement expressions.

4. **No i18n gender dispatch, Arabic 6-form pluralization, or shell-UI key allowlist (`GAP-6`)**
   - **What could not be expressed:** `Say.text` is a single static key ID (no `pc_gender` suffix dispatch or `plural_ar` selector). `achievements.json` also lacks a `description_key` field, and `project.json` has no `ui_keys` allowlist, causing the 8 spec-required shell/plural/achievement-description keys (`ui.currency.egp`, `ui.shop.stock.*`, `ach.first_cup.desc`) to emit `I18N_UNUSED_KEY` warnings.
   - **Workaround used:** Branched `vs.d1.open.012` across `masc`/`fem`/`neutral` using `jump_if` + `sub_open_012_gender` (5 extra nodes for 1 gendered line), embedded Unicode BiDi isolates directly in `ar.json`, and retained the 8 shell keys.
   - **Cost:** ~5× node inflation per gendered Arabic line if handled in `story.json`, plus noisy `I18N_UNUSED_KEY` warnings for legitimate shell UI keys.

5. **Playthrough `expect` blocks cannot assert `GameState` variable values or `seen_nodes` count**
   - **What could not be expressed:** `play.rs` supports `mode`, `frame_kind`, `frame_node`, `events`, and `state_hash`, but cannot assert `egp == 285`, `energy == 55`, `hosny_trust == 2`, or `seen_nodes.len() >= 90`.
   - **Workaround used:** Asserted exact `frame_node` transitions, `events` (`TravelArrived`, `TransactionCompleted`, `GameSaved`, `GameLoaded`, `QuestAdvanced`, `TriggerFired`, `AchievementUnlocked`), and pinned exact `state_hash` values at undo, save/reload, rollback, and end.
   - **Cost:* Regressions in numeric state are detected via hash mismatch, but debugging requires manual trace inspection instead of readable variable assertions.

6. **No recipe / multi-ingredient bundle consumption or day-of-week shop price overrides in `vn-sim`**
   - **What could not be expressed:** `sim.json` has no `recipes` primitive (atomic multi-ingredient check-and-consume), no Friday price override (`ing_cardamom` 18→24 EGP), and no standalone non-currency stat (`reputation`).
   - **Workaround used:** Modeled `rec_koshary_tea` and `rec_turkish_coffee` as `max_stack: 1` recipe items paired with `sub_brew_serve` host commands, and modeled `reputation` as a second capped `vn-sim` currency (`default: 10`, `max: 100`).
   - **Cost:** Two-ingredient drinks later in Season 1 cannot consume both ingredients in a single atomic host command without a custom handler or `vn-sim` recipe primitive, and Friday price surges will need engine/schema support before Day 7.

7. **`Cue::Show` bypasses `vn-actor` appearance resolution, and `vn-world` lacks `day_num`/`phase`**
   - **What could not be expressed:** `cue_kind: "show"` requires a hardcoded `asset` ID rather than resolving `vn-actor`'s active `outfit_var`/`pose_var`. Meanwhile, `vn-world` stores only logical minutes (no `day_num`/`phase`) and stores `current_loc` as an interned integer ID that cannot be compared against string literals in trigger conditions.
   - **Workaround used:** Kept `vn-actor` poses synced via `set_pose_fixed` alongside explicit `Cue::Show` asset swaps, and tracked `day_num`/`phase` in story variables alongside `advance_clock_fixed`.
   - **Cost:** Dual bookkeeping between actor state and visual cues (risk of drift) and manual day/phase sync.
