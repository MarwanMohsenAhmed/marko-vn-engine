//! `vn-audio` — Deterministic multi-channel audio mixer and backend abstraction
//! for the Marko VN Engine.
//!
//! By default (`default = []`), this crate is `std`-only with zero third-party
//! dependencies (relying only on workspace std-only crates `vn-core` and `vn-story`)
//! and enforces `#![forbid(unsafe_code)]`.
//!
//! # Architecture
//! - **Channels** ([`AudioChannel`]): `Bgm`, `Ambience`, `Sfx`, `Voice`.
//! - **Commands** ([`AudioCommand`]): `Play`, `Stop`, `SetVolume`, `SetMasterVolume`,
//!   `SetMute`, `SetMasterMute`, `Pause`, `Resume`, `PauseAll`, `ResumeAll`.
//! - **Mixer** ([`AudioMixer`]): deterministic gain computation, `NaN`/out-of-range
//!   volume clamping ([`clamp_volume`]), automatic voice ducking ([`DuckConfig`]),
//!   smooth fade-in / fade-out / crossfade, pause/resume state preservation, and
//!   direct `vn_story::Cue` / `vn_story::Frame` (`Say` voice) integration.
//! - **Backends** ([`AudioBackend`]):
//!   - [`NullBackend`]: zero-I/O trace recorder for deterministic tests and headless runs.
//!   - `desktop::RodioBackend` (behind `feature = "desktop"`): desktop playback via `rodio`.
//!   - `android::AndroidAudioBackend` / `android::AndroidSinkSurface` (behind
//!     `feature = "android"`): JNI/Oboe/AAudio sink surface for Android hosts.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod backend;
pub mod mixer;
pub mod types;

#[cfg(feature = "desktop")]
pub mod desktop;

#[cfg(feature = "android")]
pub mod android;

pub use crate::backend::{AudioBackend, BackendEvent, NullBackend};
pub use crate::mixer::AudioMixer;
pub use crate::types::{
    clamp_volume, AudioChannel, AudioCommand, AudioError, ChannelSnapshot, DuckConfig, MixerConfig,
};
