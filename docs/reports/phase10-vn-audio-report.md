# Phase 10 — `vn-audio` & Runtime Voice Cue Implementation Report

## 1. Scope & Files Changed

Phase 10 only (parallel with Phase 9; `crates/vn-gpu` untouched; `vn-runtime` does NOT depend on `vn-audio`):

- `crates/vn-audio/Cargo.toml` — New crate; `std`-only default (`vn-core`, `vn-story`, zero third-party deps), optional `desktop` (`rodio 0.20`), optional `android` (sink surface).
- `crates/vn-audio/src/lib.rs` — Crate root with `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, feature-gated `desktop` and `android` modules, and public re-exports.
- `crates/vn-audio/src/types.rs` — `AudioChannel` (`Bgm`, `Ambience`, `Sfx`, `Voice`), `AudioCommand` (`Play`, `Stop`, `SetVolume`, `SetMasterVolume`, `SetMute`, `SetMasterMute`, `Pause`, `Resume`, `PauseAll`, `ResumeAll`), `clamp_volume`, `DuckConfig`, `MixerConfig`, `ChannelSnapshot`, and typed `AudioError`.
- `crates/vn-audio/src/backend.rs` — `AudioBackend` trait, `BackendEvent`, and `NullBackend` deterministic trace recorder with `mark_finished` simulation.
- `crates/vn-audio/src/mixer.rs` — `AudioMixer<B>` with deterministic gain math, voice ducking attack/release ramps, two-phase crossfade, fade-in/fade-out, pause/resume state preservation, and `vn_story::Cue` / `vn_story::Frame` (`Say` voice) application and deduplication.
- `crates/vn-audio/src/desktop.rs` — `feature = "desktop"` `RodioBackend` isolating `rodio::OutputStream` on a dedicated worker thread (`Send`, `#![forbid(unsafe_code)]`) with `AudioAssetLoader` / `FileAssetLoader`.
- `crates/vn-audio/src/android.rs` — `feature = "android"` `AndroidSinkSurface` trait, `AndroidAudioConfig`, `AndroidAudioUsage`, `AudioFocusState`, `AndroidAudioBackend<S>`, and `StubAndroidSink`.
- `crates/vn-audio/tests/phase10_hostile.rs` — Hostile integration suite covering duck/restore, end-to-end continue-stops-voice-not-BGM, `NaN`/`±Inf`/out-of-range volume clamping, pause/resume preservation, crossfade preemption, cue/frame validation, Android focus handling, and desktop backend compile/headless behavior.
- `crates/vn-runtime/src/config.rs` — Added `VOICE_CHANNEL_NAME` (`"voice"`) and `EngineConfig::stop_voice_on_continue` (default `true`).
- `crates/vn-runtime/src/lib.rs` — Re-exported `VOICE_CHANNEL_NAME`.
- `crates/vn-runtime/src/engine.rs` — Interned `"voice"` channel at startup (`Engine::voice_channel()`), emitted `Cue::Audio { channel: voice, cue }` for voiced `Say` frames, and emitted `Cue::StopAudio { channel: voice }` on `EngineCommand::Continue` when `stop_voice_on_continue` is enabled without affecting BGM or other channels.
- `crates/vn-runtime/tests/voice_cues.rs` — Integration tests for runtime voice cue emission and `stop_voice_on_continue` (`true` vs `false`).
- `Cargo.lock` — Updated workspace lockfile with optional `rodio` desktop dependency graph.
- `docs/reports/phase10-vn-audio-report.md` — This report.

## 2. Implemented Changes

1. **`vn-audio` Core Mixer & Backends (`crates/vn-audio/src/`)**
   - **Channels & Commands**: Four canonical buses (`Bgm`, `Ambience`, `Sfx`, `Voice`) with alias-aware name/ID parsing (`AudioChannel::from_name`, `AudioChannel::from_id`) and full `AudioCommand` dispatch (`play`, `stop`, `volume`, `mute`, `pause`, `resume`, plus master/global variants).
   - **Volume Clamping**: `clamp_volume` sanitizes `NaN`, `-NaN`, `-Inf`, negative values, and `-0.0` to `0.0`, and `+Inf` / `> 1.0` to `1.0` across user volume, master volume, track volume, and `DuckConfig::duck_factor`.
   - **Voice Ducking**: Automatically ducks `Bgm` (and optionally `Ambience`) while `Voice` is actively playing with configurable `duck_factor`, `attack_ms`, and `release_ms`. Overlapping voice plays never double-duck; stopping voice or natural completion via `AudioBackend::is_finished` restores exact pre-duck gain with zero drift.
   - **Crossfade & Fades**: Supports immediate switches, fade-in, fade-out stop, and two-phase crossfade (`AudioMixer::crossfade` / `Play { fade_in_ms > 0 }`), cleanly handling mid-crossfade preemption.
   - **Pause / Resume Preservation**: `pause`, `resume`, `pause_all`, and `resume_all` freeze fades and ducking on paused channels during `tick(dt_ms)` and preserve active tracks, mute flags, volumes, duck state, and crossfade progress across resume.
   - **`vn-story` Integration**: `apply_cue`, `apply_cues`, `apply_frame` (`FrameKind::Say` voice), and `apply_step` (deduplicating `Say.voice` when already emitted in `cues`).
   - **Backends**: `AudioBackend` trait + `NullBackend` with ordered `Vec<BackendEvent>` trace; `desktop::RodioBackend` (`rodio 0.20`) behind `feature = "desktop"`; `android::AndroidAudioBackend` + `AndroidSinkSurface` + `StubAndroidSink` behind `feature = "android"`.

2. **`vn-runtime` Voice Cue Emission (`crates/vn-runtime/src/`)**
   - Added `EngineConfig::stop_voice_on_continue: bool` (default `true`) and `VOICE_CHANNEL_NAME = "voice"`.
   - When resting on a `FrameKind::Say` with `voice: Some(cue)`, `Engine::step` emits `Cue::Audio { channel: voice, cue }` (avoiding duplication if already emitted by story cues).
   - When advancing past a voiced `Say` frame via `EngineCommand::Continue` with `stop_voice_on_continue == true`, `Engine::step` emits `Cue::StopAudio { channel: voice }` prior to subsequent cues while leaving BGM and stage audio untouched.
   - `crates/vn-runtime/Cargo.toml` unchanged; `vn-runtime` has zero dependency on `vn-audio`.

## 3. Verification Commands & Exact Test Counts

- `cargo fmt -p vn-audio -p vn-runtime -- --check` — **PASS** (0 diffs)
- `cargo clippy -p vn-audio --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo clippy -p vn-audio --features desktop --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo clippy -p vn-audio --features android --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo clippy -p vn-audio --all-features --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo clippy -p vn-runtime --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo test -p vn-audio` (default, std-only) — **PASS** (**5 passed, 0 failed**)
- `cargo test -p vn-audio --features android` — **PASS** (**6 passed, 0 failed**)
- `cargo test -p vn-audio --features desktop` — **PASS** (**6 passed, 0 failed**)
- `cargo test -p vn-audio --all-features` — **PASS** (**7 passed, 0 failed**)
- `cargo test -p vn-runtime` — **PASS** (**40 passed, 0 failed**: 9 + 12 + 17 existing + 2 new voice cue tests)
- `cargo tree -p vn-audio --edges normal --depth 1` — **PASS** (only `vn-core`, `vn-story`; 0 third-party deps in default)
- `cargo tree -p vn-runtime --edges normal --depth 1` — **PASS** (no dependency on `vn-audio`)
- Arabic `.rs` scan (`crates/vn-audio`, `crates/vn-runtime`) — **PASS** (**0** Arabic codepoints)
- `crates/vn-gpu` — **untouched**
