# Last Night Café — Headless Integration Proof Slice

Minimal data-pack slice of the reference game (`docs/reference-game/`)
proving the nine-library main engine end to end through `vn-tools`:
validate, compile, pack, and a deterministic headless playthrough over a
real `vn-runtime` Engine (story menu branch, host built-in, trigger,
travel, shop buys, achievement, quest advance, outfit/pose, save/undo/
redo/load). Asset files are labeled placeholders until Flow generation;
Arabic is the default locale with English parity.

Run from the repo root:

```sh
cargo run -p vn-tools -- validate examples/last-night-cafe-slice
cargo run -p vn-tools -- compile examples/last-night-cafe-slice --json
cargo run -p vn-tools -- pack examples/last-night-cafe-slice --json
cargo run -p vn-tools -- play examples/last-night-cafe-slice --script examples/last-night-cafe-slice/playthrough.json --json
```
