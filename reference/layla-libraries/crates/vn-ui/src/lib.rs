//! vn-ui — our own UI sub-engine (architecture v2 stage 3,
//! `docs/engine-architecture-v2.md`). Not a clone of the source
//! game's GUI: data-driven [`screen`]s, a [`layout`] interpreter
//! resolving transforms/styles to a descriptive draw list shells
//! rasterise verbatim, one [`theme::Theme`] value for the whole
//! look, and Arabic/RTL [`text`] helpers (direction detection,
//! cluster-safe typewriter reveal in logical order).
//!
//! Depends only on `vn-core` (expressions for widget conditions,
//! `Effect` commands). No event bus: picking a widget returns its
//! commanded effects/action to the runtime explicitly.

pub mod layout;
pub mod screen;
pub mod text;
pub mod theme;

pub use screen::{Rect, Screen, ScreenAction, ScreenView, Widget, WidgetView};
pub use theme::{Color, Direction, Theme};
