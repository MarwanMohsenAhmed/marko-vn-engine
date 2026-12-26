use std::error::Error as StdError;

use vn_core::{Expr, Id, Interner, Value};
use vn_sim::{
    CatalogError, CraftOutcome, CurrencyDef, Grant, ItemDef, LootAward, LootEntry, LootReward,
    LootTableDef, RecipeCurrencyCost, RecipeDef, RecipeItem, ShopDef, ShopEntry, SimCatalog,
    SimError, SimField, SimLimitKind, Stock, TradeKind, TradeLine, VarOwner, MAX_CURRENCIES,
    MAX_ENTRIES_PER_LOOT_TABLE, MAX_ENTRIES_PER_SHOP, MAX_ITEMS, MAX_LOOT_TABLES, MAX_RECIPES,
    MAX_RECIPE_CURRENCY_COSTS, MAX_RECIPE_INPUTS, MAX_RECIPE_OUTPUTS, MAX_SHOPS,
};
use vn_state::{GameState, Rollback};

fn id(raw: u32) -> Id {
    Id::from_raw(raw).expect("non-zero test id")
}

fn compile_expr_with_interner(src: &str, interner: &mut Interner) -> Expr {
    Expr::parse(src, interner).expect("valid test expr")
}

// Standard IDs for fixtures
const CURR_GOLD: u32 = 1;
const CURR_GEMS: u32 = 2;
const VAR_GOLD: u32 = 101;
const VAR_GEMS: u32 = 102;

const ITEM_POTION: u32 = 10;
const ITEM_SWORD: u32 = 11;
const ITEM_RELIC: u32 = 12;
const ITEM_SAMPLE: u32 = 13;
const VAR_POTION: u32 = 201;
const VAR_SWORD: u32 = 202;
const VAR_RELIC: u32 = 203;
const VAR_SAMPLE: u32 = 204;

const SHOP_GENERAL: u32 = 30;
const VAR_STOCK_SWORD: u32 = 301;
const VAR_STOCK_SAMPLE: u32 = 302;
const VAR_VIP_FLAG: u32 = 1;

const LOOT_CHEST: u32 = 50;

fn sample_catalog() -> SimCatalog {
    let mut interner = Interner::new();
    let vip_id = interner.intern("vip");
    assert_eq!(vip_id, id(VAR_VIP_FLAG));
    let vip_cond = compile_expr_with_interner("vip == true", &mut interner);

    SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: id(CURR_GOLD),
            name_key: id(1001),
            balance_var: id(VAR_GOLD),
            default_balance: 100,
            max_balance: 10_000,
        })
        .with_currency(CurrencyDef {
            id: id(CURR_GEMS),
            name_key: id(1002),
            balance_var: id(VAR_GEMS),
            default_balance: 5,
            max_balance: i64::MAX,
        })
        .with_item(ItemDef {
            id: id(ITEM_POTION),
            name_key: id(2001),
            description_key: Some(id(2101)),
            icon_asset: Some(id(2201)),
            count_var: id(VAR_POTION),
            default_count: 2,
            max_stack: 10,
            base_price: Some(25),
            sell_permille: 500, // sell = floor(25 * 500 / 1000) = 12
        })
        .with_item(ItemDef {
            id: id(ITEM_SWORD),
            name_key: id(2002),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_SWORD),
            default_count: 0,
            max_stack: 3,
            base_price: Some(100),
            sell_permille: 600, // sell = 60 (or override * 600 / 1000)
        })
        .with_item(ItemDef {
            id: id(ITEM_RELIC),
            name_key: id(2003),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_RELIC),
            default_count: 0,
            max_stack: 5,
            base_price: None, // quest item, not in shop
            sell_permille: 0,
        })
        .with_item(ItemDef {
            id: id(ITEM_SAMPLE),
            name_key: id(2004),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_SAMPLE),
            default_count: 0,
            max_stack: 5,
            base_price: Some(0), // free gift item
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: id(SHOP_GENERAL),
            name_key: id(3001),
            currency: id(CURR_GOLD),
            entries: vec![
                ShopEntry {
                    item: id(ITEM_POTION),
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                },
                ShopEntry {
                    item: id(ITEM_SWORD),
                    price_override: Some(120), // overrides 100; sell = 72
                    stock: Stock::Limited {
                        stock_var: id(VAR_STOCK_SWORD),
                        default_stock: 2,
                        max_stock: 5,
                    },
                    condition: Some(vip_cond),
                },
                ShopEntry {
                    item: id(ITEM_SAMPLE),
                    price_override: Some(0),
                    stock: Stock::Limited {
                        stock_var: id(VAR_STOCK_SAMPLE),
                        default_stock: 1,
                        max_stock: 1,
                    },
                    condition: None,
                },
            ],
        })
        .with_loot_table(LootTableDef {
            id: id(LOOT_CHEST),
            entries: vec![
                LootEntry {
                    reward: LootReward::Item {
                        item: id(ITEM_POTION),
                        min_qty: 1,
                        max_qty: 3,
                    },
                    weight: 70,
                },
                LootEntry {
                    reward: LootReward::Currency {
                        currency: id(CURR_GOLD),
                        min_qty: 10,
                        max_qty: 50,
                    },
                    weight: 20,
                },
                LootEntry {
                    reward: LootReward::Item {
                        item: id(ITEM_RELIC),
                        min_qty: 1,
                        max_qty: 1,
                    },
                    weight: 10,
                },
            ],
        })
        .build()
        .expect("sample catalog must be valid")
}

fn init_sample_state(cat: &SimCatalog, seed: u64) -> GameState {
    let mut state = GameState::new(seed);
    state.set(id(VAR_VIP_FLAG), Value::Bool(true)).unwrap();
    let out = cat.initialize(&mut state).unwrap();
    assert_eq!(out.variables_written, 8);
    state
}

// =============================================================================
// 1. Catalog validation battery
// =============================================================================

#[test]
fn empty_catalog_is_valid_degenerate() {
    let cat = SimCatalog::empty();
    assert_eq!(cat.currency_count(), 0);
    assert_eq!(cat.item_count(), 0);
    assert_eq!(cat.shop_count(), 0);
    assert_eq!(cat.loot_table_count(), 0);
    assert!(cat.owned_vars().is_empty());
    assert!(cat.condition_vars().is_empty());
    assert!(cat.referenced_vars().is_empty());

    let mut state = GameState::new(1);
    let h0 = state.state_hash();
    assert_eq!(cat.initialize(&mut state).unwrap().variables_written, 0);
    assert_eq!(state.state_hash(), h0);
    assert!(cat.validate_state(&state).is_valid());
}

#[test]
fn catalog_rejects_duplicates_and_dangling_references() {
    let base_curr = CurrencyDef {
        id: id(1),
        name_key: id(10),
        balance_var: id(100),
        default_balance: 0,
        max_balance: 1000,
    };
    let base_item = ItemDef {
        id: id(2),
        name_key: id(20),
        description_key: None,
        icon_asset: None,
        count_var: id(200),
        default_count: 0,
        max_stack: 10,
        base_price: Some(10),
        sell_permille: 500,
    };

    // Duplicate currency ID
    let err = SimCatalog::builder()
        .with_currency(base_curr)
        .with_currency(CurrencyDef {
            balance_var: id(101),
            ..base_curr
        })
        .build()
        .unwrap_err();
    assert_eq!(err, CatalogError::DuplicateCurrencyId { currency: id(1) });

    // Duplicate item ID
    let err = SimCatalog::builder()
        .with_item(base_item)
        .with_item(ItemDef {
            count_var: id(201),
            ..base_item
        })
        .build()
        .unwrap_err();
    assert_eq!(err, CatalogError::DuplicateItemId { item: id(2) });

    // Duplicate shop ID
    let err = SimCatalog::builder()
        .with_currency(base_curr)
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(30),
            currency: id(1),
            entries: vec![],
        })
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(31),
            currency: id(1),
            entries: vec![],
        })
        .build()
        .unwrap_err();
    assert_eq!(err, CatalogError::DuplicateShopId { shop: id(3) });

    // Duplicate item inside one shop
    let err = SimCatalog::builder()
        .with_currency(base_curr)
        .with_item(base_item)
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(30),
            currency: id(1),
            entries: vec![
                ShopEntry {
                    item: id(2),
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                },
                ShopEntry {
                    item: id(2),
                    price_override: Some(20),
                    stock: Stock::Unlimited,
                    condition: None,
                },
            ],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::DuplicateShopItem {
            shop: id(3),
            item: id(2)
        }
    );

    // Dangling shop currency
    let err = SimCatalog::builder()
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(30),
            currency: id(99),
            entries: vec![],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::UnknownShopCurrency {
            shop: id(3),
            currency: id(99)
        }
    );

    // Dangling shop item
    let err = SimCatalog::builder()
        .with_currency(base_curr)
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(30),
            currency: id(1),
            entries: vec![ShopEntry {
                item: id(99),
                price_override: Some(10),
                stock: Stock::Unlimited,
                condition: None,
            }],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::UnknownShopItem {
            shop: id(3),
            item: id(99)
        }
    );

    // Duplicate loot table ID
    let err = SimCatalog::builder()
        .with_currency(base_curr)
        .with_loot_table(LootTableDef {
            id: id(5),
            entries: vec![LootEntry {
                reward: LootReward::Currency {
                    currency: id(1),
                    min_qty: 1,
                    max_qty: 5,
                },
                weight: 1,
            }],
        })
        .with_loot_table(LootTableDef {
            id: id(5),
            entries: vec![LootEntry {
                reward: LootReward::Currency {
                    currency: id(1),
                    min_qty: 1,
                    max_qty: 5,
                },
                weight: 1,
            }],
        })
        .build()
        .unwrap_err();
    assert_eq!(err, CatalogError::DuplicateLootTableId { table: id(5) });

    // Dangling loot item / currency
    let err = SimCatalog::builder()
        .with_loot_table(LootTableDef {
            id: id(5),
            entries: vec![LootEntry {
                reward: LootReward::Item {
                    item: id(88),
                    min_qty: 1,
                    max_qty: 1,
                },
                weight: 1,
            }],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::UnknownLootItem {
            table: id(5),
            item: id(88)
        }
    );

    let err = SimCatalog::builder()
        .with_loot_table(LootTableDef {
            id: id(5),
            entries: vec![LootEntry {
                reward: LootReward::Currency {
                    currency: id(88),
                    min_qty: 1,
                    max_qty: 1,
                },
                weight: 1,
            }],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::UnknownLootCurrency {
            table: id(5),
            currency: id(88)
        }
    );
}

#[test]
fn catalog_rejects_variable_collisions_and_invalid_ids() {
    // Currency vs Item var collision
    let err = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: id(1),
            name_key: id(10),
            balance_var: id(500),
            default_balance: 0,
            max_balance: 100,
        })
        .with_item(ItemDef {
            id: id(2),
            name_key: id(20),
            description_key: None,
            icon_asset: None,
            count_var: id(500),
            default_count: 0,
            max_stack: 5,
            base_price: Some(10),
            sell_permille: 500,
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::DuplicateVariableId {
            var: id(500),
            first_owner: VarOwner::CurrencyBalance { currency: id(1) },
            second_owner: VarOwner::ItemCount { item: id(2) },
        }
    );

    // Item vs Shop stock var collision
    let err = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: id(1),
            name_key: id(10),
            balance_var: id(500),
            default_balance: 0,
            max_balance: 100,
        })
        .with_item(ItemDef {
            id: id(2),
            name_key: id(20),
            description_key: None,
            icon_asset: None,
            count_var: id(501),
            default_count: 0,
            max_stack: 5,
            base_price: Some(10),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: id(3),
            name_key: id(30),
            currency: id(1),
            entries: vec![ShopEntry {
                item: id(2),
                price_override: None,
                stock: Stock::Limited {
                    stock_var: id(501),
                    default_stock: 1,
                    max_stock: 5,
                },
                condition: None,
            }],
        })
        .build()
        .unwrap_err();
    assert_eq!(
        err,
        CatalogError::DuplicateVariableId {
            var: id(501),
            first_owner: VarOwner::ItemCount { item: id(2) },
            second_owner: VarOwner::ShopStock {
                shop: id(3),
                item: id(2),
            },
        }
    );

    // Id::INVALID rejected across fields
    let err = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: Id::INVALID,
            name_key: id(10),
            balance_var: id(100),
            default_balance: 0,
            max_balance: 100,
        })
        .build()
        .unwrap_err();
    assert!(matches!(err, CatalogError::InvalidId { .. }));

    let err = SimCatalog::builder()
        .with_item(ItemDef {
            id: id(1),
            name_key: id(10),
            description_key: Some(Id::INVALID),
            icon_asset: None,
            count_var: id(100),
            default_count: 0,
            max_stack: 5,
            base_price: Some(1),
            sell_permille: 500,
        })
        .build()
        .unwrap_err();
    assert!(matches!(
        err,
        CatalogError::InvalidId {
            field: "item.description_key",
            ..
        }
    ));
}

#[test]
fn catalog_rejects_invalid_bounds_prices_and_loot_shapes() {
    let valid_curr = CurrencyDef {
        id: id(1),
        name_key: id(10),
        balance_var: id(100),
        default_balance: 0,
        max_balance: 100,
    };
    let unpriced_item = ItemDef {
        id: id(2),
        name_key: id(20),
        description_key: None,
        icon_asset: None,
        count_var: id(200),
        default_count: 0,
        max_stack: 5,
        base_price: None,
        sell_permille: 500,
    };

    // Currency bounds
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(CurrencyDef {
                default_balance: -1,
                ..valid_curr
            })
            .build(),
        Err(CatalogError::InvalidCurrencyBounds { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(CurrencyDef {
                default_balance: 101,
                ..valid_curr
            })
            .build(),
        Err(CatalogError::InvalidCurrencyBounds { .. })
    ));

    // Item stack, price, permille bounds
    assert!(matches!(
        SimCatalog::builder()
            .with_item(ItemDef {
                max_stack: 0,
                ..unpriced_item
            })
            .build(),
        Err(CatalogError::InvalidItemStackBounds { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_item(ItemDef {
                default_count: 6,
                ..unpriced_item
            })
            .build(),
        Err(CatalogError::InvalidItemStackBounds { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_item(ItemDef {
                base_price: Some(-5),
                ..unpriced_item
            })
            .build(),
        Err(CatalogError::NegativeBasePrice { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_item(ItemDef {
                sell_permille: 1001,
                ..unpriced_item
            })
            .build(),
        Err(CatalogError::InvalidSellPermille { .. })
    ));

    // Shop entry missing effective price, negative override, invalid stock bounds
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_item(unpriced_item)
            .with_shop(ShopDef {
                id: id(3),
                name_key: id(30),
                currency: id(1),
                entries: vec![ShopEntry {
                    item: id(2),
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                }],
            })
            .build(),
        Err(CatalogError::MissingEffectivePrice { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_item(unpriced_item)
            .with_shop(ShopDef {
                id: id(3),
                name_key: id(30),
                currency: id(1),
                entries: vec![ShopEntry {
                    item: id(2),
                    price_override: Some(-1),
                    stock: Stock::Unlimited,
                    condition: None,
                }],
            })
            .build(),
        Err(CatalogError::NegativePriceOverride { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_item(unpriced_item)
            .with_shop(ShopDef {
                id: id(3),
                name_key: id(30),
                currency: id(1),
                entries: vec![ShopEntry {
                    item: id(2),
                    price_override: Some(10),
                    stock: Stock::Limited {
                        stock_var: id(300),
                        default_stock: 0,
                        max_stock: 0,
                    },
                    condition: None,
                }],
            })
            .build(),
        Err(CatalogError::InvalidStockBounds { .. })
    ));

    // Loot table empty, zero weight, invalid qty, max_qty > target cap
    assert!(matches!(
        SimCatalog::builder()
            .with_loot_table(LootTableDef {
                id: id(5),
                entries: vec![],
            })
            .build(),
        Err(CatalogError::EmptyLootTable { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_loot_table(LootTableDef {
                id: id(5),
                entries: vec![LootEntry {
                    reward: LootReward::Currency {
                        currency: id(1),
                        min_qty: 1,
                        max_qty: 5,
                    },
                    weight: 0,
                }],
            })
            .build(),
        Err(CatalogError::ZeroLootWeight { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_loot_table(LootTableDef {
                id: id(5),
                entries: vec![LootEntry {
                    reward: LootReward::Currency {
                        currency: id(1),
                        min_qty: 10,
                        max_qty: 5,
                    },
                    weight: 1,
                }],
            })
            .build(),
        Err(CatalogError::InvalidLootQuantity { .. })
    ));
    assert!(matches!(
        SimCatalog::builder()
            .with_currency(valid_curr)
            .with_loot_table(LootTableDef {
                id: id(5),
                entries: vec![LootEntry {
                    reward: LootReward::Currency {
                        currency: id(1),
                        min_qty: 1,
                        max_qty: 101,
                    },
                    weight: 1,
                }],
            })
            .build(),
        Err(CatalogError::LootMaxExceedsTargetCap { .. })
    ));
}

#[test]
fn catalog_enforces_all_capacity_caps() {
    // Currencies cap
    let mut b = SimCatalog::builder();
    for i in 1..=(MAX_CURRENCIES as u32 + 1) {
        b.push_currency(CurrencyDef {
            id: id(i),
            name_key: id(i),
            balance_var: id(i),
            default_balance: 0,
            max_balance: 100,
        });
    }
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::Currencies,
            ..
        })
    ));

    // Items cap
    let mut b = SimCatalog::builder();
    for i in 1..=(MAX_ITEMS as u32 + 1) {
        b.push_item(ItemDef {
            id: id(i),
            name_key: id(i),
            description_key: None,
            icon_asset: None,
            count_var: id(i),
            default_count: 0,
            max_stack: 1,
            base_price: Some(1),
            sell_permille: 500,
        });
    }
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::Items,
            ..
        })
    ));

    // Shops cap
    let mut b = SimCatalog::builder().with_currency(CurrencyDef {
        id: id(1),
        name_key: id(1),
        balance_var: id(1),
        default_balance: 0,
        max_balance: 100,
    });
    for i in 1..=(MAX_SHOPS as u32 + 1) {
        b.push_shop(ShopDef {
            id: id(i),
            name_key: id(i),
            currency: id(1),
            entries: vec![],
        });
    }
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::Shops,
            ..
        })
    ));

    // Entries per shop cap
    let mut b = SimCatalog::builder().with_currency(CurrencyDef {
        id: id(1),
        name_key: id(1),
        balance_var: id(1),
        default_balance: 0,
        max_balance: 100,
    });
    let mut entries = Vec::new();
    for i in 1..=(MAX_ENTRIES_PER_SHOP as u32 + 1) {
        b.push_item(ItemDef {
            id: id(100 + i),
            name_key: id(100 + i),
            description_key: None,
            icon_asset: None,
            count_var: id(1000 + i),
            default_count: 0,
            max_stack: 1,
            base_price: Some(1),
            sell_permille: 500,
        });
        entries.push(ShopEntry {
            item: id(100 + i),
            price_override: None,
            stock: Stock::Unlimited,
            condition: None,
        });
    }
    b.push_shop(ShopDef {
        id: id(1),
        name_key: id(1),
        currency: id(1),
        entries,
    });
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::EntriesPerShop,
            ..
        })
    ));

    // Loot tables cap
    let mut b = SimCatalog::builder().with_currency(CurrencyDef {
        id: id(1),
        name_key: id(1),
        balance_var: id(1),
        default_balance: 0,
        max_balance: 100,
    });
    for i in 1..=(MAX_LOOT_TABLES as u32 + 1) {
        b.push_loot_table(LootTableDef {
            id: id(i),
            entries: vec![LootEntry {
                reward: LootReward::Currency {
                    currency: id(1),
                    min_qty: 1,
                    max_qty: 1,
                },
                weight: 1,
            }],
        });
    }
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::LootTables,
            ..
        })
    ));

    // Entries per loot table cap
    let mut b = SimCatalog::builder().with_currency(CurrencyDef {
        id: id(1),
        name_key: id(1),
        balance_var: id(1),
        default_balance: 0,
        max_balance: 100,
    });
    let entries: Vec<_> = (0..=MAX_ENTRIES_PER_LOOT_TABLE)
        .map(|_| LootEntry {
            reward: LootReward::Currency {
                currency: id(1),
                min_qty: 1,
                max_qty: 1,
            },
            weight: 1,
        })
        .collect();
    b.push_loot_table(LootTableDef { id: id(1), entries });
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::EntriesPerLootTable,
            ..
        })
    ));
}

#[test]
fn owned_condition_and_referenced_vars_split_is_exact() {
    let cat = sample_catalog();
    assert_eq!(
        cat.owned_vars(),
        &[
            id(VAR_GOLD),
            id(VAR_GEMS),
            id(VAR_POTION),
            id(VAR_SWORD),
            id(VAR_RELIC),
            id(VAR_SAMPLE),
            id(VAR_STOCK_SWORD),
            id(VAR_STOCK_SAMPLE),
        ]
    );
    assert_eq!(cat.condition_vars(), &[id(VAR_VIP_FLAG)]);
    assert_eq!(
        cat.referenced_vars(),
        &[
            id(VAR_VIP_FLAG),
            id(VAR_GOLD),
            id(VAR_GEMS),
            id(VAR_POTION),
            id(VAR_SWORD),
            id(VAR_RELIC),
            id(VAR_SAMPLE),
            id(VAR_STOCK_SWORD),
            id(VAR_STOCK_SAMPLE),
        ]
    );
}

// =============================================================================
// 2. Initialize idempotence, non-overwrite, and atomicity
// =============================================================================

#[test]
fn initialize_idempotent_non_overwriting_and_atomic() {
    let cat = sample_catalog();
    let mut state = GameState::new(7);

    // Pre-populate one valid variable; initialize must preserve it and fill the remaining 7.
    state.set(id(VAR_GOLD), Value::Int(777)).unwrap();
    let out1 = cat.initialize(&mut state).unwrap();
    assert_eq!(out1.variables_written, 7);
    assert_eq!(cat.balance(&state, id(CURR_GOLD)).unwrap(), 777);
    assert_eq!(cat.balance(&state, id(CURR_GEMS)).unwrap(), 5);
    assert_eq!(cat.count(&state, id(ITEM_POTION)).unwrap(), 2);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(2)
    );
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_POTION))
            .unwrap(),
        None
    );

    // Second call is a strict no-op.
    let h_before = state.state_hash();
    let out2 = cat.initialize(&mut state).unwrap();
    assert_eq!(out2.variables_written, 0);
    assert_eq!(state.state_hash(), h_before);

    // Atomicity: corrupt variable causes failure with zero writes to missing vars.
    let mut bad_state = GameState::new(7);
    bad_state
        .set(id(VAR_STOCK_SAMPLE), Value::Int(999))
        .unwrap(); // max_stock is 1
    let bad_hash = bad_state.state_hash();
    let err = cat.initialize(&mut bad_state).unwrap_err();
    assert!(matches!(err, SimError::CorruptStock { .. }));
    assert_eq!(bad_state.state_hash(), bad_hash);
    assert!(!bad_state.contains(id(VAR_GOLD)));
}

// =============================================================================
// 3. Currency & Item add/remove bounds + i64 extremes
// =============================================================================

#[test]
fn currency_and_item_bounds_and_i64_extremes() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 11);

    // Validated zero no-op
    let h0 = state.state_hash();
    let noop = cat.add_currency(&mut state, id(CURR_GOLD), 0).unwrap();
    assert_eq!(noop.before, 100);
    assert_eq!(noop.after, 100);
    assert_eq!(state.state_hash(), h0);

    // Negative amount rejected
    let err = cat.add_currency(&mut state, id(CURR_GOLD), -1).unwrap_err();
    assert_eq!(
        err,
        SimError::InvalidAmount {
            currency: id(CURR_GOLD),
            amount: -1
        }
    );
    assert_eq!(state.state_hash(), h0);

    // InsufficientFunds carries exact amounts
    let err = cat
        .remove_currency(&mut state, id(CURR_GOLD), 101)
        .unwrap_err();
    assert_eq!(
        err,
        SimError::InsufficientFunds {
            currency: id(CURR_GOLD),
            available: 100,
            requested: 101
        }
    );
    assert_eq!(state.state_hash(), h0);

    // CurrencyCapExceeded carries exact i128 attempted
    let err = cat
        .add_currency(&mut state, id(CURR_GOLD), 9_901)
        .unwrap_err();
    assert_eq!(
        err,
        SimError::CurrencyCapExceeded {
            currency: id(CURR_GOLD),
            current: 100,
            max_balance: 10_000,
            attempted: 10_001
        }
    );
    assert_eq!(state.state_hash(), h0);

    // i64::MAX extreme on CURR_GEMS (default 5, max i64::MAX)
    let ok = cat
        .add_currency(&mut state, id(CURR_GEMS), i64::MAX - 5)
        .unwrap();
    assert_eq!(ok.after, i64::MAX);
    let h_max = state.state_hash();
    let err = cat
        .add_currency(&mut state, id(CURR_GEMS), i64::MAX)
        .unwrap_err();
    assert_eq!(
        err,
        SimError::CurrencyCapExceeded {
            currency: id(CURR_GEMS),
            current: i64::MAX,
            max_balance: i64::MAX,
            attempted: i128::from(i64::MAX) * 2,
        }
    );
    assert_eq!(state.state_hash(), h_max);

    // Item bounds: add, remove, InventoryFull, InsufficientItems
    let ok = cat.add_item(&mut state, id(ITEM_POTION), 8).unwrap();
    assert_eq!((ok.before, ok.after), (2, 10));
    let h_full = state.state_hash();
    let err = cat.add_item(&mut state, id(ITEM_POTION), 1).unwrap_err();
    assert_eq!(
        err,
        SimError::InventoryFull {
            item: id(ITEM_POTION),
            current: 10,
            max_stack: 10,
            requested: 1,
        }
    );
    assert_eq!(state.state_hash(), h_full);

    let err = cat
        .remove_item(&mut state, id(ITEM_POTION), 11)
        .unwrap_err();
    assert_eq!(
        err,
        SimError::InsufficientItems {
            item: id(ITEM_POTION),
            available: 10,
            requested: 11,
        }
    );
    assert_eq!(state.state_hash(), h_full);
}

// =============================================================================
// 4. Buy, Sell, Sell Rounding Floor, Conditions, Stock
// =============================================================================

#[test]
fn sell_price_floor_rounding_pinned_cases() {
    let cases = [
        (1i64, 500u32, 0i64),
        (3, 500, 1),
        (100, 333, 33),
        (999, 500, 499),
        (0, 1000, 0),
        (100, 0, 0),
        (i64::MAX, 1000, i64::MAX),
        (i64::MAX, 500, i64::MAX / 2),
    ];
    for (idx, (price, permille, expected)) in cases.into_iter().enumerate() {
        let cat = SimCatalog::builder()
            .with_currency(CurrencyDef {
                id: id(1),
                name_key: id(1),
                balance_var: id(10),
                default_balance: 0,
                max_balance: i64::MAX,
            })
            .with_item(ItemDef {
                id: id(2),
                name_key: id(2),
                description_key: None,
                icon_asset: None,
                count_var: id(20),
                default_count: 0,
                max_stack: 10,
                base_price: Some(price),
                sell_permille: permille,
            })
            .with_shop(ShopDef {
                id: id(3),
                name_key: id(3),
                currency: id(1),
                entries: vec![ShopEntry {
                    item: id(2),
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                }],
            })
            .build()
            .unwrap();
        assert_eq!(
            cat.sell_price(id(3), id(2)).unwrap(),
            expected,
            "case {idx}: price={price}, permille={permille}"
        );
    }
}

#[test]
fn buy_sell_conditions_stock_and_free_items() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 19);

    // Pure price queries work regardless of condition state
    state.set(id(VAR_VIP_FLAG), Value::Bool(false)).unwrap();
    assert_eq!(cat.price(id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(), 120);
    assert_eq!(
        cat.sell_price(id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        72
    );

    // shop_entries reports locked status accurately
    let entries = cat.shop_entries(&state, id(SHOP_GENERAL)).unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries[0].unlocked); // potion
    assert!(!entries[1].unlocked); // sword locked when vip == false
    assert_eq!(entries[1].stock, Some(2));

    // Buying locked item fails cleanly with state unchanged
    cat.add_currency(&mut state, id(CURR_GOLD), 500).unwrap();
    let h_locked = state.state_hash();
    assert_eq!(
        cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1)
            .unwrap_err(),
        SimError::EntryLocked {
            shop: id(SHOP_GENERAL),
            item: id(ITEM_SWORD),
        }
    );
    assert_eq!(state.state_hash(), h_locked);

    // Condition error (missing variable) propagates typed with source()
    state.remove(id(VAR_VIP_FLAG));
    let h_cond_err = state.state_hash();
    let err = cat
        .buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1)
        .unwrap_err();
    assert!(matches!(err, SimError::EntryConditionError { .. }));
    assert!(err.source().is_some());
    assert_eq!(state.state_hash(), h_cond_err);

    // Unlock VIP and buy 2 swords (drains limited stock 2 -> 0)
    state.set(id(VAR_VIP_FLAG), Value::Bool(true)).unwrap();
    let tx = cat
        .buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 2)
        .unwrap();
    assert_eq!(tx.net_currency_delta, -240);
    assert_eq!(tx.balance_before, 600);
    assert_eq!(tx.balance_after, 360);
    assert_eq!(cat.count(&state, id(ITEM_SWORD)).unwrap(), 2);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(0)
    );

    // Out of stock on 3rd sword
    let h_oos = state.state_hash();
    assert_eq!(
        cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1)
            .unwrap_err(),
        SimError::OutOfStock {
            shop: id(SHOP_GENERAL),
            item: id(ITEM_SWORD),
            available: 0,
            requested: 1,
        }
    );
    assert_eq!(state.state_hash(), h_oos);

    // Selling 1 sword credits 72 gold and does NOT replenish limited stock
    let sell_tx = cat
        .sell(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1)
        .unwrap();
    assert_eq!(sell_tx.net_currency_delta, 72);
    assert_eq!(sell_tx.balance_after, 432);
    assert_eq!(cat.count(&state, id(ITEM_SWORD)).unwrap(), 1);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(0)
    );

    // Free item (price 0) succeeds with 0 currency delta and decrements stock
    let free_tx = cat
        .buy(&mut state, id(SHOP_GENERAL), id(ITEM_SAMPLE), 1)
        .unwrap();
    assert_eq!(free_tx.net_currency_delta, 0);
    assert_eq!(free_tx.balance_after, 432);
    assert_eq!(cat.count(&state, id(ITEM_SAMPLE)).unwrap(), 1);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SAMPLE))
            .unwrap(),
        Some(0)
    );

    // Selling an item not listed in the shop fails with UnknownShopEntry
    let h_unlisted = state.state_hash();
    assert_eq!(
        cat.sell(&mut state, id(SHOP_GENERAL), id(ITEM_RELIC), 1)
            .unwrap_err(),
        SimError::UnknownShopEntry {
            shop: id(SHOP_GENERAL),
            item: id(ITEM_RELIC),
        }
    );
    assert_eq!(state.state_hash(), h_unlisted);
}

// =============================================================================
// 5. Multi-line cart all-or-nothing, trade-in netting, duplicate rejection
// =============================================================================

#[test]
fn transact_cart_netting_atomicity_and_duplicate_rejection() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 23);

    // Player starts with 100 gold and 2 potions (sell price 12 each -> +24 gold).
    // Sword costs 120 gold. Player CANNOT afford sword alone (100 < 120),
    // but CAN afford it via trade-in cart (100 + 24 - 120 = 4 gold)!
    let h_before_solo = state.state_hash();
    assert!(matches!(
        cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1),
        Err(SimError::InsufficientFunds {
            available: 100,
            requested: 120,
            ..
        })
    ));
    assert_eq!(state.state_hash(), h_before_solo);

    let tx = cat
        .transact(
            &mut state,
            id(SHOP_GENERAL),
            &[
                TradeLine {
                    kind: TradeKind::Buy,
                    item: id(ITEM_SWORD),
                    qty: 1,
                },
                TradeLine {
                    kind: TradeKind::Sell,
                    item: id(ITEM_POTION),
                    qty: 2,
                },
            ],
        )
        .unwrap();
    assert_eq!(tx.lines.len(), 2);
    assert_eq!(tx.net_currency_delta, -96);
    assert_eq!(tx.balance_before, 100);
    assert_eq!(tx.balance_after, 4);
    assert_eq!(cat.count(&state, id(ITEM_SWORD)).unwrap(), 1);
    assert_eq!(cat.count(&state, id(ITEM_POTION)).unwrap(), 0);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(1)
    );

    // All-or-nothing: line 1 valid (sell sword), line 2 fails (out of stock sample x2) -> zero writes
    let h_atomic = state.state_hash();
    let err = cat
        .transact(
            &mut state,
            id(SHOP_GENERAL),
            &[
                TradeLine {
                    kind: TradeKind::Sell,
                    item: id(ITEM_SWORD),
                    qty: 1,
                },
                TradeLine {
                    kind: TradeKind::Buy,
                    item: id(ITEM_SAMPLE),
                    qty: 2,
                },
            ],
        )
        .unwrap_err();
    assert!(matches!(err, SimError::OutOfStock { .. }));
    assert_eq!(state.state_hash(), h_atomic);

    // Duplicate item in cart rejected
    let err = cat
        .transact(
            &mut state,
            id(SHOP_GENERAL),
            &[
                TradeLine {
                    kind: TradeKind::Sell,
                    item: id(ITEM_SWORD),
                    qty: 1,
                },
                TradeLine {
                    kind: TradeKind::Buy,
                    item: id(ITEM_SWORD),
                    qty: 1,
                },
            ],
        )
        .unwrap_err();
    assert_eq!(
        err,
        SimError::DuplicateTradeItem {
            shop: id(SHOP_GENERAL),
            item: id(ITEM_SWORD),
        }
    );
    assert_eq!(state.state_hash(), h_atomic);

    // Empty cart and zero qty rejected
    assert_eq!(
        cat.transact(&mut state, id(SHOP_GENERAL), &[]).unwrap_err(),
        SimError::EmptyTransaction {
            shop: id(SHOP_GENERAL)
        }
    );
    assert_eq!(
        cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_POTION), 0)
            .unwrap_err(),
        SimError::ZeroQuantity {
            context: "transact",
            target: id(ITEM_POTION),
        }
    );
    assert_eq!(state.state_hash(), h_atomic);
}

// =============================================================================
// 6. Grant bundle atomicity
// =============================================================================

#[test]
fn grant_bundle_is_atomic_and_sums_duplicates() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 31);

    // Empty grant slice is a valid no-op
    let h0 = state.state_hash();
    let empty = cat.grant(&mut state, &[]).unwrap();
    assert!(empty.currencies.is_empty());
    assert!(empty.items.is_empty());
    assert_eq!(state.state_hash(), h0);

    // Duplicate item entries summed in pre-flight: potion count=2, max=10; +5 and +4 = +9 -> 11 > 10!
    let err = cat
        .grant(
            &mut state,
            &[
                Grant::Currency {
                    currency: id(CURR_GOLD),
                    amount: 50,
                },
                Grant::Item {
                    item: id(ITEM_POTION),
                    qty: 5,
                },
                Grant::Item {
                    item: id(ITEM_POTION),
                    qty: 4,
                },
            ],
        )
        .unwrap_err();
    assert_eq!(
        err,
        SimError::InventoryFull {
            item: id(ITEM_POTION),
            current: 2,
            max_stack: 10,
            requested: 9,
        }
    );
    assert_eq!(state.state_hash(), h0);

    // Valid multi-item + currency grant
    let out = cat
        .grant(
            &mut state,
            &[
                Grant::Currency {
                    currency: id(CURR_GOLD),
                    amount: 50,
                },
                Grant::Item {
                    item: id(ITEM_POTION),
                    qty: 3,
                },
                Grant::Item {
                    item: id(ITEM_RELIC),
                    qty: 2,
                },
            ],
        )
        .unwrap();
    assert_eq!(out.currencies.len(), 1);
    assert_eq!(out.currencies[0].before, 100);
    assert_eq!(out.currencies[0].after, 150);
    assert_eq!(out.items.len(), 2);
    assert_eq!(cat.count(&state, id(ITEM_POTION)).unwrap(), 5);
    assert_eq!(cat.count(&state, id(ITEM_RELIC)).unwrap(), 2);
}

// =============================================================================
// 7. Loot determinism, pinned vectors, weight distribution, RNG-untouched failure
// =============================================================================

#[test]
fn loot_determinism_pinned_vectors_and_constant_stream_consumption() {
    let cat = sample_catalog();

    // Pinned vector for seed 42:
    // Canonical entry order in LOOT_CHEST:
    //   idx 0: Item(10, 1..=3) weight 70
    //   idx 1: Item(12, 1..=1) weight 10
    //   idx 2: Currency(1, 10..=50) weight 20
    let mut s42 = init_sample_state(&cat, 42);
    let r1 = cat.roll_loot(&mut s42, id(LOOT_CHEST)).unwrap();
    let r2 = cat.roll_loot(&mut s42, id(LOOT_CHEST)).unwrap();
    let r3 = cat.roll_loot(&mut s42, id(LOOT_CHEST)).unwrap();

    // Re-running on a fresh state with seed 42 must match bit-for-bit.
    let mut s42_b = init_sample_state(&cat, 42);
    assert_eq!(cat.roll_loot(&mut s42_b, id(LOOT_CHEST)).unwrap(), r1);
    assert_eq!(cat.roll_loot(&mut s42_b, id(LOOT_CHEST)).unwrap(), r2);
    assert_eq!(cat.roll_loot(&mut s42_b, id(LOOT_CHEST)).unwrap(), r3);
    assert_eq!(s42.state_hash(), s42_b.state_hash());

    // Pin exact deterministic vectors for seed 42 (independently verified against SplitMix64 + xoshiro256**).
    assert_eq!(r1.entry_index, 0);
    assert_eq!(
        r1.award,
        LootAward::Item {
            item: id(ITEM_POTION),
            qty: 1,
            count_before: 2,
            count_after: 3,
        }
    );
    assert_eq!(r2.entry_index, 0);
    assert_eq!(
        r2.award,
        LootAward::Item {
            item: id(ITEM_POTION),
            qty: 3,
            count_before: 3,
            count_after: 6,
        }
    );
    assert_eq!(r3.entry_index, 1);
    assert_eq!(
        r3.award,
        LootAward::Item {
            item: id(ITEM_RELIC),
            qty: 1,
            count_before: 0,
            count_after: 1,
        }
    );
    assert_eq!(
        s42.rng().state(),
        [
            0x78c8_746f_aa0e_fe8c,
            0x741e_f06a_280f_653d,
            0x0afd_49f3_dc0b_e7b1,
            0x9da5_20de_f33a_2064,
        ]
    );

    // Pinned vector for seed 0:
    let mut s0 = init_sample_state(&cat, 0);
    let r0 = cat.roll_loot(&mut s0, id(LOOT_CHEST)).unwrap();
    assert_eq!(r0.entry_index, 0);
    assert_eq!(
        r0.award,
        LootAward::Item {
            item: id(ITEM_POTION),
            qty: 3,
            count_before: 2,
            count_after: 5,
        }
    );

    // Constant RNG stream draw check: min == max (1..=1) STILL consumes Draw 2,
    // advancing RNG by exactly 2 draws (identical to min=1..=5).
    let cat_fixed = SimCatalog::builder()
        .with_item(ItemDef {
            id: id(1),
            name_key: id(1),
            description_key: None,
            icon_asset: None,
            count_var: id(10),
            default_count: 0,
            max_stack: 10,
            base_price: None,
            sell_permille: 0,
        })
        .with_loot_table(LootTableDef {
            id: id(1),
            entries: vec![LootEntry {
                reward: LootReward::Item {
                    item: id(1),
                    min_qty: 1,
                    max_qty: 1,
                },
                weight: 10,
            }],
        })
        .build()
        .unwrap();
    let mut sf = GameState::new(99);
    cat_fixed.initialize(&mut sf).unwrap();
    let _ = cat_fixed.roll_loot(&mut sf, id(1)).unwrap();

    let mut expected_rng = vn_core::Rng::from_seed(99);
    let _ = expected_rng.next_range(0, 10).unwrap();
    let _ = expected_rng.next_range_inclusive(1, 1).unwrap();
    assert_eq!(sf.rng().state(), expected_rng.state());
}

#[test]
fn loot_weight_distribution_and_failed_roll_leaves_rng_untouched() {
    let cat = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: id(1),
            name_key: id(1),
            balance_var: id(10),
            default_balance: 0,
            max_balance: 1_000_000,
        })
        .with_item(ItemDef {
            id: id(2),
            name_key: id(2),
            description_key: None,
            icon_asset: None,
            count_var: id(20),
            default_count: 0,
            max_stack: 10_000,
            base_price: None,
            sell_permille: 0,
        })
        .with_item(ItemDef {
            id: id(3),
            name_key: id(3),
            description_key: None,
            icon_asset: None,
            count_var: id(30),
            default_count: 0,
            max_stack: 10_000,
            base_price: None,
            sell_permille: 0,
        })
        .with_loot_table(LootTableDef {
            id: id(1),
            entries: vec![
                LootEntry {
                    reward: LootReward::Item {
                        item: id(2),
                        min_qty: 1,
                        max_qty: 1,
                    },
                    weight: 70,
                },
                LootEntry {
                    reward: LootReward::Item {
                        item: id(3),
                        min_qty: 1,
                        max_qty: 1,
                    },
                    weight: 20,
                },
                LootEntry {
                    reward: LootReward::Currency {
                        currency: id(1),
                        min_qty: 10,
                        max_qty: 20,
                    },
                    weight: 10,
                },
            ],
        })
        .build()
        .unwrap();

    let mut state = GameState::new(1337);
    cat.initialize(&mut state).unwrap();
    let mut hits = [0u32; 3];
    for _ in 0..1_000 {
        let out = cat.roll_loot(&mut state, id(1)).unwrap();
        hits[out.entry_index] += 1;
        if let LootAward::Currency { amount, .. } = out.award {
            assert!((10..=20).contains(&amount));
        }
    }
    // Deterministic exact pinned counts for seed 1337 (matches 700/200/100 expectation).
    assert_eq!(hits, [701, 196, 103]);

    // Failed roll pre-flight leaves RNG stream and state_hash bit-identical!
    let cat2 = sample_catalog();
    let mut st = init_sample_state(&cat2, 42);
    // Potion max_stack=10; LOOT_CHEST potion max_qty=3. Set potion count=8 so 8+3=11 > 10.
    cat2.add_item(&mut st, id(ITEM_POTION), 6).unwrap();
    let rng_before = st.rng().state();
    let hash_before = st.state_hash();
    let err = cat2.roll_loot(&mut st, id(LOOT_CHEST)).unwrap_err();
    assert_eq!(
        err,
        SimError::InventoryFull {
            item: id(ITEM_POTION),
            current: 8,
            max_stack: 10,
            requested: 3,
        }
    );
    assert_eq!(st.rng().state(), rng_before);
    assert_eq!(st.state_hash(), hash_before);
}

// =============================================================================
// 8. Restock
// =============================================================================

#[test]
fn restock_resets_limited_entries_atomically() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 55);
    cat.add_currency(&mut state, id(CURR_GOLD), 500).unwrap();

    // Drain both limited entries
    cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 2)
        .unwrap();
    cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SAMPLE), 1)
        .unwrap();
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(0)
    );
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SAMPLE))
            .unwrap(),
        Some(0)
    );

    let out = cat.restock(&mut state, id(SHOP_GENERAL)).unwrap();
    assert_eq!(out.entries_restocked, 2);
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SWORD)).unwrap(),
        Some(2)
    );
    assert_eq!(
        cat.stock(&state, id(SHOP_GENERAL), id(ITEM_SAMPLE))
            .unwrap(),
        Some(1)
    );

    // Atomicity: corrupt second stock var prevents first from being overwritten
    cat.buy(&mut state, id(SHOP_GENERAL), id(ITEM_SWORD), 1)
        .unwrap();
    state.set(id(VAR_STOCK_SAMPLE), Value::Int(-5)).unwrap();
    let h_corrupt = state.state_hash();
    assert!(matches!(
        cat.restock(&mut state, id(SHOP_GENERAL)),
        Err(SimError::CorruptStock { .. })
    ));
    assert_eq!(state.state_hash(), h_corrupt);
}

// =============================================================================
// 9. Content-hash insertion-order invariance
// =============================================================================

#[test]
fn content_hash_is_insertion_order_and_whitespace_invariant() {
    let cat_a = sample_catalog();

    let mut interner = Interner::new();
    let _ = interner.intern("vip");
    let vip_cond_spaced = compile_expr_with_interner("   vip   ==   true   ", &mut interner);
    let cat_b = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: id(CURR_GEMS),
            name_key: id(1002),
            balance_var: id(VAR_GEMS),
            default_balance: 5,
            max_balance: i64::MAX,
        })
        .with_currency(CurrencyDef {
            id: id(CURR_GOLD),
            name_key: id(1001),
            balance_var: id(VAR_GOLD),
            default_balance: 100,
            max_balance: 10_000,
        })
        .with_item(ItemDef {
            id: id(ITEM_SAMPLE),
            name_key: id(2004),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_SAMPLE),
            default_count: 0,
            max_stack: 5,
            base_price: Some(0),
            sell_permille: 500,
        })
        .with_item(ItemDef {
            id: id(ITEM_RELIC),
            name_key: id(2003),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_RELIC),
            default_count: 0,
            max_stack: 5,
            base_price: None,
            sell_permille: 0,
        })
        .with_item(ItemDef {
            id: id(ITEM_SWORD),
            name_key: id(2002),
            description_key: None,
            icon_asset: None,
            count_var: id(VAR_SWORD),
            default_count: 0,
            max_stack: 3,
            base_price: Some(100),
            sell_permille: 600,
        })
        .with_item(ItemDef {
            id: id(ITEM_POTION),
            name_key: id(2001),
            description_key: Some(id(2101)),
            icon_asset: Some(id(2201)),
            count_var: id(VAR_POTION),
            default_count: 2,
            max_stack: 10,
            base_price: Some(25),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: id(SHOP_GENERAL),
            name_key: id(3001),
            currency: id(CURR_GOLD),
            entries: vec![
                ShopEntry {
                    item: id(ITEM_SAMPLE),
                    price_override: Some(0),
                    stock: Stock::Limited {
                        stock_var: id(VAR_STOCK_SAMPLE),
                        default_stock: 1,
                        max_stock: 1,
                    },
                    condition: None,
                },
                ShopEntry {
                    item: id(ITEM_SWORD),
                    price_override: Some(120),
                    stock: Stock::Limited {
                        stock_var: id(VAR_STOCK_SWORD),
                        default_stock: 2,
                        max_stock: 5,
                    },
                    condition: Some(vip_cond_spaced),
                },
                ShopEntry {
                    item: id(ITEM_POTION),
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                },
            ],
        })
        .with_loot_table(LootTableDef {
            id: id(LOOT_CHEST),
            entries: vec![
                LootEntry {
                    reward: LootReward::Item {
                        item: id(ITEM_RELIC),
                        min_qty: 1,
                        max_qty: 1,
                    },
                    weight: 10,
                },
                LootEntry {
                    reward: LootReward::Currency {
                        currency: id(CURR_GOLD),
                        min_qty: 10,
                        max_qty: 50,
                    },
                    weight: 20,
                },
                LootEntry {
                    reward: LootReward::Item {
                        item: id(ITEM_POTION),
                        min_qty: 1,
                        max_qty: 3,
                    },
                    weight: 70,
                },
            ],
        })
        .build()
        .unwrap();

    assert_eq!(cat_a.content_hash(), cat_b.content_hash());
}

// =============================================================================
// 10. Hostile state battery & collect-all validate_state
// =============================================================================

#[test]
fn hostile_state_battery_typed_errors_no_panics() {
    let cat = sample_catalog();

    // Uninitialized state
    let empty_state = GameState::new(1);
    assert!(matches!(
        cat.balance(&empty_state, id(CURR_GOLD)),
        Err(SimError::NotInitialized {
            field: SimField::CurrencyBalance(_),
            ..
        })
    ));
    let report = cat.validate_state(&empty_state);
    assert!(!report.is_valid());
    assert_eq!(report.len(), 8);

    // Partially initialized + multiple corruptions collected together
    let mut hostile = GameState::new(1);
    hostile
        .set(id(VAR_GOLD), Value::Str("rich".to_string()))
        .unwrap();
    hostile.set(id(VAR_GEMS), Value::Int(-1)).unwrap();
    hostile.set(id(VAR_POTION), Value::Int(i64::MAX)).unwrap();
    hostile.set(id(VAR_STOCK_SWORD), Value::Null).unwrap();
    // Remaining 4 owned vars omitted -> PartiallyInitialized

    let report = cat.validate_state(&hostile);
    assert!(!report.is_valid());
    assert!(report.issues().iter().any(|e| matches!(
        e,
        SimError::StateError {
            field: SimField::CurrencyBalance(_),
            ..
        }
    )));
    assert!(report
        .issues()
        .iter()
        .any(|e| matches!(e, SimError::CorruptBalance { .. })));
    assert!(report
        .issues()
        .iter()
        .any(|e| matches!(e, SimError::CorruptItemCount { .. })));
    assert!(report.issues().iter().any(|e| matches!(
        e,
        SimError::StateError {
            field: SimField::ShopStock { .. },
            ..
        }
    )));
    assert!(report.issues().iter().any(|e| matches!(
        e,
        SimError::PartiallyInitialized {
            present_count: 4,
            expected_count: 8,
            ..
        }
    )));

    // Invalid IDs & unknown IDs return typed errors with zero mutations
    let mut state = init_sample_state(&cat, 1);
    let h = state.state_hash();
    assert!(matches!(
        cat.balance(&state, Id::INVALID),
        Err(SimError::InvalidId { .. })
    ));
    assert!(matches!(
        cat.balance(&state, id(999)),
        Err(SimError::UnknownCurrency { .. })
    ));
    assert!(matches!(
        cat.count(&state, id(999)),
        Err(SimError::UnknownItem { .. })
    ));
    assert!(matches!(
        cat.stock(&state, id(999), id(ITEM_POTION)),
        Err(SimError::UnknownShop { .. })
    ));
    assert!(matches!(
        cat.roll_loot(&mut state, id(999)),
        Err(SimError::UnknownLootTable { .. })
    ));
    assert_eq!(state.state_hash(), h);
}

// =============================================================================
// 11. Save / Snapshot / Rollback proof (including RNG stream position)
// =============================================================================

#[test]
fn save_snapshot_and_rollback_revert_buy_and_loot_including_rng() {
    let cat = sample_catalog();
    let mut state = init_sample_state(&cat, 42);

    let mut rollback = Rollback::with_capacity(8).unwrap();
    rollback.checkpoint(&state);
    let snapshot = state.to_snapshot();
    let hash_before = state.state_hash();
    let rng_before = state.rng().state();

    // Perform buy + loot
    let tx1 = cat
        .buy(&mut state, id(SHOP_GENERAL), id(ITEM_POTION), 1)
        .unwrap();
    let loot1 = cat.roll_loot(&mut state, id(LOOT_CHEST)).unwrap();
    let hash_after = state.state_hash();
    assert_ne!(hash_after, hash_before);
    assert_ne!(state.rng().state(), rng_before);

    // 1. Rollback restore reverts state_hash and RNG stream bit-for-bit
    let mut restored_rb = state.clone();
    assert!(rollback.undo(&mut restored_rb));
    assert_eq!(restored_rb.state_hash(), hash_before);
    assert_eq!(restored_rb.rng().state(), rng_before);

    // Replaying exact same buy + loot yields identical outcomes and final hash
    let tx2 = cat
        .buy(&mut restored_rb, id(SHOP_GENERAL), id(ITEM_POTION), 1)
        .unwrap();
    let loot2 = cat.roll_loot(&mut restored_rb, id(LOOT_CHEST)).unwrap();
    assert_eq!(tx2, tx1);
    assert_eq!(loot2, loot1);
    assert_eq!(restored_rb.state_hash(), hash_after);

    // 2. Snapshot restore also reverts state_hash and RNG stream bit-for-bit
    let mut restored_snap = GameState::from_snapshot(&snapshot).unwrap();
    assert_eq!(restored_snap.state_hash(), hash_before);
    assert_eq!(restored_snap.rng().state(), rng_before);
    let tx3 = cat
        .buy(&mut restored_snap, id(SHOP_GENERAL), id(ITEM_POTION), 1)
        .unwrap();
    let loot3 = cat.roll_loot(&mut restored_snap, id(LOOT_CHEST)).unwrap();
    assert_eq!(tx3, tx1);
    assert_eq!(loot3, loot1);
    assert_eq!(restored_snap.state_hash(), hash_after);
}

// ---------------------------------------------------------------------------
// Phase 2: Crafting Recipes (RecipeDef, can_craft, atomic craft)
// ---------------------------------------------------------------------------

fn parse_expr(src: &str, interner: &mut Interner) -> Expr {
    compile_expr_with_interner(src, interner)
}

fn make_currency(cid: u32, var: u32, default_balance: i64, max_balance: i64) -> CurrencyDef {
    CurrencyDef {
        id: id(cid),
        name_key: id(cid),
        balance_var: id(var),
        default_balance,
        max_balance,
    }
}

fn make_item(
    iid: u32,
    var: u32,
    default_count: u32,
    max_stack: u32,
    base_price: Option<i64>,
    sell_permille: u32,
) -> ItemDef {
    ItemDef {
        id: id(iid),
        name_key: id(iid),
        description_key: None,
        icon_asset: None,
        count_var: id(var),
        default_count,
        max_stack,
        base_price,
        sell_permille,
    }
}

#[test]
fn recipe_catalog_validation_caps_and_hash_invariance() {
    let mut interner = Interner::new();
    let unlocked_var = interner.intern("has_kettle");
    let cond_a = parse_expr("has_kettle == true", &mut interner);
    let cond_b = parse_expr("  has_kettle==true  ", &mut interner);

    let curr1 = make_currency(1, 100, 50, 1000);
    let curr2 = make_currency(2, 101, 50, 1000);
    let item1 = make_item(10, 200, 5, 10, Some(10), 500);
    let item2 = make_item(11, 201, 5, 10, Some(10), 500);
    let item3 = make_item(12, 202, 0, 5, Some(25), 500);

    let r1 = RecipeDef {
        id: id(50),
        inputs: vec![
            RecipeItem {
                item: id(11),
                qty: 2,
            },
            RecipeItem {
                item: id(10),
                qty: 1,
            },
        ],
        currency_costs: vec![
            RecipeCurrencyCost {
                currency: id(2),
                amount: 5,
            },
            RecipeCurrencyCost {
                currency: id(1),
                amount: 10,
            },
        ],
        outputs: vec![RecipeItem {
            item: id(12),
            qty: 1,
        }],
        time_cost: 15,
        condition: Some(cond_a),
    };
    let r1_reordered = RecipeDef {
        id: id(50),
        inputs: vec![
            RecipeItem {
                item: id(10),
                qty: 1,
            },
            RecipeItem {
                item: id(11),
                qty: 2,
            },
        ],
        currency_costs: vec![
            RecipeCurrencyCost {
                currency: id(1),
                amount: 10,
            },
            RecipeCurrencyCost {
                currency: id(2),
                amount: 5,
            },
        ],
        outputs: vec![RecipeItem {
            item: id(12),
            qty: 1,
        }],
        time_cost: 15,
        condition: Some(cond_b),
    };
    let r2 = RecipeDef {
        id: id(60),
        inputs: vec![],
        currency_costs: vec![],
        outputs: vec![RecipeItem {
            item: id(12),
            qty: 2,
        }],
        time_cost: 0,
        condition: None,
    };

    let cat_a = SimCatalog::builder()
        .with_currency(curr1)
        .with_currency(curr2)
        .with_item(item1)
        .with_item(item2)
        .with_item(item3)
        .with_recipe(r1.clone())
        .with_recipe(r2.clone())
        .build()
        .unwrap();
    let cat_b = SimCatalog::builder()
        .with_currency(curr2)
        .with_currency(curr1)
        .with_item(item3)
        .with_item(item2)
        .with_item(item1)
        .with_recipe(r2.clone())
        .with_recipe(r1_reordered)
        .build()
        .unwrap();

    assert_eq!(cat_a.content_hash(), cat_b.content_hash());
    assert_eq!(cat_a.recipe_count(), 2);
    assert!(cat_a.condition_vars().contains(&unlocked_var));
    assert!(cat_a.referenced_vars().contains(&unlocked_var));

    // Duplicate recipe ID rejected.
    assert_eq!(
        SimCatalog::builder()
            .with_currency(curr1)
            .with_currency(curr2)
            .with_item(item1)
            .with_item(item2)
            .with_item(item3)
            .with_recipe(r1.clone())
            .with_recipe(r1.clone())
            .build()
            .unwrap_err(),
        CatalogError::DuplicateRecipeId { recipe: id(50) }
    );

    // Empty outputs rejected.
    assert_eq!(
        SimCatalog::builder()
            .with_item(item1)
            .with_recipe(RecipeDef {
                id: id(51),
                inputs: vec![RecipeItem {
                    item: id(10),
                    qty: 1
                }],
                currency_costs: vec![],
                outputs: vec![],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::EmptyRecipeOutputs { recipe: id(51) }
    );

    // Duplicate input / currency_cost / output rejected.
    assert_eq!(
        SimCatalog::builder()
            .with_item(item1)
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(52),
                inputs: vec![
                    RecipeItem {
                        item: id(10),
                        qty: 1
                    },
                    RecipeItem {
                        item: id(10),
                        qty: 2
                    },
                ],
                currency_costs: vec![],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 1
                }],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::DuplicateRecipeInput {
            recipe: id(52),
            item: id(10),
        }
    );
    assert_eq!(
        SimCatalog::builder()
            .with_currency(curr1)
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(53),
                inputs: vec![],
                currency_costs: vec![
                    RecipeCurrencyCost {
                        currency: id(1),
                        amount: 5
                    },
                    RecipeCurrencyCost {
                        currency: id(1),
                        amount: 5
                    },
                ],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 1
                }],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::DuplicateRecipeCurrencyCost {
            recipe: id(53),
            currency: id(1),
        }
    );
    assert_eq!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(54),
                inputs: vec![],
                currency_costs: vec![],
                outputs: vec![
                    RecipeItem {
                        item: id(12),
                        qty: 1
                    },
                    RecipeItem {
                        item: id(12),
                        qty: 1
                    },
                ],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::DuplicateRecipeOutput {
            recipe: id(54),
            item: id(12),
        }
    );

    // Zero input qty, zero output qty, zero/negative currency cost, and output > max_stack rejected.
    assert_eq!(
        SimCatalog::builder()
            .with_item(item1)
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(55),
                inputs: vec![RecipeItem {
                    item: id(10),
                    qty: 0
                }],
                currency_costs: vec![],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 1
                }],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::ZeroRecipeQuantity {
            recipe: id(55),
            target: id(10),
        }
    );
    assert_eq!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(56),
                inputs: vec![],
                currency_costs: vec![],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 0
                }],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::ZeroRecipeQuantity {
            recipe: id(56),
            target: id(12),
        }
    );
    for bad_amt in [0i64, -10] {
        assert_eq!(
            SimCatalog::builder()
                .with_currency(curr1)
                .with_item(item3)
                .with_recipe(RecipeDef {
                    id: id(57),
                    inputs: vec![],
                    currency_costs: vec![RecipeCurrencyCost {
                        currency: id(1),
                        amount: bad_amt,
                    }],
                    outputs: vec![RecipeItem {
                        item: id(12),
                        qty: 1
                    }],
                    time_cost: 0,
                    condition: None,
                })
                .build()
                .unwrap_err(),
            CatalogError::InvalidRecipeCurrencyCost {
                recipe: id(57),
                currency: id(1),
                amount: bad_amt,
            }
        );
    }
    assert_eq!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(58),
                inputs: vec![],
                currency_costs: vec![],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 6
                }],
                time_cost: 0,
                condition: None,
            })
            .build()
            .unwrap_err(),
        CatalogError::RecipeOutputExceedsMaxStack {
            recipe: id(58),
            item: id(12),
            qty: 6,
            max_stack: 5,
        }
    );

    // Capacity caps enforced.
    let mut too_many = SimCatalog::builder().with_item(item3);
    for i in 1..=(MAX_RECIPES as u32 + 1) {
        too_many.push_recipe(RecipeDef {
            id: id(1000 + i),
            inputs: vec![],
            currency_costs: vec![],
            outputs: vec![RecipeItem {
                item: id(12),
                qty: 1,
            }],
            time_cost: 0,
            condition: None,
        });
    }
    assert!(matches!(
        too_many.build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::Recipes,
            ..
        })
    ));

    let too_many_inputs: Vec<RecipeItem> = (1..=(MAX_RECIPE_INPUTS as u32 + 1))
        .map(|i| RecipeItem {
            item: id(i),
            qty: 1,
        })
        .collect();
    assert!(matches!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(90),
                inputs: too_many_inputs,
                currency_costs: vec![],
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 1
                }],
                time_cost: 0,
                condition: None,
            })
            .build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::InputsPerRecipe,
            ..
        })
    ));

    let too_many_costs: Vec<RecipeCurrencyCost> = (1..=(MAX_RECIPE_CURRENCY_COSTS as u32 + 1))
        .map(|i| RecipeCurrencyCost {
            currency: id(i),
            amount: 1,
        })
        .collect();
    assert!(matches!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(91),
                inputs: vec![],
                currency_costs: too_many_costs,
                outputs: vec![RecipeItem {
                    item: id(12),
                    qty: 1
                }],
                time_cost: 0,
                condition: None,
            })
            .build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::CurrencyCostsPerRecipe,
            ..
        })
    ));

    let too_many_outputs: Vec<RecipeItem> = (1..=(MAX_RECIPE_OUTPUTS as u32 + 1))
        .map(|i| RecipeItem {
            item: id(i),
            qty: 1,
        })
        .collect();
    assert!(matches!(
        SimCatalog::builder()
            .with_item(item3)
            .with_recipe(RecipeDef {
                id: id(92),
                inputs: vec![],
                currency_costs: vec![],
                outputs: too_many_outputs,
                time_cost: 0,
                condition: None,
            })
            .build(),
        Err(CatalogError::LimitExceeded {
            kind: SimLimitKind::OutputsPerRecipe,
            ..
        })
    ));
}

#[test]
fn craft_atomic_preflight_all_or_nothing_and_hostile_failures() {
    let mut interner = Interner::new();
    let unlocked_var = interner.intern("station_unlocked");
    let cond = parse_expr("station_unlocked == true", &mut interner);

    let sim = SimCatalog::builder()
        .with_currency(make_currency(1, 100, 20, 1000))
        .with_item(make_item(10, 200, 3, 10, Some(5), 500)) // beans
        .with_item(make_item(11, 201, 1, 10, Some(5), 500)) // sugar (short for qty 2!)
        .with_item(make_item(12, 202, 0, 2, Some(25), 500)) // coffee (max_stack = 2)
        .with_recipe(RecipeDef {
            id: id(50),
            inputs: vec![
                RecipeItem {
                    item: id(10),
                    qty: 2,
                },
                RecipeItem {
                    item: id(11),
                    qty: 2,
                },
            ],
            currency_costs: vec![RecipeCurrencyCost {
                currency: id(1),
                amount: 15,
            }],
            outputs: vec![RecipeItem {
                item: id(12),
                qty: 1,
            }],
            time_cost: 10,
            condition: Some(cond),
        })
        .with_recipe(RecipeDef {
            id: id(51),
            // Overlapping input & output: consumes 2 beans, produces 1 bean (net -1)
            inputs: vec![RecipeItem {
                item: id(10),
                qty: 2,
            }],
            currency_costs: vec![],
            outputs: vec![RecipeItem {
                item: id(10),
                qty: 1,
            }],
            time_cost: 5,
            condition: None,
        })
        .build()
        .unwrap();

    let mut state = GameState::new(99);
    sim.initialize(&mut state).unwrap();
    state.set(unlocked_var, Value::Bool(false)).unwrap();

    // 1. Locked condition -> can_craft=false, craft=RecipeLocked, hash identical.
    let hash_locked = state.state_hash();
    assert_eq!(sim.can_craft(&state, id(50)), Ok(false));
    assert_eq!(
        sim.craft(&mut state, id(50)),
        Err(SimError::RecipeLocked { recipe: id(50) })
    );
    assert_eq!(state.state_hash(), hash_locked);

    // Unlock station.
    state.set(unlocked_var, Value::Bool(true)).unwrap();

    // 2. Hostile: short on second input (sugar=1 < 2) while currency & first input pass ->
    //    must leave state_hash BIT-IDENTICAL (no currency/beans/clock mutation).
    let hash_short = state.state_hash();
    assert_eq!(sim.can_craft(&state, id(50)), Ok(false));
    assert_eq!(
        sim.craft(&mut state, id(50)),
        Err(SimError::InsufficientItems {
            item: id(11),
            available: 1,
            requested: 2,
        })
    );
    assert_eq!(state.state_hash(), hash_short);
    assert_eq!(sim.balance(&state, id(1)), Ok(20));
    assert_eq!(sim.count(&state, id(10)), Ok(3));
    assert_eq!(state.clock().total_minutes(), 0);

    // Add missing sugar -> now craft succeeds!
    sim.add_item(&mut state, id(11), 2).unwrap(); // sugar = 3
    let mut rollback = Rollback::new();
    rollback.checkpoint(&state);
    let hash_pre_craft = state.state_hash();

    assert_eq!(sim.can_craft(&state, id(50)), Ok(true));
    let outcome = sim.craft(&mut state, id(50)).unwrap();
    assert_eq!(
        outcome,
        CraftOutcome {
            recipe: id(50),
            inputs_consumed: vec![
                RecipeItem {
                    item: id(10),
                    qty: 2
                },
                RecipeItem {
                    item: id(11),
                    qty: 2
                },
            ],
            currency_spent: vec![RecipeCurrencyCost {
                currency: id(1),
                amount: 15,
            }],
            outputs_produced: vec![RecipeItem {
                item: id(12),
                qty: 1
            }],
            time_spent: 10,
            finished_at_minute: 10,
        }
    );
    assert_eq!(sim.balance(&state, id(1)), Ok(5));
    assert_eq!(sim.count(&state, id(10)), Ok(1));
    assert_eq!(sim.count(&state, id(11)), Ok(1));
    assert_eq!(sim.count(&state, id(12)), Ok(1));
    assert_eq!(state.clock().total_minutes(), 10);

    // 3. Hostile: insufficient currency (balance=5 < 15) leaves hash identical.
    sim.add_item(&mut state, id(10), 2).unwrap();
    sim.add_item(&mut state, id(11), 2).unwrap();
    let hash_no_funds = state.state_hash();
    assert_eq!(sim.can_craft(&state, id(50)), Ok(false));
    assert_eq!(
        sim.craft(&mut state, id(50)),
        Err(SimError::InsufficientFunds {
            currency: id(1),
            available: 5,
            requested: 15,
        })
    );
    assert_eq!(state.state_hash(), hash_no_funds);

    // 4. Hostile: output max_stack exceeded (coffee=2 == max_stack=2) leaves hash identical.
    sim.add_currency(&mut state, id(1), 50).unwrap();
    sim.add_item(&mut state, id(12), 1).unwrap(); // coffee = 2 (full)
    let hash_full = state.state_hash();
    assert_eq!(sim.can_craft(&state, id(50)), Ok(false));
    assert_eq!(
        sim.craft(&mut state, id(50)),
        Err(SimError::InventoryFull {
            item: id(12),
            current: 2,
            max_stack: 2,
            requested: 1,
        })
    );
    assert_eq!(state.state_hash(), hash_full);

    // 5. Hostile: clock overflow leaves hash identical.
    sim.remove_item(&mut state, id(12), 1).unwrap(); // coffee = 1
    let to_near_max = u64::MAX - state.clock().total_minutes() - 5;
    state.clock_mut().advance(to_near_max).unwrap();
    let hash_clock = state.state_hash();
    assert_eq!(sim.can_craft(&state, id(50)), Ok(false));
    assert_eq!(
        sim.craft(&mut state, id(50)),
        Err(SimError::ClockOverflow {
            current_minute: u64::MAX - 5,
            add_minutes: 10,
        })
    );
    assert_eq!(state.state_hash(), hash_clock);

    // Rollback restores exact pre-craft state_hash.
    assert!(rollback.undo(&mut state));
    assert_eq!(state.state_hash(), hash_pre_craft);

    // 6. Overlapping input+output at max_stack succeeds (10 - 2 + 1 = 9 <= 10).
    sim.add_item(&mut state, id(10), 7).unwrap(); // beans = 10 == max_stack
    assert_eq!(sim.can_craft(&state, id(51)), Ok(true));
    let overlap = sim.craft(&mut state, id(51)).unwrap();
    assert_eq!(overlap.time_spent, 5);
    assert_eq!(sim.count(&state, id(10)), Ok(9));

    // 7. Unknown recipe and Id::INVALID rejected.
    assert_eq!(
        sim.can_craft(&state, id(999)),
        Err(SimError::UnknownRecipe { recipe: id(999) })
    );
    assert_eq!(
        sim.craft(&mut state, Id::INVALID),
        Err(SimError::InvalidId { field: "recipe" })
    );
}
