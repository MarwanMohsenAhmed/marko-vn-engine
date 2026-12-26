//! Core audio types: channels, commands, volume sanitization, mixer configuration,
//! snapshots, and typed errors.

use std::fmt;

use vn_core::{Id, Interner};

/// Canonical audio bus channels supported by [`crate::AudioMixer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioChannel {
    /// Background music bus (loops by default; ducked when voice plays).
    Bgm,
    /// Environmental ambience bus (loops by default; optionally ducked when voice plays).
    Ambience,
    /// One-shot sound effects bus (non-looping by default; never ducked).
    Sfx,
    /// Character voice-line bus (non-looping by default; triggers ducking on `Bgm`/`Ambience`).
    Voice,
}

impl AudioChannel {
    /// All four channels in canonical deterministic order.
    pub const ALL: [Self; 4] = [Self::Bgm, Self::Ambience, Self::Sfx, Self::Voice];

    /// Fixed array index (`0..4`) for fast table lookups.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Bgm => 0,
            Self::Ambience => 1,
            Self::Sfx => 2,
            Self::Voice => 3,
        }
    }

    /// Canonical lowercase name of this channel.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bgm => "bgm",
            Self::Ambience => "ambience",
            Self::Sfx => "sfx",
            Self::Voice => "voice",
        }
    }

    /// Parses a channel name (case-insensitive) including common VN aliases.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        if trimmed.eq_ignore_ascii_case("bgm") || trimmed.eq_ignore_ascii_case("music") {
            Some(Self::Bgm)
        } else if trimmed.eq_ignore_ascii_case("ambience")
            || trimmed.eq_ignore_ascii_case("ambient")
            || trimmed.eq_ignore_ascii_case("bgs")
        {
            Some(Self::Ambience)
        } else if trimmed.eq_ignore_ascii_case("sfx") || trimmed.eq_ignore_ascii_case("se") {
            Some(Self::Sfx)
        } else if trimmed.eq_ignore_ascii_case("voice") || trimmed.eq_ignore_ascii_case("vo") {
            Some(Self::Voice)
        } else {
            None
        }
    }

    /// Resolves an interned channel [`Id`] via `interner` and maps it to an [`AudioChannel`].
    #[must_use]
    pub fn from_id(id: Id, interner: &Interner) -> Option<Self> {
        let name = interner.resolve(id)?;
        Self::from_name(name)
    }

    /// Whether tracks on this channel loop by default when triggered from story cues.
    #[must_use]
    pub const fn default_loops(self) -> bool {
        matches!(self, Self::Bgm | Self::Ambience)
    }
}

impl fmt::Display for AudioChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Clamps any `f32` volume or gain factor into the safe finite unit interval `[0.0, 1.0]`.
///
/// - `NaN` (including `-NaN`) clamps to `0.0` (safe silence, never propagates).
/// - `-inf` and negative values clamp to `0.0` (normalized from `-0.0` to `+0.0`).
/// - `+inf` and values above `1.0` clamp to `1.0`.
#[must_use]
pub fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() || volume <= 0.0 {
        0.0
    } else if volume >= 1.0 {
        1.0
    } else {
        volume
    }
}

/// Plain-data command processed by [`crate::AudioMixer::execute`].
#[derive(Debug, Clone, PartialEq)]
pub enum AudioCommand {
    /// Start playing `track` on `channel` (crossfading if `fade_in_ms > 0` and a track is active).
    Play {
        /// Target bus channel.
        channel: AudioChannel,
        /// Asset key or path identifying the audio track.
        track: String,
        /// Whether playback loops continuously.
        looping: bool,
        /// Fade-in or crossfade duration in milliseconds (`0` = immediate).
        fade_in_ms: u32,
        /// Per-track gain multiplier (clamped via [`clamp_volume`]).
        volume: f32,
    },
    /// Stop playback on `channel` immediately (`fade_out_ms == 0`) or after a fade-out.
    Stop {
        /// Target bus channel.
        channel: AudioChannel,
        /// Fade-out duration in milliseconds (`0` = immediate stop).
        fade_out_ms: u32,
    },
    /// Set the user volume for `channel` (clamped to `[0.0, 1.0]`).
    SetVolume {
        /// Target bus channel.
        channel: AudioChannel,
        /// Desired linear volume (sanitized with [`clamp_volume`]).
        volume: f32,
    },
    /// Set the global master volume applied to all channels (clamped to `[0.0, 1.0]`).
    SetMasterVolume {
        /// Desired linear master volume (sanitized with [`clamp_volume`]).
        volume: f32,
    },
    /// Mute or unmute a single channel without altering its stored user volume.
    SetMute {
        /// Target bus channel.
        channel: AudioChannel,
        /// `true` to mute, `false` to unmute.
        muted: bool,
    },
    /// Mute or unmute all channels globally without altering per-channel mute or volume.
    SetMasterMute {
        /// `true` to mute globally, `false` to unmute.
        muted: bool,
    },
    /// Pause playback on `channel`, preserving track, volume, mute, ducking, and fade state.
    Pause {
        /// Target bus channel.
        channel: AudioChannel,
    },
    /// Resume playback on `channel`, restoring the exact state held prior to pause.
    Resume {
        /// Target bus channel.
        channel: AudioChannel,
    },
    /// Pause all channels, preserving per-channel state.
    PauseAll,
    /// Resume all channels, preserving per-channel state.
    ResumeAll,
}

/// Configuration for automatic ducking of background channels while voice is playing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DuckConfig {
    /// Whether voice ducking is active.
    pub enabled: bool,
    /// Target gain multiplier applied to ducked channels while voice is active (`0.0..=1.0`).
    pub duck_factor: f32,
    /// Ramp-down duration in milliseconds when voice starts (`0` = instant).
    pub attack_ms: u32,
    /// Ramp-up duration in milliseconds when voice stops (`0` = instant).
    pub release_ms: u32,
    /// Whether `Ambience` is ducked alongside `Bgm` (`Bgm` is always ducked when enabled).
    pub duck_ambience: bool,
}

impl Default for DuckConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            duck_factor: 0.35,
            attack_ms: 120,
            release_ms: 250,
            duck_ambience: true,
        }
    }
}

impl DuckConfig {
    /// Returns a sanitized copy with `duck_factor` clamped into `[0.0, 1.0]`.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            duck_factor: clamp_volume(self.duck_factor),
            ..self
        }
    }
}

/// Top-level configuration for [`crate::AudioMixer`].
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct MixerConfig {
    /// Automatic voice ducking policy.
    pub duck: DuckConfig,
    /// Default crossfade duration in milliseconds when a story `Cue::Audio` replaces active BGM.
    pub default_bgm_crossfade_ms: u32,
    /// Default crossfade duration in milliseconds when a story `Cue::Audio` replaces active ambience.
    pub default_ambience_crossfade_ms: u32,
}

/// Read-only snapshot of a single channel's live mixer state.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelSnapshot {
    /// Channel identifier.
    pub channel: AudioChannel,
    /// Active track name, if playing or paused.
    pub track: Option<String>,
    /// Whether the active track is looping.
    pub looping: bool,
    /// Stored user volume (`0.0..=1.0`).
    pub user_volume: f32,
    /// Per-track volume multiplier (`0.0..=1.0`).
    pub track_volume: f32,
    /// Current computed output gain (`0.0..=1.0`), accounting for master/mute/fade/ducking.
    pub effective_gain: f32,
    /// Whether this channel is muted.
    pub muted: bool,
    /// Whether this channel is paused.
    pub paused: bool,
    /// Current duck multiplier (`duck_factor..=1.0`).
    pub duck_multiplier: f32,
    /// Whether a fade-in, fade-out, or crossfade is currently in progress.
    pub is_fading: bool,
    /// Whether a crossfade to a queued next track is currently in progress.
    pub is_crossfading: bool,
}

/// Typed error returned by [`crate::AudioMixer`] and [`crate::AudioBackend`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// An interned [`Id`] could not be resolved in the supplied [`Interner`].
    UnresolvedId {
        /// The unresolved identifier.
        id: Id,
        /// Context field (`"channel"` or `"cue"` or `"voice"`).
        field: &'static str,
    },
    /// A resolved channel name did not match any known [`AudioChannel`].
    UnknownChannel {
        /// The unrecognized channel name.
        name: String,
    },
    /// A play or crossfade command supplied an empty or whitespace-only track name.
    EmptyTrackName,
    /// An audio asset could not be located by a backend resolver.
    AssetNotFound {
        /// Requested track key or path.
        track: String,
    },
    /// Audio bytes could not be decoded by a playback backend.
    DecodeFailed {
        /// Track key or path that failed decoding.
        track: String,
        /// Human-readable decode error description.
        reason: String,
    },
    /// Backend device or transport error.
    Backend {
        /// Human-readable backend failure description.
        message: String,
    },
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnresolvedId { id, field } => {
                write!(f, "unresolved {field} id ({})", id.raw())
            }
            Self::UnknownChannel { name } => write!(f, "unknown audio channel '{name}'"),
            Self::EmptyTrackName => write!(f, "audio track name must not be empty"),
            Self::AssetNotFound { track } => write!(f, "audio asset not found: '{track}'"),
            Self::DecodeFailed { track, reason } => {
                write!(f, "failed to decode audio '{track}': {reason}")
            }
            Self::Backend { message } => write!(f, "audio backend error: {message}"),
        }
    }
}

impl std::error::Error for AudioError {}
