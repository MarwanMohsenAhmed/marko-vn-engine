//! vn-media — the media sub-engine (architecture v2 stage 3,
//! `docs/engine-architecture-v2.md`): raw-DEFLATE [`inflate`] for
//! embedded data, descriptive [`audio`] cues shells play, a
//! byte-budget LRU [`cache::ByteCache`] for decoded images
//! (96–128 MB on weak Android), and [`asset`] pack manifest /
//! override→own→base resolution matching the small-update system.
//!
//! Zero external dependencies. Shells own decode/playback hardware;
//! this crate carries data, budgets and pure resolution logic.

pub mod asset;
pub mod audio;
pub mod cache;
pub mod inflate;

pub use asset::{AssetEntry, AssetId, AssetPack, AssetSource};
pub use audio::{encode_cues, AudioAction, AudioChannel, AudioCue};
pub use cache::{ByteCache, DEFAULT_IMAGE_BUDGET};
