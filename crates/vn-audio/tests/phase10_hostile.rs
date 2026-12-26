//! Phase 10 hostile integration tests for `vn-audio` and `vn-runtime` -> `vn-audio` integration.
//!
//! Covers:
//! - Voice ducking & clean restoration (instant, ramped, overlapping voices, natural completion)
//! - Continue stops voice, NOT BGM (end-to-end with `vn_runtime::Engine`)
//! - Volume clamping for `NaN`, `-NaN`, `+Inf`, `-Inf`, negative, and `> 1.0`
//! - Pause / resume preservation (track, volume, mute, ducking, crossfade progress)
//! - Crossfade lifecycle, mid-crossfade preemption, fade-out stop
//! - `Cue` and `Frame` (`Say` voice) application and deduplication
//! - Android sink surface & focus handling (`feature = "android"`)
//! - Desktop `RodioBackend` compile & graceful headless check (`feature = "desktop"`)

use std::collections::BTreeMap;

use vn_audio::{
    clamp_volume, AudioChannel, AudioCommand, AudioError, AudioMixer, BackendEvent, DuckConfig,
    MixerConfig, NullBackend,
};
use vn_core::Interner;
use vn_runtime::{ContentBundle, Engine, EngineCommand, EngineConfig};
use vn_story::{Cue, Frame, FrameKind, Instruction, Node, Program};

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4
}

#[test]
fn hostile_duck_and_restore_single_overlapping_and_natural_end() {
    let config = MixerConfig {
        duck: DuckConfig {
            enabled: true,
            duck_factor: 0.3,
            attack_ms: 100,
            release_ms: 200,
            duck_ambience: true,
        },
        ..MixerConfig::default()
    };
    let mut mixer = AudioMixer::with_config(NullBackend::new(), config);

    // Start BGM at 0.8 and Ambience at 0.5, plus SFX at 0.9.
    mixer.set_volume(AudioChannel::Bgm, 0.8).unwrap();
    mixer.set_volume(AudioChannel::Ambience, 0.5).unwrap();
    mixer.set_volume(AudioChannel::Sfx, 0.9).unwrap();

    mixer
        .play(AudioChannel::Bgm, "bgm/cafe.ogg", true, 0, 1.0)
        .unwrap();
    mixer
        .play(AudioChannel::Ambience, "amb/rain.ogg", true, 0, 1.0)
        .unwrap();
    mixer
        .play(AudioChannel::Sfx, "sfx/cup.ogg", false, 0, 1.0)
        .unwrap();

    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.8));
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Ambience), 0.5));
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Sfx), 0.9));

    // Voice 1 starts -> ramps down over 100ms.
    mixer
        .play(AudioChannel::Voice, "vo/line1.ogg", false, 0, 1.0)
        .unwrap();
    assert!(mixer.is_ducking());
    mixer.tick(50).unwrap();
    // Halfway from 1.0 to 0.3 = 0.65 -> BGM = 0.8 * 0.65 = 0.52.
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.52));
    // SFX must never be ducked.
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Sfx), 0.9));

    mixer.tick(50).unwrap();
    assert!(approx_eq(
        mixer.effective_gain(AudioChannel::Bgm),
        0.8 * 0.3
    ));
    assert!(approx_eq(
        mixer.effective_gain(AudioChannel::Ambience),
        0.5 * 0.3
    ));

    // Hostile overlapping Voice 2 starts while Voice 1 is still active:
    // MUST NOT double-duck to 0.3 * 0.3!
    mixer
        .play(AudioChannel::Voice, "vo/line2.ogg", false, 0, 1.0)
        .unwrap();
    mixer.tick(200).unwrap();
    assert!(approx_eq(
        mixer.effective_gain(AudioChannel::Bgm),
        0.8 * 0.3
    ));
    assert!(approx_eq(
        mixer.channel(AudioChannel::Bgm).duck_multiplier,
        0.3
    ));

    // Voice 2 finishes naturally on backend -> next tick detects completion and begins restore.
    mixer.backend_mut().mark_finished(AudioChannel::Voice);
    mixer.tick(100).unwrap();
    assert!(!mixer.is_ducking());
    // Halfway restored from 0.3 to 1.0 = 0.65.
    assert!(approx_eq(
        mixer.channel(AudioChannel::Bgm).duck_multiplier,
        0.65
    ));
    mixer.tick(100).unwrap();
    // Fully restored to exact 1.0 multiplier and exact 0.8 / 0.5 gains.
    assert!(approx_eq(
        mixer.channel(AudioChannel::Bgm).duck_multiplier,
        1.0
    ));
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.8));
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Ambience), 0.5));

    // Hostile redundant Stop on idle Voice must be a clean no-op with zero drift.
    mixer.stop(AudioChannel::Voice, 0).unwrap();
    mixer.tick(500).unwrap();
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.8));
}

#[test]
fn hostile_continue_stops_voice_not_bgm_end_to_end() {
    let mut interner = Interner::new();
    let prog_id = interner.intern("scene.cafe");
    let ch_bgm = interner.intern("bgm");
    let track_bgm = interner.intern("bgm/night_jazz.ogg");
    let line1 = interner.intern("text.1");
    let line2 = interner.intern("text.2");
    let voice1 = interner.intern("vo/hero_01.ogg");
    let n1 = interner.intern("n1");
    let n2 = interner.intern("n2");
    let n3 = interner.intern("n3");
    let n4 = interner.intern("n4");

    let nodes = vec![
        Node::new(
            n1,
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: track_bgm,
            }),
        ),
        Node::new(
            n2,
            Instruction::Say {
                speaker: None,
                face: None,
                text: line1,
                args: BTreeMap::new(),
                voice: Some(voice1),
            },
        ),
        Node::new(
            n3,
            Instruction::Say {
                speaker: None,
                face: None,
                text: line2,
                args: BTreeMap::new(),
                voice: None,
            },
        ),
        Node::new(n4, Instruction::End),
    ];

    let program = Program::new(prog_id, nodes, Vec::new()).unwrap();
    let bundle = ContentBundle::builder(program, interner).build();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 7).unwrap();

    // Instant ducking/restore for crisp assertions.
    let mixer_cfg = MixerConfig {
        duck: DuckConfig {
            enabled: true,
            duck_factor: 0.4,
            attack_ms: 0,
            release_ms: 0,
            duck_ambience: true,
        },
        ..MixerConfig::default()
    };
    let mut mixer = AudioMixer::with_config(NullBackend::new(), mixer_cfg);

    // Step 1: starts BGM and plays voice1; BGM is ducked immediately.
    let out1 = engine.step(EngineCommand::Continue).unwrap();
    mixer
        .apply_step(&out1.cues, out1.frame.as_ref(), engine.interner())
        .unwrap();

    assert_eq!(
        mixer.backend().active_track(AudioChannel::Bgm),
        Some("bgm/night_jazz.ogg")
    );
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Voice),
        Some("vo/hero_01.ogg")
    );
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.4));

    // Step 2: Continue -> stops Voice, restores BGM, and NEVER stops BGM!
    mixer.backend_mut().clear_trace();
    let out2 = engine.step(EngineCommand::Continue).unwrap();
    mixer
        .apply_step(&out2.cues, out2.frame.as_ref(), engine.interner())
        .unwrap();

    assert_eq!(mixer.backend().active_track(AudioChannel::Voice), None);
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Bgm),
        Some("bgm/night_jazz.ogg")
    );
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 1.0));
    assert!(mixer.backend().trace().contains(&BackendEvent::Stop {
        channel: AudioChannel::Voice
    }));
    assert!(!mixer.backend().trace().contains(&BackendEvent::Stop {
        channel: AudioChannel::Bgm
    }));
}

#[test]
fn hostile_volume_clamp_nan_inf_negative_and_overflow() {
    assert_eq!(clamp_volume(f32::NAN), 0.0);
    assert_eq!(clamp_volume(-f32::NAN), 0.0);
    assert_eq!(clamp_volume(f32::NEG_INFINITY), 0.0);
    assert_eq!(clamp_volume(-0.0), 0.0);
    assert!(!clamp_volume(-0.0).is_sign_negative());
    assert_eq!(clamp_volume(-42.0), 0.0);
    assert_eq!(clamp_volume(f32::INFINITY), 1.0);
    assert_eq!(clamp_volume(999.5), 1.0);
    assert_eq!(clamp_volume(0.42), 0.42);

    let cfg = MixerConfig {
        duck: DuckConfig {
            enabled: true,
            duck_factor: f32::NAN,
            attack_ms: 0,
            release_ms: 0,
            duck_ambience: true,
        },
        ..MixerConfig::default()
    };
    let mut mixer = AudioMixer::with_config(NullBackend::new(), cfg);
    assert_eq!(mixer.duck_config().duck_factor, 0.0);

    mixer
        .execute(AudioCommand::Play {
            channel: AudioChannel::Bgm,
            track: "bgm/theme.ogg".to_string(),
            looping: true,
            fade_in_ms: 0,
            volume: f32::INFINITY,
        })
        .unwrap();
    assert_eq!(mixer.effective_gain(AudioChannel::Bgm), 1.0);

    for hostile in [f32::NAN, -f32::NAN, f32::NEG_INFINITY, -10.0] {
        mixer.set_volume(AudioChannel::Bgm, hostile).unwrap();
        assert_eq!(mixer.channel(AudioChannel::Bgm).user_volume, 0.0);
        assert_eq!(mixer.effective_gain(AudioChannel::Bgm), 0.0);

        mixer.set_master_volume(hostile).unwrap();
        assert_eq!(mixer.master_volume(), 0.0);
        assert_eq!(mixer.effective_gain(AudioChannel::Bgm), 0.0);
    }

    mixer.set_master_volume(f32::INFINITY).unwrap();
    mixer.set_volume(AudioChannel::Bgm, 5.0).unwrap();
    assert_eq!(mixer.master_volume(), 1.0);
    assert_eq!(mixer.effective_gain(AudioChannel::Bgm), 1.0);

    // Every single gain ever recorded in NullBackend must be finite and in 0.0..=1.0.
    for ev in mixer.backend().trace() {
        match ev {
            BackendEvent::Play { gain, .. } | BackendEvent::SetGain { gain, .. } => {
                assert!(gain.is_finite(), "non-finite gain leaked: {gain}");
                assert!(
                    (0.0..=1.0).contains(gain),
                    "out-of-range gain leaked: {gain}"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn hostile_pause_resume_preserves_track_volume_mute_duck_and_crossfade() {
    let cfg = MixerConfig {
        duck: DuckConfig {
            enabled: true,
            duck_factor: 0.5,
            attack_ms: 0,
            release_ms: 0,
            duck_ambience: true,
        },
        ..MixerConfig::default()
    };
    let mut mixer = AudioMixer::with_config(NullBackend::new(), cfg);

    mixer.set_volume(AudioChannel::Bgm, 0.8).unwrap();
    mixer.set_mute(AudioChannel::Ambience, true).unwrap();

    mixer
        .play(AudioChannel::Bgm, "bgm/track_a.ogg", true, 0, 1.0)
        .unwrap();
    mixer
        .play(AudioChannel::Ambience, "amb/wind.ogg", true, 0, 1.0)
        .unwrap();
    mixer
        .play(AudioChannel::Voice, "vo/intro.ogg", false, 0, 1.0)
        .unwrap();

    // Start a 400ms crossfade on BGM (200ms out + 200ms in), advance 100ms (halfway out).
    mixer
        .crossfade(AudioChannel::Bgm, "bgm/track_b.ogg", true, 400)
        .unwrap();
    mixer.tick(100).unwrap();
    assert!(mixer.channel(AudioChannel::Bgm).is_crossfading);
    let gain_before_pause = mixer.effective_gain(AudioChannel::Bgm);
    // 0.8 (user) * 0.5 (duck) * 0.5 (fade out halfway) = 0.2.
    assert!(approx_eq(gain_before_pause, 0.2));

    // PauseAll -> advance time massively -> nothing may advance, swap, or lose state!
    mixer.pause_all().unwrap();
    assert!(mixer.channel(AudioChannel::Bgm).paused);
    assert!(mixer.channel(AudioChannel::Voice).paused);
    assert!(mixer.backend().is_paused(AudioChannel::Bgm));
    assert!(mixer.backend().is_paused(AudioChannel::Voice));

    mixer.tick(5_000).unwrap();
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Bgm),
        Some("bgm/track_a.ogg")
    );
    assert!(mixer.channel(AudioChannel::Bgm).is_crossfading);
    assert!(approx_eq(
        mixer.effective_gain(AudioChannel::Bgm),
        gain_before_pause
    ));

    // Change BGM volume while paused -> stored and applied cleanly on resume.
    mixer.set_volume(AudioChannel::Bgm, 0.6).unwrap();

    // ResumeAll -> preserves mute on Ambience, active ducking from Voice, and finishes crossfade.
    mixer.resume_all().unwrap();
    assert!(!mixer.channel(AudioChannel::Bgm).paused);
    assert!(!mixer.backend().is_paused(AudioChannel::Bgm));
    assert!(mixer.channel(AudioChannel::Ambience).muted);
    assert_eq!(mixer.effective_gain(AudioChannel::Ambience), 0.0);
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Voice),
        Some("vo/intro.ogg")
    );
    assert!(mixer.is_ducking());

    // Remaining 100ms of crossfade-out switches to track_b; 200ms fade-in completes it.
    mixer.tick(100).unwrap();
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Bgm),
        Some("bgm/track_b.ogg")
    );
    mixer.tick(200).unwrap();
    assert!(!mixer.channel(AudioChannel::Bgm).is_fading);
    // 0.6 (updated user volume) * 0.5 (voice duck) = 0.3.
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.3));
}

#[test]
fn hostile_crossfade_preemption_fade_out_and_cue_frame_validation() {
    let mut mixer = AudioMixer::new(NullBackend::new());

    // Empty track name rejected cleanly.
    assert_eq!(
        mixer.play(AudioChannel::Bgm, "   ", true, 0, 1.0),
        Err(AudioError::EmptyTrackName)
    );

    // Crossfade A -> B preempted mid-way by C.
    mixer
        .play(AudioChannel::Bgm, "bgm/a.ogg", true, 0, 1.0)
        .unwrap();
    mixer
        .crossfade(AudioChannel::Bgm, "bgm/b.ogg", true, 400)
        .unwrap();
    mixer.tick(100).unwrap();
    mixer
        .crossfade(AudioChannel::Bgm, "bgm/c.ogg", true, 200)
        .unwrap();
    mixer.tick(200).unwrap();
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Bgm),
        Some("bgm/c.ogg")
    );
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 1.0));

    // Fade-out stop over 100ms.
    mixer.stop(AudioChannel::Bgm, 100).unwrap();
    mixer.tick(50).unwrap();
    assert!(approx_eq(mixer.effective_gain(AudioChannel::Bgm), 0.5));
    assert!(mixer.channel(AudioChannel::Bgm).track.is_some());
    mixer.tick(50).unwrap();
    assert_eq!(mixer.channel(AudioChannel::Bgm).track, None);
    assert_eq!(mixer.backend().active_track(AudioChannel::Bgm), None);

    // Apply Frame (Say with voice) directly and check unknown channel error.
    let mut interner = Interner::new();
    let voice_id = interner.intern("vo/direct.ogg");
    let bad_ch = interner.intern("subwoofer");
    let dummy_cue = interner.intern("boom.ogg");
    let bg_id = interner.intern("bg/street.png");

    // Non-audio cue returns Ok(false).
    assert_eq!(
        mixer.apply_cue(&Cue::Background { asset: bg_id }, &interner),
        Ok(false)
    );

    // Unknown channel returns typed AudioError::UnknownChannel.
    assert_eq!(
        mixer.apply_cue(
            &Cue::Audio {
                channel: bad_ch,
                cue: dummy_cue
            },
            &interner
        ),
        Err(AudioError::UnknownChannel {
            name: "subwoofer".to_string()
        })
    );

    let say_frame = Frame {
        node: None,
        kind: FrameKind::Say,
        speaker: None,
        face: None,
        text: None,
        text_args: BTreeMap::new(),
        voice: Some(voice_id),
        screen: None,
        minigame: None,
        minigame_params: BTreeMap::new(),
        options: Vec::new(),
    };
    assert_eq!(mixer.apply_frame(&say_frame, &interner), Ok(true));
    assert_eq!(
        mixer.backend().active_track(AudioChannel::Voice),
        Some("vo/direct.ogg")
    );
}

#[cfg(feature = "android")]
#[test]
fn android_sink_surface_and_audio_focus_transitions() {
    use vn_audio::android::{
        AndroidAudioBackend, AndroidAudioConfig, AudioFocusState, StubAndroidSink,
    };

    let sink = StubAndroidSink::default();
    let cfg = AndroidAudioConfig {
        focus_duck_factor: 0.25,
        ..AndroidAudioConfig::default()
    };
    let backend = AndroidAudioBackend::try_new(sink, cfg).unwrap();
    let mut mixer = AudioMixer::new(backend);

    mixer
        .play(AudioChannel::Bgm, "bgm/android.ogg", true, 0, 0.8)
        .unwrap();
    assert!(approx_eq(
        mixer.backend().sink().gains[AudioChannel::Bgm.index()],
        0.8
    ));

    mixer
        .backend_mut()
        .on_audio_focus_change(AudioFocusState::LossTransientCanDuck)
        .unwrap();
    assert!(approx_eq(
        mixer.backend().sink().gains[AudioChannel::Bgm.index()],
        0.2
    ));

    mixer
        .backend_mut()
        .on_audio_focus_change(AudioFocusState::LossTransient)
        .unwrap();
    assert!(mixer.backend().sink().paused[AudioChannel::Bgm.index()]);

    mixer
        .backend_mut()
        .on_audio_focus_change(AudioFocusState::Gain)
        .unwrap();
    assert!(!mixer.backend().sink().paused[AudioChannel::Bgm.index()]);
    assert!(approx_eq(
        mixer.backend().sink().gains[AudioChannel::Bgm.index()],
        0.8
    ));
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_rodio_backend_api_compiles_and_handles_missing_device_gracefully() {
    use vn_audio::desktop::{FileAssetLoader, RodioBackend};

    // On headless CI without an audio output device, try_new returns Err(AudioError::Backend)
    // cleanly rather than panicking; on a desktop with audio hardware, it returns Ok.
    let loader = FileAssetLoader::new("nonexistent-assets-dir");
    match RodioBackend::try_new(loader) {
        Ok(backend) => {
            let mut mixer = AudioMixer::new(backend);
            let res = mixer.play(AudioChannel::Sfx, "missing.wav", false, 0, 1.0);
            assert!(matches!(res, Err(AudioError::AssetNotFound { .. })));
        }
        Err(AudioError::Backend { .. }) => {}
        Err(other) => panic!("unexpected error variant: {other:?}"),
    }
}
