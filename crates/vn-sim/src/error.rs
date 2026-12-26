//! Typed build-time ([`CatalogError`]) and runtime ([`SimError`]) errors.

use std::fmt;

use vn_core::Id;

/// Identifies which catalog capacity cap was exceeded during [`crate::SimCatalog`] construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimLimitKind {
    /// Total currencies exceeded [`crate::MAX_CURRENCIES`].
    Currencies,
    /// Total items exceeded [`crate::MAX_ITEMS`].
    Items,
    /// Total shops exceeded [`crate::MAX_SHOPS`].
    Shops,
    /// Entries on a single shop exceeded [`crate::MAX_ENTRIES_PER_SHOP`].
    EntriesPerShop,
    /// Total loot tables exceeded [`crate::MAX_LOOT_TABLES`].
    LootTables,
    /// Entries on a single loot table exceeded [`crate::MAX_ENTRIES_PER_LOOT_TABLE`].
    EntriesPerLootTable,
    /// Total recipes exceeded [`crate::MAX_RECIPES`].
    Recipes,
    /// Inputs on a single recipe exceeded [`crate::MAX_RECIPE_INPUTS`].
    InputsPerRecipe,
    /// Currency costs on a single recipe exceeded [`crate::MAX_RECIPE_CURRENCY_COSTS`].
    CurrencyCostsPerRecipe,
    /// Outputs on a single recipe exceeded [`crate::MAX_RECIPE_OUTPUTS`].
    OutputsPerRecipe,
}

impl fmt::Display for SimLimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Currencies => f.write_str("currencies per catalog"),
            Self::Items => f.write_str("items per catalog"),
            Self::Shops => f.write_str("shops per catalog"),
            Self::EntriesPerShop => f.write_str("entries per shop"),
            Self::LootTables => f.write_str("loot tables per catalog"),
            Self::EntriesPerLootTable => f.write_str("entries per loot table"),
            Self::Recipes => f.write_str("recipes per catalog"),
            Self::InputsPerRecipe => f.write_str("inputs per recipe"),
            Self::CurrencyCostsPerRecipe => f.write_str("currency costs per recipe"),
            Self::OutputsPerRecipe => f.write_str("outputs per recipe"),
        }
    }
}

/// Identifies which economy entity owns a declared `GameState` variable [`Id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VarOwner {
    /// A currency's `balance_var`.
    CurrencyBalance {
        /// Owning currency ID.
        currency: Id,
    },
    /// An item's `count_var`.
    ItemCount {
        /// Owning item ID.
        item: Id,
    },
    /// A shop entry's limited `stock_var`.
    ShopStock {
        /// Owning shop ID.
        shop: Id,
        /// Item ID within the shop.
        item: Id,
    },
}

impl fmt::Display for VarOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurrencyBalance { currency } => write!(f, "currency {currency} balance_var"),
            Self::ItemCount { item } => write!(f, "item {item} count_var"),
            Self::ShopStock { shop, item } => write!(f, "shop {shop} item {item} stock_var"),
        }
    }
}

/// Build-time validation error returned when constructing a [`crate::SimCatalog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// A catalog or per-entity capacity cap was exceeded.
    LimitExceeded {
        /// Which capacity cap was exceeded.
        kind: SimLimitKind,
        /// Owning entity ID (shop or loot table), if applicable.
        owner: Option<Id>,
        /// Maximum allowed count.
        limit: usize,
        /// Actual count supplied.
        actual: usize,
    },
    /// An [`Id::INVALID`] (`0`) was encountered where a valid ID is required.
    InvalidId {
        /// Field name carrying the invalid ID.
        field: &'static str,
        /// Owning entity ID, if already validated.
        owner: Option<Id>,
    },
    /// Two currencies shared the same ID.
    DuplicateCurrencyId {
        /// Duplicated currency ID.
        currency: Id,
    },
    /// A currency had invalid balance bounds (`default_balance < 0`, `max_balance < 0`,
    /// or `default_balance > max_balance`).
    InvalidCurrencyBounds {
        /// Currency ID.
        currency: Id,
        /// Declared default balance.
        default_balance: i64,
        /// Declared maximum balance.
        max_balance: i64,
    },
    /// Two items shared the same ID.
    DuplicateItemId {
        /// Duplicated item ID.
        item: Id,
    },
    /// An item had invalid stack bounds (`max_stack == 0` or `default_count > max_stack`).
    InvalidItemStackBounds {
        /// Item ID.
        item: Id,
        /// Declared default count.
        default_count: u32,
        /// Declared maximum stack size.
        max_stack: u32,
    },
    /// An item declared a negative `base_price`.
    NegativeBasePrice {
        /// Item ID.
        item: Id,
        /// Negative base price supplied.
        price: i64,
    },
    /// An item declared a `sell_permille` outside `0..=1000`.
    InvalidSellPermille {
        /// Item ID.
        item: Id,
        /// Invalid permille value supplied.
        sell_permille: u32,
    },
    /// Two shops shared the same ID.
    DuplicateShopId {
        /// Duplicated shop ID.
        shop: Id,
    },
    /// A shop referenced a currency ID not defined in the catalog.
    UnknownShopCurrency {
        /// Shop ID.
        shop: Id,
        /// Missing currency ID.
        currency: Id,
    },
    /// A shop entry referenced an item ID not defined in the catalog.
    UnknownShopItem {
        /// Shop ID.
        shop: Id,
        /// Missing item ID.
        item: Id,
    },
    /// A shop listed the same item ID more than once.
    DuplicateShopItem {
        /// Shop ID.
        shop: Id,
        /// Duplicated item ID.
        item: Id,
    },
    /// A shop entry declared a negative `price_override`.
    NegativePriceOverride {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
        /// Negative price override supplied.
        price: i64,
    },
    /// A shop entry had neither a `price_override` nor an item `base_price`.
    MissingEffectivePrice {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
    },
    /// A shop entry's limited stock had `max_stock == 0` or `default_stock > max_stock`.
    InvalidStockBounds {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
        /// Declared default stock.
        default_stock: u32,
        /// Declared maximum stock.
        max_stock: u32,
    },
    /// Two loot tables shared the same ID.
    DuplicateLootTableId {
        /// Duplicated loot table ID.
        table: Id,
    },
    /// A loot table declared zero entries.
    EmptyLootTable {
        /// Loot table ID.
        table: Id,
    },
    /// A loot entry referenced an item ID not defined in the catalog.
    UnknownLootItem {
        /// Loot table ID.
        table: Id,
        /// Missing item ID.
        item: Id,
    },
    /// A loot entry referenced a currency ID not defined in the catalog.
    UnknownLootCurrency {
        /// Loot table ID.
        table: Id,
        /// Missing currency ID.
        currency: Id,
    },
    /// A loot entry had `weight == 0`.
    ZeroLootWeight {
        /// Loot table ID.
        table: Id,
        /// Zero-based entry index in the input list.
        entry_index: usize,
    },
    /// A loot entry had invalid quantity bounds (`min_qty < 1` or `min_qty > max_qty`).
    InvalidLootQuantity {
        /// Loot table ID.
        table: Id,
        /// Zero-based entry index in the input list.
        entry_index: usize,
        /// Declared minimum quantity.
        min_qty: i64,
        /// Declared maximum quantity.
        max_qty: i64,
    },
    /// A loot entry's `max_qty` exceeded the target item's `max_stack` or currency's `max_balance`.
    LootMaxExceedsTargetCap {
        /// Loot table ID.
        table: Id,
        /// Zero-based entry index in the input list.
        entry_index: usize,
        /// Target item or currency ID.
        target: Id,
        /// Declared maximum roll quantity.
        max_qty: i64,
        /// Target's configured maximum stack or balance.
        target_cap: i64,
    },
    /// The sum of weights in a loot table overflowed `i64`.
    LootWeightOverflow {
        /// Loot table ID.
        table: Id,
    },
    /// Two recipes shared the same ID.
    DuplicateRecipeId {
        /// Duplicated recipe ID.
        recipe: Id,
    },
    /// A recipe declared zero outputs.
    EmptyRecipeOutputs {
        /// Recipe ID.
        recipe: Id,
    },
    /// A recipe input or output referenced an item ID not defined in the catalog.
    UnknownRecipeItem {
        /// Recipe ID.
        recipe: Id,
        /// Missing item ID.
        item: Id,
    },
    /// A recipe currency cost referenced a currency ID not defined in the catalog.
    UnknownRecipeCurrency {
        /// Recipe ID.
        recipe: Id,
        /// Missing currency ID.
        currency: Id,
    },
    /// A recipe listed the same input item ID more than once.
    DuplicateRecipeInput {
        /// Recipe ID.
        recipe: Id,
        /// Duplicated input item ID.
        item: Id,
    },
    /// A recipe listed the same currency cost ID more than once.
    DuplicateRecipeCurrencyCost {
        /// Recipe ID.
        recipe: Id,
        /// Duplicated currency ID.
        currency: Id,
    },
    /// A recipe listed the same output item ID more than once.
    DuplicateRecipeOutput {
        /// Recipe ID.
        recipe: Id,
        /// Duplicated output item ID.
        item: Id,
    },
    /// A recipe input or output declared quantity `0`.
    ZeroRecipeQuantity {
        /// Recipe ID.
        recipe: Id,
        /// Target item ID.
        target: Id,
    },
    /// A recipe currency cost declared a non-positive amount (`<= 0`).
    InvalidRecipeCurrencyCost {
        /// Recipe ID.
        recipe: Id,
        /// Currency ID.
        currency: Id,
        /// Invalid cost amount.
        amount: i64,
    },
    /// A recipe output quantity exceeded the target item's `max_stack`.
    RecipeOutputExceedsMaxStack {
        /// Recipe ID.
        recipe: Id,
        /// Target item ID.
        item: Id,
        /// Declared output quantity.
        qty: u32,
        /// Item's configured `max_stack`.
        max_stack: u32,
    },
    /// Two declared `GameState` variable slots across the catalog shared the same variable ID.
    DuplicateVariableId {
        /// Colliding variable ID.
        var: Id,
        /// First owner declaring `var`.
        first_owner: VarOwner,
        /// Second owner declaring `var`.
        second_owner: VarOwner,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimitExceeded {
                kind,
                owner,
                limit,
                actual,
            } => match owner {
                Some(id) => write!(
                    f,
                    "{kind} limit of {limit} exceeded for {id} (got {actual})"
                ),
                None => write!(f, "{kind} limit of {limit} exceeded (got {actual})"),
            },
            Self::InvalidId { field, owner } => match owner {
                Some(id) => write!(f, "invalid Id(0) in {field} for {id}"),
                None => write!(f, "invalid Id(0) in {field}"),
            },
            Self::DuplicateCurrencyId { currency } => {
                write!(f, "duplicate currency id {currency}")
            }
            Self::InvalidCurrencyBounds {
                currency,
                default_balance,
                max_balance,
            } => write!(
                f,
                "invalid balance bounds for currency {currency}: default={default_balance}, max={max_balance}"
            ),
            Self::DuplicateItemId { item } => write!(f, "duplicate item id {item}"),
            Self::InvalidItemStackBounds {
                item,
                default_count,
                max_stack,
            } => write!(
                f,
                "invalid stack bounds for item {item}: default={default_count}, max_stack={max_stack}"
            ),
            Self::NegativeBasePrice { item, price } => {
                write!(f, "item {item} has negative base_price {price}")
            }
            Self::InvalidSellPermille {
                item,
                sell_permille,
            } => write!(
                f,
                "item {item} has sell_permille {sell_permille} outside 0..=1000"
            ),
            Self::DuplicateShopId { shop } => write!(f, "duplicate shop id {shop}"),
            Self::UnknownShopCurrency { shop, currency } => {
                write!(f, "shop {shop} references unknown currency {currency}")
            }
            Self::UnknownShopItem { shop, item } => {
                write!(f, "shop {shop} entry references unknown item {item}")
            }
            Self::DuplicateShopItem { shop, item } => {
                write!(f, "shop {shop} declares duplicate entry for item {item}")
            }
            Self::NegativePriceOverride { shop, item, price } => write!(
                f,
                "shop {shop} item {item} has negative price_override {price}"
            ),
            Self::MissingEffectivePrice { shop, item } => write!(
                f,
                "shop {shop} item {item} has neither price_override nor item base_price"
            ),
            Self::InvalidStockBounds {
                shop,
                item,
                default_stock,
                max_stock,
            } => write!(
                f,
                "invalid stock bounds for shop {shop} item {item}: default={default_stock}, max={max_stock}"
            ),
            Self::DuplicateLootTableId { table } => {
                write!(f, "duplicate loot table id {table}")
            }
            Self::EmptyLootTable { table } => {
                write!(f, "loot table {table} must contain at least one entry")
            }
            Self::UnknownLootItem { table, item } => {
                write!(f, "loot table {table} references unknown item {item}")
            }
            Self::UnknownLootCurrency { table, currency } => {
                write!(
                    f,
                    "loot table {table} references unknown currency {currency}"
                )
            }
            Self::ZeroLootWeight { table, entry_index } => {
                write!(f, "loot table {table} entry {entry_index} has zero weight")
            }
            Self::InvalidLootQuantity {
                table,
                entry_index,
                min_qty,
                max_qty,
            } => write!(
                f,
                "loot table {table} entry {entry_index} has invalid quantity range [{min_qty}, {max_qty}]"
            ),
            Self::LootMaxExceedsTargetCap {
                table,
                entry_index,
                target,
                max_qty,
                target_cap,
            } => write!(
                f,
                "loot table {table} entry {entry_index} max_qty {max_qty} exceeds target {target} cap {target_cap}"
            ),
            Self::LootWeightOverflow { table } => {
                write!(f, "loot table {table} total weight overflows i64")
            }
            Self::DuplicateRecipeId { recipe } => write!(f, "duplicate recipe id {recipe}"),
            Self::EmptyRecipeOutputs { recipe } => {
                write!(f, "recipe {recipe} must declare at least one output")
            }
            Self::UnknownRecipeItem { recipe, item } => {
                write!(f, "recipe {recipe} references unknown item {item}")
            }
            Self::UnknownRecipeCurrency { recipe, currency } => {
                write!(f, "recipe {recipe} references unknown currency {currency}")
            }
            Self::DuplicateRecipeInput { recipe, item } => {
                write!(f, "recipe {recipe} declares duplicate input item {item}")
            }
            Self::DuplicateRecipeCurrencyCost { recipe, currency } => {
                write!(
                    f,
                    "recipe {recipe} declares duplicate currency cost {currency}"
                )
            }
            Self::DuplicateRecipeOutput { recipe, item } => {
                write!(f, "recipe {recipe} declares duplicate output item {item}")
            }
            Self::ZeroRecipeQuantity { recipe, target } => {
                write!(f, "recipe {recipe} declares zero quantity for {target}")
            }
            Self::InvalidRecipeCurrencyCost {
                recipe,
                currency,
                amount,
            } => write!(
                f,
                "recipe {recipe} currency {currency} cost must be > 0 (got {amount})"
            ),
            Self::RecipeOutputExceedsMaxStack {
                recipe,
                item,
                qty,
                max_stack,
            } => write!(
                f,
                "recipe {recipe} output item {item} qty {qty} exceeds max_stack {max_stack}"
            ),
            Self::DuplicateVariableId {
                var,
                first_owner,
                second_owner,
            } => write!(
                f,
                "duplicate variable id {var}: shared by {first_owner} and {second_owner}"
            ),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Identifies which live-state economy field caused a runtime error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SimField {
    /// A currency's balance variable.
    CurrencyBalance(Id),
    /// An item's count variable.
    ItemCount(Id),
    /// A shop entry's limited stock variable.
    ShopStock {
        /// Owning shop ID.
        shop: Id,
        /// Item ID within the shop.
        item: Id,
    },
}

impl fmt::Display for SimField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurrencyBalance(currency) => write!(f, "currency {currency} balance"),
            Self::ItemCount(item) => write!(f, "item {item} count"),
            Self::ShopStock { shop, item } => write!(f, "shop {shop} item {item} stock"),
        }
    }
}

/// Runtime error returned by live-state economy operations over [`vn_state::GameState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimError {
    /// Caller supplied [`Id::INVALID`] (`0`) as an argument.
    InvalidId {
        /// Parameter name carrying the invalid ID.
        field: &'static str,
    },
    /// The requested currency ID does not exist in the catalog.
    UnknownCurrency {
        /// Requested currency ID.
        currency: Id,
    },
    /// The requested item ID does not exist in the catalog.
    UnknownItem {
        /// Requested item ID.
        item: Id,
    },
    /// The requested shop ID does not exist in the catalog.
    UnknownShop {
        /// Requested shop ID.
        shop: Id,
    },
    /// The requested item is not listed in the specified shop.
    UnknownShopEntry {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
    },
    /// The requested recipe ID does not exist in the catalog.
    UnknownRecipe {
        /// Requested recipe ID.
        recipe: Id,
    },
    /// A recipe exists, but its unlock condition evaluated to `false`.
    RecipeLocked {
        /// Recipe ID.
        recipe: Id,
    },
    /// Evaluating a recipe's unlock condition failed with a [`vn_core::Error`].
    RecipeConditionError {
        /// Recipe ID.
        recipe: Id,
        /// Underlying `vn-core` evaluation error.
        source: vn_core::Error,
    },
    /// Advancing the simulation clock during crafting would overflow `u64`.
    ClockOverflow {
        /// Current total elapsed minutes.
        current_minute: u64,
        /// Crafting time cost requested.
        add_minutes: u64,
    },
    /// The requested loot table ID does not exist in the catalog.
    UnknownLootTable {
        /// Requested loot table ID.
        table: Id,
    },
    /// Caller supplied a negative or non-positive currency amount where invalid.
    InvalidAmount {
        /// Currency ID.
        currency: Id,
        /// Invalid amount supplied.
        amount: i64,
    },
    /// Caller supplied a zero quantity in a trade line or grant.
    ZeroQuantity {
        /// Context describing the rejected operation.
        context: &'static str,
        /// Target item or currency ID.
        target: Id,
    },
    /// Caller submitted an empty transaction cart.
    EmptyTransaction {
        /// Shop ID.
        shop: Id,
    },
    /// A transaction cart contained more than one line for the same item.
    DuplicateTradeItem {
        /// Shop ID.
        shop: Id,
        /// Duplicated item ID.
        item: Id,
    },
    /// The player lacks sufficient currency for a debit or transaction.
    InsufficientFunds {
        /// Currency ID.
        currency: Id,
        /// Funds available (including net sale proceeds in a multi-line cart).
        available: i128,
        /// Funds required.
        requested: i128,
    },
    /// Crediting currency would exceed the currency's configured `max_balance`.
    CurrencyCapExceeded {
        /// Currency ID.
        currency: Id,
        /// Current balance before the operation.
        current: i64,
        /// Configured maximum balance.
        max_balance: i64,
        /// Attempted resulting balance.
        attempted: i128,
    },
    /// The player lacks sufficient item count for a removal or sale.
    InsufficientItems {
        /// Item ID.
        item: Id,
        /// Current count owned.
        available: u32,
        /// Quantity requested to remove/sell.
        requested: u32,
    },
    /// Adding items would exceed the item's configured `max_stack`.
    InventoryFull {
        /// Item ID.
        item: Id,
        /// Current count owned.
        current: u32,
        /// Configured maximum stack size.
        max_stack: u32,
        /// Quantity requested to add.
        requested: u64,
    },
    /// A shop entry's limited stock is insufficient for the requested purchase quantity.
    OutOfStock {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
        /// Current remaining stock.
        available: u32,
        /// Quantity requested.
        requested: u32,
    },
    /// A shop entry exists, but its unlock condition evaluated to `false`.
    EntryLocked {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
    },
    /// Evaluating a shop entry's unlock condition failed with a [`vn_core::Error`].
    EntryConditionError {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
        /// Underlying `vn-core` evaluation error.
        source: vn_core::Error,
    },
    /// An internal RNG error occurred (propagated from [`vn_core::Rng`]).
    RngError {
        /// Loot table ID.
        table: Id,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// The variable backing an economy field is absent from [`vn_state::GameState`].
    NotInitialized {
        /// Missing field.
        field: SimField,
        /// Backing variable ID.
        var: Id,
    },
    /// During state validation, some economy variables were present and others were missing.
    PartiallyInitialized {
        /// Missing `(field, var)` pairs in deterministic order.
        missing: Vec<(SimField, Id)>,
        /// Number of economy variables present.
        present_count: usize,
        /// Total number of economy variables declared by the catalog.
        expected_count: usize,
    },
    /// Underlying [`vn_core::Error`] from [`vn_state::GameState`] access (e.g. type mismatch).
    StateError {
        /// Field being accessed.
        field: SimField,
        /// Backing variable ID.
        var: Id,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// Stored currency balance in `GameState` is outside `[0, max_balance]`.
    CorruptBalance {
        /// Currency ID.
        currency: Id,
        /// Backing variable ID.
        var: Id,
        /// Corrupt stored value.
        stored: i64,
        /// Configured maximum balance.
        max_balance: i64,
    },
    /// Stored item count in `GameState` is outside `[0, max_stack]`.
    CorruptItemCount {
        /// Item ID.
        item: Id,
        /// Backing variable ID.
        var: Id,
        /// Corrupt stored value.
        stored: i64,
        /// Configured maximum stack size.
        max_stack: u32,
    },
    /// Stored limited shop stock in `GameState` is outside `[0, max_stock]`.
    CorruptStock {
        /// Shop ID.
        shop: Id,
        /// Item ID.
        item: Id,
        /// Backing variable ID.
        var: Id,
        /// Corrupt stored value.
        stored: i64,
        /// Configured maximum stock.
        max_stock: u32,
    },
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId { field } => write!(f, "invalid Id(0) supplied for {field}"),
            Self::UnknownCurrency { currency } => write!(f, "unknown currency {currency}"),
            Self::UnknownItem { item } => write!(f, "unknown item {item}"),
            Self::UnknownShop { shop } => write!(f, "unknown shop {shop}"),
            Self::UnknownShopEntry { shop, item } => {
                write!(f, "item {item} is not listed in shop {shop}")
            }
            Self::UnknownRecipe { recipe } => write!(f, "unknown recipe {recipe}"),
            Self::RecipeLocked { recipe } => write!(f, "recipe {recipe} is locked"),
            Self::RecipeConditionError { recipe, source } => write!(
                f,
                "error evaluating condition for recipe {recipe}: {source}"
            ),
            Self::ClockOverflow {
                current_minute,
                add_minutes,
            } => write!(
                f,
                "clock overflow advancing {current_minute} by {add_minutes} minutes"
            ),
            Self::UnknownLootTable { table } => write!(f, "unknown loot table {table}"),
            Self::InvalidAmount { currency, amount } => {
                write!(f, "invalid amount {amount} for currency {currency}")
            }
            Self::ZeroQuantity { context, target } => {
                write!(f, "zero quantity not permitted in {context} for {target}")
            }
            Self::EmptyTransaction { shop } => {
                write!(f, "transaction cart for shop {shop} cannot be empty")
            }
            Self::DuplicateTradeItem { shop, item } => {
                write!(
                    f,
                    "duplicate item {item} in transaction cart for shop {shop}"
                )
            }
            Self::InsufficientFunds {
                currency,
                available,
                requested,
            } => write!(
                f,
                "insufficient funds for currency {currency}: available {available}, requested {requested}"
            ),
            Self::CurrencyCapExceeded {
                currency,
                current,
                max_balance,
                attempted,
            } => write!(
                f,
                "currency {currency} cap exceeded: current {current}, max {max_balance}, attempted {attempted}"
            ),
            Self::InsufficientItems {
                item,
                available,
                requested,
            } => write!(
                f,
                "insufficient items for {item}: available {available}, requested {requested}"
            ),
            Self::InventoryFull {
                item,
                current,
                max_stack,
                requested,
            } => write!(
                f,
                "inventory full for item {item}: current {current}, max_stack {max_stack}, requested +{requested}"
            ),
            Self::OutOfStock {
                shop,
                item,
                available,
                requested,
            } => write!(
                f,
                "shop {shop} item {item} out of stock: available {available}, requested {requested}"
            ),
            Self::EntryLocked { shop, item } => {
                write!(f, "shop {shop} entry for item {item} is locked")
            }
            Self::EntryConditionError { shop, item, source } => write!(
                f,
                "error evaluating condition for shop {shop} item {item}: {source}"
            ),
            Self::RngError { table, source } => {
                write!(f, "rng error rolling loot table {table}: {source}")
            }
            Self::NotInitialized { field, var } => {
                write!(f, "{field} (var {var}) is not initialized in game state")
            }
            Self::PartiallyInitialized {
                missing,
                present_count,
                expected_count,
            } => write!(
                f,
                "sim state is partially initialized ({present_count}/{expected_count} vars present; {} missing)",
                missing.len()
            ),
            Self::StateError { field, var, source } => {
                write!(f, "state error accessing {field} (var {var}): {source}")
            }
            Self::CorruptBalance {
                currency,
                var,
                stored,
                max_balance,
            } => write!(
                f,
                "corrupt state: currency {currency} balance (var {var}) is {stored}, outside [0, {max_balance}]"
            ),
            Self::CorruptItemCount {
                item,
                var,
                stored,
                max_stack,
            } => write!(
                f,
                "corrupt state: item {item} count (var {var}) is {stored}, outside [0, {max_stack}]"
            ),
            Self::CorruptStock {
                shop,
                item,
                var,
                stored,
                max_stock,
            } => write!(
                f,
                "corrupt state: shop {shop} item {item} stock (var {var}) is {stored}, outside [0, {max_stock}]"
            ),
        }
    }
}

impl std::error::Error for SimError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EntryConditionError { source, .. }
            | Self::RecipeConditionError { source, .. }
            | Self::RngError { source, .. }
            | Self::StateError { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn catalog_error_display_covers_all_variants() {
        let cases = [
            CatalogError::LimitExceeded {
                kind: SimLimitKind::Currencies,
                owner: None,
                limit: 64,
                actual: 65,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::Items,
                owner: None,
                limit: 1024,
                actual: 1025,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::Shops,
                owner: None,
                limit: 256,
                actual: 257,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::EntriesPerShop,
                owner: Some(id(1)),
                limit: 128,
                actual: 129,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::LootTables,
                owner: None,
                limit: 512,
                actual: 513,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::EntriesPerLootTable,
                owner: Some(id(2)),
                limit: 64,
                actual: 65,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::Recipes,
                owner: None,
                limit: 512,
                actual: 513,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::InputsPerRecipe,
                owner: Some(id(3)),
                limit: 32,
                actual: 33,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::CurrencyCostsPerRecipe,
                owner: Some(id(3)),
                limit: 16,
                actual: 17,
            },
            CatalogError::LimitExceeded {
                kind: SimLimitKind::OutputsPerRecipe,
                owner: Some(id(3)),
                limit: 32,
                actual: 33,
            },
            CatalogError::DuplicateRecipeId { recipe: id(3) },
            CatalogError::EmptyRecipeOutputs { recipe: id(3) },
            CatalogError::UnknownRecipeItem {
                recipe: id(3),
                item: id(9),
            },
            CatalogError::UnknownRecipeCurrency {
                recipe: id(3),
                currency: id(9),
            },
            CatalogError::DuplicateRecipeInput {
                recipe: id(3),
                item: id(4),
            },
            CatalogError::DuplicateRecipeCurrencyCost {
                recipe: id(3),
                currency: id(5),
            },
            CatalogError::DuplicateRecipeOutput {
                recipe: id(3),
                item: id(6),
            },
            CatalogError::ZeroRecipeQuantity {
                recipe: id(3),
                target: id(4),
            },
            CatalogError::InvalidRecipeCurrencyCost {
                recipe: id(3),
                currency: id(5),
                amount: 0,
            },
            CatalogError::RecipeOutputExceedsMaxStack {
                recipe: id(3),
                item: id(6),
                qty: 20,
                max_stack: 10,
            },
            CatalogError::InvalidId {
                field: "currency.id",
                owner: None,
            },
            CatalogError::InvalidId {
                field: "item.name_key",
                owner: Some(id(1)),
            },
            CatalogError::DuplicateCurrencyId { currency: id(1) },
            CatalogError::InvalidCurrencyBounds {
                currency: id(1),
                default_balance: 10,
                max_balance: 5,
            },
            CatalogError::DuplicateItemId { item: id(2) },
            CatalogError::InvalidItemStackBounds {
                item: id(2),
                default_count: 5,
                max_stack: 3,
            },
            CatalogError::NegativeBasePrice {
                item: id(2),
                price: -1,
            },
            CatalogError::InvalidSellPermille {
                item: id(2),
                sell_permille: 1001,
            },
            CatalogError::DuplicateShopId { shop: id(3) },
            CatalogError::UnknownShopCurrency {
                shop: id(3),
                currency: id(9),
            },
            CatalogError::UnknownShopItem {
                shop: id(3),
                item: id(9),
            },
            CatalogError::DuplicateShopItem {
                shop: id(3),
                item: id(2),
            },
            CatalogError::NegativePriceOverride {
                shop: id(3),
                item: id(2),
                price: -5,
            },
            CatalogError::MissingEffectivePrice {
                shop: id(3),
                item: id(2),
            },
            CatalogError::InvalidStockBounds {
                shop: id(3),
                item: id(2),
                default_stock: 5,
                max_stock: 2,
            },
            CatalogError::DuplicateLootTableId { table: id(4) },
            CatalogError::EmptyLootTable { table: id(4) },
            CatalogError::UnknownLootItem {
                table: id(4),
                item: id(9),
            },
            CatalogError::UnknownLootCurrency {
                table: id(4),
                currency: id(9),
            },
            CatalogError::ZeroLootWeight {
                table: id(4),
                entry_index: 0,
            },
            CatalogError::InvalidLootQuantity {
                table: id(4),
                entry_index: 0,
                min_qty: 5,
                max_qty: 2,
            },
            CatalogError::LootMaxExceedsTargetCap {
                table: id(4),
                entry_index: 0,
                target: id(1),
                max_qty: 200,
                target_cap: 100,
            },
            CatalogError::LootWeightOverflow { table: id(4) },
            CatalogError::DuplicateVariableId {
                var: id(10),
                first_owner: VarOwner::CurrencyBalance { currency: id(1) },
                second_owner: VarOwner::ItemCount { item: id(2) },
            },
            CatalogError::DuplicateVariableId {
                var: id(11),
                first_owner: VarOwner::ItemCount { item: id(2) },
                second_owner: VarOwner::ShopStock {
                    shop: id(3),
                    item: id(2),
                },
            },
        ];
        for err in cases {
            assert!(!err.to_string().is_empty());
            assert!(err.source().is_none());
        }
    }

    #[test]
    fn sim_error_display_and_source_cover_all_variants() {
        let core_err = vn_core::Error::InvalidArgument {
            message: "test".to_string(),
        };
        let cases = [
            (SimError::InvalidId { field: "shop" }, false),
            (SimError::UnknownCurrency { currency: id(1) }, false),
            (SimError::UnknownItem { item: id(2) }, false),
            (SimError::UnknownShop { shop: id(3) }, false),
            (
                SimError::UnknownShopEntry {
                    shop: id(3),
                    item: id(2),
                },
                false,
            ),
            (SimError::UnknownLootTable { table: id(4) }, false),
            (
                SimError::InvalidAmount {
                    currency: id(1),
                    amount: -1,
                },
                false,
            ),
            (
                SimError::ZeroQuantity {
                    context: "grant",
                    target: id(2),
                },
                false,
            ),
            (SimError::EmptyTransaction { shop: id(3) }, false),
            (
                SimError::DuplicateTradeItem {
                    shop: id(3),
                    item: id(2),
                },
                false,
            ),
            (
                SimError::InsufficientFunds {
                    currency: id(1),
                    available: 10,
                    requested: 20,
                },
                false,
            ),
            (
                SimError::CurrencyCapExceeded {
                    currency: id(1),
                    current: 90,
                    max_balance: 100,
                    attempted: 120,
                },
                false,
            ),
            (
                SimError::InsufficientItems {
                    item: id(2),
                    available: 1,
                    requested: 3,
                },
                false,
            ),
            (
                SimError::InventoryFull {
                    item: id(2),
                    current: 8,
                    max_stack: 10,
                    requested: 5,
                },
                false,
            ),
            (
                SimError::OutOfStock {
                    shop: id(3),
                    item: id(2),
                    available: 0,
                    requested: 1,
                },
                false,
            ),
            (
                SimError::EntryLocked {
                    shop: id(3),
                    item: id(2),
                },
                false,
            ),
            (
                SimError::EntryConditionError {
                    shop: id(3),
                    item: id(2),
                    source: core_err.clone(),
                },
                true,
            ),
            (
                SimError::RngError {
                    table: id(4),
                    source: core_err.clone(),
                },
                true,
            ),
            (
                SimError::NotInitialized {
                    field: SimField::CurrencyBalance(id(1)),
                    var: id(10),
                },
                false,
            ),
            (
                SimError::PartiallyInitialized {
                    missing: vec![(SimField::ItemCount(id(2)), id(20))],
                    present_count: 1,
                    expected_count: 2,
                },
                false,
            ),
            (
                SimError::StateError {
                    field: SimField::ShopStock {
                        shop: id(3),
                        item: id(2),
                    },
                    var: id(30),
                    source: core_err,
                },
                true,
            ),
            (
                SimError::CorruptBalance {
                    currency: id(1),
                    var: id(10),
                    stored: -5,
                    max_balance: 100,
                },
                false,
            ),
            (
                SimError::CorruptItemCount {
                    item: id(2),
                    var: id(20),
                    stored: 99,
                    max_stack: 10,
                },
                false,
            ),
            (
                SimError::CorruptStock {
                    shop: id(3),
                    item: id(2),
                    var: id(30),
                    stored: 99,
                    max_stock: 5,
                },
                false,
            ),
        ];
        for (err, has_source) in cases {
            assert!(!err.to_string().is_empty());
            assert_eq!(err.source().is_some(), has_source);
        }
    }
}
