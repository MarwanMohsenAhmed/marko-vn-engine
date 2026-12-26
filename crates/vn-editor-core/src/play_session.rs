//! Re-exports the canonical [`vn_player::PlaySession`] and [`vn_player::PlayError`]
//! so editor Play Mode preview and standalone `vn-app` execute the exact same runtime,
//! Rhai, and `vn-ui` draw-list paths.

pub use vn_player::{PlayError, PlaySession};
