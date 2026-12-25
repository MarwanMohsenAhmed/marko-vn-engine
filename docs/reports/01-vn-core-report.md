# vn-core — Implementation Report

## 1. Argument Against the Guide

The brief is well-scoped and gets the core architecture right (std-only, zero dependencies, no event bus, integer money/counts, strict typing, no transcendentals). However, several points in the spec contain subtle traps or contradictions that would compromise type safety, determinism, or save-file integrity if implemented literally:

1. **Public `Value::Float(f64)` defeats the NaN/infinity invariant.**
   The guide specifies `Value::Float(f64)` while also requiring that `Float` construction rejects `NaN`/`±Inf` and normalizes `-0.0`. If the enum variant holds a raw `f64`, any downstream crate can write `Value::Float(f64::NAN)` or `Value::Float(-0.0)` directly, bypassing the constructor and breaking `Eq` and state hashing.
   - **Fix**: Wrapped the payload in `FiniteF64(f64)` with a private field and fallible constructor `FiniteF64::new(f64) -> Result<FiniteF64>` (plus convenience `Value::float(f64) -> Result<Value>`). `FiniteF64` rejects `NaN`/`±Inf` with `Error::NonFiniteFloat` and canonicalizes `-0.0` to `+0.0`. `Value` therefore implements `Eq` honestly and cannot hold non-finite floats in safe Rust.

2. **Cross-type `Int(2) == Float(2.0)` on Rust `PartialEq` conflicts with type-tagged state identity and risks lossy `i64 as f64` transitivity bugs.**
   The guide leans toward `Int(2) == Float(2.0)` being true, while also stating that money/counts are integers and floats are ratios/multipliers, and requiring deterministic state hashing.
   - Making Rust's `PartialEq` equate `Int(2)` and `Float(2.0)` would mask type-drift bugs in `vn-state` and `vn-save` (e.g., `assert_eq!(loaded, saved)` passing even if an `Int` silently became a `Float`), and would conflict with type-tagged state hashing (`state_hash(Int(2)) != state_hash(Float(2.0))`).
   - Additionally, a naive `i64 as f64` comparison breaks transitivity above `2^53` (`Int(2^53 + 1)` would compare equal to `Float(2^53)`).
   - **Fix**: Rust's `PartialEq`/`Eq` on `Value` is **strict** (variant-exact, matching `Value::state_hash`). Expression-language `==`, `!=`, `<`, `<=`, `>`, `>=` use `Value::expr_eq` and `Value::expr_cmp`, which implement **exact mathematical** `Int`/`Float` equality and ordering without lossy `i64 as f64` casts (`Int(2) == Float(2.0)` is `true`; `Int(9007199254740993) == Float(9007199254740992.0)` is `false`).

3. **Flat operator precedence tier `== != < <= > >=` breaks natural boolean comparisons.**
   The guide groups `== != < <= > >=` in one precedence tier. In a single left-associative tier, `true == 1 < 2` parses as `(true == 1) < 2`, failing with a type mismatch.
   - **Fix**: Split into two standard tiers (matching Rust/C/JS/Java): `< <= > >=` binds tighter than `== !=`, so both `1 < 2 == true` and `true == 1 < 2` evaluate cleanly to `true`.

4. **`LimitExceeded` vs. `Parse` error tension on safety limits.**
   The `error` spec lists `LimitExceeded` as a distinct variant, whereas the `expr` spec says exceeding source length / AST nodes / nesting depth is "a parse error with span".
   - **Fix**: `Error::LimitExceeded` carries `kind: LimitKind`, `limit: usize`, and `span: Option<Span>`. Parse-time safety limits return `Error::LimitExceeded { span: Some(span), .. }`, preserving both the byte span for authors and a distinct error variant for programmatic handling.

5. **Hidden panic/degeneracy traps not mentioned in the guide.**
   - **`xoshiro256**` all-zero state**: Restoring `[0, 0, 0, 0]` from a corrupted save puts `xoshiro256**` into a permanent zero fixed point. `Rng::from_state` rejects `[0, 0, 0, 0]` with `Error::InvalidArgument`.
   - **Duplicate entries on `Interner` rebuild**: Silently deduplicating a corrupted save table would shift all subsequent IDs. `Interner::from_entries` rejects duplicates with `Error::InvalidArgument`.
   - **`i64::MIN` literal (`-9223372036854775808`)**: Parsing `9223372036854775808` as positive `i64` before applying unary `-` overflows `i64::MAX`, making `i64::MIN` unrepresentable. The parser folds `-9223372036854775808` directly to `Value::Int(i64::MIN)` while runtime `-(-9223372036854775808)` and `abs(-9223372036854775808)` still return `Error::IntegerOverflow`.
   - **`clamp(x, lo, hi)` when `lo > hi`**: Rust's `Ord::clamp` panics. Our `clamp` validates `lo <= hi` and returns `Error::InvalidArgument`.
   - **Recursive AST evaluation & `Drop`**: Even with bounded nesting depth, a 1,000-term chain (`1 + 1 + ...`) in a recursive `Box<Expr>` AST recurses 1,000 stack frames during `eval` and `Drop`. Storing the AST in a flat `Vec<Node>` arena and evaluating with an explicit iterative stack eliminates call-stack recursion in both `eval` and `Drop`, and reduces heap fragmentation on 3 GB Android devices.
   - **32-bit vs. 64-bit `usize` in state hashing**: Hashing string lengths with `usize::to_ne_bytes()` would diverge between 32-bit Android (`armeabi-v7a`) and 64-bit Windows. `StateHasher::write_str` always encodes length as `u64::to_le_bytes()`.

---

## 2. Summary of Deviations from the Guide

| Area | Guide | Implemented Deviation | Reason |
| --- | --- | --- | --- |
| `value` | `Value::Float(f64)` | `Value::Float(FiniteF64)` + `Value::float(f64) -> Result<Value>` | Makes `NaN`/`±Inf`/`-0.0` unrepresentable in safe Rust and enables `Eq`. |
| `value` | Guide leans toward `Int(2) == Float(2.0)` on `Value` | Strict `PartialEq`/`Eq` on `Value`; exact cross-type `Value::expr_eq` / `Value::expr_cmp` for expressions | Preserves state-type identity and hash consistency in Rust while giving exact mathematical equality/ordering in expressions. |
| `expr` | Single precedence tier `== != < <= > >=` | Two tiers: `< <= > >=` higher than `== !=` | Standard precedence; allows `true == a < b`. |
| `error` / `expr` | Parse limits described as parse error with span while `LimitExceeded` is a separate variant | `Error::LimitExceeded { kind, limit, span: Option<Span> }` | Preserves byte spans while keeping limit violations programmatically distinct from syntax errors. |
| `error` | Minimum 7 error variants | Added `Error::InvalidArgument { message }` | Cleanly covers invalid RNG ranges, `permille > 1000`, all-zero RNG state, duplicate interner tables, invalid clock day/hour/minute, and `clamp` with `lo > hi`. |
| `id` | `intern(&str) -> Id` | Added `try_intern(&str) -> Result<Id>`, `get(&str) -> Option<Id>`, `from_entries`, `entries()`, `iter()`, backed by `Arc<str>` | Avoids duplicating string allocations on 3 GB Android, supports read-only lookup, and rejects duplicate save-table entries. |
| `rng` | `next_range(min, max)` | `next_range(min, max)` is half-open `[min, max)` plus `next_range_inclusive(min, max)` for `[min, max]` | Matches Rust indexing conventions while also supporting inclusive dice rolls without overflow on `i64::MIN..=i64::MAX`. |

---

## 3. Decisions on Open Guide Choices

- **RNG algorithm**: Kept **`SplitMix64` + `xoshiro256**`**. It requires only 64-bit bitwise/multiply operations (no 128-bit multiply overhead on 32-bit ARM), has a 256-bit state (`[u64; 4]`) with period $2^{256} - 1$, passes BigCrush/PractRand, and serializes cleanly as 4 `u64`s. Known-answer vectors for seeds `0` and `42` are independently verified against the reference algorithm and pinned in tests.
- **Clock representation**: Kept **total elapsed minutes as `u64`**. Covers ~35 billion in-game years with zero unit-conversion ambiguity; sub-minute presentation/frame timing belongs in the render loop, not the deterministic simulation clock. Added `Clock::from_day_time(day, hour, minute)` with checked arithmetic.
- **Variable lookup trait**: Kept `pub trait VarLookup { fn get(&self, id: Id) -> Option<&Value>; }` (with blanket impl for `&T`, `HashMap<Id, Value>`, and `BTreeMap<Id, Value>`). Zero-copy borrowing avoids per-lookup allocations in hot loops on Android; if a future crate needs virtual/computed variables, a `Cow<'_, Value>` adapter can be layered without complicating the common table-backed case.
- **String concatenation**: **Not supported** (equality/inequality only). Prevents unbounded string-allocation DoS in expressions and respects the architectural boundary where `vn-i18n` owns text formatting/interpolation.
- **Integer division/remainder**: Truncates toward zero (Rust `checked_div` / `checked_rem`), satisfying `(a / b) * b + (a % b) == a`. Documented and tested for all sign combinations (`-7 / 2 == -3`, `-7 % 2 == -1`, `7 / -2 == -3`, `7 % -2 == 1`, `-7 / -2 == 3`, `-7 % -2 == -1`).
- **Float determinism boundary**: Only IEEE 754 basic arithmetic (`+ - * / %`), comparisons, and `min`/`max`/`clamp`/`abs` are supported. Transcendentals (`sin`, `pow`, `exp`, `log`) must never be added via platform `libm` because glibc/MSVC/Bionic differ in ULP rounding.

---

## 4. Verification Commands & Exact Test Counts

Commands run (all exited with status `0`):

```bash
cargo fmt
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Exact test counts from `cargo test`:
- **Unit tests (`src/lib.rs`)**: `24 passed; 0 failed; 0 ignored`
- **Integration tests (`tests/determinism_and_hostile.rs`)**: `8 passed; 0 failed; 0 ignored`
- **Doc-tests**: `0 passed; 0 failed; 0 ignored`
- **Total**: **32 passed, 0 failed, 0 ignored**

Toolchain used: `rustc 1.100.1`, `cargo 1.100.1`, `clippy 0.1.100`, `rustfmt 1.11.0-stable`. `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` are enabled crate-wide with zero warnings.

---

## 5. Deliberately Not Covered (Out of Scope)

- Event bus or pub/sub messaging.
- Serialization formats (`serde`, JSON, binary codecs) — plain Rust primitives (`[u64; 4]`, `u64`, ordered `&str` slices) are exposed for `vn-save`.
- Async runtimes, threads, file I/O, or logging.
- String formatting, interpolation, or localization (`vn-i18n`).
- Named effects, mutations, loops, or assignment (`vn-runtime`).
- Calendars, months, weekdays, or wall-clock time beyond the logical elapsed-minute clock.
