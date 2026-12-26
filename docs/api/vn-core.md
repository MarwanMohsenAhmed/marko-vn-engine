# `vn-core` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic core primitives and pure expression engine for the Marko VN Engine
- **Workspace dependencies:** None (`std`-only leaf crate)
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-core/src/lib.rs` | `vn-core` — Deterministic core primitives and pure expression engine for the Marko VN Engine. |
| `clock` | `crates/vn-core/src/clock.rs` | Logical, deterministic game clock with zero wall-clock access. |
| `error` | `crates/vn-core/src/error.rs` | Error types and source spans for `vn-core`. |
| `expr` | `crates/vn-core/src/expr.rs` | Pure, deterministic expression language for story conditions and management formulas. |
| `id` | `crates/vn-core/src/id.rs` | Deterministic string interning and compact `Id` handles. |
| `rng` | `crates/vn-core/src/rng.rs` | Deterministic seeded PRNG (`SplitMix64` seed expansion + `xoshiro256**`). |
| `value` | `crates/vn-core/src/value.rs` | Strictly typed runtime values, finite floats, exact numeric comparison, and platform-independent deterministic state hashing. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const MINUTES_PER_DAY: u64 = 1_440` | `clock` | Number of logical minutes in a single game day (`24 * 60`). |
| `pub const MINUTES_PER_HOUR: u64 = 60` | `clock` | Number of logical minutes in an hour. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `Clock` | `clock` | Logical simulation clock storing total elapsed minutes as `u64`. |
| `struct` | `Span` | `error` | A half-open byte range `[start, end)` within an expression source string. |
| `enum` | `LimitKind` | `error` | Identifies which safety limit was exceeded. |
| `enum` | `Error` | `error` | Unified error type for all fallible operations in `vn-core`. |
| `type` | `Result` | `error` | Crate-wide result alias using [`Error`]. |
| `struct` | `ParseLimits` | `expr` | Safety limits enforced while parsing an expression. |
| `trait` | `VarLookup` | `expr` | Variable lookup interface implemented by simulation state containers. |
| `struct` | `NodeId` | `expr` | Index of a [`Node`] inside an [`Expr`]'s flat AST arena. |
| `enum` | `UnaryOp` | `expr` | Unary operators supported by the expression language. |
| `enum` | `BinOp` | `expr` | Binary operators supported by the expression language. |
| `enum` | `BuiltinFn` | `expr` | Whitelisted pure built-in functions. |
| `enum` | `NodeKind` | `expr` | Payload of an AST [`Node`]. |
| `struct` | `Node` | `expr` | A single node in a compiled expression AST. |
| `struct` | `Expr` | `expr` | A compiled, immutable expression AST stored in a flat contiguous arena. |
| `struct` | `Id` | `id` | A compact, deterministic identifier assigned by an [`Interner`]. |
| `struct` | `Interner` | `id` | Deterministic string interner assigning sequential 1-based [`Id`]s. |
| `struct` | `Rng` | `rng` | Deterministic 256-bit pseudorandom number generator using `xoshiro256**` seeded via `SplitMix64`. |
| `struct` | `FiniteF64` | `value` | A finite IEEE 754 `f64` with `-0.0` canonicalized to `+0.0`. |
| `enum` | `Value` | `value` | Strictly typed value used across simulation state and expression evaluation. |
| `struct` | `StateHasher` | `value` | Deterministic, platform-independent 64-bit state hasher. |

## Trait Methods

### `trait VarLookup`

- `fn get(&self, id: Id) -> Option<&Value>` — Looks up the value bound to `id`.

## Type Methods

### `BuiltinFn`

- `pub const fn arity(self) -> Option<usize>` — Returns the exact argument count for fixed-arity built-ins, or `None` for variadic built-ins such as [`BuiltinFn::CountTrue`].
- `pub const fn min_arity(self) -> usize` — Returns the minimum number of arguments required by this built-in function.
- `pub const fn name(self) -> &'static str` — Returns the canonical function name in expression source.

### `Clock`

- `pub const fn new() -> Self` — Creates a clock starting at Day 1, 00:00 (`0` elapsed minutes).
- `pub const fn from_total_minutes(total_minutes: u64) -> Self` — Restores a clock from a saved total elapsed minute count.
- `pub fn from_day_time(day: u64, hour: u8, minute: u8) -> Result<Self>` — Constructs a clock from a 1-based `day`, `hour` (`0..=23`), and `minute` (`0..=59`).
- `pub const fn total_minutes(&self) -> u64` — Returns total elapsed minutes since Day 1, 00:00 (for save files).
- `pub fn advance(&mut self, minutes: u64) -> Result<()>` — Advances the clock by `minutes`, returning [`Error::IntegerOverflow`] on overflow.
- `pub const fn day(&self) -> u64` — Returns the 1-based day number (`1` at `0` elapsed minutes).
- `pub const fn minute_of_day(&self) -> u16` — Returns elapsed minutes within the current day (`0..=1439`).
- `pub const fn hour(&self) -> u8` — Returns the hour of the current day (`0..=23`).
- `pub const fn minute(&self) -> u8` — Returns the minute of the current hour (`0..=59`).

### `Expr`

- `pub fn parse(source: &str, interner: &mut Interner) -> Result<Self>` — Parses `source` using [`ParseLimits::default()`], interning any variable identifiers into `interner`.
- `pub fn parse_with_limits( source: &str, interner: &mut Interner, limits: ParseLimits, ) -> Result<Self>` — Parses `source` using explicit safety `limits`, interning any variable identifiers into `interner`.
- `pub fn nodes(&self) -> &[Node]` — Returns all AST nodes in arena order for static inspection and validation.
- `pub const fn root(&self) -> NodeId` — Returns the root [`NodeId`] of the compiled expression.
- `pub fn referenced_vars(&self) -> Vec<Id>` — Returns every distinct variable [`Id`] referenced by this expression, in deterministic order of first appearance.
- `pub fn referenced_symbols(&self) -> Vec<Id>` — Returns every distinct symbol literal [`Id`] (`@name`) referenced by this expression, in deterministic order of first appearance.
- `pub fn eval<V: VarLookup>(&self, vars: &V) -> Result<Value>` — Evaluates the expression against `vars` using an explicit iterative stack (never recurses on the native call stack).
- `pub fn eval_bool<V: VarLookup>(&self, vars: &V) -> Result<bool>` — Evaluates the expression as a strict boolean condition.

### `FiniteF64`

- `pub fn new(value: f64) -> Result<Self>` — Constructs a [`FiniteF64`], rejecting `NaN` and `±infinity` and normalizing `-0.0` to `+0.0`.
- `pub const fn get(self) -> f64` — Returns the underlying finite `f64` (never `NaN`, infinite, or `-0.0`).
- `pub const fn to_bits(self) -> u64` — Returns the canonical IEEE 754 little-endian bit representation.

### `Id`

- `pub const fn from_raw(raw: u32) -> Option<Self>` — Constructs a valid `Id` from a raw `u32`, returning `None` for `0`.
- `pub const fn raw(self) -> u32` — Returns the underlying `u32` representation (`0` for [`Id::INVALID`]).
- `pub const fn is_valid(self) -> bool` — Returns `true` if this identifier is non-zero.

### `Interner`

- `pub fn new() -> Self` — Creates an empty interner.
- `pub fn from_entries<I, S>(entries: I) -> Result<Self> where I: IntoIterator<Item = S>, S: AsRef<str>,` — Reconstructs an interner from an ordered sequence of strings, reproducing identical 1-based [`Id`]s (`index + 1`).
- `pub fn try_intern(&mut self, s: &str) -> Result<Id>` — Interns `s`, returning its existing [`Id`] if already present or assigning the next sequential 1-based [`Id`].
- `pub fn intern(&mut self, s: &str) -> Id` — Interns `s`, returning its [`Id`].
- `pub fn get(&self, s: &str) -> Option<Id>` — Looks up the [`Id`] for `s` without inserting it.
- `pub fn resolve(&self, id: Id) -> Option<&str>` — Resolves `id` back to its interned string slice, returning `None` for [`Id::INVALID`] or out-of-range IDs.
- `pub fn len(&self) -> usize` — Returns the number of interned strings.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no strings have been interned.
- `pub fn iter(&self) -> impl ExactSizeIterator<Item = (Id, &str)>` — Iterates over all interned strings in deterministic ID order (`Id(1)`, `Id(2)`, ...).
- `pub fn entries(&self) -> impl ExactSizeIterator<Item = &str>` — Returns the ordered list of interned strings suitable for save-file persistence.

### `Rng`

- `pub fn from_seed(seed: u64) -> Self` — Creates a new generator from a 64-bit seed expanded with `SplitMix64`.
- `pub const fn state(&self) -> [u64` — Returns the internal state as four plain `u64` integers for save files.
- `pub fn from_state(state: [u64` — Restores a generator from previously saved state integers.
- `pub fn next_u64(&mut self) -> u64` — Advances the generator and returns the next uniformly distributed `u64`.
- `pub fn next_range(&mut self, min: i64, max: i64) -> Result<i64>` — Returns an unbiased random `i64` in the **half-open** range `[min, max)`.
- `pub fn next_range_inclusive(&mut self, min: i64, max: i64) -> Result<i64>` — Returns an unbiased random `i64` in the **inclusive** range `[min, max]`.
- `pub fn next_bool(&mut self) -> bool` — Returns a uniformly distributed boolean (50/50), using the top bit of `next_u64()`.
- `pub fn chance_permille(&mut self, permille: u16) -> Result<bool>` — Integer-only probability roll in permille (`0..=1000`, where `1000` is 100.0%).

### `Span`

- `pub const fn new(start: usize, end: usize) -> Self` — Creates a new byte span `[start, end)`.
- `pub const fn point(pos: usize) -> Self` — Creates a zero-width span at `pos`.

### `StateHasher`

- `pub const fn new() -> Self` — Creates a new deterministic hasher with a fixed offset basis.
- `pub fn write_bytes(&mut self, bytes: &[u8])` — Feeds raw bytes into the hasher.
- `pub fn write_u8(&mut self, value: u8)` — Feeds a `u8` tag into the hasher.
- `pub fn write_u32(&mut self, value: u32)` — Feeds a `u32` in canonical little-endian byte order.
- `pub fn write_u64(&mut self, value: u64)` — Feeds a `u64` in canonical little-endian byte order.
- `pub fn write_i64(&mut self, value: i64)` — Feeds an `i64` in canonical little-endian byte order.
- `pub fn write_str(&mut self, s: &str)` — Feeds a length-prefixed UTF-8 string (`u64` LE length + bytes).
- `pub fn write_value(&mut self, value: &Value)` — Feeds a tagged [`Value`] into the hasher.
- `pub const fn finish(&self) -> u64` — Finalizes the hash with a SplitMix64 avalanche step.

### `Value`

- `pub fn float(value: f64) -> Result<Self>` — Constructs a [`Value::Float`], rejecting `NaN` and `±infinity` and normalizing `-0.0`.
- `pub fn id(value: Id) -> Result<Self>` — Constructs a [`Value::Id`], rejecting [`Id::INVALID`] (`0`).
- `pub const fn type_name(&self) -> &'static str` — Returns a static human-readable type name for error diagnostics.
- `pub const fn as_bool(&self) -> Option<bool>` — Returns the boolean if this value is [`Value::Bool`].
- `pub const fn as_int(&self) -> Option<i64>` — Returns the integer if this value is [`Value::Int`].
- `pub const fn as_float(&self) -> Option<f64>` — Returns the finite `f64` if this value is [`Value::Float`].
- `pub fn as_str(&self) -> Option<&str>` — Returns the string slice if this value is [`Value::Str`].
- `pub const fn as_id(&self) -> Option<Id>` — Returns the identifier if this value is [`Value::Id`].
- `pub fn expr_eq(&self, other: &Self) -> Result<bool>` — Expression-language equality (`==`).
- `pub fn expr_cmp(&self, other: &Self) -> Result<Ordering>` — Expression-language numeric ordering (`<`, `<=`, `>`, `>=`).
- `pub fn state_hash(&self) -> u64` — Computes a deterministic, platform-independent 64-bit hash of this value for simulation state hashing.
