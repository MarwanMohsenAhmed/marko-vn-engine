# REPORT — Last Night Café («مقهى آخر الليل») Vertical Slice Content Pack (G1)

**Repo base:** `marko-vn-engine @ 6017ec5`  
**Deliverable:** `games/last-night-cafe/` (Project Format v1, data-only; **zero changes** to `crates/` or `examples/`)

---

## 1. What Was Built

A complete, headless-provable Day 1 + Night 1 Vertical Slice content pack at `games/last-night-cafe/`:

- **`project.json`** — Format v1 manifest (`game_id: "last_night_cafe"`, `entry_label: "vs_d1_open"`, `locales: ["ar", "en"]`, `default_locale: "ar"`, 29 built-in `required_effects`, strict error-policy asset budgets).
- **`story.json`** — All 6 scenes with all **134 exact specced stable node IDs** (`vs_d1_open_001..028`, `vs_d1_mkt_001..022`, `vs_d1_prep_001..012`, `vs_d1_hos_001..030`, `vs_d1_sal_001..026`, `vs_d1_cls_001..016`), plus 55 sub-scene/init nodes (`sub_init_001..011`, `sub_open_012_gender`, `sub_inspect_table4`, `sub_brew_serve`, `sub_vs_end_banner`) = **189 total nodes**.
- **`i18n/ar.json` & `i18n/en.json`** — **149 / 149** keys with 100% key and `{placeholder}` parity. Scene 1 uses the verbatim Egyptian Arabic text from `docs/reference-game/vertical-slice.md` §7; Scenes 2–6 are authored in warm, light Egyptian Arabic with Alexandrian coastal cozy-mystery texture, BiDi isolates (`\u2066...\u2069`, `\u2068...\u2069`), `pc_gender` variants (`masc`/`fem`/`neutral`), and natural English parity.
- **`catalogs/actors.json`** — 4 actors (`nour`, `char_saber`, `char_hosny`, `char_salma`) with outfits/poses bound to the real Flow manifest filenames and bounded stats (`energy` 0–100, `mood` 0–100, `trust` 0–5).
- **`catalogs/world.json`** — 3 locations (`loc_cafe_floor`, `loc_market`, `loc_kitchen`), timed exits, 3 NPC schedules, quest `q_hosny_01` (`locked -> active -> complete`), and world trigger `t_hosny_quest_complete_trust`.
- **`catalogs/sim.json`** — Currencies `egp` (start 250, cap 9999) and `reputation` (start 10, cap 100), 9 items (starter pantry `4x ing_tea_leaf`, `4x ing_coffee_dark`, `0x ing_cardamom`, known recipes, clues/props), Amm Saber's `saber_stall` shop (coffee 12 EGP × 8, cardamom 18 EGP × 3, tea 6 EGP × 10), and `loot_market_crate`.
- **`catalogs/achievements.json`** — `ach_first_cup` (`cups_served >= 1` → `+20 EGP` once + profile unlock).
- **`assets/assets.json` + 33 placeholder asset files** — Real Flow manifest filenames (4 BGs, 15 character sprites/busts, 7 icon sheets) + 7 audio cue placeholders. Tiny valid unique-hash PNG/OGG placeholders in-repo (630 MB masters live outside the repo).
- **`playthrough_golden.json` & `playthrough_branch.json`** — Two deterministic headless playthrough scripts (`seed=20261015`) exercising all mechanics, cart undo, Slot 1 save/reload, `q_hosny_01`, `ach_first_cup`, dialogue rollback(2), Slot 0 auto-save, and alternate branch choices (`fem` gender, pantry-first, Saber prices, Good tea / Table 4 hint, Perfect coffee / power outlet).
- **`games/last-night-cafe/README.md`** — Commands, inventory, end-state table, and ranked difficulties.

---

## 2. Content Counts

| Metric | Value |
| :--- | :---: |
| Spec stable story nodes | **134** (`vs_d1_open_001..028`, `vs_d1_mkt_001..022`, `vs_d1_prep_001..012`, `vs_d1_hos_001..030`, `vs_d1_sal_001..026`, `vs_d1_cls_001..016`) |
| Sub-scene & init nodes | **55** (`sub_init_*`, `sub_open_012_gender`, `sub_inspect_table4`, `sub_brew_serve`, `sub_vs_end_banner`) |
| Total compiled nodes | **189** |
| i18n keys (`ar` / `en`) | **149** / **149** (100% parity) |
| Arabic words (story / all i18n) | **3,481** / **3,708** (within 3,000–5,000 target) |
| English words (story / all i18n) | **4,262** / **4,509** |
| Actors / Locations / Items / Assets | **4** / **3** / **9** / **33** |

---

## 3. Verification Outputs

All commands were executed cleanly against the unmodified workspace:

```text
$ cargo run --quiet -p vn-tools -- validate games/last-night-cafe
validate: OK (0 error(s), 8 warning(s))
  (All 8 warnings are I18N_UNUSED_KEY for the 8 Section 4 shell-UI/plural/achievement-desc keys:
   ui.currency.egp, ui.shop.stock.{zero,one,two,few,many,other}, ach.first_cup.desc)

$ cargo run --quiet -p vn-tools -- compile games/last-night-cafe
compiled `last_night_cafe`: bundle_hash=0xc75fdf8b04a24a01 nodes=189 actors=4 locations=3 items=9 assets=33 (8 warning(s))

$ cargo run --quiet -p vn-tools -- pack games/last-night-cafe --out /tmp/lnc_manifest.json
packed 33 asset(s), 2205 total byte(s), manifest_hash=0xce4bbbe5eb56b770

$ cargo run --quiet -p vn-tools -- play games/last-night-cafe --script games/last-night-cafe/playthrough_golden.json
playthrough `last_night_cafe` (seed=20261015): 93 step(s), final_state_hash=0x86919e03d0e756d1

$ cargo run --quiet -p vn-tools -- play games/last-night-cafe --script games/last-night-cafe/playthrough_branch.json
playthrough `last_night_cafe` (seed=20261015): 85 step(s), final_state_hash=0xe1bdbba9e07ec709

$ cargo test --workspace
194 passed; 0 failed; 0 ignored
```

---

## 4. End-State Numbers (Golden Path vs. Branch Variant)

| Variable | Start | Golden Path (`0x86919e03d0e756d1`) | Branch Variant (`0xe1bdbba9e07ec709`) | Notes |
| :--- | :---: | :---: | :---: | :--- |
| `egp` | `250` | **`285`** | **`288`** | Golden: `250 - 42 (shop) + 25 (Hosny Perfect) + 20 (ach_first_cup) + 32 (Salma Good)` |
| `reputation` | `10` | **`13`** | **`15`** | Golden: `10 + 2 + 1`; Branch: `10 + 1 + 2 + 2 (outlet)` |
| `energy` | `100` | **`55`** | **`55`** | `100 - 15 (market) - 15 (Hosny) - 15 (Salma)` |
| `hosny_trust` | `0` | **`2`** | **`1`** | Golden: `+1` Perfect tea + `+1` `t_hosny_quest_complete_trust` trigger |
| `salma_trust` | `0` | **`2`** | **`2`** | Golden: `+1` Good coffee + `+1` quiet corner; Branch: `+2` Perfect coffee |
| `inv_ing_tea_leaf` | `4` | **`3`** | **`3`** | `-1` for Hosny Koshary Tea |
| `inv_ing_coffee_dark` | `4` | **`5`** | **`5`** | `+2` shop, `-1` Salma Turkish Coffee |
| `inv_ing_cardamom` | `0` | **`1`** | **`1`** | `+1` shop (`saber_cardamom_stock` `3 -> 2`) |
| `q_hosny_01_stage` | `locked` | **`complete`** | **`complete`** | `locked -> active -> complete` |
| `table4_inspected` | `false` | **`true`** | **`true`** | Set inside `sub_inspect_table4` |
| `ach_first_cup` | locked | **unlocked** | **unlocked** | Emits `AchievementUnlocked` once + `+20 EGP` |
| `day_num` / `phase` | `1` / `day` | **`2` / `day`** | **`2` / `day`** | `day -> night -> closing -> day` |

Exact hash-identity proofs pinned in `playthrough_golden.json`:
- **Cart Undo (steps 26→27→28):** `buy 3x ing_coffee_dark` then `undo` restores exact pre-buy hash `0xff49db9b3a8b8d9b`.
- **Save/Reload Slot 1 (steps 39→40→41→42):** `save 1` at `vs_d1_prep_006`, advance to `vs_d1_prep_007`, `load 1` restores exact hash `0xf840fbd9caeea5fb`.
- **Dialogue Rollback(2) (steps 64→66→68):** `undo` twice from `vs_d1_sal_008` returns to `vs_d1_sal_006` with exact hash `0x2dfd26864fad671f`.

---

## 5. Ranked Biggest Difficulties & Engine Gaps Hit

1. **No declarative minigame format or `vn-tools play` minigame support (Rank #1 — Highest Impact)**
   - **Gap:** `vn-runtime` has a `Minigame` trait and `MinigameRegistry`, but Project Format v1 cannot declare minigames, and `crates/vn-tools/src/play.rs` hardcodes `MinigameRegistry::new()` with no `start_minigame`/`minigame_input` commands.
   - **Workaround:** Modeled `KanakaBrew` as a deterministic `menu` choice (`perfect` 100 pts / `good` 85 pts) calling `sub_brew_serve` with built-in host effects.
   - **Cost:** Proves all downstream economic/trust/achievement state, but leaves `vn-runtime`'s 10 Hz `Mode::Minigame` loop untested by content packs.

2. **Custom host effects break `vn-tools play` CLI, and `rollback_barrier` is missing (Rank #2)**
   - **Gap:** Any `required_effects` entry without a `builtin` mapping fails `vn-tools play` CLI (`custom host effect X has no built-in mapping and no handler supplied in PlayOptions`). There is also no `rollback_barrier` instruction or built-in (`GAP-1`).
   - **Workaround:** Replaced `HostCmd("show_ledger")` with a native `screen` node (`vs_d1_cls_004` → `"night_ledger"`), and restricted all host effects to `vn-runtime` built-ins.
   - **Cost:** Shell-only presentation host commands (toasts, overlays, camera/UI cues) cannot be authored in data packs without breaking CLI `play`, and rollback can currently cross committed shop/loot steps.

3. **No static story-variable defaults — silent `validate` pass followed by Step 0 runtime crash (Rank #3)**
   - **Gap:** Story-owned variables (`hosny_served`, `cups_served`, `day_num`, `phase`) have no initial-value declaration in `project.json`/`story.json`. When `hosny_served` was initialized inside `vs_d1_open_005` menu effects, `vn-tools validate` passed with **0 errors**, yet `vn-tools play` crashed on Step 0 (`[trigger-eval] world error: unknown variable`) because triggers/achievements evaluate on the first resting frame.
   - **Workaround:** Added an 11-node `sub_init_001..011` preamble before `vs_d1_open_001`.
   - **Cost:** Boilerplate init nodes in every game pack plus a validator blind spot (missing def-before-first-resting-frame check for trigger/achievement expressions).

4. **No i18n gender dispatch, Arabic 6-form pluralization, or shell-UI key allowlist (Rank #4 — `GAP-6`)**
   - **Gap:** `Say.text` is a single static key ID (no `pc_gender` dispatch or `plural_ar` lookup). `achievements.json` has no `description_key` field, and `project.json` has no `ui_keys` allowlist, so the 8 spec-required shell/plural/achievement keys trigger 8 `I18N_UNUSED_KEY` warnings.
   - **Workaround:** Branched `vs.d1.open.012` via `jump_if` + `sub_open_012_gender` (5 extra nodes for 1 gendered line), kept Unicode BiDi isolates inline in `ar.json`, and retained the 8 shell keys.
   - **Cost:** ~5× node bloat per gendered Arabic line if implemented in `story.json` instead of `vn-i18n`, plus unavoidable unused-key warnings for shell UI strings.

5. **Playthrough `expect` cannot assert `GameState` variable values or `seen_nodes` count (Rank #5)**
   - **Gap:** `play.rs` `expect` supports only `mode`, `frame_kind`, `frame_node`, `events`, and `state_hash` — not `vars` (e.g., `egp == 285`) or `seen_nodes_min`.
   - **Workaround:** Combined per-step `frame_node` + `events` assertions with pinned `state_hash` checks at cart undo, save/reload, rollback, and end.
   - **Cost:** Numeric regressions only surface as opaque hash mismatches rather than readable domain-level diffs.

6. **No recipe bundle consumption or day-of-week shop price overrides in `vn-sim` (Rank #6)**
   - **Gap:** `sim.json` lacks a `recipes` primitive (atomic multi-ingredient consume) and day-of-week price overrides (Friday cardamom 18→24 EGP), and has no standalone non-currency stat for `reputation`.
   - **Workaround:** Modeled recipes as `max_stack: 1` items + `sub_brew_serve` host commands, and modeled `reputation` as a second capped `vn-sim` currency.
   - **Cost:** Multi-ingredient recipes in Days 2–21 cannot consume multiple items atomically in one built-in host effect, and Friday price overrides will require schema/engine support before Day 7.

7. **`Cue::Show` bypasses `vn-actor` appearance resolution, and `vn-world` lacks `day_num`/`phase` (Rank #7)**
   - **Gap:** `cue_kind: "show"` takes a raw `asset` ID rather than resolving `vn-actor` outfits/poses; `vn-world` has no built-in `day_num`/`phase` fields and stores `current_loc` as an interned integer ID unusable in string comparisons.
   - **Workaround:** Synchronized `set_pose_fixed` alongside explicit `Cue::Show` assets and maintained `day_num`/`phase` as story variables alongside `advance_clock_fixed`.
   - **Cost:** Duplicate state/visual bookkeeping with risk of pose/asset drift.
