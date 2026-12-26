# Last Night Café — Showcase Vertical Slice

Minimal data-pack slice of the reference game (`docs/reference-game/`)
proving the Marko VN Engine end to end through `vn-tools`:

- **Typed variable defaults (`vars`)**: `project.json#vars` initializes `player_name`, `served_cups`, `market_packs_left`, and `visited_market`.
- **Parameterized subroutine calls (`call` / `let` / `add_var` / `return`)**: `sub_serve_cup(bonus_egp)` with `preserve_stage: true`.
- **Crafting recipe (`recipe`)**: `brew_plain_coffee` in `catalogs/sim.json`, executed via `std.craft` (`CraftCompleted`).
- **Clue discovery (`clue`)**: `clue_table_four_note` in `catalogs/world.json`, discovered via `std.discover_clue` (`ClueDiscovered`).
- **Interpolated dialogue (`say` `args`)**: `{player}`, `{count}`, and `{cups}` bound to live `GameState` variables with full Arabic (`ar`, default) and English (`en`) parity.
- **Voice cues & export (`voice` / `voice-export`)**: 3 voiced lines (`vo_hosny_open`, `vo_saber_market`, `vo_hosny_brew`) and 1 unvoiced line (`n_clue_say`).
- **Binary bundle & indexed asset archive (`.vnbundle` / `.vnpak`)**: deterministic `compile --bundle` and `pack --archive`.
- **Deterministic playthrough (`playthrough.json`)**: 17-step script verifying menu branch, host built-in, trigger, travel, shop buys, achievement, crafting, clue discovery, subroutine call/return, quest advance, outfit/pose, save/undo/redo/load, and pinned final `state_hash` (`0xf08197584eda9d7c`).

Asset files are lightweight placeholders until final art/audio assets are dropped in.

## Run from the repo root

```sh
cargo run -p vn-tools -- validate examples/last-night-cafe-slice
cargo run -p vn-tools -- compile examples/last-night-cafe-slice --out target/slice-report.json --bundle target/slice.vnbundle --json
cargo run -p vn-tools -- pack examples/last-night-cafe-slice --out target/slice-manifest.json --archive target/slice.vnpak --json
cargo run -p vn-tools -- voice-export examples/last-night-cafe-slice --out target/slice-voice-ar.csv
cargo run -p vn-tools -- voice-export examples/last-night-cafe-slice --locale en --out target/slice-voice-en.csv
cargo run -p vn-tools -- play examples/last-night-cafe-slice --script examples/last-night-cafe-slice/playthrough.json --json
```
