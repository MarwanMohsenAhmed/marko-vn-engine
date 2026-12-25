# `vn-sim` — Engineering Report (Library 7)

`vn-sim` is the deterministic, headless economy simulation sub-engine for the Marko VN Engine. It provides immutable, validated economy catalogs (`SimCatalog`) and atomic live-state operations over `vn_state::GameState` for currencies, inventory counts, shops, multi-line buy/sell carts, atomic reward grants, deterministic weighted loot tables, and daily shop restocks.

---

## 1. Central Architectural Decisions Argued Against the Brief

### 1.1 Dependency Graph: `vn-sim` on `vn-core` + `vn-state` Only
**Decision:** Agree with the brief — `vn-sim` depends **only** on `vn-core`, `vn-state`, and `std` (not `vn-actor` or `vn-world`), matching `vn-world`'s precedent.

**Trade-off Analysis:**
- **Why this is right:** Currency, item, shop, and loot table IDs are opaque `vn_core::Id` handles. Shop unlock conditions are compiled `vn_core::Expr` trees evaluated against `GameState` (which implements `VarLookup`), so a shop entry can already gate on actor affection, quest stages, or world flags without `vn-sim` importing `vn-actor` or `vn-world`. Keeping `vn-sim` decoupled avoids diamond-dependency friction and keeps Android incremental build times and binary size minimal.
- **What the brief understates:** Because `vn-sim` cannot inspect `ActorCatalog` or `WorldCatalog`, two invariants cannot be enforced inside `vn-sim`:
  1. Cross-catalog `GameState` variable disjointness (e.g., an item `count_var` colliding with an actor `stat_var` or quest `stage_var`).
  2. Verification that every variable in `condition_vars()` actually exists in some catalog or game script.
- **Mitigation:** `SimCatalog` exposes sorted, deduplicated `owned_vars()`, `condition_vars()`, and `referenced_vars()` slices (identical to `vn-world`), enabling `vn-tools` / `vn-runtime` to assert global variable disjointness in $O(V \log V)$ at content-link time.

### 1.2 One Count Variable per Item, One Balance Variable per Currency
**Decision:** Agree with the brief for v1 — every currency owns one `Value::Int` balance variable and every item owns one `Value::Int` count variable in `GameState`.

**Trade-off Analysis:**
- **Strengths:** Zero changes to `GameStateSnapshot` or save formats; atomic `vn-state::Rollback` and bit-exact `state_hash()` work automatically; `vn-core::Expr` conditions (`coins >= 100 && potion_count > 0`) work natively without custom host functions; lookup is $O(\log V)$.
- **Costs & Limitations:**
  - *State footprint:* `initialize` populates all catalog-owned variables upfront even for zero-count items. At `MAX_ITEMS = 1024`, this is ~25 KB in `BTreeMap<Id, Value>` (~10 comparisons per lookup), which is negligible even on low-RAM Android devices.
  - *Unique item instances:* Items with per-instance state (durability, enchantments, serial numbers, custom names) cannot be modeled by a scalar integer count. We agree with deferring unique instances to a dedicated future extension rather than burdening every consumable and key item with heap-allocated stack vectors in v1.
  - *Crafting recipes:* While a recipe resembles a multi-line `transact`, crafting typically consumes multiple items without a shop or currency and may produce multiple outputs. Deferring crafting avoids shoehorning recipe books into `ShopDef`.

---

## 2. Deviations from the Brief (Argued & Pinned)

| # | Brief Proposal | Implemented Design | Rationale |
|---|----------------|--------------------|-----------|
| 1 | `LootEntry { item: Option<Id>, currency: Option<Id>, min_qty: u32, max_qty: u32, weight: u32 }` | `LootReward::Item { item, min_qty: u32, max_qty: u32 }` \| `LootReward::Currency { currency, min_qty: i64, max_qty: i64 }` inside `LootEntry { reward, weight }` | Makes `(None, None)` and `(Some, Some)` unrepresentable at compile time and gives currency rewards full `i64` quantity range instead of truncating to `u32`. |
| 2 | Clamp-and-report on `add_currency` (mirroring `vn-actor` stats) vs reject | **Strict lossless reject** on all upper bounds (`CurrencyCapExceeded` / `InventoryFull`) across `add_currency`, `add_item`, `transact`, `grant`, and `roll_loot` | Stats (mood, affection) are bounded scales where saturation is expected gameplay. Currencies and items are conserved economic quantities: silent truncation destroys earned value and contradicts `roll_loot`'s pre-flight-before-RNG guarantee. |
| 3 | `price(state, shop, item)` / `sell_price(state, shop, item)` taking `state` | Pure `price(&self, shop, item)` and `sell_price(&self, shop, item)` without `state`, plus `shop_entries(&self, state, shop) -> Result<Vec<EvaluatedShopEntry>, SimError>` | Price lookup and unlock buyability are distinct queries (shop UIs display prices on locked entries). Dropping unused `state` makes price queries pure; `shop_entries` mirrors `vn-world::exits_from` for live UI rendering. |
| 4 | Single signed `add_currency(delta: i64)` vs split ops | Separate `add_currency(state, currency, amount: i64)` and `remove_currency(state, currency, amount: i64)` requiring `amount >= 0` | Prevents sign-flip and `i64::MIN` negation hazards at call sites, mirrors `add_item`/`remove_item`, and separates `CurrencyCapExceeded` from `InsufficientFunds`. |
| 5 | Empty loot table: decide reject vs valid no-op | **Rejected at build time** (`CatalogError::EmptyLootTable`) | An empty loot table can never return a `LootOutcome` and is always an authoring error. |
| 6 | Loot entry ordering | Canonicalized by `(reward_kind, target_id, min_qty, max_qty, weight)` at catalog build time | Guarantees `SimCatalog::content_hash()` is 100% insertion-order invariant and prevents JSON/TOML key-reordering from shifting cumulative weight buckets. |
| 7 | `max_balance` lower cap vs `i64::MAX` | Full `0..=i64::MAX` permitted; all intermediate arithmetic performed in `i128` | `i64::MAX * u32::MAX < 2^95 < i128::MAX`, so `i128` intermediates eliminate overflow without imposing an artificial ceiling that breaks high-number management/idle VNs. |

---

## 3. Money & Item Cap Policies, Prices, and Rounding

- **Lower bound (0):** Removing currency below `0` returns `SimError::InsufficientFunds { currency, available, requested }` (using `i128` so large `qty * price` totals never overflow). Removing items below `0` returns `SimError::InsufficientItems { item, available, requested }`. State is never modified.
- **Upper bound (`max_balance`, `max_stack`):** Adding currency above `max_balance` returns `SimError::CurrencyCapExceeded { currency, current, max_balance, attempted }`. Adding items above `max_stack` returns `SimError::InventoryFull { item, current, max_stack, requested }`. State is never modified.
- **Zero-quantity policy:**
  - `add_currency(..., 0)`, `remove_currency(..., 0)`, `add_item(..., 0)`, `remove_item(..., 0)` are **validated no-ops** (existence, initialization, and corruption are still checked).
  - `TradeLine { qty: 0 }` (in `buy`/`sell`/`transact`) and `Grant` with `0` amount/qty are **rejected** with `SimError::ZeroQuantity`.
  - Negative `amount` on `add_currency`/`remove_currency`/`Grant::Currency` is **rejected** with `SimError::InvalidAmount`.
- **Free items (`price == 0`):** Permitted on both `ItemDef.base_price` and `ShopEntry.price_override` to support daily free samples/gifts gated by `Stock::Limited`. Negative prices are rejected at catalog build time.
- **Sell price rounding:** Exact integer floor in `i128`:
  $$\text{sell\_price} = \left\lfloor \frac{\text{effective\_price} \times \text{sell\_permille}}{1000} \right\rfloor$$
  Minimum sell price is `0` (no forced floor of `1`), preserving monotonicity and honoring `sell_permille == 0` and free items. Pinned test cases: `(1, 500) -> 0`, `(3, 500) -> 1`, `(100, 333) -> 33`, `(999, 500) -> 499`, `(i64::MAX, 500) -> i64::MAX / 2`.

---

## 4. Cart Netting Semantics (`transact`)

- **All-or-nothing:** Every line, unlock condition, stock level, inventory capacity, and final currency bound is validated in pre-flight before any `GameState` variable is written. On any error, `state_hash()` is bit-identical.
- **Entry-gated selling:** A shop only buys items listed in its `entries` whose unlock `condition` evaluates to `true`. Selling does **not** increment `Stock::Limited` (preventing stock cap bypasses or restock exploits).
- **Trade-in netting:** All sale proceeds credit before purchase debits are checked:
  $$\text{net\_currency\_delta} = \sum \text{sell\_totals} - \sum \text{buy\_totals} \quad (\text{in } \texttt{i128})$$
  If `balance_before + net_currency_delta < 0`, returns `InsufficientFunds { available: balance_before + total_sells, requested: total_buys }`. If `> max_balance`, returns `CurrencyCapExceeded`.
- **Duplicate items in cart:** Rejected with `SimError::DuplicateTradeItem` (whether `Buy+Buy`, `Sell+Sell`, or `Buy+Sell`). Empty carts are rejected with `SimError::EmptyTransaction`.

---

## 5. Deterministic Loot RNG Algorithm & Pinned Vectors

`roll_loot(state, table)` uses `GameState`'s `vn_core::Rng` (`SplitMix64` + `xoshiro256**`) exclusively:

1. **Worst-case pre-flight (before touching RNG):** For every entry in `table.entries`, validate the target variable in `state` and check `current + max_qty <= cap`. If any entry fails, return a typed `SimError` with both `state_hash()` and `rng().state()` **bit-identical**.
2. **Draw 1 (entry selection):** `roll = rng.next_range(0, total_weight)` (half-open `[0, total_weight)`). Walk canonicalized `table.entries`, accumulating `acc += weight`; select the first entry with `roll < acc`.
3. **Draw 2 (quantity selection):** `qty = rng.next_range_inclusive(min_qty, max_qty)`. **Always consumed even when `min_qty == max_qty`** so every `roll_loot` consumes a constant 2-draw structure; editing an entry's quantity range from `1..=1` to `1..=3` does not shift downstream RNG alignment.
4. **Infallible apply:** Credit the rolled item or currency and return `LootOutcome`.

### Pinned Test Vectors (`LOOT_CHEST`: canonical entries `[0] Item(10, 1..=3) w=70`, `[1] Item(12, 1..=1) w=10`, `[2] Currency(1, 10..=50) w=20`)

| Seed | Roll # | `entry_index` | Award | Post-Roll `Rng::state()` |
|------|--------|---------------|-------|--------------------------|
| `42` | 1 | `0` | `Item(10)` qty `1` (`2 -> 3`) | `[0x9d1c68b67d1ceb43, 0x23acb714c3a78d01, 0x9d431c524cad8dc5, 0x72e82a070b0b9ddb]` |
| `42` | 2 | `0` | `Item(10)` qty `3` (`3 -> 6`) | `[0x6db07c7dd404690b, 0x81ddc5fe6c157698, 0x25cfe223490d9d1f, 0x9252543d113b0c36]` |
| `42` | 3 | `1` | `Item(12)` qty `1` (`0 -> 1`) | `[0x78c8746faa0efe8c, 0x741ef06a280f653d, 0x0afd49f3dc0be7b1, 0x9da520def33a2064]` |
| `0`  | 1 | `0` | `Item(10)` qty `3` (`2 -> 5`) | `[0x42ccf76e969d9edd, 0x267e53e3c2b94c43, 0x7a748df3423ca157, 0xb6ed46c3ef32a7ce]` |
| `1337` | 1,000 rolls (`70/20/10` table) | — | Exact hit counts `[701, 196, 103]` | Verified deterministic |

---

## 6. Capacity Caps Argued for Weak Android

| Constant | Cap | Weak-Android Rationale |
|----------|-----|------------------------|
| `MAX_CURRENCIES` | `64` | Management VNs rarely exceed 5–15 currencies; 64 gives ample headroom while keeping `initialize`/`validate_state` trivial. |
| `MAX_ITEMS` | `1_024` | 1,024 `BTreeMap<Id, Value>` entries occupy ~25 KB RAM and take $\le 10$ comparisons per lookup, keeping save snapshots and rollback clones fast on budget Android devices. |
| `MAX_SHOPS` | `256` | Covers large city-sim VNs with location-specific and seasonal vendors. |
| `MAX_ENTRIES_PER_SHOP` | `128` | Mobile shop UIs become unwieldy beyond ~50–100 items; caps `shop_entries`, `transact`, and `restock` scan time. |
| `MAX_LOOT_TABLES` | `512` | Covers encounters, chests, daily drops, and quest rewards without unbounded memory. |
| `MAX_ENTRIES_PER_LOOT_TABLE` | `64` | Bounds `roll_loot` worst-case pre-flight to at most 64 `GameState` reads and guarantees `total_weight <= 64 * u32::MAX < i64::MAX`. |

---

## 7. Verification Commands & Test Counts

All verification commands were run cleanly inside `vn-sim/` with zero warnings:

- `cargo fmt --check` — **clean** (exit code 0)
- `cargo clippy --all-targets -- -D warnings` — **clean** (exit code 0, `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`)
- `cargo test` — **20 passed, 0 failed, 0 ignored**:
  - Unit tests (`src/lib.rs` / `src/error.rs`): **2 passed** (`Display` and `std::error::Error::source()` coverage across all 31 `CatalogError` and 24 `SimError` cases)
  - Integration & hostile battery (`tests/acceptance_and_hostile.rs`): **18 passed** (empty catalog, duplicates/dangling refs, var collisions/invalid IDs, bounds/prices/loot shapes, all 6 capacity caps, `owned_vars`/`condition_vars`/`referenced_vars` split, `initialize` idempotence/non-overwrite/atomicity, currency/item bounds & `i64::MAX` extremes, sell rounding floor vectors, buy/sell/conditions/stock/free items, multi-line cart netting/atomicity/duplicates, `grant` atomicity & duplicate summing, loot pinned RNG vectors & constant stream draws, loot 1,000-roll distribution & failed-roll RNG-untouched proof, `restock` atomicity, `content_hash` insertion-order & whitespace invariance, hostile state battery & collect-all `validate_state`, and `GameStateSnapshot` + `Rollback` restore proof including RNG stream position)

---

## 8. Out of Scope / Not Covered

- Shop and inventory UI, localization/i18n string resolution, and icon media loading.
- Equipment slots, stat modifiers, and passive item effects (`vn-actor` / `vn-runtime`).
- Crafting recipes and item-to-item transmutation (deferred to a later extension).
- Unique/non-stackable item instances (durability, enchantments, serial numbers).
- Dynamic market/AI pricing, auctions, player-to-player trade, and taxes/fees beyond `sell_permille`.
- Definition serialization/deserialization (`vn-tools`), host-command dispatch (`vn-runtime`), cross-catalog variable disjointness checks (`vn-tools`/`vn-runtime`), and achievements (`vn-runtime` + `PersistentProfile`).
