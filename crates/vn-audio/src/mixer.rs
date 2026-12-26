//! Deterministic multi-channel [`AudioMixer`] with voice ducking, crossfades,
//! pause/resume state preservation, and `vn-story` cue/frame integration.

use std::collections::BTreeMap;

use vn_core::{Id, Interner};
use vn_story::{Cue, Frame, FrameKind};

use crate::backend::AudioBackend;
use crate::types::{
    clamp_volume, AudioChannel, AudioCommand, AudioError, ChannelSnapshot, DuckConfig, MixerConfig,
};

const GAIN_EPSILON: f32 = 1e-6;

#[derive(Debug, Clone)]
enum FadeState {
    FadeIn {
        elapsed_ms: u32,
        duration_ms: u32,
        from: f32,
    },
    FadeOutStop {
        elapsed_ms: u32,
        duration_ms: u32,
        from: f32,
    },
    CrossfadeOut {
        elapsed_ms: u32,
        duration_ms: u32,
        from: f32,
        next_track: String,
        next_looping: bool,
        next_volume: f32,
        fade_in_ms: u32,
    },
}

#[derive(Debug, Clone)]
struct ChannelState {
    track: Option<String>,
    looping: bool,
    user_volume: f32,
    track_volume: f32,
    muted: bool,
    paused: bool,
    fade_gain: f32,
    fade: Option<FadeState>,
    duck_multiplier: f32,
    last_sent_gain: Option<f32>,
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            track: None,
            looping: false,
            user_volume: 1.0,
            track_volume: 1.0,
            muted: false,
            paused: false,
            fade_gain: 1.0,
            fade: None,
            duck_multiplier: 1.0,
            last_sent_gain: None,
        }
    }
}

/// Deterministic four-channel audio mixer driving any [`AudioBackend`].
#[derive(Debug)]
pub struct AudioMixer<B: AudioBackend> {
    backend: B,
    config: MixerConfig,
    master_volume: f32,
    master_muted: bool,
    channels: [ChannelState; 4],
}

impl<B: AudioBackend> AudioMixer<B> {
    /// Creates a new [`AudioMixer`] with default [`MixerConfig`] and `1.0` master/channel volumes.
    #[must_use]
    pub fn new(backend: B) -> Self {
        Self::with_config(backend, MixerConfig::default())
    }

    /// Creates a new [`AudioMixer`] with explicit [`MixerConfig`] (sanitizing `duck_factor`).
    #[must_use]
    pub fn with_config(backend: B, mut config: MixerConfig) -> Self {
        config.duck = config.duck.sanitized();
        Self {
            backend,
            config,
            master_volume: 1.0,
            master_muted: false,
            channels: [
                ChannelState::default(),
                ChannelState::default(),
                ChannelState::default(),
                ChannelState::default(),
            ],
        }
    }

    /// Read-only access to the underlying [`AudioBackend`].
    #[must_use]
    pub const fn backend(&self) -> &B {
        &self.backend
    }

    /// Mutable access to the underlying [`AudioBackend`] (e.g. to inspect or clear trace).
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Consumes the mixer and returns the underlying [`AudioBackend`].
    #[must_use]
    pub fn into_backend(self) -> B {
        self.backend
    }

    /// Current sanitized master volume (`0.0..=1.0`).
    #[must_use]
    pub const fn master_volume(&self) -> f32 {
        self.master_volume
    }

    /// Whether global master mute is active.
    #[must_use]
    pub const fn master_muted(&self) -> bool {
        self.master_muted
    }

    /// Current [`DuckConfig`].
    #[must_use]
    pub const fn duck_config(&self) -> DuckConfig {
        self.config.duck
    }

    /// Updates [`DuckConfig`] (sanitizing `duck_factor`) and reconciles immediate ducking.
    pub fn set_duck_config(&mut self, duck: DuckConfig) -> Result<(), AudioError> {
        self.config.duck = duck.sanitized();
        self.sync_ducking_immediate()?;
        Ok(())
    }

    /// Returns `true` when voice ducking is enabled and the `Voice` channel is actively playing.
    #[must_use]
    pub fn is_ducking(&self) -> bool {
        self.config.duck.enabled && self.voice_is_active()
    }

    /// Computes the current effective linear output gain (`0.0..=1.0`) for `channel`.
    #[must_use]
    pub fn effective_gain(&self, channel: AudioChannel) -> f32 {
        let ch = &self.channels[channel.index()];
        if self.master_muted || ch.muted {
            return 0.0;
        }
        clamp_volume(
            self.master_volume
                * ch.user_volume
                * ch.track_volume
                * ch.fade_gain
                * ch.duck_multiplier,
        )
    }

    /// Returns a read-only [`ChannelSnapshot`] of `channel`'s live state.
    #[must_use]
    pub fn channel(&self, channel: AudioChannel) -> ChannelSnapshot {
        let ch = &self.channels[channel.index()];
        ChannelSnapshot {
            channel,
            track: ch.track.clone(),
            looping: ch.looping,
            user_volume: ch.user_volume,
            track_volume: ch.track_volume,
            effective_gain: self.effective_gain(channel),
            muted: ch.muted,
            paused: ch.paused,
            duck_multiplier: ch.duck_multiplier,
            is_fading: ch.fade.is_some(),
            is_crossfading: matches!(ch.fade, Some(FadeState::CrossfadeOut { .. })),
        }
    }

    // -----------------------------------------------------------------------
    // Command dispatch & ergonomic helpers
    // -----------------------------------------------------------------------

    /// Executes a single [`AudioCommand`] on the mixer and underlying backend.
    pub fn execute(&mut self, command: AudioCommand) -> Result<(), AudioError> {
        match command {
            AudioCommand::Play {
                channel,
                track,
                looping,
                fade_in_ms,
                volume,
            } => self.play(channel, track, looping, fade_in_ms, volume),
            AudioCommand::Stop {
                channel,
                fade_out_ms,
            } => self.stop(channel, fade_out_ms),
            AudioCommand::SetVolume { channel, volume } => self.set_volume(channel, volume),
            AudioCommand::SetMasterVolume { volume } => self.set_master_volume(volume),
            AudioCommand::SetMute { channel, muted } => self.set_mute(channel, muted),
            AudioCommand::SetMasterMute { muted } => self.set_master_mute(muted),
            AudioCommand::Pause { channel } => self.pause(channel),
            AudioCommand::Resume { channel } => self.resume(channel),
            AudioCommand::PauseAll => self.pause_all(),
            AudioCommand::ResumeAll => self.resume_all(),
        }
    }

    /// Plays `track` on `channel`. If `fade_in_ms > 0` and a track is already playing on
    /// `channel`, performs a smooth two-phase crossfade; otherwise starts immediately or fades in.
    pub fn play(
        &mut self,
        channel: AudioChannel,
        track: impl Into<String>,
        looping: bool,
        fade_in_ms: u32,
        volume: f32,
    ) -> Result<(), AudioError> {
        let track = track.into();
        if track.trim().is_empty() {
            return Err(AudioError::EmptyTrackName);
        }
        let track_volume = clamp_volume(volume);
        let idx = channel.index();

        if fade_in_ms > 0 && self.channels[idx].track.is_some() {
            let out_ms = fade_in_ms / 2;
            let in_ms = fade_in_ms.saturating_sub(out_ms);
            if out_ms > 0 {
                let from = self.channels[idx].fade_gain;
                self.channels[idx].fade = Some(FadeState::CrossfadeOut {
                    elapsed_ms: 0,
                    duration_ms: out_ms,
                    from,
                    next_track: track,
                    next_looping: looping,
                    next_volume: track_volume,
                    fade_in_ms: in_ms,
                });
                return Ok(());
            }
        }

        if self.channels[idx].track.is_some() {
            self.backend.stop(channel)?;
        }

        self.start_track_now(channel, track, looping, track_volume, fade_in_ms)?;
        if channel == AudioChannel::Voice {
            self.sync_ducking_immediate()?;
        }
        Ok(())
    }

    /// Explicitly crossfades `channel` to `track` over `duration_ms` milliseconds.
    pub fn crossfade(
        &mut self,
        channel: AudioChannel,
        track: impl Into<String>,
        looping: bool,
        duration_ms: u32,
    ) -> Result<(), AudioError> {
        self.play(channel, track, looping, duration_ms, 1.0)
    }

    /// Stops playback on `channel` immediately (`fade_out_ms == 0`) or after a fade-out.
    pub fn stop(&mut self, channel: AudioChannel, fade_out_ms: u32) -> Result<(), AudioError> {
        let idx = channel.index();
        if self.channels[idx].track.is_none() {
            return Ok(());
        }
        if fade_out_ms > 0 {
            let from = self.channels[idx].fade_gain;
            self.channels[idx].fade = Some(FadeState::FadeOutStop {
                elapsed_ms: 0,
                duration_ms: fade_out_ms,
                from,
            });
            return Ok(());
        }

        self.stop_track_now(channel)?;
        if channel == AudioChannel::Voice {
            self.sync_ducking_immediate()?;
        }
        Ok(())
    }

    /// Sets user volume for `channel` (clamped via [`clamp_volume`]).
    pub fn set_volume(&mut self, channel: AudioChannel, volume: f32) -> Result<(), AudioError> {
        self.channels[channel.index()].user_volume = clamp_volume(volume);
        self.sync_channel_gain(channel)
    }

    /// Sets global master volume (clamped via [`clamp_volume`]).
    pub fn set_master_volume(&mut self, volume: f32) -> Result<(), AudioError> {
        self.master_volume = clamp_volume(volume);
        for ch in AudioChannel::ALL {
            self.sync_channel_gain(ch)?;
        }
        Ok(())
    }

    /// Mutes or unmutes `channel` without modifying its stored user volume.
    pub fn set_mute(&mut self, channel: AudioChannel, muted: bool) -> Result<(), AudioError> {
        self.channels[channel.index()].muted = muted;
        self.sync_channel_gain(channel)
    }

    /// Mutes or unmutes all channels globally without modifying per-channel settings.
    pub fn set_master_mute(&mut self, muted: bool) -> Result<(), AudioError> {
        self.master_muted = muted;
        for ch in AudioChannel::ALL {
            self.sync_channel_gain(ch)?;
        }
        Ok(())
    }

    /// Pauses `channel`, preserving track, volume, mute, ducking, and fade progress.
    pub fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let ch = &mut self.channels[channel.index()];
        if ch.paused {
            return Ok(());
        }
        ch.paused = true;
        if ch.track.is_some() {
            self.backend.pause(channel)?;
        }
        Ok(())
    }

    /// Resumes `channel`, restoring the exact playback state held before pausing.
    pub fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let was_paused = self.channels[channel.index()].paused;
        if !was_paused {
            return Ok(());
        }
        self.channels[channel.index()].paused = false;
        if self.channels[channel.index()].track.is_some() {
            self.backend.resume(channel)?;
            self.sync_channel_gain(channel)?;
        }
        Ok(())
    }

    /// Pauses all four channels cleanly, preserving every channel's state.
    pub fn pause_all(&mut self) -> Result<(), AudioError> {
        for ch in AudioChannel::ALL {
            self.pause(ch)?;
        }
        Ok(())
    }

    /// Resumes all four channels cleanly, preserving every channel's state.
    pub fn resume_all(&mut self) -> Result<(), AudioError> {
        for ch in AudioChannel::ALL {
            self.resume(ch)?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Deterministic time progression
    // -----------------------------------------------------------------------

    /// Advances all active (non-paused) fades, crossfades, natural-completion checks,
    /// and voice ducking ramps by `dt_ms` logical milliseconds.
    pub fn tick(&mut self, dt_ms: u32) -> Result<(), AudioError> {
        // 1. Poll natural end-of-stream on non-paused active channels.
        for ch in AudioChannel::ALL {
            let idx = ch.index();
            if !self.channels[idx].paused
                && self.channels[idx].track.is_some()
                && self.backend.is_finished(ch)
            {
                self.channels[idx].track = None;
                self.channels[idx].looping = false;
                self.channels[idx].fade = None;
                self.channels[idx].fade_gain = 1.0;
                self.channels[idx].last_sent_gain = None;
            }
        }

        // 2. Advance fades and crossfades on non-paused channels.
        for ch in AudioChannel::ALL {
            let idx = ch.index();
            if self.channels[idx].paused {
                continue;
            }
            let Some(fade) = self.channels[idx].fade.take() else {
                continue;
            };
            match fade {
                FadeState::FadeIn {
                    elapsed_ms,
                    duration_ms,
                    from,
                } => {
                    let next_elapsed = elapsed_ms.saturating_add(dt_ms);
                    if duration_ms == 0 || next_elapsed >= duration_ms {
                        self.channels[idx].fade_gain = 1.0;
                        self.channels[idx].fade = None;
                    } else {
                        let t = next_elapsed as f32 / duration_ms as f32;
                        self.channels[idx].fade_gain = clamp_volume(from + (1.0 - from) * t);
                        self.channels[idx].fade = Some(FadeState::FadeIn {
                            elapsed_ms: next_elapsed,
                            duration_ms,
                            from,
                        });
                    }
                    self.sync_channel_gain(ch)?;
                }
                FadeState::FadeOutStop {
                    elapsed_ms,
                    duration_ms,
                    from,
                } => {
                    let next_elapsed = elapsed_ms.saturating_add(dt_ms);
                    if duration_ms == 0 || next_elapsed >= duration_ms {
                        self.stop_track_now(ch)?;
                    } else {
                        let t = next_elapsed as f32 / duration_ms as f32;
                        self.channels[idx].fade_gain = clamp_volume(from * (1.0 - t));
                        self.channels[idx].fade = Some(FadeState::FadeOutStop {
                            elapsed_ms: next_elapsed,
                            duration_ms,
                            from,
                        });
                        self.sync_channel_gain(ch)?;
                    }
                }
                FadeState::CrossfadeOut {
                    elapsed_ms,
                    duration_ms,
                    from,
                    next_track,
                    next_looping,
                    next_volume,
                    fade_in_ms,
                } => {
                    let next_elapsed = elapsed_ms.saturating_add(dt_ms);
                    if duration_ms == 0 || next_elapsed >= duration_ms {
                        let leftover_ms = next_elapsed.saturating_sub(duration_ms);
                        self.backend.stop(ch)?;
                        self.start_track_now(
                            ch,
                            next_track,
                            next_looping,
                            next_volume,
                            fade_in_ms,
                        )?;
                        if leftover_ms > 0 && fade_in_ms > 0 {
                            if leftover_ms >= fade_in_ms {
                                self.channels[idx].fade_gain = 1.0;
                                self.channels[idx].fade = None;
                            } else {
                                let t = leftover_ms as f32 / fade_in_ms as f32;
                                self.channels[idx].fade_gain = clamp_volume(t);
                                self.channels[idx].fade = Some(FadeState::FadeIn {
                                    elapsed_ms: leftover_ms,
                                    duration_ms: fade_in_ms,
                                    from: 0.0,
                                });
                            }
                            self.sync_channel_gain(ch)?;
                        }
                    } else {
                        let t = next_elapsed as f32 / duration_ms as f32;
                        self.channels[idx].fade_gain = clamp_volume(from * (1.0 - t));
                        self.channels[idx].fade = Some(FadeState::CrossfadeOut {
                            elapsed_ms: next_elapsed,
                            duration_ms,
                            from,
                            next_track,
                            next_looping,
                            next_volume,
                            fade_in_ms,
                        });
                        self.sync_channel_gain(ch)?;
                    }
                }
            }
        }

        // 3. Advance ducking ramps on non-paused duckable channels.
        let duck_active = self.is_ducking();
        let duck_factor = self.config.duck.duck_factor;
        let attack_ms = self.config.duck.attack_ms;
        let release_ms = self.config.duck.release_ms;

        for ch in AudioChannel::ALL {
            if !self.is_duckable(ch) {
                continue;
            }
            let idx = ch.index();
            if self.channels[idx].paused {
                continue;
            }
            let target = if duck_active { duck_factor } else { 1.0 };
            let current = self.channels[idx].duck_multiplier;
            if (current - target).abs() <= GAIN_EPSILON {
                self.channels[idx].duck_multiplier = target;
                continue;
            }

            let span = (1.0 - duck_factor).max(GAIN_EPSILON);
            let next = if target < current {
                if attack_ms == 0 {
                    target
                } else {
                    let step = span * (dt_ms as f32 / attack_ms as f32);
                    (current - step).max(target)
                }
            } else if release_ms == 0 {
                target
            } else {
                let step = span * (dt_ms as f32 / release_ms as f32);
                (current + step).min(target)
            };

            self.channels[idx].duck_multiplier = clamp_volume(next);
            self.sync_channel_gain(ch)?;
        }

        Ok(())
    }

    // -----------------------------------------------------------------------
    // vn-story Cue & Frame integration
    // -----------------------------------------------------------------------

    /// Applies a single [`vn_story::Cue`] to the mixer.
    ///
    /// Returns `Ok(true)` if the cue was an audio cue (`Cue::Audio` or `Cue::StopAudio`),
    /// or `Ok(false)` for non-audio presentation cues.
    pub fn apply_cue(&mut self, cue: &Cue, interner: &Interner) -> Result<bool, AudioError> {
        match cue {
            Cue::Audio { channel, cue } => {
                let ch_name = interner.resolve(*channel).ok_or(AudioError::UnresolvedId {
                    id: *channel,
                    field: "channel",
                })?;
                let ch =
                    AudioChannel::from_name(ch_name).ok_or_else(|| AudioError::UnknownChannel {
                        name: ch_name.to_string(),
                    })?;
                let track = interner.resolve(*cue).ok_or(AudioError::UnresolvedId {
                    id: *cue,
                    field: "cue",
                })?;
                let fade_ms = match ch {
                    AudioChannel::Bgm => self.config.default_bgm_crossfade_ms,
                    AudioChannel::Ambience => self.config.default_ambience_crossfade_ms,
                    AudioChannel::Sfx | AudioChannel::Voice => 0,
                };
                self.play(ch, track, ch.default_loops(), fade_ms, 1.0)?;
                Ok(true)
            }
            Cue::StopAudio { channel } => {
                let ch_name = interner.resolve(*channel).ok_or(AudioError::UnresolvedId {
                    id: *channel,
                    field: "channel",
                })?;
                let ch =
                    AudioChannel::from_name(ch_name).ok_or_else(|| AudioError::UnknownChannel {
                        name: ch_name.to_string(),
                    })?;
                self.stop(ch, 0)?;
                Ok(true)
            }
            Cue::Background { .. }
            | Cue::Scene { .. }
            | Cue::Show { .. }
            | Cue::Hide { .. }
            | Cue::HideAll
            | Cue::PushStage
            | Cue::PopStage => Ok(false),
        }
    }

    /// Applies a slice of [`vn_story::Cue`]s in order, returning the number of audio cues applied.
    pub fn apply_cues(&mut self, cues: &[Cue], interner: &Interner) -> Result<usize, AudioError> {
        let mut applied = 0usize;
        for cue in cues {
            if self.apply_cue(cue, interner)? {
                applied += 1;
            }
        }
        Ok(applied)
    }

    /// Applies a [`vn_story::Frame`]: if it is a [`FrameKind::Say`] frame with `voice: Some(id)`,
    /// plays that voice line on [`AudioChannel::Voice`]. Returns `Ok(true)` if voice was played.
    pub fn apply_frame(&mut self, frame: &Frame, interner: &Interner) -> Result<bool, AudioError> {
        if frame.kind != FrameKind::Say {
            return Ok(false);
        }
        let Some(voice_id) = frame.voice else {
            return Ok(false);
        };
        let track = interner.resolve(voice_id).ok_or(AudioError::UnresolvedId {
            id: voice_id,
            field: "voice",
        })?;
        self.play(AudioChannel::Voice, track, false, 0, 1.0)?;
        Ok(true)
    }

    /// Applies both `cues` and an optional resting `frame` from a single runtime step.
    ///
    /// Deduplicates `Say.voice` when `cues` already started the same voice track on
    /// [`AudioChannel::Voice`] so callers never double-trigger voice playback.
    pub fn apply_step(
        &mut self,
        cues: &[Cue],
        frame: Option<&Frame>,
        interner: &Interner,
    ) -> Result<usize, AudioError> {
        let mut applied = self.apply_cues(cues, interner)?;
        if let Some(frame) = frame {
            if frame.kind == FrameKind::Say {
                if let Some(voice_id) = frame.voice {
                    let expected_track = interner.resolve(voice_id);
                    let already_playing = expected_track.is_some()
                        && self.channels[AudioChannel::Voice.index()].track.as_deref()
                            == expected_track;
                    if !already_playing && self.apply_frame(frame, interner)? {
                        applied += 1;
                    }
                }
            }
        }
        Ok(applied)
    }

    /// Synchronizes looping/active channels (`Bgm`, `Ambience`, `Sfx`, `Voice`) to match
    /// `active_audio` (e.g. `vn_state::StageState::audio()`):
    /// - Stops any currently active channel absent from `active_audio`.
    /// - Starts or switches any channel whose target track differs from the active track.
    /// - Leaves matching channels playing without interrupting them.
    pub fn sync_from_stage_audio(
        &mut self,
        active_audio: &BTreeMap<Id, Id>,
        interner: &Interner,
    ) -> Result<(), AudioError> {
        let mut desired: [Option<String>; 4] = [None, None, None, None];
        for (&ch_id, &cue_id) in active_audio {
            let ch_name = interner.resolve(ch_id).ok_or(AudioError::UnresolvedId {
                id: ch_id,
                field: "channel",
            })?;
            let ch =
                AudioChannel::from_name(ch_name).ok_or_else(|| AudioError::UnknownChannel {
                    name: ch_name.to_string(),
                })?;
            let track = interner.resolve(cue_id).ok_or(AudioError::UnresolvedId {
                id: cue_id,
                field: "cue",
            })?;
            desired[ch.index()] = Some(track.to_string());
        }

        for ch in AudioChannel::ALL {
            let idx = ch.index();
            match (&self.channels[idx].track, &desired[idx]) {
                (Some(_), None) => self.stop(ch, 0)?,
                (Some(cur), Some(target)) if cur == target => {}
                (_, Some(target)) => {
                    let fade_ms = match ch {
                        AudioChannel::Bgm => self.config.default_bgm_crossfade_ms,
                        AudioChannel::Ambience => self.config.default_ambience_crossfade_ms,
                        AudioChannel::Sfx | AudioChannel::Voice => 0,
                    };
                    self.play(ch, target, ch.default_loops(), fade_ms, 1.0)?;
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Internal helpers
    // -----------------------------------------------------------------------

    fn voice_is_active(&self) -> bool {
        let voice = &self.channels[AudioChannel::Voice.index()];
        voice.track.is_some() && !voice.paused
    }

    fn is_duckable(&self, channel: AudioChannel) -> bool {
        match channel {
            AudioChannel::Bgm => true,
            AudioChannel::Ambience => self.config.duck.duck_ambience,
            AudioChannel::Sfx | AudioChannel::Voice => false,
        }
    }

    fn start_track_now(
        &mut self,
        channel: AudioChannel,
        track: String,
        looping: bool,
        track_volume: f32,
        fade_in_ms: u32,
    ) -> Result<(), AudioError> {
        let idx = channel.index();
        self.channels[idx].track = Some(track.clone());
        self.channels[idx].looping = looping;
        self.channels[idx].track_volume = track_volume;
        self.channels[idx].paused = false;
        if fade_in_ms > 0 {
            self.channels[idx].fade_gain = 0.0;
            self.channels[idx].fade = Some(FadeState::FadeIn {
                elapsed_ms: 0,
                duration_ms: fade_in_ms,
                from: 0.0,
            });
        } else {
            self.channels[idx].fade_gain = 1.0;
            self.channels[idx].fade = None;
        }
        let gain = self.effective_gain(channel);
        self.backend.play(channel, &track, looping, gain)?;
        self.channels[idx].last_sent_gain = Some(gain);
        Ok(())
    }

    fn stop_track_now(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let idx = channel.index();
        self.backend.stop(channel)?;
        self.channels[idx].track = None;
        self.channels[idx].looping = false;
        self.channels[idx].paused = false;
        self.channels[idx].fade = None;
        self.channels[idx].fade_gain = 1.0;
        self.channels[idx].last_sent_gain = None;
        Ok(())
    }

    fn sync_channel_gain(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        let idx = channel.index();
        if self.channels[idx].track.is_none() {
            return Ok(());
        }
        let gain = self.effective_gain(channel);
        let should_send = match self.channels[idx].last_sent_gain {
            Some(prev) => (prev - gain).abs() > GAIN_EPSILON,
            None => true,
        };
        if should_send {
            self.backend.set_gain(channel, gain)?;
            self.channels[idx].last_sent_gain = Some(gain);
        }
        Ok(())
    }

    fn sync_ducking_immediate(&mut self) -> Result<(), AudioError> {
        let duck_active = self.is_ducking();
        let duck_factor = self.config.duck.duck_factor;
        let instant_down = self.config.duck.attack_ms == 0;
        let instant_up = self.config.duck.release_ms == 0;

        for ch in AudioChannel::ALL {
            if !self.is_duckable(ch) {
                continue;
            }
            let idx = ch.index();
            if self.channels[idx].paused {
                continue;
            }
            let target = if duck_active { duck_factor } else { 1.0 };
            let current = self.channels[idx].duck_multiplier;
            let should_snap =
                (target < current && instant_down) || (target > current && instant_up);
            if should_snap {
                self.channels[idx].duck_multiplier = target;
                self.sync_channel_gain(ch)?;
            }
        }
        Ok(())
    }
}
