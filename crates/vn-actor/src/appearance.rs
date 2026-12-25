//! Bridge-facing appearance resolution output types.

use vn_core::Id;

/// A single paper-doll layer in resolved draw order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResolvedLayer {
    /// Slot identifier (e.g., body, hair, top, accessory).
    pub slot: Id,
    /// Media asset identifier for this layer.
    pub asset: Id,
    /// Draw-order z-index (lower values draw first / behind higher values).
    pub z: i32,
}

/// Pure, plain-data snapshot of an actor's resolved visual appearance.
///
/// Consumed by downstream UI/media bridge layers. Contains only compact [`Id`]
/// handles and `i32` draw indices; `layers` is guaranteed to be sorted in
/// strictly ascending `z` order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Appearance {
    /// Actor identifier.
    pub actor: Id,
    /// Currently worn outfit identifier.
    pub outfit: Id,
    /// Current pose identifier.
    pub pose: Id,
    /// Base sprite/pose media asset identifier.
    pub pose_asset: Id,
    /// Outfit paper-doll layers in strictly ascending `z` draw order.
    pub layers: Vec<ResolvedLayer>,
}
