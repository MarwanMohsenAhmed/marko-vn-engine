# Neon brief — Library 1: vn-core (Marko VN Engine)

You are Neon, building one library of a visual-novel / management-simulation
engine, library by library. This brief is self-contained; you have no memory
of earlier chats. First argue with this guide: if part of it is wrong, say so
in your report and implement the corrected version, flagging every deviation.
If you find a fundamental blocker, stop and report instead of building the
wrong thing.

## Context

- Deterministic simulation: same inputs + same seed must produce the same
  state hash on Android and Windows, headless included.
- Weak Android target: Android 10 / API 29, 3 GB RAM, OpenGL ES 3.0.
- No general event bus anywhere in this engine. vn-core must not grow one.
- Later libraries (vn-state, vn-story, vn-save, ...) will build on this
  crate. Its API stability matters more than feature count.
- Money and counts in the game layer are integers (minor units); floats
  exist for ratios/multipliers only.

## Deliverable

A single Rust crate named `vn-core` (edition 2021), **std-only, zero
external dependencies**, with:

- `src/lib.rs` re-exporting the public API, documented with `///` comments.
- Modules: `value`, `id`, `rng`, `clock`, `expr`, `error`.
- Extensive tests (unit tests in modules are fine).
- `REPORT.md`: your argument against the guide, every deviation and why,
  exact test count and commands run, and what is deliberately not covered.
- Return as a zip. **Delete `target/` before zipping.** Do not include any
  build artifacts.
- No Arabic text inside code identifiers or string literals; English only
  (Arabic allowed in comments, but prefer English).
- Must pass: `cargo test`, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`.

## Spec

### error
One `Error` enum + `pub type Result<T>`. Implements `Display` and
`std::error::Error`. Variants at least: parse error with byte span,
unknown variable, type mismatch, division by zero, integer overflow,
non-finite float, limit exceeded. No panics on user/content input anywhere
in the crate.

### value
`Value`: `Null`, `Bool(bool)`, `Int(i64)`, `Float(f64)`, `Str(String)`.
- Construction of `Float` rejects NaN/infinity (fallible constructor or
  normalization — argue your choice).
- Strict typing: conditions accept only `Bool`; no implicit truthiness,
  no implicit string/number coercion.
- Equality: `Int(2) == Float(2.0)` — decide, document, test. (Guide leans:
  numeric equality across Int/Float is true; ordering likewise.)
- A deterministic hash function for state hashing later: same value, same
  u64 on every platform. Float hashing must be bit-based with -0.0
  normalized. Do not use `std`'s randomized hasher for this.

### id
`Id(u32)` newtype + `Interner`.
- `Id(0)` is invalid/reserved; interning starts at 1.
- IDs are assigned in insertion order, deterministically. Hash-map
  randomization must never affect assigned IDs.
- `intern(&str) -> Id`, `resolve(Id) -> Option<&str>`, `len`, `is_empty`.
- Interner must be reconstructable from an ordered list of strings
  (save files will store the table), reproducing identical IDs.

### rng
Deterministic seeded RNG. Guide suggests SplitMix64 seed expansion feeding
xoshiro256** — argue if you prefer PCG or another well-tested generator.
- `Rng::from_seed(u64)`, `next_u64()`, state save/restore as plain integers
  (exact continuation after restore).
- `next_range(min, max)` inclusive/exclusive — document; unbiased
  (rejection sampling, not bare modulo); empty/invalid range is an error,
  not a panic.
- `next_bool()` and a probability helper in permille (integer, no float).
- Known-answer test vectors pinned in tests so a future refactor cannot
  silently change the stream (that would break replays/saves).

### clock
Logical game clock, no wall-clock access.
- Stores total elapsed minutes as `u64` (argue if you want ticks + minutes).
- `advance(minutes)`, `day()` (1-based), `minute_of_day()`, `hour()`,
  `minute()`, checked arithmetic (overflow is an error).
- Plain-integer save/restore.

### expr
Tiny pure expression language for story conditions and management formulas.
Compiled at content-build time to an AST; evaluated many times.
- Literals: integers, floats, `true`, `false`, `null`, strings
  (double-quoted, minimal escapes).
- Operators by precedence: `||`, `&&`, `== != < <= > >=`, `+ -`, `* / %`,
  unary `!` and `-`, parentheses.
- Variables: identifiers resolved through the `Interner` at parse time to
  `Id`s; evaluation reads them via a lookup trait the caller implements
  (`fn get(&self, id: Id) -> Option<&Value>` or argue a better shape).
  Unknown variable at eval time is an error, never silently Null.
- Whitelisted pure functions only: `min`, `max`, `clamp`, `abs`.
  No loops, no assignment, no side effects, no other calls.
- Short-circuit `&&` / `||` (an unknown variable on the un-taken side must
  not error).
- Checked integer arithmetic: overflow and division by zero are errors.
  Integer division semantics documented and tested for negatives.
  Float results that become non-finite are errors.
- String operations: equality/inequality only (no concatenation — argue if
  you disagree).
- Safety limits: max source length, max AST nodes, max nesting depth —
  exceeding them is a parse error with span, never a stack overflow.
- Parse errors carry byte span + human-readable message (content authors
  will read these; file/line is added by the caller).
- The AST must be inspectable enough for a validator to list every variable
  `Id` an expression reads (static checking of content before launch).

## Out of scope — do not build

Event bus, serialization formats (serde etc.), async, threads, file I/O,
logging, string formatting/interpolation (vn-i18n owns that), named effects
(vn-runtime owns those), dates/calendars beyond the logical clock.

## Acceptance

- All commands above green; report exact test count.
- Determinism tests: RNG vectors, interner rebuild identity, value hash
  stability, expression eval identical across repeated runs.
- Hostile-input tests: deeply nested parens, huge literal, division by
  zero, overflow, unknown variable, unterminated string — all errors, no
  panics, no hangs.
