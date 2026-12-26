# `vn-audio` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic multi-channel audio mixer, voice ducking, crossfade, and pluggable backends for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-story`
- **External dependencies:** `rodio`
- **Cargo features:** `desktop` = `["dep:rodio"]`, `android` = `[]`

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-audio/src/lib.rs` | `vn-audio` — Deterministic multi-channel audio mixer and backend abstraction for the Marko VN Engine. |
| `android` | `crates/vn-audio/src/android.rs` | Android audio sink surface (`feature = "android"`). |
| `backend` | `crates/vn-audio/src/backend.rs` | Pluggable [`AudioBackend`] trait and deterministic [`NullBackend`] trace recorder. |
| `desktop` | `crates/vn-audio/src/desktop.rs` | Desktop audio playback backend powered by `rodio` (`feature = "desktop"`). |
| `mixer` | `crates/vn-audio/src/mixer.rs` | Deterministic multi-channel [`AudioMixer`] with voice ducking, crossfades, pause/resume state preservation, and `vn-story` cue/frame integration. |
| `types` | `crates/vn-audio/src/types.rs` | Core audio types: channels, commands, volume sanitization, mixer configuration, snapshots, and typed errors. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `enum` | `AndroidAudioUsage` | `android` | Android `AudioAttributes` usage hint for a sink stream. |
| `struct` | `AndroidAudioConfig` | `android` | Configuration parameters passed when opening an Android audio sink surface. |
| `enum` | `AudioFocusState` | `android` | Android `AudioManager` focus transitions forwarded by the native host shell. |
| `trait` | `AndroidSinkSurface` | `android` | Host-implemented Android audio sink surface (JNI `AudioTrack`/`MediaPlayer` or NDK `AAudio`/`Oboe`). |
| `struct` | `AndroidAudioBackend` | `android` | [`AudioBackend`] adapter wrapping any [`AndroidSinkSurface`] and managing OS audio focus. |
| `struct` | `StubAndroidSink` | `android` | In-memory [`AndroidSinkSurface`] stub for compile-check and host-side integration testing. |
| `enum` | `BackendEvent` | `backend` | Single backend invocation recorded by [`NullBackend`]. |
| `trait` | `AudioBackend` | `backend` | Pluggable audio output backend driven by [`crate::AudioMixer`]. |
| `struct` | `NullBackend` | `backend` | Zero-I/O [`AudioBackend`] implementation that records every call into an ordered trace. |
| `trait` | `AudioAssetLoader` | `desktop` | Resolves logical track identifiers into raw encoded audio bytes (OGG/WAV/MP3/FLAC). |
| `struct` | `FileAssetLoader` | `desktop` | Simple filesystem-backed [`AudioAssetLoader`] resolving track keys relative to a root directory. |
| `struct` | `RodioBackend` | `desktop` | Desktop [`AudioBackend`] powered by `rodio`. |
| `struct` | `AudioMixer` | `mixer` | Deterministic four-channel audio mixer driving any [`AudioBackend`]. |
| `enum` | `AudioChannel` | `types` | Canonical audio bus channels supported by [`crate::AudioMixer`]. |
| `enum` | `AudioCommand` | `types` | Plain-data command processed by [`crate::AudioMixer::execute`]. |
| `struct` | `DuckConfig` | `types` | Configuration for automatic ducking of background channels while voice is playing. |
| `struct` | `MixerConfig` | `types` | Top-level configuration for [`crate::AudioMixer`]. |
| `struct` | `ChannelSnapshot` | `types` | Read-only snapshot of a single channel's live mixer state. |
| `enum` | `AudioError` | `types` | Typed error returned by [`crate::AudioMixer`] and [`crate::AudioBackend`] operations. |

## Public Free Functions

- `pub fn clamp_volume(volume: f32) -> f32` (`types`) — Clamps any `f32` volume or gain factor into the safe finite unit interval `[0.0, 1.0]`.

## Trait Methods

### `trait AndroidSinkSurface`

- `fn configure(&mut self, config: AndroidAudioConfig) -> Result<(), AudioError>` — Called once when the backend initializes with the requested stream configuration.
- `fn start_channel( &mut self, channel: AudioChannel, track: &str, looping: bool, gain: f32, ) -> Result<(), AudioError>` — Start playing `track` on `channel` with initial linear `gain` (`0.0..=1.0`).
- `fn stop_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Stop playback on `channel`.
- `fn set_channel_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError>` — Set the live linear gain (`0.0..=1.0`) for `channel`.
- `fn pause_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Pause playback on `channel`.
- `fn resume_channel(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Resume playback on `channel`.
- `fn is_channel_finished(&self, _channel: AudioChannel) -> bool` — Returns `true` if a non-looping track on `channel` has completed natively.

### `trait AudioAssetLoader`

- `fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError>` — Loads the raw encoded bytes for `track`.

### `trait AudioBackend`

- `fn play( &mut self, channel: AudioChannel, track: &str, looping: bool, gain: f32, ) -> Result<(), AudioError>` — Begin playing `track` on `channel` with initial linear `gain` (`0.0..=1.0`).
- `fn stop(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Stop active playback on `channel`.
- `fn set_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError>` — Update the live linear output gain (`0.0..=1.0`) for `channel`.
- `fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Pause playback on `channel`.
- `fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Resume paused playback on `channel`.
- `fn is_finished(&self, _channel: AudioChannel) -> bool` — Returns `true` if a non-looping track on `channel` has naturally finished playback.

## Type Methods

### `AndroidAudioBackend`

- `pub fn try_new(mut sink: S, mut config: AndroidAudioConfig) -> Result<Self, AudioError>` — Initializes an [`AndroidAudioBackend`] and configures `sink`.
- `pub const fn sink(&self) -> &S` — Read-only access to the underlying [`AndroidSinkSurface`].
- `pub fn sink_mut(&mut self) -> &mut S` — Mutable access to the underlying [`AndroidSinkSurface`].
- `pub const fn focus_state(&self) -> AudioFocusState` — Current Android audio focus state.
- `pub fn on_audio_focus_change(&mut self, focus: AudioFocusState) -> Result<(), AudioError>` — Handles an Android `AudioManager.OnAudioFocusChangeListener` callback.

### `AudioChannel`

- `pub const fn index(self) -> usize` — Fixed array index (`0..4`) for fast table lookups.
- `pub const fn as_str(self) -> &'static str` — Canonical lowercase name of this channel.
- `pub fn from_name(name: &str) -> Option<Self>` — Parses a channel name (case-insensitive) including common VN aliases.
- `pub fn from_id(id: Id, interner: &Interner) -> Option<Self>` — Resolves an interned channel [`Id`] via `interner` and maps it to an [`AudioChannel`].
- `pub const fn default_loops(self) -> bool` — Whether tracks on this channel loop by default when triggered from story cues.

### `AudioMixer`

- `pub fn new(backend: B) -> Self` — Creates a new [`AudioMixer`] with default [`MixerConfig`] and `1.0` master/channel volumes.
- `pub fn with_config(backend: B, mut config: MixerConfig) -> Self` — Creates a new [`AudioMixer`] with explicit [`MixerConfig`] (sanitizing `duck_factor`).
- `pub const fn backend(&self) -> &B` — Read-only access to the underlying [`AudioBackend`].
- `pub fn backend_mut(&mut self) -> &mut B` — Mutable access to the underlying [`AudioBackend`] (e.g. to inspect or clear trace).
- `pub fn into_backend(self) -> B` — Consumes the mixer and returns the underlying [`AudioBackend`].
- `pub const fn master_volume(&self) -> f32` — Current sanitized master volume (`0.0..=1.0`).
- `pub const fn master_muted(&self) -> bool` — Whether global master mute is active.
- `pub const fn duck_config(&self) -> DuckConfig` — Current [`DuckConfig`].
- `pub fn set_duck_config(&mut self, duck: DuckConfig) -> Result<(), AudioError>` — Updates [`DuckConfig`] (sanitizing `duck_factor`) and reconciles immediate ducking.
- `pub fn is_ducking(&self) -> bool` — Returns `true` when voice ducking is enabled and the `Voice` channel is actively playing.
- `pub fn effective_gain(&self, channel: AudioChannel) -> f32` — Computes the current effective linear output gain (`0.0..=1.0`) for `channel`.
- `pub fn channel(&self, channel: AudioChannel) -> ChannelSnapshot` — Returns a read-only [`ChannelSnapshot`] of `channel`'s live state.
- `pub fn execute(&mut self, command: AudioCommand) -> Result<(), AudioError>` — Executes a single [`AudioCommand`] on the mixer and underlying backend.
- `pub fn play( &mut self, channel: AudioChannel, track: impl Into<String>, looping: bool, fade_in_ms: u32, volume: f32, ) -> Result<(), AudioError>` — Plays `track` on `channel`. If `fade_in_ms > 0` and a track is already playing on `channel`, performs a smooth two-phase crossfade; otherwise starts immediately or fades in.
- `pub fn crossfade( &mut self, channel: AudioChannel, track: impl Into<String>, looping: bool, duration_ms: u32, ) -> Result<(), AudioError>` — Explicitly crossfades `channel` to `track` over `duration_ms` milliseconds.
- `pub fn stop(&mut self, channel: AudioChannel, fade_out_ms: u32) -> Result<(), AudioError>` — Stops playback on `channel` immediately (`fade_out_ms == 0`) or after a fade-out.
- `pub fn set_volume(&mut self, channel: AudioChannel, volume: f32) -> Result<(), AudioError>` — Sets user volume for `channel` (clamped via [`clamp_volume`]).
- `pub fn set_master_volume(&mut self, volume: f32) -> Result<(), AudioError>` — Sets global master volume (clamped via [`clamp_volume`]).
- `pub fn set_mute(&mut self, channel: AudioChannel, muted: bool) -> Result<(), AudioError>` — Mutes or unmutes `channel` without modifying its stored user volume.
- `pub fn set_master_mute(&mut self, muted: bool) -> Result<(), AudioError>` — Mutes or unmutes all channels globally without modifying per-channel settings.
- `pub fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Pauses `channel`, preserving track, volume, mute, ducking, and fade progress.
- `pub fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError>` — Resumes `channel`, restoring the exact playback state held before pausing.
- `pub fn pause_all(&mut self) -> Result<(), AudioError>` — Pauses all four channels cleanly, preserving every channel's state.
- `pub fn resume_all(&mut self) -> Result<(), AudioError>` — Resumes all four channels cleanly, preserving every channel's state.
- `pub fn tick(&mut self, dt_ms: u32) -> Result<(), AudioError>` — Advances all active (non-paused) fades, crossfades, natural-completion checks, and voice ducking ramps by `dt_ms` logical milliseconds.
- `pub fn apply_cue(&mut self, cue: &Cue, interner: &Interner) -> Result<bool, AudioError>` — Applies a single [`vn_story::Cue`] to the mixer.
- `pub fn apply_cues(&mut self, cues: &[Cue], interner: &Interner) -> Result<usize, AudioError>` — Applies a slice of [`vn_story::Cue`]s in order, returning the number of audio cues applied.
- `pub fn apply_frame(&mut self, frame: &Frame, interner: &Interner) -> Result<bool, AudioError>` — Applies a [`vn_story::Frame`]: if it is a [`FrameKind::Say`] frame with `voice: Some(id)`, plays that voice line on [`AudioChannel::Voice`]. Returns `Ok(true)` if voice was played.
- `pub fn apply_step( &mut self, cues: &[Cue], frame: Option<&Frame>, interner: &Interner, ) -> Result<usize, AudioError>` — Applies both `cues` and an optional resting `frame` from a single runtime step.

### `DuckConfig`

- `pub fn sanitized(self) -> Self` — Returns a sanitized copy with `duck_factor` clamped into `[0.0, 1.0]`.

### `FileAssetLoader`

- `pub fn new(root: impl Into<PathBuf>) -> Self` — Creates a new [`FileAssetLoader`] rooted at `root`.

### `NullBackend`

- `pub fn new() -> Self` — Creates a new empty [`NullBackend`] with no active tracks and an empty trace.
- `pub fn trace(&self) -> &[BackendEvent]` — Returns the ordered slice of all recorded [`BackendEvent`]s.
- `pub fn clear_trace(&mut self)` — Clears the recorded event trace without altering active channel playback state.
- `pub fn active_track(&self, channel: AudioChannel) -> Option<&str>` — Returns the currently active track name on `channel`, if any.
- `pub fn last_gain(&self, channel: AudioChannel) -> f32` — Returns the last linear gain sent to `channel`.
- `pub fn is_paused(&self, channel: AudioChannel) -> bool` — Returns whether `channel` is currently paused on the backend.
- `pub fn mark_finished(&mut self, channel: AudioChannel)` — Simulates natural end-of-stream for a non-looping track on `channel`.

### `RodioBackend`

- `pub fn try_new<L: AudioAssetLoader>(loader: L) -> Result<Self, AudioError>` — Initializes the default desktop audio output device on a dedicated audio worker thread.
