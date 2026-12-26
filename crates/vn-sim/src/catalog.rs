//! Immutable, validated economy content definitions and [`SimCatalog`].

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{BinOp, BuiltinFn, Expr, Id, NodeId, NodeKind, StateHasher, UnaryOp};

use crate::error::{CatalogError, SimLimitKind, VarOwner};

/// Domain separation tag for [`SimCatalog::content_hash`].
const SIM_CATALOG_HASH_DOMAIN: &[u8] = b"vn-sim:SimCatalog:v1";

/// Maximum number of currencies permitted in a single [`SimCatalog`].
pub const MAX_CURRENCIES: usize = 64;

/// Maximum number of items permitted in a single [`SimCatalog`].
pub const MAX_ITEMS: usize = 1_024;

/// Maximum number of shops permitted in a single [`SimCatalog`].
pub const MAX_SHOPS: usize = 256;

/// Maximum number of item entries permitted in a single [`ShopDef`].
pub const MAX_ENTRIES_PER_SHOP: usize = 128;

/// Maximum number of loot tables permitted in a single [`SimCatalog`].
pub const MAX_LOOT_TABLES: usize = 512;

/// Maximum number of entries permitted in a single [`LootTableDef`].
pub const MAX_ENTRIES_PER_LOOT_TABLE: usize = 64;

/// Maximum number of crafting recipes permitted in a single [`SimCatalog`].
pub const MAX_RECIPES: usize = 512;

/// Maximum number of item inputs permitted on a single [`RecipeDef`].
pub const MAX_RECIPE_INPUTS: usize = 32;

/// Maximum number of currency costs permitted on a single [`RecipeDef`].
pub const MAX_RECIPE_CURRENCY_COSTS: usize = 16;

/// Maximum number of item outputs permitted on a single [`RecipeDef`].
pub const MAX_RECIPE_OUTPUTS: usize = 32;

/// An immutable currency definition backed by a `GameState` integer variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CurrencyDef {
    /// Unique currency identifier.
    pub id: Id,
    /// Opaque localization key for the currency's display name.
    pub name_key: Id,
    /// Backing `GameState` variable ID storing the balance (unique across catalog).
    pub balance_var: Id,
    /// Initial balance written during initialization (`0 <= default_balance <= max_balance`).
    pub default_balance: i64,
    /// Inclusive upper bound for live balances (`0 <= max_balance <= i64::MAX`).
    pub max_balance: i64,
}

/// An immutable item definition backed by a `GameState` integer count variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemDef {
    /// Unique item identifier.
    pub id: Id,
    /// Opaque localization key for the item's display name.
    pub name_key: Id,
    /// Optional opaque localization key for the item's description.
    pub description_key: Option<Id>,
    /// Optional opaque media asset ID for the item's icon.
    pub icon_asset: Option<Id>,
    /// Backing `GameState` variable ID storing the owned count (unique across catalog).
    pub count_var: Id,
    /// Initial count written during initialization (`default_count <= max_stack`).
    pub default_count: u32,
    /// Inclusive upper bound for owned count (`max_stack >= 1`).
    pub max_stack: u32,
    /// Optional default unit buy price (`Some(p)` with `p >= 0`; `None` = non-commercial by default).
    pub base_price: Option<i64>,
    /// Resale ratio in permille (`0..=1000`); sell price is `floor(effective_price * sell_permille / 1000)`.
    pub sell_permille: u32,
}

/// Stock tracking mode for a [`ShopEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stock {
    /// Infinite supply; purchasing never decrements a stock variable.
    Unlimited,
    /// Finite supply tracked in a catalog-unique `GameState` integer variable.
    Limited {
        /// Backing `GameState` variable ID storing remaining stock (unique across catalog).
        stock_var: Id,
        /// Initial and restocked quantity (`default_stock <= max_stock`).
        default_stock: u32,
        /// Inclusive upper bound for stock (`max_stock >= 1`).
        max_stock: u32,
    },
}

/// A single item listing inside a [`ShopDef`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopEntry {
    /// Item identifier (must exist in the catalog; unique within its owning shop).
    pub item: Id,
    /// Optional shop-specific unit price override (`Some(p)` with `p >= 0`).
    ///
    /// Effective price is `price_override.or(item_def.base_price)`; at least one must be `Some`.
    pub price_override: Option<i64>,
    /// Supply mode (`Unlimited` or `Limited`).
    pub stock: Stock,
    /// Optional boolean unlock/visibility condition evaluated against [`vn_state::GameState`].
    pub condition: Option<Expr>,
}

/// An immutable shop definition trading items in a single catalog currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopDef {
    /// Unique shop identifier.
    pub id: Id,
    /// Opaque localization key for the shop's display name.
    pub name_key: Id,
    /// Currency identifier used for all purchases and sales in this shop (must exist in catalog).
    pub currency: Id,
    /// Shop item listings (canonicalized in ascending `item` ID order inside [`SimCatalog`]).
    pub entries: Vec<ShopEntry>,
}

impl ShopDef {
    /// Looks up a shop entry by item [`Id`] using binary search on canonicalized entries.
    #[must_use]
    pub fn find_entry(&self, item: Id) -> Option<&ShopEntry> {
        self.entries
            .binary_search_by_key(&item, |e| e.item)
            .ok()
            .map(|idx| &self.entries[idx])
    }
}

/// Typed reward payload for a [`LootEntry`], making invalid item/currency combinations unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LootReward {
    /// Awards between `min_qty` and `max_qty` (inclusive) of an item (`1 <= min_qty <= max_qty <= max_stack`).
    Item {
        /// Target item identifier (must exist in catalog).
        item: Id,
        /// Inclusive minimum quantity (`>= 1`).
        min_qty: u32,
        /// Inclusive maximum quantity (`>= min_qty`).
        max_qty: u32,
    },
    /// Awards between `min_qty` and `max_qty` (inclusive) of a currency (`1 <= min_qty <= max_qty <= max_balance`).
    Currency {
        /// Target currency identifier (must exist in catalog).
        currency: Id,
        /// Inclusive minimum amount (`>= 1`).
        min_qty: i64,
        /// Inclusive maximum amount (`>= min_qty`).
        max_qty: i64,
    },
}

impl LootReward {
    fn canonical_key(&self) -> (u8, u32, i64, i64) {
        match *self {
            Self::Item {
                item,
                min_qty,
                max_qty,
            } => (0, item.raw(), i64::from(min_qty), i64::from(max_qty)),
            Self::Currency {
                currency,
                min_qty,
                max_qty,
            } => (1, currency.raw(), min_qty, max_qty),
        }
    }
}

/// A weighted entry inside a [`LootTableDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LootEntry {
    /// Item or currency reward with inclusive quantity bounds.
    pub reward: LootReward,
    /// Relative selection weight (`>= 1`).
    pub weight: u32,
}

/// An immutable weighted loot table definition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LootTableDef {
    /// Unique loot table identifier.
    pub id: Id,
    /// Non-empty weighted entries (canonicalized inside [`SimCatalog`] for order-invariant hashing and draws).
    pub entries: Vec<LootEntry>,
}

/// An item quantity entry used as a crafting recipe input or output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecipeItem {
    /// Target item identifier (must exist in the catalog).
    pub item: Id,
    /// Quantity required (for inputs) or produced (for outputs); must be `>= 1`.
    pub qty: u32,
}

/// A currency cost entry for a crafting recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecipeCurrencyCost {
    /// Target currency identifier (must exist in the catalog).
    pub currency: Id,
    /// Positive currency amount deducted when crafting (`>= 1`).
    pub amount: i64,
}

/// An immutable crafting recipe definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeDef {
    /// Unique recipe identifier.
    pub id: Id,
    /// Consumed item inputs (canonicalized in ascending `item` ID order; no duplicate items, `qty >= 1`).
    pub inputs: Vec<RecipeItem>,
    /// Consumed currency costs (canonicalized in ascending `currency` ID order; no duplicate currencies, `amount >= 1`).
    pub currency_costs: Vec<RecipeCurrencyCost>,
    /// Produced item outputs (non-empty; canonicalized in ascending `item` ID order; no duplicate items, `qty >= 1`).
    pub outputs: Vec<RecipeItem>,
    /// Logical clock minutes spent crafting (`0` is allowed for instant recipes).
    pub time_cost: u32,
    /// Optional boolean unlock condition evaluated against [`vn_state::GameState`].
    pub condition: Option<Expr>,
}

/// Fluent builder for constructing a validated [`SimCatalog`].
#[derive(Debug, Clone, Default)]
pub struct SimCatalogBuilder {
    currencies: Vec<CurrencyDef>,
    items: Vec<ItemDef>,
    shops: Vec<ShopDef>,
    loot_tables: Vec<LootTableDef>,
    recipes: Vec<RecipeDef>,
}

impl SimCatalogBuilder {
    /// Creates an empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a currency definition in a fluent builder chain.
    #[must_use]
    pub fn with_currency(mut self, currency: CurrencyDef) -> Self {
        self.currencies.push(currency);
        self
    }

    /// Appends a currency definition by mutable reference.
    pub fn push_currency(&mut self, currency: CurrencyDef) -> &mut Self {
        self.currencies.push(currency);
        self
    }

    /// Appends an item definition in a fluent builder chain.
    #[must_use]
    pub fn with_item(mut self, item: ItemDef) -> Self {
        self.items.push(item);
        self
    }

    /// Appends an item definition by mutable reference.
    pub fn push_item(&mut self, item: ItemDef) -> &mut Self {
        self.items.push(item);
        self
    }

    /// Appends a shop definition in a fluent builder chain.
    #[must_use]
    pub fn with_shop(mut self, shop: ShopDef) -> Self {
        self.shops.push(shop);
        self
    }

    /// Appends a shop definition by mutable reference.
    pub fn push_shop(&mut self, shop: ShopDef) -> &mut Self {
        self.shops.push(shop);
        self
    }

    /// Appends a loot table definition in a fluent builder chain.
    #[must_use]
    pub fn with_loot_table(mut self, table: LootTableDef) -> Self {
        self.loot_tables.push(table);
        self
    }

    /// Appends a loot table definition by mutable reference.
    pub fn push_loot_table(&mut self, table: LootTableDef) -> &mut Self {
        self.loot_tables.push(table);
        self
    }

    /// Appends a recipe definition in a fluent builder chain.
    #[must_use]
    pub fn with_recipe(mut self, recipe: RecipeDef) -> Self {
        self.recipes.push(recipe);
        self
    }

    /// Appends a recipe definition by mutable reference.
    pub fn push_recipe(&mut self, recipe: RecipeDef) -> &mut Self {
        self.recipes.push(recipe);
        self
    }

    /// Validates all definitions, enforces capacity caps and variable uniqueness,
    /// canonicalizes internal collections, and constructs an immutable [`SimCatalog`].
    pub fn build(self) -> Result<SimCatalog, CatalogError> {
        SimCatalog::from_parts(
            self.currencies,
            self.items,
            self.shops,
            self.loot_tables,
            self.recipes,
        )
    }
}

/// Validated, immutable catalog of all economy content definitions.
///
/// An empty catalog is valid and acts as a clean no-op for `initialize` and `validate_state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimCatalog {
    currencies: BTreeMap<Id, CurrencyDef>,
    items: BTreeMap<Id, ItemDef>,
    shops: BTreeMap<Id, ShopDef>,
    loot_tables: BTreeMap<Id, LootTableDef>,
    loot_total_weights: BTreeMap<Id, i64>,
    recipes: BTreeMap<Id, RecipeDef>,
    owned_vars: Vec<Id>,
    condition_vars: Vec<Id>,
    referenced_vars: Vec<Id>,
    content_hash: u64,
}

impl SimCatalog {
    /// Returns a new [`SimCatalogBuilder`].
    #[must_use]
    pub fn builder() -> SimCatalogBuilder {
        SimCatalogBuilder::new()
    }

    /// Constructs an empty valid catalog.
    #[must_use]
    pub fn empty() -> Self {
        Self::from_parts(Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())
            .expect("empty SimCatalog is always valid")
    }

    fn from_parts(
        raw_currencies: Vec<CurrencyDef>,
        raw_items: Vec<ItemDef>,
        raw_shops: Vec<ShopDef>,
        raw_loot_tables: Vec<LootTableDef>,
        raw_recipes: Vec<RecipeDef>,
    ) -> Result<Self, CatalogError> {
        // 1. Top-level capacity caps.
        if raw_currencies.len() > MAX_CURRENCIES {
            return Err(CatalogError::LimitExceeded {
                kind: SimLimitKind::Currencies,
                owner: None,
                limit: MAX_CURRENCIES,
                actual: raw_currencies.len(),
            });
        }
        if raw_items.len() > MAX_ITEMS {
            return Err(CatalogError::LimitExceeded {
                kind: SimLimitKind::Items,
                owner: None,
                limit: MAX_ITEMS,
                actual: raw_items.len(),
            });
        }
        if raw_shops.len() > MAX_SHOPS {
            return Err(CatalogError::LimitExceeded {
                kind: SimLimitKind::Shops,
                owner: None,
                limit: MAX_SHOPS,
                actual: raw_shops.len(),
            });
        }
        if raw_loot_tables.len() > MAX_LOOT_TABLES {
            return Err(CatalogError::LimitExceeded {
                kind: SimLimitKind::LootTables,
                owner: None,
                limit: MAX_LOOT_TABLES,
                actual: raw_loot_tables.len(),
            });
        }
        if raw_recipes.len() > MAX_RECIPES {
            return Err(CatalogError::LimitExceeded {
                kind: SimLimitKind::Recipes,
                owner: None,
                limit: MAX_RECIPES,
                actual: raw_recipes.len(),
            });
        }

        let mut var_owners: BTreeMap<Id, VarOwner> = BTreeMap::new();
        let mut cond_var_set: BTreeSet<Id> = BTreeSet::new();

        // 2. Validate currencies.
        let mut currencies: BTreeMap<Id, CurrencyDef> = BTreeMap::new();
        for curr in raw_currencies {
            require_valid_id(curr.id, "currency.id", None)?;
            if currencies.contains_key(&curr.id) {
                return Err(CatalogError::DuplicateCurrencyId { currency: curr.id });
            }
            require_valid_id(curr.name_key, "currency.name_key", Some(curr.id))?;
            require_valid_id(curr.balance_var, "currency.balance_var", Some(curr.id))?;

            if curr.default_balance < 0
                || curr.max_balance < 0
                || curr.default_balance > curr.max_balance
            {
                return Err(CatalogError::InvalidCurrencyBounds {
                    currency: curr.id,
                    default_balance: curr.default_balance,
                    max_balance: curr.max_balance,
                });
            }

            register_var(
                &mut var_owners,
                curr.balance_var,
                VarOwner::CurrencyBalance { currency: curr.id },
            )?;
            currencies.insert(curr.id, curr);
        }

        // 3. Validate items.
        let mut items: BTreeMap<Id, ItemDef> = BTreeMap::new();
        for item in raw_items {
            require_valid_id(item.id, "item.id", None)?;
            if items.contains_key(&item.id) {
                return Err(CatalogError::DuplicateItemId { item: item.id });
            }
            require_valid_id(item.name_key, "item.name_key", Some(item.id))?;
            if let Some(desc) = item.description_key {
                require_valid_id(desc, "item.description_key", Some(item.id))?;
            }
            if let Some(icon) = item.icon_asset {
                require_valid_id(icon, "item.icon_asset", Some(item.id))?;
            }
            require_valid_id(item.count_var, "item.count_var", Some(item.id))?;

            if item.max_stack == 0 || item.default_count > item.max_stack {
                return Err(CatalogError::InvalidItemStackBounds {
                    item: item.id,
                    default_count: item.default_count,
                    max_stack: item.max_stack,
                });
            }
            if let Some(price) = item.base_price {
                if price < 0 {
                    return Err(CatalogError::NegativeBasePrice {
                        item: item.id,
                        price,
                    });
                }
            }
            if item.sell_permille > 1000 {
                return Err(CatalogError::InvalidSellPermille {
                    item: item.id,
                    sell_permille: item.sell_permille,
                });
            }

            register_var(
                &mut var_owners,
                item.count_var,
                VarOwner::ItemCount { item: item.id },
            )?;
            items.insert(item.id, item);
        }

        // 4. Validate shops.
        let mut shops: BTreeMap<Id, ShopDef> = BTreeMap::new();
        for mut shop in raw_shops {
            require_valid_id(shop.id, "shop.id", None)?;
            if shops.contains_key(&shop.id) {
                return Err(CatalogError::DuplicateShopId { shop: shop.id });
            }
            let shop_id = shop.id;
            require_valid_id(shop.name_key, "shop.name_key", Some(shop_id))?;
            require_valid_id(shop.currency, "shop.currency", Some(shop_id))?;
            if !currencies.contains_key(&shop.currency) {
                return Err(CatalogError::UnknownShopCurrency {
                    shop: shop_id,
                    currency: shop.currency,
                });
            }
            if shop.entries.len() > MAX_ENTRIES_PER_SHOP {
                return Err(CatalogError::LimitExceeded {
                    kind: SimLimitKind::EntriesPerShop,
                    owner: Some(shop_id),
                    limit: MAX_ENTRIES_PER_SHOP,
                    actual: shop.entries.len(),
                });
            }

            let mut seen_items: BTreeSet<Id> = BTreeSet::new();
            for entry in &shop.entries {
                require_valid_id(entry.item, "shop.entry.item", Some(shop_id))?;
                let Some(item_def) = items.get(&entry.item) else {
                    return Err(CatalogError::UnknownShopItem {
                        shop: shop_id,
                        item: entry.item,
                    });
                };
                if !seen_items.insert(entry.item) {
                    return Err(CatalogError::DuplicateShopItem {
                        shop: shop_id,
                        item: entry.item,
                    });
                }
                if let Some(price) = entry.price_override {
                    if price < 0 {
                        return Err(CatalogError::NegativePriceOverride {
                            shop: shop_id,
                            item: entry.item,
                            price,
                        });
                    }
                }
                if entry.price_override.or(item_def.base_price).is_none() {
                    return Err(CatalogError::MissingEffectivePrice {
                        shop: shop_id,
                        item: entry.item,
                    });
                }
                if let Stock::Limited {
                    stock_var,
                    default_stock,
                    max_stock,
                } = entry.stock
                {
                    require_valid_id(stock_var, "shop.entry.stock_var", Some(shop_id))?;
                    if max_stock == 0 || default_stock > max_stock {
                        return Err(CatalogError::InvalidStockBounds {
                            shop: shop_id,
                            item: entry.item,
                            default_stock,
                            max_stock,
                        });
                    }
                    register_var(
                        &mut var_owners,
                        stock_var,
                        VarOwner::ShopStock {
                            shop: shop_id,
                            item: entry.item,
                        },
                    )?;
                }
                if let Some(cond) = &entry.condition {
                    for var_id in cond.referenced_vars() {
                        require_valid_id(var_id, "shop.entry.condition.var", Some(shop_id))?;
                        cond_var_set.insert(var_id);
                    }
                }
            }

            shop.entries.sort_by_key(|e| e.item);
            shops.insert(shop_id, shop);
        }

        // 5. Validate loot tables.
        let mut loot_tables: BTreeMap<Id, LootTableDef> = BTreeMap::new();
        let mut loot_total_weights: BTreeMap<Id, i64> = BTreeMap::new();
        for mut table in raw_loot_tables {
            require_valid_id(table.id, "loot_table.id", None)?;
            if loot_tables.contains_key(&table.id) {
                return Err(CatalogError::DuplicateLootTableId { table: table.id });
            }
            let table_id = table.id;
            if table.entries.is_empty() {
                return Err(CatalogError::EmptyLootTable { table: table_id });
            }
            if table.entries.len() > MAX_ENTRIES_PER_LOOT_TABLE {
                return Err(CatalogError::LimitExceeded {
                    kind: SimLimitKind::EntriesPerLootTable,
                    owner: Some(table_id),
                    limit: MAX_ENTRIES_PER_LOOT_TABLE,
                    actual: table.entries.len(),
                });
            }

            let mut total_weight: i64 = 0;
            for (idx, entry) in table.entries.iter().enumerate() {
                if entry.weight == 0 {
                    return Err(CatalogError::ZeroLootWeight {
                        table: table_id,
                        entry_index: idx,
                    });
                }
                total_weight = total_weight
                    .checked_add(i64::from(entry.weight))
                    .ok_or(CatalogError::LootWeightOverflow { table: table_id })?;

                match entry.reward {
                    LootReward::Item {
                        item,
                        min_qty,
                        max_qty,
                    } => {
                        require_valid_id(item, "loot_entry.item", Some(table_id))?;
                        let Some(item_def) = items.get(&item) else {
                            return Err(CatalogError::UnknownLootItem {
                                table: table_id,
                                item,
                            });
                        };
                        if min_qty == 0 || min_qty > max_qty {
                            return Err(CatalogError::InvalidLootQuantity {
                                table: table_id,
                                entry_index: idx,
                                min_qty: i64::from(min_qty),
                                max_qty: i64::from(max_qty),
                            });
                        }
                        if max_qty > item_def.max_stack {
                            return Err(CatalogError::LootMaxExceedsTargetCap {
                                table: table_id,
                                entry_index: idx,
                                target: item,
                                max_qty: i64::from(max_qty),
                                target_cap: i64::from(item_def.max_stack),
                            });
                        }
                    }
                    LootReward::Currency {
                        currency,
                        min_qty,
                        max_qty,
                    } => {
                        require_valid_id(currency, "loot_entry.currency", Some(table_id))?;
                        let Some(curr_def) = currencies.get(&currency) else {
                            return Err(CatalogError::UnknownLootCurrency {
                                table: table_id,
                                currency,
                            });
                        };
                        if min_qty <= 0 || min_qty > max_qty {
                            return Err(CatalogError::InvalidLootQuantity {
                                table: table_id,
                                entry_index: idx,
                                min_qty,
                                max_qty,
                            });
                        }
                        if max_qty > curr_def.max_balance {
                            return Err(CatalogError::LootMaxExceedsTargetCap {
                                table: table_id,
                                entry_index: idx,
                                target: currency,
                                max_qty,
                                target_cap: curr_def.max_balance,
                            });
                        }
                    }
                }
            }

            table
                .entries
                .sort_by_key(|e| (e.reward.canonical_key(), e.weight));
            loot_total_weights.insert(table_id, total_weight);
            loot_tables.insert(table_id, table);
        }

        // 6. Validate recipes.
        let mut recipes: BTreeMap<Id, RecipeDef> = BTreeMap::new();
        for mut recipe in raw_recipes {
            require_valid_id(recipe.id, "recipe.id", None)?;
            if recipes.contains_key(&recipe.id) {
                return Err(CatalogError::DuplicateRecipeId { recipe: recipe.id });
            }
            let recipe_id = recipe.id;
            if recipe.outputs.is_empty() {
                return Err(CatalogError::EmptyRecipeOutputs { recipe: recipe_id });
            }
            if recipe.inputs.len() > MAX_RECIPE_INPUTS {
                return Err(CatalogError::LimitExceeded {
                    kind: SimLimitKind::InputsPerRecipe,
                    owner: Some(recipe_id),
                    limit: MAX_RECIPE_INPUTS,
                    actual: recipe.inputs.len(),
                });
            }
            if recipe.currency_costs.len() > MAX_RECIPE_CURRENCY_COSTS {
                return Err(CatalogError::LimitExceeded {
                    kind: SimLimitKind::CurrencyCostsPerRecipe,
                    owner: Some(recipe_id),
                    limit: MAX_RECIPE_CURRENCY_COSTS,
                    actual: recipe.currency_costs.len(),
                });
            }
            if recipe.outputs.len() > MAX_RECIPE_OUTPUTS {
                return Err(CatalogError::LimitExceeded {
                    kind: SimLimitKind::OutputsPerRecipe,
                    owner: Some(recipe_id),
                    limit: MAX_RECIPE_OUTPUTS,
                    actual: recipe.outputs.len(),
                });
            }

            let mut seen_inputs: BTreeSet<Id> = BTreeSet::new();
            for input in &recipe.inputs {
                require_valid_id(input.item, "recipe.input.item", Some(recipe_id))?;
                if !items.contains_key(&input.item) {
                    return Err(CatalogError::UnknownRecipeItem {
                        recipe: recipe_id,
                        item: input.item,
                    });
                }
                if !seen_inputs.insert(input.item) {
                    return Err(CatalogError::DuplicateRecipeInput {
                        recipe: recipe_id,
                        item: input.item,
                    });
                }
                if input.qty == 0 {
                    return Err(CatalogError::ZeroRecipeQuantity {
                        recipe: recipe_id,
                        target: input.item,
                    });
                }
            }

            let mut seen_currencies: BTreeSet<Id> = BTreeSet::new();
            for cost in &recipe.currency_costs {
                require_valid_id(
                    cost.currency,
                    "recipe.currency_cost.currency",
                    Some(recipe_id),
                )?;
                if !currencies.contains_key(&cost.currency) {
                    return Err(CatalogError::UnknownRecipeCurrency {
                        recipe: recipe_id,
                        currency: cost.currency,
                    });
                }
                if !seen_currencies.insert(cost.currency) {
                    return Err(CatalogError::DuplicateRecipeCurrencyCost {
                        recipe: recipe_id,
                        currency: cost.currency,
                    });
                }
                if cost.amount <= 0 {
                    return Err(CatalogError::InvalidRecipeCurrencyCost {
                        recipe: recipe_id,
                        currency: cost.currency,
                        amount: cost.amount,
                    });
                }
            }

            let mut seen_outputs: BTreeSet<Id> = BTreeSet::new();
            for output in &recipe.outputs {
                require_valid_id(output.item, "recipe.output.item", Some(recipe_id))?;
                let Some(item_def) = items.get(&output.item) else {
                    return Err(CatalogError::UnknownRecipeItem {
                        recipe: recipe_id,
                        item: output.item,
                    });
                };
                if !seen_outputs.insert(output.item) {
                    return Err(CatalogError::DuplicateRecipeOutput {
                        recipe: recipe_id,
                        item: output.item,
                    });
                }
                if output.qty == 0 {
                    return Err(CatalogError::ZeroRecipeQuantity {
                        recipe: recipe_id,
                        target: output.item,
                    });
                }
                if output.qty > item_def.max_stack {
                    return Err(CatalogError::RecipeOutputExceedsMaxStack {
                        recipe: recipe_id,
                        item: output.item,
                        qty: output.qty,
                        max_stack: item_def.max_stack,
                    });
                }
            }

            if let Some(cond) = &recipe.condition {
                for var_id in cond.referenced_vars() {
                    require_valid_id(var_id, "recipe.condition.var", Some(recipe_id))?;
                    cond_var_set.insert(var_id);
                }
            }

            recipe.inputs.sort_by_key(|i| i.item);
            recipe.currency_costs.sort_by_key(|c| c.currency);
            recipe.outputs.sort_by_key(|o| o.item);
            recipes.insert(recipe_id, recipe);
        }

        let owned_vars: Vec<Id> = var_owners.keys().copied().collect();
        let condition_vars: Vec<Id> = cond_var_set.iter().copied().collect();
        let mut all_vars: BTreeSet<Id> = var_owners.keys().copied().collect();
        all_vars.extend(cond_var_set);
        let referenced_vars: Vec<Id> = all_vars.into_iter().collect();

        let content_hash =
            compute_content_hash(&currencies, &items, &shops, &loot_tables, &recipes);

        Ok(Self {
            currencies,
            items,
            shops,
            loot_tables,
            loot_total_weights,
            recipes,
            owned_vars,
            condition_vars,
            referenced_vars,
            content_hash,
        })
    }

    /// Returns the deterministic, domain-separated 64-bit content hash of this catalog.
    ///
    /// Invariant to definition insertion order and expression source whitespace/spans.
    #[must_use]
    pub const fn content_hash(&self) -> u64 {
        self.content_hash
    }

    /// Returns the number of currencies in the catalog.
    #[must_use]
    pub fn currency_count(&self) -> usize {
        self.currencies.len()
    }

    /// Looks up a validated [`CurrencyDef`] by its [`Id`].
    #[must_use]
    pub fn currency(&self, id: Id) -> Option<&CurrencyDef> {
        self.currencies.get(&id)
    }

    /// Iterates over all validated [`CurrencyDef`]s in ascending [`Id`] order.
    pub fn currencies(&self) -> impl ExactSizeIterator<Item = &CurrencyDef> {
        self.currencies.values()
    }

    /// Returns the number of items in the catalog.
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Looks up a validated [`ItemDef`] by its [`Id`].
    #[must_use]
    pub fn item(&self, id: Id) -> Option<&ItemDef> {
        self.items.get(&id)
    }

    /// Iterates over all validated [`ItemDef`]s in ascending [`Id`] order.
    pub fn items(&self) -> impl ExactSizeIterator<Item = &ItemDef> {
        self.items.values()
    }

    /// Returns the number of shops in the catalog.
    #[must_use]
    pub fn shop_count(&self) -> usize {
        self.shops.len()
    }

    /// Looks up a validated [`ShopDef`] by its [`Id`].
    #[must_use]
    pub fn shop(&self, id: Id) -> Option<&ShopDef> {
        self.shops.get(&id)
    }

    /// Iterates over all validated [`ShopDef`]s in ascending [`Id`] order.
    pub fn shops(&self) -> impl ExactSizeIterator<Item = &ShopDef> {
        self.shops.values()
    }

    /// Returns the number of loot tables in the catalog.
    #[must_use]
    pub fn loot_table_count(&self) -> usize {
        self.loot_tables.len()
    }

    /// Looks up a validated [`LootTableDef`] by its [`Id`].
    #[must_use]
    pub fn loot_table(&self, id: Id) -> Option<&LootTableDef> {
        self.loot_tables.get(&id)
    }

    /// Iterates over all validated [`LootTableDef`]s in ascending [`Id`] order.
    pub fn loot_tables(&self) -> impl ExactSizeIterator<Item = &LootTableDef> {
        self.loot_tables.values()
    }

    /// Returns the number of recipes in the catalog.
    #[must_use]
    pub fn recipe_count(&self) -> usize {
        self.recipes.len()
    }

    /// Looks up a validated [`RecipeDef`] by its [`Id`].
    #[must_use]
    pub fn recipe(&self, id: Id) -> Option<&RecipeDef> {
        self.recipes.get(&id)
    }

    /// Iterates over all validated [`RecipeDef`]s in ascending [`Id`] order.
    pub fn recipes(&self) -> impl ExactSizeIterator<Item = &RecipeDef> {
        self.recipes.values()
    }

    /// Returns the precomputed total weight for a validated loot table, if present.
    pub(crate) fn loot_total_weight(&self, table: Id) -> Option<i64> {
        self.loot_total_weights.get(&table).copied()
    }

    /// Returns all `GameState` variable IDs owned (written) by this catalog in ascending order.
    ///
    /// Includes currency `balance_var`s, item `count_var`s, and limited shop entry `stock_var`s.
    /// Used by `vn-runtime` / `vn-tools` to verify cross-catalog variable disjointness.
    #[must_use]
    pub fn owned_vars(&self) -> &[Id] {
        &self.owned_vars
    }

    /// Returns all `GameState` variable IDs read by shop entry unlock conditions in ascending order.
    #[must_use]
    pub fn condition_vars(&self) -> &[Id] {
        &self.condition_vars
    }

    /// Returns the sorted deduplicated union of [`Self::owned_vars`] and [`Self::condition_vars`].
    #[must_use]
    pub fn referenced_vars(&self) -> &[Id] {
        &self.referenced_vars
    }
}

fn require_valid_id(id: Id, field: &'static str, owner: Option<Id>) -> Result<(), CatalogError> {
    if !id.is_valid() {
        return Err(CatalogError::InvalidId { field, owner });
    }
    Ok(())
}

fn register_var(
    owners: &mut BTreeMap<Id, VarOwner>,
    var: Id,
    owner: VarOwner,
) -> Result<(), CatalogError> {
    if let Some(&first_owner) = owners.get(&var) {
        return Err(CatalogError::DuplicateVariableId {
            var,
            first_owner,
            second_owner: owner,
        });
    }
    owners.insert(var, owner);
    Ok(())
}

fn compute_content_hash(
    currencies: &BTreeMap<Id, CurrencyDef>,
    items: &BTreeMap<Id, ItemDef>,
    shops: &BTreeMap<Id, ShopDef>,
    loot_tables: &BTreeMap<Id, LootTableDef>,
    recipes: &BTreeMap<Id, RecipeDef>,
) -> u64 {
    let mut h = StateHasher::new();
    h.write_bytes(SIM_CATALOG_HASH_DOMAIN);

    h.write_u64(currencies.len() as u64);
    for curr in currencies.values() {
        h.write_u32(curr.id.raw());
        h.write_u32(curr.name_key.raw());
        h.write_u32(curr.balance_var.raw());
        h.write_i64(curr.default_balance);
        h.write_i64(curr.max_balance);
    }

    h.write_u64(items.len() as u64);
    for item in items.values() {
        h.write_u32(item.id.raw());
        h.write_u32(item.name_key.raw());
        write_opt_id(&mut h, item.description_key);
        write_opt_id(&mut h, item.icon_asset);
        h.write_u32(item.count_var.raw());
        h.write_u32(item.default_count);
        h.write_u32(item.max_stack);
        write_opt_i64(&mut h, item.base_price);
        h.write_u32(item.sell_permille);
    }

    h.write_u64(shops.len() as u64);
    for shop in shops.values() {
        h.write_u32(shop.id.raw());
        h.write_u32(shop.name_key.raw());
        h.write_u32(shop.currency.raw());
        h.write_u64(shop.entries.len() as u64);
        for entry in &shop.entries {
            h.write_u32(entry.item.raw());
            write_opt_i64(&mut h, entry.price_override);
            match entry.stock {
                Stock::Unlimited => h.write_u8(0),
                Stock::Limited {
                    stock_var,
                    default_stock,
                    max_stock,
                } => {
                    h.write_u8(1);
                    h.write_u32(stock_var.raw());
                    h.write_u32(default_stock);
                    h.write_u32(max_stock);
                }
            }
            write_opt_expr(&mut h, entry.condition.as_ref());
        }
    }

    h.write_u64(loot_tables.len() as u64);
    for table in loot_tables.values() {
        h.write_u32(table.id.raw());
        h.write_u64(table.entries.len() as u64);
        for entry in &table.entries {
            match entry.reward {
                LootReward::Item {
                    item,
                    min_qty,
                    max_qty,
                } => {
                    h.write_u8(0);
                    h.write_u32(item.raw());
                    h.write_u32(min_qty);
                    h.write_u32(max_qty);
                }
                LootReward::Currency {
                    currency,
                    min_qty,
                    max_qty,
                } => {
                    h.write_u8(1);
                    h.write_u32(currency.raw());
                    h.write_i64(min_qty);
                    h.write_i64(max_qty);
                }
            }
            h.write_u32(entry.weight);
        }
    }

    h.write_u64(recipes.len() as u64);
    for recipe in recipes.values() {
        h.write_u32(recipe.id.raw());
        h.write_u64(recipe.inputs.len() as u64);
        for input in &recipe.inputs {
            h.write_u32(input.item.raw());
            h.write_u32(input.qty);
        }
        h.write_u64(recipe.currency_costs.len() as u64);
        for cost in &recipe.currency_costs {
            h.write_u32(cost.currency.raw());
            h.write_i64(cost.amount);
        }
        h.write_u64(recipe.outputs.len() as u64);
        for output in &recipe.outputs {
            h.write_u32(output.item.raw());
            h.write_u32(output.qty);
        }
        h.write_u32(recipe.time_cost);
        write_opt_expr(&mut h, recipe.condition.as_ref());
    }

    h.finish()
}

fn write_opt_id(h: &mut StateHasher, id: Option<Id>) {
    match id {
        None => h.write_u8(0),
        Some(inner) => {
            h.write_u8(1);
            h.write_u32(inner.raw());
        }
    }
}

fn write_opt_i64(h: &mut StateHasher, value: Option<i64>) {
    match value {
        None => h.write_u8(0),
        Some(v) => {
            h.write_u8(1);
            h.write_i64(v);
        }
    }
}

fn write_opt_expr(h: &mut StateHasher, expr: Option<&Expr>) {
    match expr {
        None => h.write_u8(0),
        Some(e) => {
            h.write_u8(1);
            write_expr(h, e);
        }
    }
}

/// Iteratively hashes an [`Expr`] AST in pre-order, ignoring byte spans and arena indices.
fn write_expr(h: &mut StateHasher, expr: &Expr) {
    let nodes = expr.nodes();
    let mut stack: Vec<NodeId> = Vec::with_capacity(16);
    stack.push(expr.root());

    while let Some(node_id) = stack.pop() {
        let Some(node) = nodes.get(node_id.0) else {
            continue;
        };
        match &node.kind {
            NodeKind::Literal(val) => {
                h.write_u8(0);
                h.write_value(val);
            }
            NodeKind::SymbolLit(id) => {
                h.write_u8(5);
                h.write_u32(id.raw());
            }
            NodeKind::Var(id) => {
                h.write_u8(1);
                h.write_u32(id.raw());
            }
            NodeKind::Unary { op, operand } => {
                h.write_u8(2);
                h.write_u8(match op {
                    UnaryOp::Not => 0,
                    UnaryOp::Neg => 1,
                });
                stack.push(*operand);
            }
            NodeKind::Binary { op, left, right } => {
                h.write_u8(3);
                h.write_u8(match op {
                    BinOp::Or => 0,
                    BinOp::And => 1,
                    BinOp::Eq => 2,
                    BinOp::Ne => 3,
                    BinOp::Lt => 4,
                    BinOp::Le => 5,
                    BinOp::Gt => 6,
                    BinOp::Ge => 7,
                    BinOp::Add => 8,
                    BinOp::Sub => 9,
                    BinOp::Mul => 10,
                    BinOp::Div => 11,
                    BinOp::Rem => 12,
                });
                // Push right before left so left is visited first.
                stack.push(*right);
                stack.push(*left);
            }
            NodeKind::Call { func, args } => {
                h.write_u8(4);
                h.write_u8(match func {
                    BuiltinFn::Min => 0,
                    BuiltinFn::Max => 1,
                    BuiltinFn::Clamp => 2,
                    BuiltinFn::Abs => 3,
                    BuiltinFn::CountTrue => 4,
                });
                h.write_u64(args.len() as u64);
                for &arg in args.iter().rev() {
                    stack.push(arg);
                }
            }
        }
    }
}
