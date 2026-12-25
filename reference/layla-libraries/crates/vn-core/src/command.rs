//! Commands, not an event bus (حودة/نيون critique, 2026-12-25):
//! a scene/screen/menu *commands* a state change or a named host
//! effect; vn-runtime orchestrates explicitly and only UI/audio
//! outputs leave the simulation step, so rollback stays exact.
//! The stage-1 generic `EventBus` was removed in stage 3 — it had
//! no users outside vn-core and hid dependencies.

use crate::expr::Expr;

/// One commanded effect of picking a menu option / widget, or of a
/// scene instruction. `Set` writes a variable; `Host` names a
/// game-layer handler the runtime dispatches explicitly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Set { name: String, expr: Expr },
    /// Named host-system effect (`buy_item chocolate_ITEM`, …):
    /// the game layer registers a handler on the VM
    /// (`Vm::set_host_handler`); the core only carries the string,
    /// so shop/inventory/wardrobe logic stays out of the engine.
    Host(String),
}

impl Effect {
    pub fn set(name: impl Into<String>, expr: Expr) -> Self {
        Effect::Set { name: name.into(), expr }
    }
    pub fn host(effect: impl Into<String>) -> Self {
        Effect::Host(effect.into())
    }
}
