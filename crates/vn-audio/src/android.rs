//! Android audio sink surface (`feature = "android"`).
//!
//! Defines a safe, `#![forbid(unsafe_code)]`, `Send` sink surface designed to be
//! bridged to Android's `AudioTrack`, `MediaPlayer`, `AAudio`, or `Oboe` from a
//! Kotlin/JNI or NDK host shell without pulling Android-only native dependencies
//! into host builds.

use crate::backend::AudioBackend;
use crate::types::{clamp_volume, AudioChannel, AudioError};

/// Android `AudioAttributes` usage hint for a sink stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AndroidAudioUsage {
    /// Interactive game audio (`USAGE_GAME`).
    Game,
    /// Media playback (`USAGE_MEDIA`).
    Media,
    /// Spoken narration or dialogue (`USAGE_ASSISTANCE_ACCESSIBILITY` / speech).
    Speech,
}

/// Configuration parameters passed when opening an Android audio sink surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AndroidAudioConfig {
    /// Preferred output sample rate in Hz (e.g. `48_000`).
    pub sample_rate_hz: u32,
    /// Preferred frames per hardware burst (`0` = platform default).
    pub frames_per_burst: u32,
    /// Android `AudioAttributes` usage hint.
    pub usage: AndroidAudioUsage,
    /// Gain multiplier applied when the OS signals `AudioFocusState::LossTransientCanDuck`.
    pub focus_duck_factor: f32,
}

impl Default for AndroidAudioConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: 48_000,
            frames_per_burst: 0,
            usage: AndroidAudioUsage::Game,
            focus_duck_factor: 0.25,
        }
    }
}

/// Android `AudioManager` focus transitions forwarded by the native host shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioFocusState {
    /// Full audio focus granted.
    Gain,
    /// Permanent audio focus loss (stop or pause playback).
    Loss,
    /// Temporary focus loss (e.g. phone call — pause until `Gain`).
    LossTransient,
    /// Temporary focus loss allowing ducked background output.
    LossTransientCanDuck,
}

/// Host-implemented Android audio sink surface (JNI `AudioTrack`/`MediaPlayer` or NDK `AAudio`/`Oboe`).
pub trait AndroidSinkSurface: Send {
    /// Called once when the backend initializes with the requested stream configuration.
    fn configure(&mut self, config: AndroidAudioConfig) -> Result<(), AudioError>;

    /// Start playing `track` on `channel` with initial linear `gain` (`0.0..=1.0`).
    fn start_channel(
        &mut self,
        channel: AudioChannel,
        track: &str,
        looping: bool,
        gain: f32,
    ) -> Result<(), AudioError>;

    /// Stop playback on `channel`.
    fn stop_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Set the live linear gain (`0.0..=1.0`) for `channel`.
    fn set_channel_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError>;

    /// Pause playback on `channel`.
    fn pause_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Resume playback on `channel`.
    fn resume_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Returns `true` if a non-looping track on `channel` has completed natively.
    fn is_channel_finished(&self, _channel: AudioChannel) -> bool {
        false
    }
}

/// [`AudioBackend`] adapter wrapping any [`AndroidSinkSurface`] and managing OS audio focus.
#[derive(Debug)]
pub struct AndroidAudioBackend<S: AndroidSinkSurface> {
    sink: S,
    config: AndroidAudioConfig,
    focus: AudioFocusState,
    channel_gains: [f32; 4],
    active: [bool; 4],
    paused_by_user: [bool; 4],
}

impl<S: AndroidSinkSurface> AndroidAudioBackend<S> {
    /// Initializes an [`AndroidAudioBackend`] and configures `sink`.
    pub fn try_new(mut sink: S, mut config: AndroidAudioConfig) -> Result<Self, AudioError> {
        config.focus_duck_factor = clamp_volume(config.focus_duck_factor);
        sink.configure(config)?;
        Ok(Self {
            sink,
            config,
            focus: AudioFocusState::Gain,
            channel_gains: [1.0; 4],
            active: [false; 4],
            paused_by_user: [false; 4],
        })
    }

    /// Read-only access to the underlying [`AndroidSinkSurface`].
    #[must_use]
    pub const fn sink(&self) -> &S {
        &self.sink
    }

    /// Mutable access to the underlying [`AndroidSinkSurface`].
    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    /// Current Android audio focus state.
    #[must_use]
    pub const fn focus_state(&self) -> AudioFocusState {
        self.focus
    }

    /// Handles an Android `AudioManager.OnAudioFocusChangeListener` callback.
    pub fn on_audio_focus_change(&mut self, focus: AudioFocusState) -> Result<(), AudioError> {
        let prev = self.focus;
        self.focus = focus;
        match focus {
            AudioFocusState::Gain => {
                for ch in AudioChannel::ALL {
                    let idx = ch.index();
                    if self.active[idx] && !self.paused_by_user[idx] {
                        if matches!(prev, AudioFocusState::Loss | AudioFocusState::LossTransient) {
                            self.sink.resume_channel(ch)?;
                        }
                        let gain = self.scaled_gain(ch);
                        self.sink.set_channel_gain(ch, gain)?;
                    }
                }
            }
            AudioFocusState::Loss | AudioFocusState::LossTransient => {
                for ch in AudioChannel::ALL {
                    let idx = ch.index();
                    if self.active[idx] && !self.paused_by_user[idx] {
                        self.sink.pause_channel(ch)?;
                    }
                }
            }
            AudioFocusState::LossTransientCanDuck => {
                for ch in AudioChannel::ALL {
                    let idx = ch.index();
                    if self.active[idx] && !self.paused_by_user[idx] {
                        if matches!(prev, AudioFocusState::Loss | AudioFocusState::LossTransient) {
                            self.sink.resume_channel(ch)?;
                        }
                        let gain = self.scaled_gain(ch);
                        self.sink.set_channel_gain(ch, gain)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn scaled_gain(&self, channel: AudioChannel) -> f32 {
        let base = self.channel_gains[channel.index()];
        match self.focus {
            AudioFocusState::Gain => clamp_volume(base),
            AudioFocusState::LossTransientCanDuck => {
                clamp_volume(base * self.config.focus_duck_factor)
            }
            AudioFocusState::Loss | AudioFocusState::LossTransient => 0.0,
        }
    }
}

impl<S: AndroidSinkSurface> AudioBackend for AndroidAudioBackend<S> {
    fn play(
        &mut self,
        channel: AudioChannel,
        track: &str,
        looping: bool,
        gain: f32,
    ) -> Result<(), AudioError> {
        let idx = channel.index();
        self.channel_gains[idx] = clamp_volume(gain);
        self.active[idx] = true;
        self.paused_by_user[idx] = false;
        let scaled = self.scaled_gain(channel);
        self.sink.start_channel(channel, track, looping, scaled)?;
        if matches!(
            self.focus,
            AudioFocusState::Loss | AudioFocusState::LossTransient
        ) {
            self.sink.pause_channel(channel)?;
        }
        Ok(())
    }

    fn stop(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let idx = channel.index();
        self.active[idx] = false;
        self.paused_by_user[idx] = false;
        self.sink.stop_channel(channel)
    }

    fn set_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError> {
        self.channel_gains[channel.index()] = clamp_volume(gain);
        let scaled = self.scaled_gain(channel);
        self.sink.set_channel_gain(channel, scaled)
    }

    fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.paused_by_user[channel.index()] = true;
        self.sink.pause_channel(channel)
    }

    fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let idx = channel.index();
        self.paused_by_user[idx] = false;
        if !matches!(
            self.focus,
            AudioFocusState::Loss | AudioFocusState::LossTransient
        ) {
            self.sink.resume_channel(channel)?;
        }
        Ok(())
    }

    fn is_finished(&self, channel: AudioChannel) -> bool {
        self.sink.is_channel_finished(channel)
    }
}

/// In-memory [`AndroidSinkSurface`] stub for compile-check and host-side integration testing.
#[derive(Debug, Default, Clone)]
pub struct StubAndroidSink {
    /// Last configuration passed to [`AndroidSinkSurface::configure`].
    pub config: Option<AndroidAudioConfig>,
    /// Active track per channel.
    pub tracks: [Option<String>; 4],
    /// Last gain sent per channel.
    pub gains: [f32; 4],
    /// Paused flag per channel.
    pub paused: [bool; 4],
}

impl AndroidSinkSurface for StubAndroidSink {
    fn configure(&mut self, config: AndroidAudioConfig) -> Result<(), AudioError> {
        self.config = Some(config);
        Ok(())
    }

    fn start_channel(
        &mut self,
        channel: AudioChannel,
        track: &str,
        _looping: bool,
        gain: f32,
    ) -> Result<(), AudioError> {
        let idx = channel.index();
        self.tracks[idx] = Some(track.to_string());
        self.gains[idx] = clamp_volume(gain);
        self.paused[idx] = false;
        Ok(())
    }

    fn stop_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let idx = channel.index();
        self.tracks[idx] = None;
        self.paused[idx] = false;
        Ok(())
    }

    fn set_channel_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError> {
        self.gains[channel.index()] = clamp_volume(gain);
        Ok(())
    }

    fn pause_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.paused[channel.index()] = true;
        Ok(())
    }

    fn resume_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.paused[channel.index()] = false;
        Ok(())
    }
}
