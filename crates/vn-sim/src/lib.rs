//! `vn-sim` — Deterministic economy simulation sub-engine for the Marko VN Engine.
//!
//! This crate depends only on `vn-core`, `vn-state`, and `std` (intentionally not
//! `vn-actor` or `vn-world`; see `REPORT.md` for the architectural rationale). It provides:
//! - [`catalog`]: Immutable, validated [`SimCatalog`], [`SimCatalogBuilder`], and data
//!   definitions ([`CurrencyDef`], [`ItemDef`], [`ShopDef`], [`ShopEntry`], [`Stock`],
//!   [`LootTableDef`], [`LootEntry`], [`LootReward`]) with explicit capacity caps and
//!   insertion-order-invariant [`SimCatalog::content_hash`].
//! - [`ops`]: Live-state operations over [`vn_state::GameState`] variables (`initialize`,
//!   `balance`, `count`, `stock`, `add_currency`, `remove_currency`, `add_item`,
//!   `remove_item`, `price`, `sell_price`, `shop_entries`, `buy`, `sell`, `transact`,
//!   `grant`, `roll_loot`, `restock`, `validate_state`) and their typed outcome receipts.
//! - [`error`]: Typed build-time ([`CatalogError`]) and runtime ([`SimError`]) errors
//!   preserving full ID, amount, and [`vn_core::Error`] context.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod catalog;
pub mod error;
pub mod ops;

pub use crate::catalog::{
    CurrencyDef, ItemDef, LootEntry, LootReward, LootTableDef, RecipeCurrencyCost, RecipeDef,
    RecipeItem, ShopDef, ShopEntry, SimCatalog, SimCatalogBuilder, Stock, MAX_CURRENCIES,
    MAX_ENTRIES_PER_LOOT_TABLE, MAX_ENTRIES_PER_SHOP, MAX_ITEMS, MAX_LOOT_TABLES, MAX_RECIPES,
    MAX_RECIPE_CURRENCY_COSTS, MAX_RECIPE_INPUTS, MAX_RECIPE_OUTPUTS, MAX_SHOPS,
};
pub use crate::error::{CatalogError, SimError, SimField, SimLimitKind, VarOwner};
pub use crate::ops::{
    BalanceOutcome, CountOutcome, CraftOutcome, CurrencyGrantReceipt, EvaluatedShopEntry, Grant,
    GrantOutcome, InitOutcome, ItemGrantReceipt, LootAward, LootOutcome, RestockOutcome,
    StateValidationReport, TradeKind, TradeLine, TradeLineReceipt, TransactionOutcome,
};
