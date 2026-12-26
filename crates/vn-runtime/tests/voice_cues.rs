//! Phase 10 integration tests for `vn-runtime` voice cue emission and
//! `EngineConfig::stop_voice_on_continue` without depending on `vn-audio`.

use std::collections::BTreeMap;

use vn_core::Interner;
use vn_runtime::{ContentBundle, Engine, EngineCommand, EngineConfig, VOICE_CHANNEL_NAME};
use vn_story::{Cue, FrameKind, Instruction, Node, Program};

fn build_voiced_engine(
    stop_voice_on_continue: bool,
) -> (Engine, vn_core::Id, vn_core::Id, vn_core::Id, vn_core::Id) {
    let mut interner = Interner::new();
    let prog_id = interner.intern("scene.voice_test");
    let ch_bgm = interner.intern("bgm");
    let track_bgm = interner.intern("bgm.cafe_night");
    let line1 = interner.intern("line.1");
    let line2 = interner.intern("line.2");
    let line3 = interner.intern("line.3");
    let voice1 = interner.intern("vo.line1");
    let voice2 = interner.intern("vo.line2");
    let n_bgm = interner.intern("n.bgm");
    let n_say1 = interner.intern("n.say1");
    let n_say2 = interner.intern("n.say2");
    let n_say3 = interner.intern("n.say3");
    let n_end = interner.intern("n.end");

    let nodes = vec![
        Node::new(
            n_bgm,
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: track_bgm,
            }),
        ),
        Node::new(
            n_say1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: line1,
                args: BTreeMap::new(),
                voice: Some(voice1),
            },
        ),
        Node::new(
            n_say2,
            Instruction::Say {
                speaker: None,
                face: None,
                text: line2,
                args: BTreeMap::new(),
                voice: Some(voice2),
            },
        ),
        Node::new(
            n_say3,
            Instruction::Say {
                speaker: None,
                face: None,
                text: line3,
                args: BTreeMap::new(),
                voice: None,
            },
        ),
        Node::new(n_end, Instruction::End),
    ];

    let program = Program::new(prog_id, nodes, Vec::new()).expect("valid voiced test program");
    let bundle = ContentBundle::builder(program, interner).build();
    let config = EngineConfig {
        stop_voice_on_continue,
        ..EngineConfig::default()
    };
    let engine = Engine::new(bundle, config, 42).expect("engine startup");
    (engine, ch_bgm, track_bgm, voice1, voice2)
}

#[test]
fn continue_stops_voice_not_bgm_by_default() {
    let (mut engine, ch_bgm, track_bgm, voice1, voice2) = build_voiced_engine(true);
    let ch_voice = engine.voice_channel();
    assert_eq!(
        engine.interner().resolve(ch_voice),
        Some(VOICE_CHANNEL_NAME)
    );

    // Step 1: starts BGM and rests on voiced Say 1.
    let out1 = engine.step(EngineCommand::Continue).expect("step 1");
    assert_eq!(out1.frame.as_ref().map(|f| f.kind), Some(FrameKind::Say));
    assert_eq!(out1.frame.as_ref().and_then(|f| f.voice), Some(voice1));
    assert!(out1.cues.contains(&Cue::Audio {
        channel: ch_bgm,
        cue: track_bgm,
    }));
    assert!(out1.cues.contains(&Cue::Audio {
        channel: ch_voice,
        cue: voice1,
    }));
    assert!(!out1.cues.contains(&Cue::StopAudio { channel: ch_voice }));
    assert!(!out1.cues.contains(&Cue::StopAudio { channel: ch_bgm }));

    // Step 2: Continue from voiced Say 1 -> voiced Say 2.
    // Must emit StopAudio(voice) BEFORE Audio(voice, voice2), and NEVER StopAudio(bgm).
    let out2 = engine.step(EngineCommand::Continue).expect("step 2");
    assert_eq!(out2.frame.as_ref().and_then(|f| f.voice), Some(voice2));
    assert_eq!(
        out2.cues,
        vec![
            Cue::StopAudio { channel: ch_voice },
            Cue::Audio {
                channel: ch_voice,
                cue: voice2,
            },
        ]
    );
    assert!(!out2.cues.contains(&Cue::StopAudio { channel: ch_bgm }));
    assert_eq!(engine.stage().audio().get(&ch_bgm), Some(&track_bgm));

    // Step 3: Continue from voiced Say 2 -> silent Say 3.
    // Must emit StopAudio(voice) only; BGM stays active on stage.
    let out3 = engine.step(EngineCommand::Continue).expect("step 3");
    assert_eq!(out3.frame.as_ref().and_then(|f| f.voice), None);
    assert_eq!(out3.cues, vec![Cue::StopAudio { channel: ch_voice }]);
    assert_eq!(engine.stage().audio().get(&ch_bgm), Some(&track_bgm));

    // Step 4: Continue from silent Say 3 -> End. No spurious StopAudio(voice).
    let out4 = engine.step(EngineCommand::Continue).expect("step 4");
    assert_eq!(out4.frame.as_ref().map(|f| f.kind), Some(FrameKind::End));
    assert!(out4.cues.is_empty());
}

#[test]
fn stop_voice_on_continue_disabled_keeps_voice_running() {
    let (mut engine, _ch_bgm, _track_bgm, voice1, voice2) = build_voiced_engine(false);
    let ch_voice = engine.voice_channel();

    let out1 = engine.step(EngineCommand::Continue).expect("step 1");
    assert!(out1.cues.contains(&Cue::Audio {
        channel: ch_voice,
        cue: voice1,
    }));

    // Step 2: Continue from voiced Say 1 -> voiced Say 2 without StopAudio(voice).
    let out2 = engine.step(EngineCommand::Continue).expect("step 2");
    assert_eq!(
        out2.cues,
        vec![Cue::Audio {
            channel: ch_voice,
            cue: voice2,
        }]
    );

    // Step 3: Continue from voiced Say 2 -> silent Say 3 without StopAudio(voice).
    let out3 = engine.step(EngineCommand::Continue).expect("step 3");
    assert!(out3.cues.is_empty());
}
