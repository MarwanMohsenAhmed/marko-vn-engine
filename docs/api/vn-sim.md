# `vn-sim` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic currencies, inventory, shops, atomic transactions, and loot tables over GameState for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-sim/src/lib.rs` | `vn-sim` — Deterministic economy simulation sub-engine for the Marko VN Engine. |
| `catalog` | `crates/vn-sim/src/catalog.rs` | Immutable, validated economy content definitions and [`SimCatalog`]. |
| `error` | `crates/vn-sim/src/error.rs` | Typed build-time ([`CatalogError`]) and runtime ([`SimError`]) errors. |
| `ops` | `crates/vn-sim/src/ops.rs` | Live-state economy operations over [`vn_state::GameState`]. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const MAX_CURRENCIES: usize = 64` | `catalog` | Maximum number of currencies permitted in a single [`SimCatalog`]. |
| `pub const MAX_ITEMS: usize = 1_024` | `catalog` | Maximum number of items permitted in a single [`SimCatalog`]. |
| `pub const MAX_SHOPS: usize = 256` | `catalog` | Maximum number of shops permitted in a single [`SimCatalog`]. |
| `pub const MAX_ENTRIES_PER_SHOP: usize = 128` | `catalog` | Maximum number of item entries permitted in a single [`ShopDef`]. |
| `pub const MAX_LOOT_TABLES: usize = 512` | `catalog` | Maximum number of loot tables permitted in a single [`SimCatalog`]. |
| `pub const MAX_ENTRIES_PER_LOOT_TABLE: usize = 64` | `catalog` | Maximum number of entries permitted in a single [`LootTableDef`]. |
| `pub const MAX_RECIPES: usize = 512` | `catalog` | Maximum number of crafting recipes permitted in a single [`SimCatalog`]. |
| `pub const MAX_RECIPE_INPUTS: usize = 32` | `catalog` | Maximum number of item inputs permitted on a single [`RecipeDef`]. |
| `pub const MAX_RECIPE_CURRENCY_COSTS: usize = 16` | `catalog` | Maximum number of currency costs permitted on a single [`RecipeDef`]. |
| `pub const MAX_RECIPE_OUTPUTS: usize = 32` | `catalog` | Maximum number of item outputs permitted on a single [`RecipeDef`]. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `CurrencyDef` | `catalog` | An immutable currency definition backed by a `GameState` integer variable. |
| `struct` | `ItemDef` | `catalog` | An immutable item definition backed by a `GameState` integer count variable. |
| `enum` | `Stock` | `catalog` | Stock tracking mode for a [`ShopEntry`]. |
| `struct` | `ShopEntry` | `catalog` | A single item listing inside a [`ShopDef`]. |
| `struct` | `ShopDef` | `catalog` | An immutable shop definition trading items in a single catalog currency. |
| `enum` | `LootReward` | `catalog` | Typed reward payload for a [`LootEntry`], making invalid item/currency combinations unrepresentable. |
| `struct` | `LootEntry` | `catalog` | A weighted entry inside a [`LootTableDef`]. |
| `struct` | `LootTableDef` | `catalog` | An immutable weighted loot table definition. |
| `struct` | `RecipeItem` | `catalog` | An item quantity entry used as a crafting recipe input or output. |
| `struct` | `RecipeCurrencyCost` | `catalog` | A currency cost entry for a crafting recipe. |
| `struct` | `RecipeDef` | `catalog` | An immutable crafting recipe definition. |
| `struct` | `SimCatalogBuilder` | `catalog` | Fluent builder for constructing a validated [`SimCatalog`]. |
| `struct` | `SimCatalog` | `catalog` | Validated, immutable catalog of all economy content definitions. |
| `enum` | `SimLimitKind` | `error` | Identifies which catalog capacity cap was exceeded during [`crate::SimCatalog`] construction. |
| `enum` | `VarOwner` | `error` | Identifies which economy entity owns a declared `GameState` variable [`Id`]. |
| `enum` | `CatalogError` | `error` | Build-time validation error returned when constructing a [`crate::SimCatalog`]. |
| `enum` | `SimField` | `error` | Identifies which live-state economy field caused a runtime error. |
| `enum` | `SimError` | `error` | Runtime error returned by live-state economy operations over [`vn_state::GameState`]. |
| `struct` | `InitOutcome` | `ops` | Result of initializing economy variables into [`GameState`]. |
| `struct` | `BalanceOutcome` | `ops` | Outcome of a currency balance mutation (`add_currency`, `remove_currency`). |
| `struct` | `CountOutcome` | `ops` | Outcome of an item count mutation (`add_item`, `remove_item`). |
| `struct` | `EvaluatedShopEntry` | `ops` | A shop listing evaluated against live [`GameState`] for UI rendering. |
| `enum` | `TradeKind` | `ops` | Direction of a single line in a shop transaction cart. |
| `struct` | `TradeLine` | `ops` | A single buy or sell request within [`SimCatalog::transact`]. |
| `struct` | `TradeLineReceipt` | `ops` | Per-line receipt returned inside [`TransactionOutcome`]. |
| `struct` | `TransactionOutcome` | `ops` | Complete receipt returned by a successful [`SimCatalog::transact`], [`SimCatalog::buy`], or [`SimCatalog::sell`] call. |
| `enum` | `Grant` | `ops` | A single currency or item addition within an atomic [`SimCatalog::grant`] bundle. |
| `struct` | `CurrencyGrantReceipt` | `ops` | Per-currency summary receipt inside [`GrantOutcome`]. |
| `struct` | `ItemGrantReceipt` | `ops` | Per-item summary receipt inside [`GrantOutcome`]. |
| `struct` | `GrantOutcome` | `ops` | Receipt returned by a successful atomic [`SimCatalog::grant`]. |
| `enum` | `LootAward` | `ops` | Specific reward applied by [`SimCatalog::roll_loot`]. |
| `struct` | `LootOutcome` | `ops` | Receipt returned by a successful [`SimCatalog::roll_loot`]. |
| `struct` | `RestockOutcome` | `ops` | Receipt returned by a successful [`SimCatalog::restock`]. |
| `struct` | `CraftOutcome` | `ops` | Receipt returned by a successful atomic [`SimCatalog::craft`] call. |
| `struct` | `StateValidationReport` | `ops` | Collect-all diagnostic report produced by [`SimCatalog::validate_state`]. |

## Type Methods

### `ShopDef`

- `pub fn find_entry(&self, item: Id) -> Option<&ShopEntry>` — Looks up a shop entry by item [`Id`] using binary search on canonicalized entries.

### `SimCatalog`

- `pub fn builder() -> SimCatalogBuilder` — Returns a new [`SimCatalogBuilder`].
- `pub fn empty() -> Self` — Constructs an empty valid catalog.
- `pub const fn content_hash(&self) -> u64` — Returns the deterministic, domain-separated 64-bit content hash of this catalog.
- `pub fn currency_count(&self) -> usize` — Returns the number of currencies in the catalog.
- `pub fn currency(&self, id: Id) -> Option<&CurrencyDef>` — Looks up a validated [`CurrencyDef`] by its [`Id`].
- `pub fn currencies(&self) -> impl ExactSizeIterator<Item = &CurrencyDef>` — Iterates over all validated [`CurrencyDef`]s in ascending [`Id`] order.
- `pub fn item_count(&self) -> usize` — Returns the number of items in the catalog.
- `pub fn item(&self, id: Id) -> Option<&ItemDef>` — Looks up a validated [`ItemDef`] by its [`Id`].
- `pub fn items(&self) -> impl ExactSizeIterator<Item = &ItemDef>` — Iterates over all validated [`ItemDef`]s in ascending [`Id`] order.
- `pub fn shop_count(&self) -> usize` — Returns the number of shops in the catalog.
- `pub fn shop(&self, id: Id) -> Option<&ShopDef>` — Looks up a validated [`ShopDef`] by its [`Id`].
- `pub fn shops(&self) -> impl ExactSizeIterator<Item = &ShopDef>` — Iterates over all validated [`ShopDef`]s in ascending [`Id`] order.
- `pub fn loot_table_count(&self) -> usize` — Returns the number of loot tables in the catalog.
- `pub fn loot_table(&self, id: Id) -> Option<&LootTableDef>` — Looks up a validated [`LootTableDef`] by its [`Id`].
- `pub fn loot_tables(&self) -> impl ExactSizeIterator<Item = &LootTableDef>` — Iterates over all validated [`LootTableDef`]s in ascending [`Id`] order.
- `pub fn recipe_count(&self) -> usize` — Returns the number of recipes in the catalog.
- `pub fn recipe(&self, id: Id) -> Option<&RecipeDef>` — Looks up a validated [`RecipeDef`] by its [`Id`].
- `pub fn recipes(&self) -> impl ExactSizeIterator<Item = &RecipeDef>` — Iterates over all validated [`RecipeDef`]s in ascending [`Id`] order.
- `pub fn owned_vars(&self) -> &[Id]` — Returns all `GameState` variable IDs owned (written) by this catalog in ascending order.
- `pub fn condition_vars(&self) -> &[Id]` — Returns all `GameState` variable IDs read by shop entry unlock conditions in ascending order.
- `pub fn referenced_vars(&self) -> &[Id]` — Returns the sorted deduplicated union of [`Self::owned_vars`] and [`Self::condition_vars`].
- `pub fn initialize(&self, state: &mut GameState) -> Result<InitOutcome, SimError>` — Atomically initializes all economy-owned variables in `state`, writing defaults **only** for missing variables.
- `pub fn balance(&self, state: &GameState, currency: Id) -> Result<i64, SimError>` — Reads the live balance for `currency` without mutating `state`.
- `pub fn count(&self, state: &GameState, item: Id) -> Result<u32, SimError>` — Reads the live owned count for `item` without mutating `state`.
- `pub fn stock(&self, state: &GameState, shop: Id, item: Id) -> Result<Option<u32>, SimError>` — Reads the live stock for `(shop, item)` without mutating `state`.
- `pub fn add_currency( &self, state: &mut GameState, currency: Id, amount: i64, ) -> Result<BalanceOutcome, SimError>` — Adds `amount` (`>= 0`) to `currency` in `state`.
- `pub fn remove_currency( &self, state: &mut GameState, currency: Id, amount: i64, ) -> Result<BalanceOutcome, SimError>` — Removes `amount` (`>= 0`) from `currency` in `state`.
- `pub fn add_item( &self, state: &mut GameState, item: Id, qty: u32, ) -> Result<CountOutcome, SimError>` — Adds `qty` to `item` in `state`.
- `pub fn remove_item( &self, state: &mut GameState, item: Id, qty: u32, ) -> Result<CountOutcome, SimError>` — Removes `qty` from `item` in `state`.
- `pub fn price(&self, shop: Id, item: Id) -> Result<i64, SimError>` — Returns the effective unit buy price for `item` in `shop`.
- `pub fn sell_price(&self, shop: Id, item: Id) -> Result<i64, SimError>` — Returns the effective unit resale price for `item` in `shop`.
- `pub fn shop_entries( &self, state: &GameState, shop: Id, ) -> Result<Vec<EvaluatedShopEntry>, SimError>` — Evaluates every listing in `shop` against live `state`, returning prices, remaining stock, and unlock status in canonical ascending item ID order.
- `pub fn buy( &self, state: &mut GameState, shop: Id, item: Id, qty: u32, ) -> Result<TransactionOutcome, SimError>` — Purchases `qty` units of `item` from `shop` atomically.
- `pub fn sell( &self, state: &mut GameState, shop: Id, item: Id, qty: u32, ) -> Result<TransactionOutcome, SimError>` — Sells `qty` units of `item` to `shop` atomically.
- `pub fn transact( &self, state: &mut GameState, shop: Id, lines: &[TradeLine], ) -> Result<TransactionOutcome, SimError>` — Executes a multi-line buy/sell cart at `shop` atomically (all-or-nothing).
- `pub fn grant(&self, state: &mut GameState, grants: &[Grant]) -> Result<GrantOutcome, SimError>` — Atomically grants a bundle of currencies and/or items (e.g. quest rewards).
- `pub fn roll_loot(&self, state: &mut GameState, table: Id) -> Result<LootOutcome, SimError>` — Deterministically rolls a single reward from `table` using `state.rng_mut()` and applies it.
- `pub fn can_craft(&self, state: &GameState, recipe: Id) -> Result<bool, SimError>` — Returns `Ok(true)` if `recipe` can currently be crafted against `state`, or `Ok(false)` if any gameplay precondition fails (locked condition, insufficient inputs, insufficient currency, output stack cap exceeded, or clock overflow).
- `pub fn craft(&self, state: &mut GameState, recipe: Id) -> Result<CraftOutcome, SimError>` — Atomically crafts `recipe`, consuming inputs and currency, advancing the clock by `time_cost`, and producing outputs.
- `pub fn restock(&self, state: &mut GameState, shop: Id) -> Result<RestockOutcome, SimError>` — Atomically resets all `Stock::Limited` entries in `shop` to their `default_stock`.
- `pub fn validate_state(&self, state: &GameState) -> StateValidationReport` — Performs a collect-all read-only audit of all catalog-owned variables in `state`.

### `SimCatalogBuilder`

- `pub fn new() -> Self` — Creates an empty builder.
- `pub fn with_currency(mut self, currency: CurrencyDef) -> Self` — Appends a currency definition in a fluent builder chain.
- `pub fn push_currency(&mut self, currency: CurrencyDef) -> &mut Self` — Appends a currency definition by mutable reference.
- `pub fn with_item(mut self, item: ItemDef) -> Self` — Appends an item definition in a fluent builder chain.
- `pub fn push_item(&mut self, item: ItemDef) -> &mut Self` — Appends an item definition by mutable reference.
- `pub fn with_shop(mut self, shop: ShopDef) -> Self` — Appends a shop definition in a fluent builder chain.
- `pub fn push_shop(&mut self, shop: ShopDef) -> &mut Self` — Appends a shop definition by mutable reference.
- `pub fn with_loot_table(mut self, table: LootTableDef) -> Self` — Appends a loot table definition in a fluent builder chain.
- `pub fn push_loot_table(&mut self, table: LootTableDef) -> &mut Self` — Appends a loot table definition by mutable reference.
- `pub fn with_recipe(mut self, recipe: RecipeDef) -> Self` — Appends a recipe definition in a fluent builder chain.
- `pub fn push_recipe(&mut self, recipe: RecipeDef) -> &mut Self` — Appends a recipe definition by mutable reference.
- `pub fn build(self) -> Result<SimCatalog, CatalogError>` — Validates all definitions, enforces capacity caps and variable uniqueness, canonicalizes internal collections, and constructs an immutable [`SimCatalog`].

### `StateValidationReport`

- `pub fn is_valid(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn len(&self) -> usize` — Returns the number of validation issues found.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn issues(&self) -> &[SimError]` — Returns all collected validation issues in deterministic order.
- `pub fn into_issues(self) -> Vec<SimError>` — Consumes the report and returns the collected issues.
- `pub fn into_result(self) -> Result<(), Vec<SimError>>` — Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.
