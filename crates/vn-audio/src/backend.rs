//! Pluggable [`AudioBackend`] trait and deterministic [`NullBackend`] trace recorder.

use crate::types::{clamp_volume, AudioChannel, AudioError};

/// Single backend invocation recorded by [`NullBackend`].
#[derive(Debug, Clone, PartialEq)]
pub enum BackendEvent {
    /// Backend started playing `track` on `channel`.
    Play {
        /// Target bus channel.
        channel: AudioChannel,
        /// Track identifier.
        track: String,
        /// Whether playback loops.
        looping: bool,
        /// Initial effective linear gain (`0.0..=1.0`).
        gain: f32,
    },
    /// Backend stopped playback on `channel`.
    Stop {
        /// Target bus channel.
        channel: AudioChannel,
    },
    /// Backend updated the live linear gain on `channel`.
    SetGain {
        /// Target bus channel.
        channel: AudioChannel,
        /// Effective linear gain (`0.0..=1.0`).
        gain: f32,
    },
    /// Backend paused playback on `channel`.
    Pause {
        /// Target bus channel.
        channel: AudioChannel,
    },
    /// Backend resumed playback on `channel`.
    Resume {
        /// Target bus channel.
        channel: AudioChannel,
    },
}

/// Pluggable audio output backend driven by [`crate::AudioMixer`].
pub trait AudioBackend: Send {
    /// Begin playing `track` on `channel` with initial linear `gain` (`0.0..=1.0`).
    fn play(
        &mut self,
        channel: AudioChannel,
        track: &str,
        looping: bool,
        gain: f32,
    ) -> Result<(), AudioError>;

    /// Stop active playback on `channel`.
    fn stop(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Update the live linear output gain (`0.0..=1.0`) for `channel`.
    fn set_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError>;

    /// Pause playback on `channel`.
    fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Resume paused playback on `channel`.
    fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError>;

    /// Returns `true` if a non-looping track on `channel` has naturally finished playback.
    ///
    /// Backends that do not poll completion may keep the default `false`.
    fn is_finished(&self, _channel: AudioChannel) -> bool {
        false
    }
}

#[derive(Debug, Default, Clone)]
struct NullChannel {
    track: Option<String>,
    looping: bool,
    gain: f32,
    paused: bool,
    finished: bool,
}

/// Zero-I/O [`AudioBackend`] implementation that records every call into an ordered trace.
///
/// Ideal for deterministic tests, CI verification, and headless engine runs.
#[derive(Debug, Default, Clone)]
pub struct NullBackend {
    channels: [NullChannel; 4],
    trace: Vec<BackendEvent>,
}

impl NullBackend {
    /// Creates a new empty [`NullBackend`] with no active tracks and an empty trace.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the ordered slice of all recorded [`BackendEvent`]s.
    #[must_use]
    pub fn trace(&self) -> &[BackendEvent] {
        &self.trace
    }

    /// Clears the recorded event trace without altering active channel playback state.
    pub fn clear_trace(&mut self) {
        self.trace.clear();
    }

    /// Returns the currently active track name on `channel`, if any.
    #[must_use]
    pub fn active_track(&self, channel: AudioChannel) -> Option<&str> {
        self.channels[channel.index()].track.as_deref()
    }

    /// Returns the last linear gain sent to `channel`.
    #[must_use]
    pub fn last_gain(&self, channel: AudioChannel) -> f32 {
        self.channels[channel.index()].gain
    }

    /// Returns whether `channel` is currently paused on the backend.
    #[must_use]
    pub fn is_paused(&self, channel: AudioChannel) -> bool {
        self.channels[channel.index()].paused
    }

    /// Simulates natural end-of-stream for a non-looping track on `channel`.
    ///
    /// On the next [`crate::AudioMixer::tick`], the mixer observes completion, clears
    /// the channel, and restores ducking if `channel == AudioChannel::Voice`.
    pub fn mark_finished(&mut self, channel: AudioChannel) {
        let slot = &mut self.channels[channel.index()];
        if slot.track.is_some() && !slot.looping && !slot.paused {
            slot.finished = true;
            slot.track = None;
        }
    }
}

impl AudioBackend for NullBackend {
    fn play(
        &mut self,
        channel: AudioChannel,
        track: &str,
        looping: bool,
        gain: f32,
    ) -> Result<(), AudioError> {
        let gain = clamp_volume(gain);
        let slot = &mut self.channels[channel.index()];
        slot.track = Some(track.to_string());
        slot.looping = looping;
        slot.gain = gain;
        slot.paused = false;
        slot.finished = false;
        self.trace.push(BackendEvent::Play {
            channel,
            track: track.to_string(),
            looping,
            gain,
        });
        Ok(())
    }

    fn stop(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let slot = &mut self.channels[channel.index()];
        slot.track = None;
        slot.looping = false;
        slot.paused = false;
        slot.finished = false;
        self.trace.push(BackendEvent::Stop { channel });
        Ok(())
    }

    fn set_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError> {
        let gain = clamp_volume(gain);
        self.channels[channel.index()].gain = gain;
        self.trace.push(BackendEvent::SetGain { channel, gain });
        Ok(())
    }

    fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.channels[channel.index()].paused = true;
        self.trace.push(BackendEvent::Pause { channel });
        Ok(())
    }

    fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.channels[channel.index()].paused = false;
        self.trace.push(BackendEvent::Resume { channel });
        Ok(())
    }

    fn is_finished(&self, channel: AudioChannel) -> bool {
        self.channels[channel.index()].finished
    }
}
