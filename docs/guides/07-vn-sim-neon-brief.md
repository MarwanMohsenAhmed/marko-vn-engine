# Library 7 — `vn-sim` Neon Brief

You are building one library of a deterministic, headless visual-novel /
management game engine in Rust. Argue with this brief before implementing:
where a decision below is wrong, say so in REPORT.md and implement the
better design. Silence means agreement.

## Context you must respect

Already built and verified (zips attached: `vn-core.zip`, `vn-state.zip`,
`vn-actor.zip`, `vn-world.zip` — read their public APIs, do not modify
them):

- `vn-core`: `Value`, 1-based `Id`, `Interner`, deterministic `Rng`
  (SplitMix64 + xoshiro256**, `next_range` half-open), `Clock` elapsed
  minutes, pure `Expr` language with `VarLookup`, `StateHasher`, `Error`.
- `vn-state`: `GameState` (variables + Clock + Rng + scene/anchor,
  typed accessors, `state_hash()`), `PersistentProfile`, `Rollback`.
- `vn-actor` / `vn-world`: the established pattern — validated immutable
  catalog with insertion-order-invariant content hash; live state in
  `GameState` variables addressed by catalog-unique IDs; atomic
  pre-flight initialize; mutators require initialized state; typed
  errors; state unchanged on failure; collect-all `validate_state`;
  `owned_vars()` / `condition_vars()` / `referenced_vars()` split
  (world); caps as documented constants argued for weak Android.

Engine laws: deterministic (same inputs, same state hash, Android and
Windows), headless, no wall clock, plain `Send` data, `BTreeMap`/`Vec`
only, no `Rc`/`RefCell`, edition 2021, `#![forbid(unsafe_code)]`,
`#![warn(missing_docs)]`, typed errors, no panics on hostile
content/state, no silent correction; clamping only where specified and
reported. Dependencies downward only. Money math is integer-only — no
floats anywhere in prices, balances, or ratios (permille integers).

## What `vn-sim` is

The economy simulation layer: **currencies, inventory, shops, atomic
transactions, and deterministic loot**. Definitions are immutable
validated content; balances and item counts live in `GameState`
variables, so save/rollback/expressions (`coins >= 100`,
`item_potion_count > 0`) and hashing work with no new persistence.
Achievements are NOT here (runtime rules stored in profile). Equipment
stat effects are NOT here (actor/runtime). This crate answers *can the
player afford/hold this, and what exactly changes if they do it* — it
never draws a shop screen or writes item descriptions.

Central decisions to argue against:

1. **`vn-sim` depends only on `vn-core` + `vn-state`.** Item/currency/
   shop IDs are opaque to actor/world/story; runtime routes host
   commands (GiveItem, AddCoins, Buy) here. Cross-catalog variable
   disjointness is checked by runtime/tools holding all catalogs.
2. **One count variable per item, one balance variable per currency.**
   No inventory Vec-of-stacks structure: counts in variables inherit
   save/rollback/expressions/hash for free, lookup is O(log n), and
   stack-splitting is presentation. Argue if unique/non-stackable item
   instances (durability, enchantments, serial numbers) must exist in
   v1 — default position: they are a later extension with their own
   state design, not a reason to complicate every potion.

## Definitions (catalog)

`SimCatalog`: validated, immutable, deterministic domain-separated
`content_hash()`, insertion-order invariant (actor/world discipline).

- `CurrencyDef { id, name_key, balance_var, default_balance: i64,
  max_balance: i64 }` — balance always in `[0, max_balance]`;
  `0 <= default <= max`; max may be `i64::MAX` (argue a lower sane cap
  vs full range; intermediate math in i128 either way).
- `ItemDef { id, name_key, description_key: Option<Id>,
  icon_asset: Option<Id>, count_var, default_count: u32,
  max_stack: u32, base_price: Option<i64>, sell_permille: u32 }` —
  `base_price: None` = not purchasable/sellable by default (quest
  items); `sell_permille` 0..=1000 of effective price, floor, decide
  minimum sell price (0 allowed? 1 if price > 0?) document and test.
  `max_stack >= 1`, `default_count <= max_stack`.
- `ShopDef { id, name_key, currency: Id, entries: Vec<ShopEntry> }`,
  `ShopEntry { item: Id, price_override: Option<i64>,
  stock: Stock, condition: Option<Expr> }` where `Stock` is
  `Unlimited` or `Limited { stock_var: Id, default_stock: u32,
  max_stock: u32 }`. Effective price = override or item base price;
  entry with neither is a build error. Duplicate item entries in one
  shop: reject (buy addresses by item ID — world duplicate-exit
  precedent). Condition = unlock/visibility gate evaluated against
  state; errors propagate typed, never silently hidden/locked.
- `LootTableDef { id, entries: Vec<LootEntry> }`,
  `LootEntry { item: Option<Id>, currency: Option<Id>,
  min_qty: u32, max_qty: u32, weight: u32 }` — exactly one of
  item/currency per entry (build-validated), `weight >= 1`,
  `min <= max`, currency quantity is i64-range (decide qty type for
  currency entries vs item entries; document). Empty table: decide
  reject/valid-noop.

Catalog validation: no `Id::INVALID` anywhere; duplicate
currency/item/shop/loot IDs rejected; shop currency and entry items
exist; loot references exist; **every owned variable ID (balance, count,
stock vars) unique across the whole catalog**; price bounds
(`>= 0`; free items price 0 allowed? argue — a 0-price buy is a gift
mechanic, but also an authoring typo; decide, document, test);
caps as documented constants (currencies, items, shops, entries per
shop, loot tables, entries per table) argued for a management VN on
weak Android; hostile content rejected, never truncated. Empty catalog
valid degenerate (actor/world precedent).

## Live operations

Actor/world invariants: atomic pre-flight initialize (defaults only for
missing, validate existing, zero writes on error, idempotent healthy);
mutators require initialized variables; unknown IDs typed errors, state
unchanged; getters distinguish not-initialized / wrong-type / corruption
(negative balance, count above max_stack, stock above max are corruption
on read, never clamped silently).

- `balance(state, currency) -> i64`, `count(state, item) -> u32`,
  `stock(state, shop, item) -> Option<u32>` (None = unlimited).
- `add_currency(state, currency, delta: i64)` and
  `remove_currency(...)` or one signed op — decide API shape; checked
  i128 intermediate; result below 0 = `InsufficientFunds` typed error
  carrying balance and requested, state unchanged (never clamp money
  silently); above max = decide reject-vs-clamp-and-report (actor stat
  precedent clamps and reports; money creation/destruction asymmetry
  argues reject for remove, clamp-report for add — argue and pin).
  Outcome { before, after, clamped } if clamping exists.
- `add_item(state, item, qty: u32)` / `remove_item(...)`: above
  max_stack and below zero policies mirror currency reasoning;
  `InsufficientItems` / `InventoryFull` typed errors carrying counts.
  qty 0: decide no-op success vs invalid argument; document, test.
- `price(state, shop, item) -> Result<i64>` effective unit price now
  (condition checked? price query vs buyability are different questions
  — decide whether price() evaluates the unlock condition; document).
  `sell_price(state, shop, item)` from effective price and item
  sell_permille, integer floor, pinned rounding tests.
- `buy(state, shop, item, qty)` single-line and
  `transact(state, shop, lines: &[TradeLine])` multi-line cart where
  `TradeLine` is buy or sell of item+qty: **all-or-nothing**. Validate
  everything first — shop/entry existence, conditions, stock, funds
  (net of sells in same cart? decide: sells credit before buys debit
  within one transaction, or each line independent — argue; a trade-in
  cart is the realistic case), inventory capacity (net of sells),
  overflow — then apply infallibly. Duplicate lines for same item:
  merge or reject, decide and test. Outcome receipt: per-line unit
  price, qty, line total; net currency delta; balance before/after.
  Sell requires item sellable (base price or override present) and
  shop accepting it (entry exists? or any shop buys any sellable item
  at sell price — decide; entry-gated selling is stricter and matches
  buy addressing, argue).
- `grant(state, grants: &[Grant])` atomic bundle of currency/item
  additions (quest rewards): same validate-then-apply, capacity/funds
  policies consistent with add ops; receipt of what was granted.
- `roll_loot(state, table) -> Result<LootOutcome>`: deterministic via
  `GameState`'s `Rng` only. Exact algorithm specified and pinned by
  test vectors: total weight sum (checked), one `next_range` draw for
  entry selection, one draw for quantity in `[min, max]` inclusive
  (even when min == max? decide — consuming the draw keeps stream
  position independent of content edits to ranges; argue). Capacity/
  balance-cap pre-flight against worst-case grant BEFORE consuming RNG,
  so a failed roll leaves RNG stream and state untouched; after
  pre-flight, roll + apply is infallible. Outcome { entry index or ID,
  item/currency, qty }. Loot does not loop/multi-roll; runtime calls
  repeatedly.
- `restock(state, shop)` reset limited stock to defaults (runtime
  triggers call this on day change): atomic, outcome count of entries
  restocked; unlimited entries untouched.
- `validate_state(state)` collect-all deterministic report;
  `owned_vars()` / `condition_vars()` / `referenced_vars()`.

One `SimError` enum (+ catalog-build type if cleaner) carrying IDs and
amounts, wrapping `vn_core::Error` via `source()`, `Display` +
`std::error::Error`. No String errors. Every failure leaves state
bit-identical — tests must prove it via `state_hash()` before/after.

## Out of scope

Shop/inventory UI, i18n/media resolution, equipment effects and stat
modifiers (actor/runtime), crafting recipes (later extension; argue if
a recipe is just a transact variant that belongs now — default defer),
dynamic pricing AI/markets beyond condition gates and overrides,
auctions, player-to-player trade, taxes/fees beyond sell_permille,
unique item instances, definition serialization (`vn-tools`),
host-command registration (`vn-runtime`), achievements (runtime +
profile).

## Deliverable

Single crate zip `vn-sim.zip` without `target/` or `Cargo.lock`,
`REPORT.md` at crate root: deviations argued, dependency and
count-variable decisions, money/item cap policies (reject vs clamp per
direction), cart netting semantics, loot RNG algorithm with pinned
vectors, caps argued, exact verification commands and counts, what is
not covered. Delete `target/` before zipping.

Acceptance tests required: catalog validation battery (duplicates,
dangling references, variable collisions, invalid IDs, caps, price/
permille/stack bounds, loot entry shape); initialize
idempotence/non-overwrite/atomicity; currency/item add/remove bounds
including i64 extremes and max caps, insufficient errors carrying
amounts, state hash unchanged on every failure; buy/sell exact money
and stock/count deltas, locked condition, condition error, out of
stock, inventory full, sell rounding floor cases; multi-line cart
all-or-nothing (one bad line, zero changes), trade-in netting per
documented semantics, duplicate lines per documented policy; grant
bundle atomicity; loot determinism pinned vectors for fixed seeds,
weight distribution sanity over many rolls (deterministic count
assertions, not statistical flakiness), failed-roll RNG untouched
proof, qty range bounds; restock; content-hash insertion-order
invariance; hostile state battery typed errors no panics;
save/rollback proof: buy + loot visible in `state_hash()` and reverted
by snapshot/rollback restore including RNG stream position.

Bar: `cargo test` pass, `cargo clippy --all-targets -- -D warnings`
clean, `cargo fmt --check` clean.
