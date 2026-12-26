//! Live-state economy operations over [`vn_state::GameState`].

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Error as CoreError, Id, Value};
use vn_state::GameState;

use crate::catalog::{
    CurrencyDef, ItemDef, LootReward, RecipeCurrencyCost, RecipeDef, RecipeItem, ShopDef,
    ShopEntry, SimCatalog, Stock,
};
use crate::error::{SimError, SimField};

/// Result of initializing economy variables into [`GameState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InitOutcome {
    /// Number of previously missing variables written with default values.
    ///
    /// Equals `0` when called on an already-initialized, healthy state.
    pub variables_written: usize,
}

/// Outcome of a currency balance mutation (`add_currency`, `remove_currency`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BalanceOutcome {
    /// Currency identifier.
    pub currency: Id,
    /// Balance before the operation.
    pub before: i64,
    /// Balance after the operation.
    pub after: i64,
}

/// Outcome of an item count mutation (`add_item`, `remove_item`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CountOutcome {
    /// Item identifier.
    pub item: Id,
    /// Owned count before the operation.
    pub before: u32,
    /// Owned count after the operation.
    pub after: u32,
}

/// A shop listing evaluated against live [`GameState`] for UI rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EvaluatedShopEntry {
    /// Item identifier.
    pub item: Id,
    /// Effective unit purchase price.
    pub buy_price: i64,
    /// Effective unit resale price (`floor(buy_price * sell_permille / 1000)`).
    pub sell_price: i64,
    /// Remaining stock (`None` = unlimited).
    pub stock: Option<u32>,
    /// `true` if the entry has no condition or its unlock condition evaluated to `true`.
    pub unlocked: bool,
}

/// Direction of a single line in a shop transaction cart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TradeKind {
    /// Player purchases `qty` units from the shop.
    Buy,
    /// Player sells `qty` units to the shop.
    Sell,
}

/// A single buy or sell request within [`SimCatalog::transact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TradeLine {
    /// Direction (`Buy` or `Sell`).
    pub kind: TradeKind,
    /// Target item identifier (must be listed in the shop; unique per cart).
    pub item: Id,
    /// Quantity to buy or sell (must be `>= 1`).
    pub qty: u32,
}

/// Per-line receipt returned inside [`TransactionOutcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TradeLineReceipt {
    /// Direction (`Buy` or `Sell`).
    pub kind: TradeKind,
    /// Item identifier.
    pub item: Id,
    /// Quantity bought or sold.
    pub qty: u32,
    /// Effective unit price used (`buy_price` for `Buy`, `sell_price` for `Sell`).
    pub unit_price: i64,
    /// Exact unsigned line total (`i128::from(unit_price) * i128::from(qty)`).
    pub line_total: i128,
}

/// Complete receipt returned by a successful [`SimCatalog::transact`], [`SimCatalog::buy`],
/// or [`SimCatalog::sell`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionOutcome {
    /// Shop identifier.
    pub shop: Id,
    /// Currency identifier used by the shop.
    pub currency: Id,
    /// Per-line receipts in the caller's input order.
    pub lines: Vec<TradeLineReceipt>,
    /// Net currency change applied to the player (`sells - buys`).
    pub net_currency_delta: i128,
    /// Player currency balance before the transaction.
    pub balance_before: i64,
    /// Player currency balance after the transaction.
    pub balance_after: i64,
}

/// A single currency or item addition within an atomic [`SimCatalog::grant`] bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grant {
    /// Credit `amount` (`>= 1`) of `currency`.
    Currency {
        /// Target currency identifier.
        currency: Id,
        /// Positive amount to add (`>= 1`).
        amount: i64,
    },
    /// Add `qty` (`>= 1`) of `item`.
    Item {
        /// Target item identifier.
        item: Id,
        /// Positive quantity to add (`>= 1`).
        qty: u32,
    },
}

/// Per-currency summary receipt inside [`GrantOutcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CurrencyGrantReceipt {
    /// Currency identifier.
    pub currency: Id,
    /// Total amount granted (summed if the currency appeared multiple times in the bundle).
    pub amount: i64,
    /// Balance before the grant.
    pub before: i64,
    /// Balance after the grant.
    pub after: i64,
}

/// Per-item summary receipt inside [`GrantOutcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemGrantReceipt {
    /// Item identifier.
    pub item: Id,
    /// Total quantity granted (summed if the item appeared multiple times in the bundle).
    pub qty: u32,
    /// Count before the grant.
    pub before: u32,
    /// Count after the grant.
    pub after: u32,
}

/// Receipt returned by a successful atomic [`SimCatalog::grant`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrantOutcome {
    /// Currency grants applied, in ascending currency ID order.
    pub currencies: Vec<CurrencyGrantReceipt>,
    /// Item grants applied, in ascending item ID order.
    pub items: Vec<ItemGrantReceipt>,
}

/// Specific reward applied by [`SimCatalog::roll_loot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LootAward {
    /// Item reward granted.
    Item {
        /// Item identifier.
        item: Id,
        /// Rolled quantity granted.
        qty: u32,
        /// Item count before the roll.
        count_before: u32,
        /// Item count after the roll.
        count_after: u32,
    },
    /// Currency reward granted.
    Currency {
        /// Currency identifier.
        currency: Id,
        /// Rolled amount granted.
        amount: i64,
        /// Currency balance before the roll.
        balance_before: i64,
        /// Currency balance after the roll.
        balance_after: i64,
    },
}

/// Receipt returned by a successful [`SimCatalog::roll_loot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LootOutcome {
    /// Loot table identifier.
    pub table: Id,
    /// Zero-based index of the selected entry in the canonicalized [`crate::LootTableDef::entries`].
    pub entry_index: usize,
    /// Specific item or currency award applied.
    pub award: LootAward,
}

/// Receipt returned by a successful [`SimCatalog::restock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RestockOutcome {
    /// Shop identifier.
    pub shop: Id,
    /// Number of `Stock::Limited` entries reset to their `default_stock`.
    pub entries_restocked: usize,
}

/// Receipt returned by a successful atomic [`SimCatalog::craft`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftOutcome {
    /// Recipe identifier.
    pub recipe: Id,
    /// Item inputs consumed, in canonical ascending item ID order.
    pub inputs_consumed: Vec<RecipeItem>,
    /// Currency costs deducted, in canonical ascending currency ID order.
    pub currency_spent: Vec<RecipeCurrencyCost>,
    /// Item outputs produced, in canonical ascending item ID order.
    pub outputs_produced: Vec<RecipeItem>,
    /// Logical minutes spent crafting.
    pub time_spent: u32,
    /// Total elapsed [`vn_core::Clock`] minutes upon completion.
    pub finished_at_minute: u64,
}

/// Collect-all diagnostic report produced by [`SimCatalog::validate_state`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateValidationReport {
    issues: Vec<SimError>,
}

impl StateValidationReport {
    /// Returns `true` if no validation issues were found.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.issues.is_empty()
    }

    /// Returns the number of validation issues found.
    #[must_use]
    pub fn len(&self) -> usize {
        self.issues.len()
    }

    /// Returns `true` if no validation issues were found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }

    /// Returns all collected validation issues in deterministic order.
    #[must_use]
    pub fn issues(&self) -> &[SimError] {
        &self.issues
    }

    /// Consumes the report and returns the collected issues.
    #[must_use]
    pub fn into_issues(self) -> Vec<SimError> {
        self.issues
    }

    /// Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.
    pub fn into_result(self) -> Result<(), Vec<SimError>> {
        if self.issues.is_empty() {
            Ok(())
        } else {
            Err(self.issues)
        }
    }
}

struct PendingWrite {
    field: SimField,
    var: Id,
    value: Value,
}

struct CraftPlan {
    pending: Vec<PendingWrite>,
    time_cost: u32,
    outcome: CraftOutcome,
}

impl SimCatalog {
    /// Atomically initializes all economy-owned variables in `state`, writing defaults
    /// **only** for missing variables.
    ///
    /// Existing economy variables are validated before any writes occur. If any existing
    /// variable has the wrong type or an out-of-range value, returns a typed [`SimError`]
    /// leaving `state` completely unchanged. Idempotent on a healthy state
    /// (`variables_written == 0`).
    pub fn initialize(&self, state: &mut GameState) -> Result<InitOutcome, SimError> {
        let mut pending = Vec::new();

        for curr in self.currencies() {
            if state.contains(curr.balance_var) {
                let _ = read_balance(state, curr)?;
            } else {
                pending.push(PendingWrite {
                    field: SimField::CurrencyBalance(curr.id),
                    var: curr.balance_var,
                    value: Value::Int(curr.default_balance),
                });
            }
        }

        for item in self.items() {
            if state.contains(item.count_var) {
                let _ = read_item_count(state, item)?;
            } else {
                pending.push(PendingWrite {
                    field: SimField::ItemCount(item.id),
                    var: item.count_var,
                    value: Value::Int(i64::from(item.default_count)),
                });
            }
        }

        for shop in self.shops() {
            for entry in &shop.entries {
                if let Stock::Limited {
                    stock_var,
                    default_stock,
                    max_stock,
                } = entry.stock
                {
                    if state.contains(stock_var) {
                        let _ = read_stock(state, shop.id, entry.item, stock_var, max_stock)?;
                    } else {
                        pending.push(PendingWrite {
                            field: SimField::ShopStock {
                                shop: shop.id,
                                item: entry.item,
                            },
                            var: stock_var,
                            value: Value::Int(i64::from(default_stock)),
                        });
                    }
                }
            }
        }

        let count = pending.len();
        for w in pending {
            write_var(state, w.field, w.var, w.value)?;
        }
        Ok(InitOutcome {
            variables_written: count,
        })
    }

    /// Reads the live balance for `currency` without mutating `state`.
    pub fn balance(&self, state: &GameState, currency: Id) -> Result<i64, SimError> {
        let curr = self.require_currency(currency)?;
        read_balance(state, curr)
    }

    /// Reads the live owned count for `item` without mutating `state`.
    pub fn count(&self, state: &GameState, item: Id) -> Result<u32, SimError> {
        let item_def = self.require_item(item)?;
        read_item_count(state, item_def)
    }

    /// Reads the live stock for `(shop, item)` without mutating `state`.
    ///
    /// Returns `Ok(None)` for `Stock::Unlimited` entries, or `Ok(Some(remaining))` for
    /// `Stock::Limited` entries.
    pub fn stock(&self, state: &GameState, shop: Id, item: Id) -> Result<Option<u32>, SimError> {
        let (shop_def, entry) = self.require_shop_entry(shop, item)?;
        match entry.stock {
            Stock::Unlimited => Ok(None),
            Stock::Limited {
                stock_var,
                max_stock,
                ..
            } => read_stock(state, shop_def.id, entry.item, stock_var, max_stock).map(Some),
        }
    }

    /// Adds `amount` (`>= 0`) to `currency` in `state`.
    ///
    /// - `amount < 0` returns [`SimError::InvalidAmount`].
    /// - `amount == 0` is a validated no-op (still checks currency existence, initialization,
    ///   and corruption).
    /// - If `current + amount > max_balance`, returns [`SimError::CurrencyCapExceeded`]
    ///   without mutating `state`.
    pub fn add_currency(
        &self,
        state: &mut GameState,
        currency: Id,
        amount: i64,
    ) -> Result<BalanceOutcome, SimError> {
        let curr = self.require_currency(currency)?;
        if amount < 0 {
            return Err(SimError::InvalidAmount { currency, amount });
        }
        let before = read_balance(state, curr)?;
        let attempted = i128::from(before) + i128::from(amount);
        if attempted > i128::from(curr.max_balance) {
            return Err(SimError::CurrencyCapExceeded {
                currency,
                current: before,
                max_balance: curr.max_balance,
                attempted,
            });
        }
        let after = attempted as i64;
        if after != before {
            write_var(
                state,
                SimField::CurrencyBalance(currency),
                curr.balance_var,
                Value::Int(after),
            )?;
        }
        Ok(BalanceOutcome {
            currency,
            before,
            after,
        })
    }

    /// Removes `amount` (`>= 0`) from `currency` in `state`.
    ///
    /// - `amount < 0` returns [`SimError::InvalidAmount`].
    /// - `amount == 0` is a validated no-op.
    /// - If `current < amount`, returns [`SimError::InsufficientFunds`] without mutating `state`.
    pub fn remove_currency(
        &self,
        state: &mut GameState,
        currency: Id,
        amount: i64,
    ) -> Result<BalanceOutcome, SimError> {
        let curr = self.require_currency(currency)?;
        if amount < 0 {
            return Err(SimError::InvalidAmount { currency, amount });
        }
        let before = read_balance(state, curr)?;
        let attempted = i128::from(before) - i128::from(amount);
        if attempted < 0 {
            return Err(SimError::InsufficientFunds {
                currency,
                available: i128::from(before),
                requested: i128::from(amount),
            });
        }
        let after = attempted as i64;
        if after != before {
            write_var(
                state,
                SimField::CurrencyBalance(currency),
                curr.balance_var,
                Value::Int(after),
            )?;
        }
        Ok(BalanceOutcome {
            currency,
            before,
            after,
        })
    }

    /// Adds `qty` to `item` in `state`.
    ///
    /// - `qty == 0` is a validated no-op.
    /// - If `current + qty > max_stack`, returns [`SimError::InventoryFull`] without mutating `state`.
    pub fn add_item(
        &self,
        state: &mut GameState,
        item: Id,
        qty: u32,
    ) -> Result<CountOutcome, SimError> {
        let item_def = self.require_item(item)?;
        let before = read_item_count(state, item_def)?;
        let attempted = u64::from(before) + u64::from(qty);
        if attempted > u64::from(item_def.max_stack) {
            return Err(SimError::InventoryFull {
                item,
                current: before,
                max_stack: item_def.max_stack,
                requested: u64::from(qty),
            });
        }
        let after = attempted as u32;
        if after != before {
            write_var(
                state,
                SimField::ItemCount(item),
                item_def.count_var,
                Value::Int(i64::from(after)),
            )?;
        }
        Ok(CountOutcome {
            item,
            before,
            after,
        })
    }

    /// Removes `qty` from `item` in `state`.
    ///
    /// - `qty == 0` is a validated no-op.
    /// - If `current < qty`, returns [`SimError::InsufficientItems`] without mutating `state`.
    pub fn remove_item(
        &self,
        state: &mut GameState,
        item: Id,
        qty: u32,
    ) -> Result<CountOutcome, SimError> {
        let item_def = self.require_item(item)?;
        let before = read_item_count(state, item_def)?;
        if before < qty {
            return Err(SimError::InsufficientItems {
                item,
                available: before,
                requested: qty,
            });
        }
        let after = before - qty;
        if after != before {
            write_var(
                state,
                SimField::ItemCount(item),
                item_def.count_var,
                Value::Int(i64::from(after)),
            )?;
        }
        Ok(CountOutcome {
            item,
            before,
            after,
        })
    }

    /// Returns the effective unit buy price for `item` in `shop`.
    ///
    /// Pure catalog query: does **not** evaluate the entry's unlock condition (use
    /// [`Self::shop_entries`] to inspect unlock status alongside prices and stock).
    pub fn price(&self, shop: Id, item: Id) -> Result<i64, SimError> {
        let (_shop_def, entry) = self.require_shop_entry(shop, item)?;
        let item_def = self
            .item(item)
            .expect("validated shop entry item always exists in catalog");
        Ok(effective_buy_price(entry, item_def))
    }

    /// Returns the effective unit resale price for `item` in `shop`.
    ///
    /// Computed as exact integer floor `((buy_price as i128) * (sell_permille as i128) / 1000) as i64`.
    /// Pure catalog query: does **not** evaluate the entry's unlock condition.
    pub fn sell_price(&self, shop: Id, item: Id) -> Result<i64, SimError> {
        let (_shop_def, entry) = self.require_shop_entry(shop, item)?;
        let item_def = self
            .item(item)
            .expect("validated shop entry item always exists in catalog");
        let buy = effective_buy_price(entry, item_def);
        Ok(compute_sell_price(buy, item_def.sell_permille))
    }

    /// Evaluates every listing in `shop` against live `state`, returning prices, remaining stock,
    /// and unlock status in canonical ascending item ID order.
    ///
    /// Any condition evaluation error or corrupt/uninitialized stock variable propagates as a
    /// typed [`SimError`].
    pub fn shop_entries(
        &self,
        state: &GameState,
        shop: Id,
    ) -> Result<Vec<EvaluatedShopEntry>, SimError> {
        let shop_def = self.require_shop(shop)?;
        let mut out = Vec::with_capacity(shop_def.entries.len());
        for entry in &shop_def.entries {
            let item_def = self
                .item(entry.item)
                .expect("validated shop entry item always exists in catalog");
            let buy_price = effective_buy_price(entry, item_def);
            let sell_price = compute_sell_price(buy_price, item_def.sell_permille);
            let stock = match entry.stock {
                Stock::Unlimited => None,
                Stock::Limited {
                    stock_var,
                    max_stock,
                    ..
                } => Some(read_stock(
                    state,
                    shop_def.id,
                    entry.item,
                    stock_var,
                    max_stock,
                )?),
            };
            let unlocked = eval_entry_condition(state, shop_def.id, entry)?;
            out.push(EvaluatedShopEntry {
                item: entry.item,
                buy_price,
                sell_price,
                stock,
                unlocked,
            });
        }
        Ok(out)
    }

    /// Purchases `qty` units of `item` from `shop` atomically.
    ///
    /// Equivalent to calling [`Self::transact`] with a single [`TradeKind::Buy`] line.
    pub fn buy(
        &self,
        state: &mut GameState,
        shop: Id,
        item: Id,
        qty: u32,
    ) -> Result<TransactionOutcome, SimError> {
        self.transact(
            state,
            shop,
            &[TradeLine {
                kind: TradeKind::Buy,
                item,
                qty,
            }],
        )
    }

    /// Sells `qty` units of `item` to `shop` atomically.
    ///
    /// Equivalent to calling [`Self::transact`] with a single [`TradeKind::Sell`] line.
    pub fn sell(
        &self,
        state: &mut GameState,
        shop: Id,
        item: Id,
        qty: u32,
    ) -> Result<TransactionOutcome, SimError> {
        self.transact(
            state,
            shop,
            &[TradeLine {
                kind: TradeKind::Sell,
                item,
                qty,
            }],
        )
    }

    /// Executes a multi-line buy/sell cart at `shop` atomically (all-or-nothing).
    ///
    /// Semantics:
    /// - Rejects empty carts ([`SimError::EmptyTransaction`]), zero-quantity lines
    ///   ([`SimError::ZeroQuantity`]), and duplicate item IDs across the cart
    ///   ([`SimError::DuplicateTradeItem`]).
    /// - Entry-gated selling: every sold item must be listed in `shop` and unlocked.
    /// - Trade-in netting: all sale proceeds credit before purchase debits are checked
    ///   (`net_delta = sum(sells) - sum(buys)` in `i128`).
    /// - Selling does **not** modify `Stock::Limited` shop stock; buying decrements it.
    /// - On any validation, condition, stock, funds, or capacity failure, `state` is left
    ///   bit-identical.
    pub fn transact(
        &self,
        state: &mut GameState,
        shop: Id,
        lines: &[TradeLine],
    ) -> Result<TransactionOutcome, SimError> {
        let shop_def = self.require_shop(shop)?;
        if lines.is_empty() {
            return Err(SimError::EmptyTransaction { shop });
        }
        let curr_def = self
            .currency(shop_def.currency)
            .expect("validated shop currency always exists in catalog");
        let balance_before = read_balance(state, curr_def)?;

        let mut seen_items: BTreeSet<Id> = BTreeSet::new();
        let mut receipts: Vec<TradeLineReceipt> = Vec::with_capacity(lines.len());
        let mut pending: Vec<PendingWrite> = Vec::with_capacity(lines.len() * 2 + 1);
        let mut total_buys: i128 = 0;
        let mut total_sells: i128 = 0;

        for line in lines {
            if !line.item.is_valid() {
                return Err(SimError::InvalidId { field: "item" });
            }
            if line.qty == 0 {
                return Err(SimError::ZeroQuantity {
                    context: "transact",
                    target: line.item,
                });
            }
            let Some(entry) = shop_def.find_entry(line.item) else {
                if self.item(line.item).is_none() {
                    return Err(SimError::UnknownItem { item: line.item });
                }
                return Err(SimError::UnknownShopEntry {
                    shop,
                    item: line.item,
                });
            };
            if !seen_items.insert(line.item) {
                return Err(SimError::DuplicateTradeItem {
                    shop,
                    item: line.item,
                });
            }

            if !eval_entry_condition(state, shop, entry)? {
                return Err(SimError::EntryLocked {
                    shop,
                    item: line.item,
                });
            }

            let item_def = self
                .item(line.item)
                .expect("validated shop entry item always exists in catalog");
            let current_count = read_item_count(state, item_def)?;
            let buy_unit = effective_buy_price(entry, item_def);

            match line.kind {
                TradeKind::Buy => {
                    if let Stock::Limited {
                        stock_var,
                        max_stock,
                        ..
                    } = entry.stock
                    {
                        let current_stock =
                            read_stock(state, shop, entry.item, stock_var, max_stock)?;
                        if current_stock < line.qty {
                            return Err(SimError::OutOfStock {
                                shop,
                                item: entry.item,
                                available: current_stock,
                                requested: line.qty,
                            });
                        }
                        let new_stock = current_stock - line.qty;
                        pending.push(PendingWrite {
                            field: SimField::ShopStock {
                                shop,
                                item: entry.item,
                            },
                            var: stock_var,
                            value: Value::Int(i64::from(new_stock)),
                        });
                    }

                    let new_count = u64::from(current_count) + u64::from(line.qty);
                    if new_count > u64::from(item_def.max_stack) {
                        return Err(SimError::InventoryFull {
                            item: entry.item,
                            current: current_count,
                            max_stack: item_def.max_stack,
                            requested: u64::from(line.qty),
                        });
                    }
                    pending.push(PendingWrite {
                        field: SimField::ItemCount(entry.item),
                        var: item_def.count_var,
                        value: Value::Int(new_count as i64),
                    });

                    let line_total = i128::from(buy_unit) * i128::from(line.qty);
                    total_buys += line_total;
                    receipts.push(TradeLineReceipt {
                        kind: TradeKind::Buy,
                        item: entry.item,
                        qty: line.qty,
                        unit_price: buy_unit,
                        line_total,
                    });
                }
                TradeKind::Sell => {
                    if current_count < line.qty {
                        return Err(SimError::InsufficientItems {
                            item: entry.item,
                            available: current_count,
                            requested: line.qty,
                        });
                    }
                    let new_count = current_count - line.qty;
                    pending.push(PendingWrite {
                        field: SimField::ItemCount(entry.item),
                        var: item_def.count_var,
                        value: Value::Int(i64::from(new_count)),
                    });

                    let sell_unit = compute_sell_price(buy_unit, item_def.sell_permille);
                    let line_total = i128::from(sell_unit) * i128::from(line.qty);
                    total_sells += line_total;
                    receipts.push(TradeLineReceipt {
                        kind: TradeKind::Sell,
                        item: entry.item,
                        qty: line.qty,
                        unit_price: sell_unit,
                        line_total,
                    });
                }
            }
        }

        let net_currency_delta = total_sells - total_buys;
        let final_balance = i128::from(balance_before) + net_currency_delta;
        if final_balance < 0 {
            return Err(SimError::InsufficientFunds {
                currency: curr_def.id,
                available: i128::from(balance_before) + total_sells,
                requested: total_buys,
            });
        }
        if final_balance > i128::from(curr_def.max_balance) {
            return Err(SimError::CurrencyCapExceeded {
                currency: curr_def.id,
                current: balance_before,
                max_balance: curr_def.max_balance,
                attempted: final_balance,
            });
        }

        let balance_after = final_balance as i64;
        if balance_after != balance_before {
            pending.push(PendingWrite {
                field: SimField::CurrencyBalance(curr_def.id),
                var: curr_def.balance_var,
                value: Value::Int(balance_after),
            });
        }

        // Infallible apply phase: all variable IDs and values were validated above.
        for w in pending {
            write_var(state, w.field, w.var, w.value)?;
        }

        Ok(TransactionOutcome {
            shop,
            currency: curr_def.id,
            lines: receipts,
            net_currency_delta,
            balance_before,
            balance_after,
        })
    }

    /// Atomically grants a bundle of currencies and/or items (e.g. quest rewards).
    ///
    /// Duplicate targets within `grants` are summed during pre-flight so cumulative totals
    /// cannot bypass `max_balance` or `max_stack`. An empty slice is a valid no-op.
    /// Zero or negative amounts are rejected. On any error, `state` is left bit-identical.
    pub fn grant(&self, state: &mut GameState, grants: &[Grant]) -> Result<GrantOutcome, SimError> {
        let mut currency_totals: BTreeMap<Id, i128> = BTreeMap::new();
        let mut item_totals: BTreeMap<Id, u64> = BTreeMap::new();

        for g in grants {
            match *g {
                Grant::Currency { currency, amount } => {
                    let _ = self.require_currency(currency)?;
                    if amount < 0 {
                        return Err(SimError::InvalidAmount { currency, amount });
                    }
                    if amount == 0 {
                        return Err(SimError::ZeroQuantity {
                            context: "grant",
                            target: currency,
                        });
                    }
                    *currency_totals.entry(currency).or_insert(0) += i128::from(amount);
                }
                Grant::Item { item, qty } => {
                    let _ = self.require_item(item)?;
                    if qty == 0 {
                        return Err(SimError::ZeroQuantity {
                            context: "grant",
                            target: item,
                        });
                    }
                    *item_totals.entry(item).or_insert(0) += u64::from(qty);
                }
            }
        }

        let mut pending: Vec<PendingWrite> =
            Vec::with_capacity(currency_totals.len() + item_totals.len());
        let mut currency_receipts: Vec<CurrencyGrantReceipt> =
            Vec::with_capacity(currency_totals.len());
        let mut item_receipts: Vec<ItemGrantReceipt> = Vec::with_capacity(item_totals.len());

        for (&currency, &delta) in &currency_totals {
            let curr_def = self
                .currency(currency)
                .expect("validated currency exists in catalog");
            let before = read_balance(state, curr_def)?;
            let attempted = i128::from(before) + delta;
            if attempted > i128::from(curr_def.max_balance) {
                return Err(SimError::CurrencyCapExceeded {
                    currency,
                    current: before,
                    max_balance: curr_def.max_balance,
                    attempted,
                });
            }
            let after = attempted as i64;
            pending.push(PendingWrite {
                field: SimField::CurrencyBalance(currency),
                var: curr_def.balance_var,
                value: Value::Int(after),
            });
            currency_receipts.push(CurrencyGrantReceipt {
                currency,
                amount: delta as i64,
                before,
                after,
            });
        }

        for (&item, &delta) in &item_totals {
            let item_def = self.item(item).expect("validated item exists in catalog");
            let before = read_item_count(state, item_def)?;
            let attempted = u64::from(before) + delta;
            if attempted > u64::from(item_def.max_stack) {
                return Err(SimError::InventoryFull {
                    item,
                    current: before,
                    max_stack: item_def.max_stack,
                    requested: delta,
                });
            }
            let after = attempted as u32;
            pending.push(PendingWrite {
                field: SimField::ItemCount(item),
                var: item_def.count_var,
                value: Value::Int(i64::from(after)),
            });
            item_receipts.push(ItemGrantReceipt {
                item,
                qty: delta as u32,
                before,
                after,
            });
        }

        for w in pending {
            write_var(state, w.field, w.var, w.value)?;
        }

        Ok(GrantOutcome {
            currencies: currency_receipts,
            items: item_receipts,
        })
    }

    /// Deterministically rolls a single reward from `table` using `state.rng_mut()` and applies it.
    ///
    /// Algorithm:
    /// 1. **Pre-flight before touching RNG**: validates every entry's target variable in `state`
    ///    against its worst-case `max_qty`. If any entry could overflow `max_stack` or
    ///    `max_balance` (or is uninitialized/corrupt), returns a typed [`SimError`] leaving
    ///    both `state` variables and the RNG stream bit-identical.
    /// 2. **Draw 1 (entry selection)**: `roll = state.rng_mut().next_range(0, total_weight)`
    ///    over the canonicalized `entries` slice; selects the first entry whose cumulative
    ///    weight strictly exceeds `roll`.
    /// 3. **Draw 2 (quantity selection)**: `qty = state.rng_mut().next_range_inclusive(min, max)`
    ///    (always consumed even when `min == max`, preserving stream alignment across content edits).
    /// 4. **Infallible apply**: credits the rolled item or currency and returns [`LootOutcome`].
    pub fn roll_loot(&self, state: &mut GameState, table: Id) -> Result<LootOutcome, SimError> {
        let table_def = self.require_loot_table(table)?;
        let total_weight = self
            .loot_total_weight(table)
            .expect("validated loot table always has total_weight");

        // 1. Worst-case pre-flight BEFORE touching RNG.
        for entry in &table_def.entries {
            match entry.reward {
                LootReward::Item { item, max_qty, .. } => {
                    let item_def = self.item(item).expect("validated loot item exists");
                    let current = read_item_count(state, item_def)?;
                    if u64::from(current) + u64::from(max_qty) > u64::from(item_def.max_stack) {
                        return Err(SimError::InventoryFull {
                            item,
                            current,
                            max_stack: item_def.max_stack,
                            requested: u64::from(max_qty),
                        });
                    }
                }
                LootReward::Currency {
                    currency, max_qty, ..
                } => {
                    let curr_def = self
                        .currency(currency)
                        .expect("validated loot currency exists");
                    let current = read_balance(state, curr_def)?;
                    let attempted = i128::from(current) + i128::from(max_qty);
                    if attempted > i128::from(curr_def.max_balance) {
                        return Err(SimError::CurrencyCapExceeded {
                            currency,
                            current,
                            max_balance: curr_def.max_balance,
                            attempted,
                        });
                    }
                }
            }
        }

        // 2. Draw 1: select entry via half-open [0, total_weight).
        let roll = state
            .rng_mut()
            .next_range(0, total_weight)
            .map_err(|source| SimError::RngError { table, source })?;

        let mut acc: i64 = 0;
        let mut selected_idx = 0usize;
        for (idx, entry) in table_def.entries.iter().enumerate() {
            acc += i64::from(entry.weight);
            if roll < acc {
                selected_idx = idx;
                break;
            }
        }
        let selected = table_def.entries[selected_idx];

        // 3. Draw 2: select quantity via inclusive [min_qty, max_qty] (always consumed).
        let award = match selected.reward {
            LootReward::Item {
                item,
                min_qty,
                max_qty,
            } => {
                let qty_i64 = state
                    .rng_mut()
                    .next_range_inclusive(i64::from(min_qty), i64::from(max_qty))
                    .map_err(|source| SimError::RngError { table, source })?;
                let qty = qty_i64 as u32;
                let item_def = self.item(item).expect("validated loot item exists");
                let count_before = read_item_count(state, item_def)?;
                let count_after = count_before + qty;
                write_var(
                    state,
                    SimField::ItemCount(item),
                    item_def.count_var,
                    Value::Int(i64::from(count_after)),
                )?;
                LootAward::Item {
                    item,
                    qty,
                    count_before,
                    count_after,
                }
            }
            LootReward::Currency {
                currency,
                min_qty,
                max_qty,
            } => {
                let amount = state
                    .rng_mut()
                    .next_range_inclusive(min_qty, max_qty)
                    .map_err(|source| SimError::RngError { table, source })?;
                let curr_def = self
                    .currency(currency)
                    .expect("validated loot currency exists");
                let balance_before = read_balance(state, curr_def)?;
                let balance_after = balance_before + amount;
                write_var(
                    state,
                    SimField::CurrencyBalance(currency),
                    curr_def.balance_var,
                    Value::Int(balance_after),
                )?;
                LootAward::Currency {
                    currency,
                    amount,
                    balance_before,
                    balance_after,
                }
            }
        };

        Ok(LootOutcome {
            table,
            entry_index: selected_idx,
            award,
        })
    }

    /// Returns `Ok(true)` if `recipe` can currently be crafted against `state`, or
    /// `Ok(false)` if any gameplay precondition fails (locked condition, insufficient inputs,
    /// insufficient currency, output stack cap exceeded, or clock overflow).
    ///
    /// Structural errors (invalid/unknown recipe ID), condition evaluation errors, and
    /// uninitialized/corrupt state variables propagate as `Err(SimError)`.
    pub fn can_craft(&self, state: &GameState, recipe: Id) -> Result<bool, SimError> {
        match self.plan_craft(state, recipe) {
            Ok(_) => Ok(true),
            Err(
                SimError::RecipeLocked { .. }
                | SimError::InsufficientItems { .. }
                | SimError::InsufficientFunds { .. }
                | SimError::InventoryFull { .. }
                | SimError::ClockOverflow { .. },
            ) => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// Atomically crafts `recipe`, consuming inputs and currency, advancing the clock by
    /// `time_cost`, and producing outputs.
    ///
    /// Performs complete all-or-nothing pre-flight validation (condition, clock overflow,
    /// currency funds, item inputs, and output `max_stack` caps) before any mutation.
    /// On any error, `state` (including variables and clock) is left bit-identical.
    pub fn craft(&self, state: &mut GameState, recipe: Id) -> Result<CraftOutcome, SimError> {
        let plan = self.plan_craft(state, recipe)?;

        if plan.time_cost > 0 {
            let current_minute = state.clock().total_minutes();
            let add_minutes = u64::from(plan.time_cost);
            state
                .clock_mut()
                .advance(add_minutes)
                .map_err(|_| SimError::ClockOverflow {
                    current_minute,
                    add_minutes,
                })?;
        }

        for w in plan.pending {
            write_var(state, w.field, w.var, w.value)?;
        }

        Ok(plan.outcome)
    }

    fn plan_craft(&self, state: &GameState, recipe: Id) -> Result<CraftPlan, SimError> {
        let recipe_def = self.require_recipe(recipe)?;

        // 1. Evaluate optional unlock condition.
        if let Some(expr) = &recipe_def.condition {
            let unlocked = expr
                .eval_bool(state)
                .map_err(|source| SimError::RecipeConditionError { recipe, source })?;
            if !unlocked {
                return Err(SimError::RecipeLocked { recipe });
            }
        }

        // 2. Check clock advance overflow.
        let current_minute = state.clock().total_minutes();
        let add_minutes = u64::from(recipe_def.time_cost);
        let finished_at_minute =
            current_minute
                .checked_add(add_minutes)
                .ok_or(SimError::ClockOverflow {
                    current_minute,
                    add_minutes,
                })?;

        let mut pending: Vec<PendingWrite> = Vec::with_capacity(
            recipe_def.currency_costs.len() + recipe_def.inputs.len() + recipe_def.outputs.len(),
        );

        // 3. Pre-flight all currency costs.
        for cost in &recipe_def.currency_costs {
            let curr_def = self
                .currency(cost.currency)
                .expect("validated recipe currency exists in catalog");
            let before = read_balance(state, curr_def)?;
            let after = i128::from(before) - i128::from(cost.amount);
            if after < 0 {
                return Err(SimError::InsufficientFunds {
                    currency: cost.currency,
                    available: i128::from(before),
                    requested: i128::from(cost.amount),
                });
            }
            pending.push(PendingWrite {
                field: SimField::CurrencyBalance(cost.currency),
                var: curr_def.balance_var,
                value: Value::Int(after as i64),
            });
        }

        // 4. Pre-flight all item inputs, tracking post-input counts in case an item is also an output.
        let mut planned_counts: BTreeMap<Id, u32> = BTreeMap::new();
        for input in &recipe_def.inputs {
            let item_def = self
                .item(input.item)
                .expect("validated recipe input item exists in catalog");
            let current = read_item_count(state, item_def)?;
            if current < input.qty {
                return Err(SimError::InsufficientItems {
                    item: input.item,
                    available: current,
                    requested: input.qty,
                });
            }
            planned_counts.insert(input.item, current - input.qty);
        }

        // 5. Pre-flight all item outputs against max_stack (using post-input counts for overlap).
        for output in &recipe_def.outputs {
            let item_def = self
                .item(output.item)
                .expect("validated recipe output item exists in catalog");
            let base_count = match planned_counts.get(&output.item) {
                Some(&after_input) => after_input,
                None => read_item_count(state, item_def)?,
            };
            let attempted = u64::from(base_count) + u64::from(output.qty);
            if attempted > u64::from(item_def.max_stack) {
                return Err(SimError::InventoryFull {
                    item: output.item,
                    current: base_count,
                    max_stack: item_def.max_stack,
                    requested: u64::from(output.qty),
                });
            }
            planned_counts.insert(output.item, attempted as u32);
        }

        for (&item, &final_count) in &planned_counts {
            let item_def = self
                .item(item)
                .expect("validated recipe item exists in catalog");
            pending.push(PendingWrite {
                field: SimField::ItemCount(item),
                var: item_def.count_var,
                value: Value::Int(i64::from(final_count)),
            });
        }

        Ok(CraftPlan {
            pending,
            time_cost: recipe_def.time_cost,
            outcome: CraftOutcome {
                recipe,
                inputs_consumed: recipe_def.inputs.clone(),
                currency_spent: recipe_def.currency_costs.clone(),
                outputs_produced: recipe_def.outputs.clone(),
                time_spent: recipe_def.time_cost,
                finished_at_minute,
            },
        })
    }

    /// Atomically resets all `Stock::Limited` entries in `shop` to their `default_stock`.
    ///
    /// `Stock::Unlimited` entries are untouched. Pre-flight validates that every limited stock
    /// variable in `shop` is initialized and uncorrupted before any writes occur.
    pub fn restock(&self, state: &mut GameState, shop: Id) -> Result<RestockOutcome, SimError> {
        let shop_def = self.require_shop(shop)?;
        let mut pending = Vec::new();

        for entry in &shop_def.entries {
            if let Stock::Limited {
                stock_var,
                default_stock,
                max_stock,
            } = entry.stock
            {
                let _ = read_stock(state, shop, entry.item, stock_var, max_stock)?;
                pending.push(PendingWrite {
                    field: SimField::ShopStock {
                        shop,
                        item: entry.item,
                    },
                    var: stock_var,
                    value: Value::Int(i64::from(default_stock)),
                });
            }
        }

        let entries_restocked = pending.len();
        for w in pending {
            write_var(state, w.field, w.var, w.value)?;
        }

        Ok(RestockOutcome {
            shop,
            entries_restocked,
        })
    }

    /// Performs a collect-all read-only audit of all catalog-owned variables in `state`.
    ///
    /// Reports missing/partial initialization, type mismatches, and out-of-range corruption
    /// in deterministic canonical order without mutating `state`.
    #[must_use]
    pub fn validate_state(&self, state: &GameState) -> StateValidationReport {
        let mut issues = Vec::new();
        let mut missing: Vec<(SimField, Id)> = Vec::new();
        let mut present_count = 0usize;
        let expected_count = self.owned_vars().len();

        for curr in self.currencies() {
            let field = SimField::CurrencyBalance(curr.id);
            if !state.contains(curr.balance_var) {
                missing.push((field, curr.balance_var));
            } else {
                present_count += 1;
                if let Err(err) = read_balance(state, curr) {
                    issues.push(err);
                }
            }
        }

        for item in self.items() {
            let field = SimField::ItemCount(item.id);
            if !state.contains(item.count_var) {
                missing.push((field, item.count_var));
            } else {
                present_count += 1;
                if let Err(err) = read_item_count(state, item) {
                    issues.push(err);
                }
            }
        }

        for shop in self.shops() {
            for entry in &shop.entries {
                if let Stock::Limited {
                    stock_var,
                    max_stock,
                    ..
                } = entry.stock
                {
                    let field = SimField::ShopStock {
                        shop: shop.id,
                        item: entry.item,
                    };
                    if !state.contains(stock_var) {
                        missing.push((field, stock_var));
                    } else {
                        present_count += 1;
                        if let Err(err) =
                            read_stock(state, shop.id, entry.item, stock_var, max_stock)
                        {
                            issues.push(err);
                        }
                    }
                }
            }
        }

        if !missing.is_empty() {
            if present_count == 0 {
                for (field, var) in missing {
                    issues.push(SimError::NotInitialized { field, var });
                }
            } else {
                issues.push(SimError::PartiallyInitialized {
                    missing,
                    present_count,
                    expected_count,
                });
            }
        }

        StateValidationReport { issues }
    }

    fn require_currency(&self, currency: Id) -> Result<&CurrencyDef, SimError> {
        if !currency.is_valid() {
            return Err(SimError::InvalidId { field: "currency" });
        }
        self.currency(currency)
            .ok_or(SimError::UnknownCurrency { currency })
    }

    fn require_item(&self, item: Id) -> Result<&ItemDef, SimError> {
        if !item.is_valid() {
            return Err(SimError::InvalidId { field: "item" });
        }
        self.item(item).ok_or(SimError::UnknownItem { item })
    }

    fn require_shop(&self, shop: Id) -> Result<&ShopDef, SimError> {
        if !shop.is_valid() {
            return Err(SimError::InvalidId { field: "shop" });
        }
        self.shop(shop).ok_or(SimError::UnknownShop { shop })
    }

    fn require_shop_entry(&self, shop: Id, item: Id) -> Result<(&ShopDef, &ShopEntry), SimError> {
        let shop_def = self.require_shop(shop)?;
        if !item.is_valid() {
            return Err(SimError::InvalidId { field: "item" });
        }
        let Some(entry) = shop_def.find_entry(item) else {
            if self.item(item).is_none() {
                return Err(SimError::UnknownItem { item });
            }
            return Err(SimError::UnknownShopEntry { shop, item });
        };
        Ok((shop_def, entry))
    }

    fn require_loot_table(&self, table: Id) -> Result<&crate::catalog::LootTableDef, SimError> {
        if !table.is_valid() {
            return Err(SimError::InvalidId { field: "table" });
        }
        self.loot_table(table)
            .ok_or(SimError::UnknownLootTable { table })
    }

    fn require_recipe(&self, recipe: Id) -> Result<&RecipeDef, SimError> {
        if !recipe.is_valid() {
            return Err(SimError::InvalidId { field: "recipe" });
        }
        self.recipe(recipe)
            .ok_or(SimError::UnknownRecipe { recipe })
    }
}

fn effective_buy_price(entry: &ShopEntry, item_def: &ItemDef) -> i64 {
    entry
        .price_override
        .or(item_def.base_price)
        .expect("validated shop entry always has an effective price")
}

fn compute_sell_price(effective_price: i64, sell_permille: u32) -> i64 {
    ((i128::from(effective_price) * i128::from(sell_permille)) / 1000) as i64
}

fn eval_entry_condition(state: &GameState, shop: Id, entry: &ShopEntry) -> Result<bool, SimError> {
    match &entry.condition {
        None => Ok(true),
        Some(expr) => expr
            .eval_bool(state)
            .map_err(|source| SimError::EntryConditionError {
                shop,
                item: entry.item,
                source,
            }),
    }
}

fn read_int_var(state: &GameState, field: SimField, var: Id) -> Result<i64, SimError> {
    match state.get_int(var) {
        Ok(v) => Ok(v),
        Err(CoreError::UnknownVariable { .. }) => Err(SimError::NotInitialized { field, var }),
        Err(source) => Err(SimError::StateError { field, var, source }),
    }
}

fn read_balance(state: &GameState, curr: &CurrencyDef) -> Result<i64, SimError> {
    let v = read_int_var(state, SimField::CurrencyBalance(curr.id), curr.balance_var)?;
    if v < 0 || v > curr.max_balance {
        return Err(SimError::CorruptBalance {
            currency: curr.id,
            var: curr.balance_var,
            stored: v,
            max_balance: curr.max_balance,
        });
    }
    Ok(v)
}

fn read_item_count(state: &GameState, item: &ItemDef) -> Result<u32, SimError> {
    let v = read_int_var(state, SimField::ItemCount(item.id), item.count_var)?;
    if v < 0 || v > i64::from(item.max_stack) {
        return Err(SimError::CorruptItemCount {
            item: item.id,
            var: item.count_var,
            stored: v,
            max_stack: item.max_stack,
        });
    }
    Ok(v as u32)
}

fn read_stock(
    state: &GameState,
    shop: Id,
    item: Id,
    stock_var: Id,
    max_stock: u32,
) -> Result<u32, SimError> {
    let v = read_int_var(state, SimField::ShopStock { shop, item }, stock_var)?;
    if v < 0 || v > i64::from(max_stock) {
        return Err(SimError::CorruptStock {
            shop,
            item,
            var: stock_var,
            stored: v,
            max_stock,
        });
    }
    Ok(v as u32)
}

fn write_var(
    state: &mut GameState,
    field: SimField,
    var: Id,
    value: Value,
) -> Result<(), SimError> {
    state
        .set(var, value)
        .map(|_| ())
        .map_err(|source| SimError::StateError { field, var, source })
}
