//! Acceptance and hostile-input test suite for `vn-story`.

use vn_core::{Error as CoreError, Expr, Id, Interner, Value};
use vn_state::{GameState, PersistentProfile, Rollback};
use vn_story::{
    CallFrame, Cue, Effect, Frame, FrameKind, FrameOption, HostCommand, Input, Instruction,
    LabelDef, MenuOption, Node, Program, ProgramBuilder, ProgramError, StepOutcome, StoryError,
    StoryMachine, StorySnapshot, SwitchCase,
};

fn id(raw: u32) -> Id {
    Id::from_raw(raw).unwrap()
}

fn parse(source: &str, interner: &mut Interner) -> Expr {
    Expr::parse(source, interner).expect("valid test expression")
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Program>();
    assert_send_sync::<StoryMachine>();
    assert_send_sync::<Frame>();
    assert_send_sync::<StepOutcome>();
    assert_send_sync::<StorySnapshot>();
    assert_send_sync::<StoryError>();
    assert_send_sync::<ProgramError>();
    assert_send_sync::<Cue>();
    assert_send_sync::<HostCommand>();
    assert_send_sync::<Input>();
}

#[test]
fn demo_scene_full_flow_frames_cues_vars_and_anchors() {
    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let has_ticket = interner.intern("has_ticket");

    let prog_id = id(100);
    let lbl_start = id(200);
    let lbl_ferry = id(201);
    let lbl_work = id(202);
    let lbl_leave = id(203);

    let bg_harbor = id(300);
    let spk_guide = id(400);
    let face_smile = id(401);
    let txt_welcome = id(500);
    let txt_menu = id(501);
    let opt_buy = id(502);
    let opt_work = id(503);
    let opt_leave = id(504);
    let txt_ferry = id(505);
    let txt_work = id(506);
    let txt_leave = id(507);

    let n_bg = id(1001);
    let n_set_coins = id(1002);
    let n_say_welcome = id(1003);
    let n_menu = id(1004);
    let n_say_ferry = id(1005);
    let n_end_ferry = id(1006);
    let n_say_work = id(1007);
    let n_end_work = id(1008);
    let n_say_leave = id(1009);
    let n_end_leave = id(1010);

    let program = ProgramBuilder::new(prog_id)
        .label(lbl_start, n_bg)
        .label(lbl_ferry, n_say_ferry)
        .label(lbl_work, n_say_work)
        .label(lbl_leave, n_say_leave)
        .node(n_bg, Instruction::Cue(Cue::Background { asset: bg_harbor }))
        .node(
            n_set_coins,
            Instruction::Set {
                name: coins,
                expr: parse("12", &mut interner),
            },
        )
        .node(
            n_say_welcome,
            Instruction::Say {
                speaker: Some(spk_guide),
                face: Some(face_smile),
                text: txt_welcome,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_menu,
            Instruction::Menu {
                text: Some(txt_menu),
                options: vec![
                    MenuOption {
                        label: opt_buy,
                        condition: Some(parse("coins >= 5", &mut interner)),
                        effects: vec![
                            Effect::Set {
                                name: coins,
                                expr: parse("coins - 5", &mut interner),
                            },
                            Effect::Set {
                                name: has_ticket,
                                expr: parse("true", &mut interner),
                            },
                        ],
                        target: Some(lbl_ferry),
                    },
                    MenuOption {
                        label: opt_work,
                        condition: None,
                        effects: vec![],
                        target: Some(lbl_work),
                    },
                    MenuOption {
                        label: opt_leave,
                        condition: None,
                        effects: vec![],
                        target: Some(lbl_leave),
                    },
                ],
            },
        )
        .node(
            n_say_ferry,
            Instruction::Say {
                speaker: Some(spk_guide),
                face: None,
                text: txt_ferry,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end_ferry, Instruction::End)
        .node(
            n_say_work,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt_work,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end_work, Instruction::End)
        .node(
            n_say_leave,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt_leave,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end_leave, Instruction::End)
        .build()
        .unwrap();

    assert!(program.validation_report().is_clean());

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(42);
    let mut profile = PersistentProfile::new();

    // Step 1: start -> executes Cue(Background) + Set(coins=12), rests on Say.
    let s1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(s1.frame.node, Some(n_say_welcome));
    assert_eq!(s1.frame.kind, FrameKind::Say);
    assert_eq!(s1.frame.speaker, Some(spk_guide));
    assert_eq!(s1.frame.face, Some(face_smile));
    assert_eq!(s1.frame.text, Some(txt_welcome));
    assert_eq!(s1.cues, vec![Cue::Background { asset: bg_harbor }]);
    assert_eq!(s1.visited, vec![n_say_welcome]);
    assert_eq!(state.scene(), Some(prog_id));
    assert_eq!(state.anchor(), Some(n_say_welcome));
    assert_eq!(state.get_int(coins), Ok(12));
    assert!(profile.has_seen(prog_id, n_say_welcome));

    // Step 2: Continue -> rests on Menu with all 3 options visible.
    let s2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(s2.frame.node, Some(n_menu));
    assert_eq!(s2.frame.kind, FrameKind::Menu);
    assert_eq!(s2.frame.text, Some(txt_menu));
    assert_eq!(
        s2.frame.options,
        vec![
            FrameOption {
                visible_index: 0,
                label: opt_buy
            },
            FrameOption {
                visible_index: 1,
                label: opt_work
            },
            FrameOption {
                visible_index: 2,
                label: opt_leave
            },
        ]
    );
    assert_eq!(state.anchor(), Some(n_menu));
    assert!(profile.has_seen(prog_id, n_menu));

    // Step 3: Choose(0) -> buys ticket (coins=7, has_ticket=true), jumps to ferry Say.
    let s3 = vm
        .advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();
    assert_eq!(s3.frame.node, Some(n_say_ferry));
    assert_eq!(s3.frame.kind, FrameKind::Say);
    assert_eq!(s3.frame.text, Some(txt_ferry));
    assert_eq!(state.anchor(), Some(n_say_ferry));
    assert_eq!(state.get_int(coins), Ok(7));
    assert_eq!(state.get_bool(has_ticket), Ok(true));

    // Step 4: Continue -> End.
    let s4 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(s4.frame.node, Some(n_end_ferry));
    assert_eq!(s4.frame.kind, FrameKind::End);
    assert_eq!(state.anchor(), Some(n_end_ferry));
}

#[test]
fn visible_index_semantics_errors_and_wrong_inputs() {
    let mut interner = Interner::new();
    let flag = interner.intern("flag");

    let n_say = id(10);
    let n_menu = id(20);
    let n_opt0 = id(30);
    let n_opt1 = id(40);
    let n_opt2 = id(50);

    let program = ProgramBuilder::new(id(1))
        .label(id(100), n_opt0)
        .label(id(101), n_opt1)
        .label(id(102), n_opt2)
        .node(
            n_say,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(500),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_menu,
            Instruction::Menu {
                text: None,
                options: vec![
                    MenuOption {
                        label: id(600),
                        condition: None,
                        effects: vec![],
                        target: Some(id(100)),
                    },
                    MenuOption {
                        label: id(601),
                        condition: Some(parse("flag", &mut interner)),
                        effects: vec![],
                        target: Some(id(101)),
                    },
                    MenuOption {
                        label: id(602),
                        condition: None,
                        effects: vec![],
                        target: Some(id(102)),
                    },
                ],
            },
        )
        .node(
            n_opt0,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(700),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_opt1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(701),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_opt2,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(702),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program.clone());
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();

    // Choose before start is an error.
    assert!(matches!(
        vm.advance(&mut state, &mut profile, Input::Choose(0)),
        Err(StoryError::InvalidInput { node: None, .. })
    ));

    // Start -> rests on Say.
    vm.advance(&mut state, &mut profile, Input::Continue)
        .unwrap();

    // Choose on Say is an error.
    assert!(matches!(
        vm.advance(&mut state, &mut profile, Input::Choose(0)),
        Err(StoryError::InvalidInput {
            node: Some(n),
            ..
        }) if n == n_say
    ));

    // Missing variable `flag` in menu condition propagates Eval error and does NOT mark seen.
    let err = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap_err();
    assert_eq!(
        err,
        StoryError::Eval {
            node: n_menu,
            source: CoreError::UnknownVariable { id: flag },
        }
    );
    assert!(!profile.has_seen(id(1), n_menu));

    // Set flag = false -> middle option hidden; visible indices are 0 (600) and 1 (602).
    state.set(flag, Value::Bool(false)).unwrap();
    let menu_out = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(
        menu_out.frame.options,
        vec![
            FrameOption {
                visible_index: 0,
                label: id(600)
            },
            FrameOption {
                visible_index: 1,
                label: id(602)
            },
        ]
    );
    assert!(profile.has_seen(id(1), n_menu));

    // Continue on Menu is an error.
    assert!(matches!(
        vm.advance(&mut state, &mut profile, Input::Continue),
        Err(StoryError::InvalidInput {
            node: Some(n),
            ..
        }) if n == n_menu
    ));

    // Out-of-range visible index (2 >= 2) is an error.
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Choose(2))
            .unwrap_err(),
        StoryError::ChoiceOutOfRange {
            node: n_menu,
            index: 2,
            visible_count: 2,
        }
    );

    // Choose(1) selects the THIRD authored option (n_opt2), skipping hidden middle option.
    let chosen_out = vm
        .advance(&mut state, &mut profile, Input::Choose(1))
        .unwrap();
    assert_eq!(chosen_out.frame.node, Some(n_opt2));
    assert_eq!(chosen_out.frame.text, Some(id(702)));

    // Zero visible options error (and does NOT mark seen).
    let zero_menu = ProgramBuilder::new(id(2))
        .node(
            id(90),
            Instruction::Menu {
                text: None,
                options: vec![MenuOption {
                    label: id(600),
                    condition: Some(parse("false", &mut interner)),
                    effects: vec![],
                    target: None,
                }],
            },
        )
        .build()
        .unwrap();
    let mut vm2 = StoryMachine::new(zero_menu);
    let mut state2 = GameState::new(1);
    let mut profile2 = PersistentProfile::new();
    assert_eq!(
        vm2.advance(&mut state2, &mut profile2, Input::Continue)
            .unwrap_err(),
        StoryError::NoVisibleOptions { node: id(90) }
    );
    assert!(!profile2.has_seen(id(2), id(90)));
}

#[test]
fn effect_order_host_commands_and_set_failure_propagation() {
    let mut interner = Interner::new();
    let gold = interner.intern("gold");
    let eff_sfx = id(900);
    let eff_banner = id(901);

    let n_menu = id(10);
    let n_target = id(20);
    let n_fallthrough = id(30);

    let program = ProgramBuilder::new(id(1))
        .label(id(100), n_target)
        .node(
            n_menu,
            Instruction::Menu {
                text: None,
                options: vec![
                    MenuOption {
                        label: id(500),
                        condition: None,
                        effects: vec![
                            Effect::Set {
                                name: gold,
                                expr: parse("gold + 10", &mut interner),
                            },
                            Effect::Host {
                                effect: eff_sfx,
                                args: std::collections::BTreeMap::from([(
                                    vn_core::Id::from_raw(1).unwrap(),
                                    parse("gold * 2", &mut interner),
                                )]),
                            },
                            Effect::Set {
                                name: gold,
                                expr: parse("gold + 5", &mut interner),
                            },
                        ],
                        target: Some(id(100)),
                    },
                    MenuOption {
                        label: id(501),
                        condition: None,
                        effects: vec![Effect::Set {
                            name: gold,
                            expr: parse("gold / 0", &mut interner),
                        }],
                        target: Some(id(100)),
                    },
                ],
            },
        )
        .node(
            n_fallthrough,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(800),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_target,
            Instruction::Host {
                effect: eff_banner,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(id(21), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program.clone());
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();
    state.set(gold, Value::Int(10)).unwrap();

    // Rest on menu.
    vm.advance(&mut state, &mut profile, Input::Continue)
        .unwrap();

    // Choose(0): gold becomes 20 -> Host(eff_sfx, 40) -> gold becomes 25 -> jumps to n_target
    // -> emits Host(eff_banner, None) -> End. Host command never overrides jump target.
    let out = vm
        .advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();
    assert_eq!(out.frame.node, Some(id(21)));
    assert_eq!(out.frame.kind, FrameKind::End);
    assert_eq!(state.get_int(gold), Ok(25));
    assert_eq!(
        out.host_commands,
        vec![
            HostCommand {
                effect: eff_sfx,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    Value::Int(40)
                )]),
            },
            HostCommand {
                effect: eff_banner,
                args: std::collections::BTreeMap::new(),
            },
        ]
    );

    // Choose(1) on a fresh run: Set division by zero propagates with menu node context.
    let mut vm2 = StoryMachine::new(program);
    let mut state2 = GameState::new(1);
    let mut profile2 = PersistentProfile::new();
    state2.set(gold, Value::Int(10)).unwrap();
    vm2.advance(&mut state2, &mut profile2, Input::Continue)
        .unwrap();
    assert_eq!(
        vm2.advance(&mut state2, &mut profile2, Input::Choose(1))
            .unwrap_err(),
        StoryError::Eval {
            node: n_menu,
            source: CoreError::DivisionByZero,
        }
    );
}

#[test]
fn call_return_nesting_empty_return_depth_cap_step_limit_and_jump_if() {
    let mut interner = Interner::new();
    let flag = interner.intern("flag");

    // 1. Nested calls + JumpIf both branches + Return at empty stack ends program.
    let program = ProgramBuilder::new(id(1))
        .label(id(100), id(30)) // sub_outer
        .label(id(101), id(40)) // sub_inner
        .label(id(102), id(14)) // branch_true
        .node(
            id(10),
            Instruction::Call {
                target: id(100),
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(
            id(11),
            Instruction::JumpIf {
                condition: parse("flag", &mut interner),
                target: id(102),
            },
        )
        .node(
            id(12),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(501), // false branch
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(13), Instruction::Return) // empty stack -> ends program
        .node(
            id(14),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(502), // true branch
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(15), Instruction::Return) // empty stack -> ends program
        // sub_outer
        .node(
            id(30),
            Instruction::Call {
                target: id(101),
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(
            id(31),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(503), // after inner return
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(32), Instruction::Return)
        // sub_inner
        .node(
            id(40),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(504), // inside inner
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(41), Instruction::Return)
        .build()
        .unwrap();

    for &(flag_val, expected_branch_text, expected_end_node) in
        &[(false, id(501), id(13)), (true, id(502), id(15))]
    {
        let mut vm = StoryMachine::new(program.clone());
        let mut state = GameState::new(1);
        let mut profile = PersistentProfile::new();
        state.set(flag, Value::Bool(flag_val)).unwrap();

        let o1 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(o1.frame.text, Some(id(504)));
        assert_eq!(vm.call_depth(), 2);

        let o2 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(o2.frame.text, Some(id(503)));
        assert_eq!(vm.call_depth(), 1);

        let o3 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(o3.frame.text, Some(expected_branch_text));
        assert_eq!(vm.call_depth(), 0);

        let o4 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(o4.frame.kind, FrameKind::End);
        assert_eq!(o4.frame.node, Some(expected_end_node));

        // Advancing after Return-at-empty end errors with ProgramEnded.
        assert_eq!(
            vm.advance(&mut state, &mut profile, Input::Continue)
                .unwrap_err(),
            StoryError::ProgramEnded {
                node: Some(expected_end_node)
            }
        );
    }

    // 2. Call depth cap (infinite recursion).
    let rec_prog = ProgramBuilder::new(id(2))
        .label(id(200), id(10))
        .node(
            id(10),
            Instruction::Call {
                target: id(200),
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(id(11), Instruction::End)
        .build()
        .unwrap();
    let mut rec_vm = StoryMachine::with_limits(rec_prog, 10_000, 4).unwrap();
    let mut rec_state = GameState::new(1);
    let mut rec_profile = PersistentProfile::new();
    assert_eq!(
        rec_vm
            .advance(&mut rec_state, &mut rec_profile, Input::Continue)
            .unwrap_err(),
        StoryError::CallStackOverflow {
            node: Some(id(10)),
            max_depth: 4,
        }
    );

    // 3. Step limit on a jump loop.
    let loop_prog = ProgramBuilder::new(id(3))
        .label(id(300), id(10))
        .node(id(10), Instruction::Jump { target: id(300) })
        .build()
        .unwrap();
    let mut loop_vm = StoryMachine::with_step_limit(loop_prog, 25).unwrap();
    let mut loop_state = GameState::new(1);
    let mut loop_profile = PersistentProfile::new();
    assert_eq!(
        loop_vm
            .advance(&mut loop_state, &mut loop_profile, Input::Continue)
            .unwrap_err(),
        StoryError::StepLimitExceeded {
            limit: 25,
            node: id(10),
        }
    );
}

#[test]
fn snapshot_roundtrip_mid_call_and_hostile_imports_including_hash_mismatch() {
    let make_program = |inner_text: Id| {
        ProgramBuilder::new(id(7))
            .label(id(100), id(20))
            .label(id(101), id(30))
            .node(
                id(10),
                Instruction::Call {
                    target: id(100),
                    args: Vec::new(),
                    preserve_stage: false,
                },
            )
            .node(
                id(11),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(503),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(id(12), Instruction::End)
            .node(
                id(20),
                Instruction::Call {
                    target: id(101),
                    args: Vec::new(),
                    preserve_stage: false,
                },
            )
            .node(
                id(21),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(502),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(id(22), Instruction::Return)
            .node(
                id(30),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: inner_text,
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(id(31), Instruction::Return)
            .build()
            .unwrap()
    };

    let program = make_program(id(501));
    let mut vm = StoryMachine::new(program.clone());
    let mut state = GameState::new(99);
    let mut profile = PersistentProfile::new();

    // Advance into nested subroutine (call stack = [11, 21]).
    let o1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o1.frame.node, Some(id(30)));
    assert_eq!(
        vm.call_stack(),
        vec![CallFrame::return_only(11), CallFrame::return_only(21)]
    );

    let snap = vm.to_snapshot();
    assert_eq!(snap.program, 7);
    assert_eq!(snap.program_hash, program.content_hash());
    assert_eq!(
        snap.call_stack,
        vec![CallFrame::return_only(11), CallFrame::return_only(21)]
    );

    // Restore into a fresh machine + cloned state and continue identically.
    let mut restored_vm = StoryMachine::from_snapshot(program.clone(), &snap).unwrap();
    let mut restored_state = state.clone();
    let mut restored_profile = profile.clone();

    for _ in 0..3 {
        let a = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        let b = restored_vm
            .advance(&mut restored_state, &mut restored_profile, Input::Continue)
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(state.state_hash(), restored_state.state_hash());
    }

    // Amendment test: same program ID, one node changed -> rejected by ProgramHashMismatch.
    let modified_program = make_program(id(599));
    assert_eq!(modified_program.id(), program.id());
    assert_ne!(modified_program.content_hash(), program.content_hash());
    assert_eq!(
        StoryMachine::from_snapshot(modified_program.clone(), &snap).unwrap_err(),
        StoryError::ProgramHashMismatch {
            program: id(7),
            expected: modified_program.content_hash(),
            found: snap.program_hash,
        }
    );

    // Hostile import: wrong program ID.
    let wrong_prog = StorySnapshot {
        program: 999,
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &wrong_prog).unwrap_err(),
        StoryError::ProgramMismatch {
            expected: id(7),
            found: Some(id(999)),
        }
    );

    // Hostile import: raw 0 program ID.
    let zero_prog = StorySnapshot {
        program: 0,
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &zero_prog).unwrap_err(),
        StoryError::InvalidSnapshotId { field: "program" }
    );

    // Hostile import: raw 0 in call stack.
    let zero_stack = StorySnapshot {
        call_stack: vec![CallFrame::return_only(11), CallFrame::return_only(0)],
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &zero_stack).unwrap_err(),
        StoryError::InvalidSnapshotId {
            field: "call_stack"
        }
    );

    // Hostile import: unknown node ID in call stack.
    let unknown_node = StorySnapshot {
        call_stack: vec![CallFrame::return_only(11), CallFrame::return_only(9999)],
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &unknown_node).unwrap_err(),
        StoryError::UnknownNode { node: id(9999) }
    );

    // Hostile import: over-deep call stack.
    let over_deep = StorySnapshot {
        call_stack: vec![CallFrame::return_only(11); 300],
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &over_deep).unwrap_err(),
        StoryError::CallStackOverflow {
            node: None,
            max_depth: 256,
        }
    );

    // restore_snapshot on error leaves existing call stack untouched.
    let mut live_vm = StoryMachine::from_snapshot(program, &snap).unwrap();
    assert!(live_vm.restore_snapshot(&unknown_node).is_err());
    assert_eq!(
        live_vm.call_stack(),
        vec![CallFrame::return_only(11), CallFrame::return_only(21)]
    );
}

#[test]
fn rollback_restores_variables_and_anchor_while_preserving_profile_seen_set() {
    let mut interner = Interner::new();
    let coins = interner.intern("coins");

    let n_menu = id(10);
    let n_bought = id(20);
    let n_end = id(21);

    let program = ProgramBuilder::new(id(1))
        .label(id(100), n_bought)
        .node(
            n_menu,
            Instruction::Menu {
                text: None,
                options: vec![MenuOption {
                    label: id(500),
                    condition: None,
                    effects: vec![Effect::Set {
                        name: coins,
                        expr: parse("coins - 5", &mut interner),
                    }],
                    target: Some(id(100)),
                }],
            },
        )
        .node(
            n_bought,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(501),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end, Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(7);
    let mut profile = PersistentProfile::new();
    let mut rollback = Rollback::new();

    state.set(coins, Value::Int(20)).unwrap();
    vm.advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(state.anchor(), Some(n_menu));
    assert!(profile.has_seen(id(1), n_menu));
    assert!(!profile.has_seen(id(1), n_bought));

    // Checkpoint before choice.
    let pre_hash = state.state_hash();
    rollback.checkpoint(&state);

    // Advance via choice.
    vm.advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();
    assert_eq!(state.anchor(), Some(n_bought));
    assert_eq!(state.get_int(coins), Ok(15));
    assert!(profile.has_seen(id(1), n_bought));

    // Undo via Rollback: variables & anchor restored; profile seen-set NOT rolled back.
    assert!(rollback.undo(&mut state));
    assert_eq!(state.anchor(), Some(n_menu));
    assert_eq!(state.get_int(coins), Ok(20));
    assert_eq!(state.state_hash(), pre_hash);
    assert!(profile.has_seen(id(1), n_menu));
    assert!(profile.has_seen(id(1), n_bought));
}

#[test]
fn program_validation_errors_and_referenced_vars_completeness() {
    let mut interner = Interner::new();
    let v_a = interner.intern("a");
    let v_b = interner.intern("b");
    let v_c = interner.intern("c");
    let v_d = interner.intern("d");
    let v_e = interner.intern("e");
    let v_f = interner.intern("f");
    let v_g = interner.intern("g");

    // Empty program.
    assert_eq!(
        Program::new(id(1), vec![], vec![]).unwrap_err(),
        ProgramError::EmptyProgram
    );

    // Duplicate node ID.
    assert_eq!(
        Program::new(
            id(1),
            vec![
                Node::new(id(10), Instruction::End),
                Node::new(id(10), Instruction::End),
            ],
            vec![],
        )
        .unwrap_err(),
        ProgramError::DuplicateNodeId { node: id(10) }
    );

    // Duplicate label.
    assert_eq!(
        Program::new(
            id(1),
            vec![Node::new(id(10), Instruction::End)],
            vec![(id(100), id(10)), (id(100), id(10))],
        )
        .unwrap_err(),
        ProgramError::DuplicateLabel { label: id(100) }
    );

    // Label targeting non-existent node.
    assert_eq!(
        Program::new(
            id(1),
            vec![Node::new(id(10), Instruction::End)],
            vec![(id(100), id(999))],
        )
        .unwrap_err(),
        ProgramError::UnresolvedLabelTarget {
            label: id(100),
            node: id(999),
        }
    );

    // Unresolved jump label.
    assert_eq!(
        Program::new(
            id(1),
            vec![Node::new(id(10), Instruction::Jump { target: id(404) })],
            vec![],
        )
        .unwrap_err(),
        ProgramError::UnresolvedLabel {
            label: id(404),
            node: Some(id(10)),
        }
    );

    // Unresolved explicit entry label.
    assert_eq!(
        Program::with_entry(
            id(1),
            vec![Node::new(id(10), Instruction::End)],
            vec![],
            id(404),
        )
        .unwrap_err(),
        ProgramError::UnresolvedLabel {
            label: id(404),
            node: None,
        }
    );

    // Zero-option menu.
    assert_eq!(
        Program::new(
            id(1),
            vec![Node::new(
                id(10),
                Instruction::Menu {
                    text: None,
                    options: vec![],
                },
            )],
            vec![],
        )
        .unwrap_err(),
        ProgramError::EmptyMenu { node: id(10) }
    );

    // referenced_vars completeness across Set, JumpIf, Host, MenuOption condition & effects.
    let prog = ProgramBuilder::new(id(1))
        .label(id(100), id(50))
        .node(
            id(10),
            Instruction::Set {
                name: v_a,
                expr: parse("b + 1", &mut interner),
            },
        )
        .node(
            id(20),
            Instruction::JumpIf {
                condition: parse("c > 0", &mut interner),
                target: id(100),
            },
        )
        .node(
            id(30),
            Instruction::Host {
                effect: id(900),
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    parse("d * 2", &mut interner),
                )]),
            },
        )
        .node(
            id(40),
            Instruction::Menu {
                text: None,
                options: vec![MenuOption {
                    label: id(600),
                    condition: Some(parse("e == true", &mut interner)),
                    effects: vec![
                        Effect::Set {
                            name: v_f,
                            expr: parse("a + 1", &mut interner),
                        },
                        Effect::Host {
                            effect: id(901),
                            args: std::collections::BTreeMap::from([(
                                vn_core::Id::from_raw(1).unwrap(),
                                parse("g", &mut interner),
                            )]),
                        },
                    ],
                    target: None,
                }],
            },
        )
        .node(id(50), Instruction::End)
        .build()
        .unwrap();

    let mut expected = vec![v_a, v_b, v_c, v_d, v_e, v_f, v_g];
    expected.sort();
    assert_eq!(prog.referenced_vars(), expected);
}

#[test]
fn determinism_identical_runs_produce_identical_outcomes_and_state_hash() {
    let mut interner = Interner::new();
    let score = interner.intern("score");

    let program = ProgramBuilder::new(id(5))
        .label(id(100), id(30))
        .node(
            id(10),
            Instruction::Cue(Cue::Show {
                actor: id(200),
                asset: id(201),
                layer: 2,
                x: 500,
                y: 800,
            }),
        )
        .node(
            id(11),
            Instruction::Set {
                name: score,
                expr: parse("10", &mut interner),
            },
        )
        .node(
            id(12),
            Instruction::Say {
                speaker: Some(id(200)),
                face: None,
                text: id(300),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            id(13),
            Instruction::Menu {
                text: Some(id(301)),
                options: vec![
                    MenuOption {
                        label: id(302),
                        condition: Some(parse("score >= 10", &mut interner)),
                        effects: vec![
                            Effect::Set {
                                name: score,
                                expr: parse("score + 7", &mut interner),
                            },
                            Effect::Host {
                                effect: id(400),
                                args: std::collections::BTreeMap::from([(
                                    vn_core::Id::from_raw(1).unwrap(),
                                    parse("score", &mut interner),
                                )]),
                            },
                        ],
                        target: Some(id(100)),
                    },
                    MenuOption {
                        label: id(303),
                        condition: None,
                        effects: vec![],
                        target: None,
                    },
                ],
            },
        )
        .node(id(30), Instruction::End)
        .build()
        .unwrap();

    let run = || {
        let mut vm = StoryMachine::new(program.clone());
        let mut state = GameState::new(12345);
        let mut profile = PersistentProfile::new();
        let inputs = [Input::Continue, Input::Continue, Input::Choose(0)];
        let outcomes: Vec<StepOutcome> = inputs
            .into_iter()
            .map(|inp| vm.advance(&mut state, &mut profile, inp).unwrap())
            .collect();
        (outcomes, state.state_hash(), profile.profile_hash())
    };

    let (out_a, hash_a, prof_a) = run();
    let (out_b, hash_b, prof_b) = run();

    assert_eq!(out_a, out_b);
    assert_eq!(hash_a, hash_b);
    assert_eq!(prof_a, prof_b);
}

#[test]
fn explicit_entry_label_and_content_hash_sensitivity() {
    let mut interner = Interner::new();
    let x = interner.intern("x");

    let mut build = |entry_label: Id, x_coord: i32, expr_src: &str| {
        ProgramBuilder::new(id(1))
            .entry_label(entry_label)
            .label(id(100), id(10))
            .label(id(101), id(20))
            .node(
                id(10),
                Instruction::Cue(Cue::Show {
                    actor: id(300),
                    asset: id(301),
                    layer: 1,
                    x: x_coord,
                    y: 0,
                }),
            )
            .node(
                id(20),
                Instruction::Set {
                    name: x,
                    expr: parse(expr_src, &mut interner),
                },
            )
            .node(id(30), Instruction::End)
            .build()
            .unwrap()
    };

    let base = build(id(101), 10, "1 + 2");
    assert_eq!(base.entry(), id(20));

    // Entry point runs starting at node 20, skipping node 10's cue.
    let mut vm = StoryMachine::new(base.clone());
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();
    let out = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert!(out.cues.is_empty());
    assert_eq!(state.get_int(x), Ok(3));
    assert_eq!(out.frame.node, Some(id(30)));

    // Any semantic mutation changes content_hash.
    assert_ne!(
        base.content_hash(),
        build(id(100), 10, "1 + 2").content_hash()
    );
    assert_ne!(
        base.content_hash(),
        build(id(101), 11, "1 + 2").content_hash()
    );
    assert_ne!(
        base.content_hash(),
        build(id(101), 10, "1 + 3").content_hash()
    );
    assert_ne!(
        base.content_hash(),
        build(id(101), 10, "1 - 2").content_hash()
    );
}

#[test]
fn paired_rollback_with_story_snapshot_across_call_return_boundary() {
    let program = ProgramBuilder::new(id(1))
        .label(id(100), id(20))
        .node(
            id(10),
            Instruction::Call {
                target: id(100),
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(
            id(11),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(502),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(12), Instruction::End)
        .node(
            id(20),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(501),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(21), Instruction::Return)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();
    let mut rollback = Rollback::new();

    // Enter subroutine; call_stack = [11], anchor = 20.
    vm.advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(state.anchor(), Some(id(20)));
    assert_eq!(vm.call_stack(), vec![CallFrame::return_only(11)]);

    // Pair GameState checkpoint with StorySnapshot before crossing Return.
    rollback.checkpoint(&state);
    let story_cp = vm.to_snapshot();

    // Advance across Return to node 11 (call_stack is now empty).
    let after = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(after.frame.node, Some(id(11)));
    assert!(vm.call_stack().is_empty());

    // Restore both GameState and StoryMachine call stack, then replay identically.
    assert!(rollback.undo(&mut state));
    vm.restore_snapshot(&story_cp).unwrap();
    assert_eq!(state.anchor(), Some(id(20)));
    assert_eq!(vm.call_stack(), vec![CallFrame::return_only(11)]);

    let replayed = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(replayed, after);
}

#[test]
fn hostile_state_scene_or_anchor_rejected_without_panic() {
    let program = ProgramBuilder::new(id(1))
        .node(
            id(10),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(500),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(20), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();

    // Mismatched scene with an anchor set.
    state.set_position(Some(id(99)), Some(id(10))).unwrap();
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Continue)
            .unwrap_err(),
        StoryError::ProgramMismatch {
            expected: id(1),
            found: Some(id(99)),
        }
    );

    // Correct scene but unknown anchor.
    state.set_position(Some(id(1)), Some(id(999))).unwrap();
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Continue)
            .unwrap_err(),
        StoryError::UnknownNode { node: id(999) }
    );
}

#[test]
fn tail_call_at_final_node_executes_and_ends_cleanly() {
    let program = ProgramBuilder::new(id(1))
        .entry_label(id(100))
        .label(id(100), id(20))
        .label(id(101), id(10))
        .node(
            id(10),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(500),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(11), Instruction::Return)
        .node(
            id(20),
            Instruction::Call {
                target: id(101),
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();

    let o1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o1.frame.node, Some(id(10)));
    assert_eq!(vm.call_depth(), 0);

    let o2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o2.frame.kind, FrameKind::End);
    assert_eq!(o2.frame.node, Some(id(11)));
}

// ===========================================================================
// P0 regression tests
// ===========================================================================

#[test]
fn p0_1_implicit_falloff_end_does_not_restart_and_persists_across_snapshot() {
    let prog = ProgramBuilder::new(id(10))
        .node(
            id(100),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(500),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(prog.clone());
    let mut state = GameState::new(7);
    let mut profile = PersistentProfile::new();

    // Start -> Say
    let out1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(out1.frame.kind, FrameKind::Say);
    assert!(!vm.is_ended());

    // Continue -> implicit fall-off End
    let out2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(out2.frame.kind, FrameKind::End);
    assert_eq!(out2.frame.node, None);
    assert!(vm.is_ended());
    let ended_hash = state.state_hash();

    // Further Continue and Choose must return ProgramEnded, never restart.
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Continue)
            .unwrap_err(),
        StoryError::ProgramEnded { node: None }
    );
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Choose(0))
            .unwrap_err(),
        StoryError::ProgramEnded { node: None }
    );
    assert_eq!(state.state_hash(), ended_hash);
    assert_eq!(state.anchor(), None);

    // Snapshot roundtrip preserves ended state and resting End frame.
    let snap = vm.to_snapshot();
    assert!(snap.ended);
    let mut restored = StoryMachine::from_snapshot(prog, &snap).unwrap();
    assert!(restored.is_ended());
    let frame = restored.reconstruct_frame(&state).unwrap().unwrap();
    assert_eq!(frame.kind, FrameKind::End);
    assert_eq!(frame.node, None);
    assert_eq!(
        restored
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap_err(),
        StoryError::ProgramEnded { node: None }
    );
}

#[test]
fn p0_3_menu_choice_resolves_against_rendered_snapshot_after_state_mutation() {
    let mut interner = Interner::new();
    let flag = interner.intern("flag");
    let picked = interner.intern("picked");

    let prog = ProgramBuilder::new(id(20))
        .node(
            id(100),
            Instruction::Menu {
                text: Some(id(500)),
                options: vec![
                    MenuOption {
                        label: id(501),
                        condition: Some(Expr::parse("flag == true", &mut interner).unwrap()),
                        effects: vec![Effect::Set {
                            name: picked,
                            expr: Expr::parse("1", &mut interner).unwrap(),
                        }],
                        target: None,
                    },
                    MenuOption {
                        label: id(502),
                        condition: None,
                        effects: vec![Effect::Set {
                            name: picked,
                            expr: Expr::parse("2", &mut interner).unwrap(),
                        }],
                        target: None,
                    },
                ],
            },
        )
        .node(id(101), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(prog);
    let mut state = GameState::new(11);
    let mut profile = PersistentProfile::new();
    state.set(flag, Value::Bool(true)).unwrap();
    state.set(picked, Value::Int(0)).unwrap();

    // Render menu while flag == true: both options visible ([0: opt A, 1: opt B]).
    let menu = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(menu.frame.kind, FrameKind::Menu);
    assert_eq!(menu.frame.options.len(), 2);

    // Flip flag to false AFTER menu render, BEFORE Choose(0).
    state.set(flag, Value::Bool(false)).unwrap();

    // Out-of-range is judged against the rendered snapshot (2 options), not live state (1).
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Choose(2))
            .unwrap_err(),
        StoryError::ChoiceOutOfRange {
            node: id(100),
            index: 2,
            visible_count: 2,
        }
    );

    // Choosing index 0 MUST run originally displayed Option A (picked = 1), not Option B (2).
    let out = vm
        .advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();
    assert_eq!(out.frame.kind, FrameKind::End);
    assert_eq!(state.get_int(picked), Ok(1));
}

#[test]
fn p0_9_advance_is_transactional_on_error_and_counts_menu_effects_toward_step_limit() {
    let mut interner = Interner::new();
    let counter = interner.intern("counter");
    let unlock = interner.intern("unlock");

    let lbl_menu2 = id(200);
    let prog = ProgramBuilder::new(id(30))
        .label(lbl_menu2, id(101))
        .node(
            id(100),
            Instruction::Menu {
                text: Some(id(500)),
                options: vec![MenuOption {
                    label: id(501),
                    condition: None,
                    effects: vec![Effect::Set {
                        name: counter,
                        expr: Expr::parse("counter + 10", &mut interner).unwrap(),
                    }],
                    target: Some(lbl_menu2),
                }],
            },
        )
        .node(
            id(101),
            Instruction::Menu {
                text: Some(id(502)),
                options: vec![MenuOption {
                    label: id(503),
                    condition: Some(Expr::parse("unlock == true", &mut interner).unwrap()),
                    effects: Vec::new(),
                    target: None,
                }],
            },
        )
        .node(id(102), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(prog.clone());
    let mut state = GameState::new(13);
    let mut profile = PersistentProfile::new();
    state.set(counter, Value::Int(0)).unwrap();
    state.set(unlock, Value::Bool(false)).unwrap();

    let _ = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(state.anchor(), Some(id(100)));
    let pre_hash = state.state_hash();

    // Target menu has zero visible options -> error, and counter must remain 0.
    assert_eq!(
        vm.advance(&mut state, &mut profile, Input::Choose(0))
            .unwrap_err(),
        StoryError::NoVisibleOptions { node: id(101) }
    );
    assert_eq!(state.get_int(counter), Ok(0));
    assert_eq!(state.state_hash(), pre_hash);
    assert_eq!(state.anchor(), Some(id(100)));

    // Fix condition and retry -> succeeds with effect applied exactly once.
    state.set(unlock, Value::Bool(true)).unwrap();
    let out = vm
        .advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();
    assert_eq!(out.frame.kind, FrameKind::Menu);
    assert_eq!(out.frame.node, Some(id(101)));
    assert_eq!(state.get_int(counter), Ok(10));

    // Menu effects must count toward step_limit and remain transactional on breach.
    let prog_eff = ProgramBuilder::new(id(31))
        .node(
            id(100),
            Instruction::Menu {
                text: Some(id(500)),
                options: vec![MenuOption {
                    label: id(501),
                    condition: None,
                    effects: vec![
                        Effect::Set {
                            name: counter,
                            expr: Expr::parse("counter + 1", &mut interner).unwrap(),
                        },
                        Effect::Set {
                            name: counter,
                            expr: Expr::parse("counter + 1", &mut interner).unwrap(),
                        },
                        Effect::Set {
                            name: counter,
                            expr: Expr::parse("counter + 1", &mut interner).unwrap(),
                        },
                    ],
                    target: None,
                }],
            },
        )
        .node(id(101), Instruction::End)
        .build()
        .unwrap();

    let mut limited_vm = StoryMachine::with_step_limit(prog_eff, 2).unwrap();
    let mut st2 = GameState::new(15);
    let mut pr2 = PersistentProfile::new();
    st2.set(counter, Value::Int(0)).unwrap();
    let _ = limited_vm
        .advance(&mut st2, &mut pr2, Input::Continue)
        .unwrap();

    assert_eq!(
        limited_vm
            .advance(&mut st2, &mut pr2, Input::Choose(0))
            .unwrap_err(),
        StoryError::StepLimitExceeded {
            limit: 2,
            node: id(100),
        }
    );
    assert_eq!(st2.get_int(counter), Ok(0));
}

// =============================================================================
// Phase 3 Acceptance & Hostile Tests
// =============================================================================

#[test]
fn phase3_parameterized_call_scoped_locals_let_and_recursion_rollback_no_leak() {
    use std::collections::BTreeMap;

    let mut interner = Interner::new();
    let n_var = interner.intern("n");
    let temp = interner.intern("temp");
    let sum = interner.intern("sum");
    let arg_n = interner.intern("arg_n");
    let arg_temp = interner.intern("arg_temp");

    let prog_id = id(700);
    let lbl_countdown = id(701);
    let lbl_done = id(702);

    // Program:
    // n10: Set sum = 0
    // n11: Set temp = 999 (global temp must NEVER be overwritten by `Let temp`)
    // n12: Call countdown(3)
    // n13: Say after_call { arg_temp: temp }  -> sees global temp = 999
    // n14: End
    //
    // countdown(n):
    // n20: Let temp = n * 10
    // n21: AddVar sum += n
    // n22: Say depth_say { arg_n: n, arg_temp: temp }
    // n23: JumpIf (n <= 1) -> lbl_done
    // n24: Call countdown(n - 1)
    // n25: Say unwind_say { arg_n: n, arg_temp: temp }
    // n26 (lbl_done): Return
    let program = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_countdown, id(20), vec![n_var])
        .label(lbl_done, id(26))
        .node(
            id(10),
            Instruction::Set {
                name: sum,
                expr: parse("0", &mut interner),
            },
        )
        .node(
            id(11),
            Instruction::Set {
                name: temp,
                expr: parse("999", &mut interner),
            },
        )
        .node(
            id(12),
            Instruction::Call {
                target: lbl_countdown,
                args: vec![parse("3", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(
            id(13),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(900),
                args: BTreeMap::from([(arg_temp, parse("temp", &mut interner))]),
                voice: None,
            },
        )
        .node(id(14), Instruction::End)
        .node(
            id(20),
            Instruction::Let {
                name: temp,
                expr: parse("n * 10", &mut interner),
            },
        )
        .node(
            id(21),
            Instruction::AddVar {
                name: sum,
                delta: parse("n", &mut interner),
            },
        )
        .node(
            id(22),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(901),
                args: BTreeMap::from([
                    (arg_n, parse("n", &mut interner)),
                    (arg_temp, parse("temp", &mut interner)),
                ]),
                voice: None,
            },
        )
        .node(
            id(23),
            Instruction::JumpIf {
                condition: parse("n <= 1", &mut interner),
                target: lbl_done,
            },
        )
        .node(
            id(24),
            Instruction::Call {
                target: lbl_countdown,
                args: vec![parse("n - 1", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(
            id(25),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(902),
                args: BTreeMap::from([
                    (arg_n, parse("n", &mut interner)),
                    (arg_temp, parse("temp", &mut interner)),
                ]),
                voice: None,
            },
        )
        .node(id(26), Instruction::Return)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(77);
    let mut profile = PersistentProfile::new();
    let mut rollback = Rollback::new();

    // Depth 1: n=3, temp=30, sum=3 (global temp still 999)
    let o1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o1.frame.node, Some(id(22)));
    assert_eq!(o1.frame.text_args.get(&arg_n), Some(&Value::Int(3)));
    assert_eq!(o1.frame.text_args.get(&arg_temp), Some(&Value::Int(30)));
    assert_eq!(state.get_int(sum), Ok(3));
    assert_eq!(state.get_int(temp), Ok(999));
    assert_eq!(vm.call_depth(), 1);

    // Depth 2: n=2, temp=20, sum=5
    let o2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o2.frame.node, Some(id(22)));
    assert_eq!(o2.frame.text_args.get(&arg_n), Some(&Value::Int(2)));
    assert_eq!(o2.frame.text_args.get(&arg_temp), Some(&Value::Int(20)));
    assert_eq!(state.get_int(sum), Ok(5));
    assert_eq!(vm.call_depth(), 2);

    // Hostile: checkpoint at depth 2, advance into depth 3 and unwind, then rollback to depth 2!
    rollback.checkpoint(&state);
    let snap_depth2 = vm.to_snapshot();
    let hash_depth2 = state.state_hash();

    // Depth 3: n=1, temp=10, sum=6
    let o3 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o3.frame.node, Some(id(22)));
    assert_eq!(o3.frame.text_args.get(&arg_n), Some(&Value::Int(1)));
    assert_eq!(o3.frame.text_args.get(&arg_temp), Some(&Value::Int(10)));
    assert_eq!(state.get_int(sum), Ok(6));
    assert_eq!(vm.call_depth(), 3);

    // Unwind depth 3 -> lands on depth 2 unwind_say with n=2, temp=20 (no leak from depth 3!)
    let o4 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o4.frame.node, Some(id(25)));
    assert_eq!(o4.frame.text_args.get(&arg_n), Some(&Value::Int(2)));
    assert_eq!(o4.frame.text_args.get(&arg_temp), Some(&Value::Int(20)));
    assert_eq!(vm.call_depth(), 2);

    // Now roll back to depth 2 checkpoint: verify ZERO leak from depth 3!
    assert!(rollback.undo(&mut state));
    vm.restore_snapshot(&snap_depth2).unwrap();
    assert_eq!(state.state_hash(), hash_depth2);
    assert_eq!(state.get_int(sum), Ok(5));
    assert_eq!(vm.call_depth(), 2);
    assert_eq!(
        vm.current_locals().and_then(|m| m.get(&n_var)),
        Some(&Value::Int(2))
    );
    assert_eq!(
        vm.current_locals().and_then(|m| m.get(&temp)),
        Some(&Value::Int(20))
    );

    // Re-run from depth 2 all the way to completion and verify outer locals + global temp=999 intact.
    let _ = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap(); // depth 3 say
    let u2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap(); // depth 2 unwind
    assert_eq!(u2.frame.text_args.get(&arg_n), Some(&Value::Int(2)));
    assert_eq!(u2.frame.text_args.get(&arg_temp), Some(&Value::Int(20)));
    let u1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap(); // depth 1 unwind
    assert_eq!(u1.frame.text_args.get(&arg_n), Some(&Value::Int(3)));
    assert_eq!(u1.frame.text_args.get(&arg_temp), Some(&Value::Int(30)));
    let after = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap(); // node 13 after_call
    assert_eq!(after.frame.node, Some(id(13)));
    assert_eq!(after.frame.text_args.get(&arg_temp), Some(&Value::Int(999)));
    assert_eq!(vm.call_depth(), 0);
    assert!(vm.current_locals().is_none());
    assert_eq!(state.get_int(sum), Ok(6));
    assert_eq!(state.get_int(temp), Ok(999));
}

#[test]
fn phase3_hostile_let_outside_call_frame_errors_atomically() {
    let mut interner = Interner::new();
    let x = interner.intern("x");
    let prog = ProgramBuilder::new(id(710))
        .node(
            id(1),
            Instruction::Let {
                name: x,
                expr: parse("42", &mut interner),
            },
        )
        .node(id(2), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(prog);
    let mut state = GameState::new(1);
    let mut profile = PersistentProfile::new();
    let before_hash = state.state_hash();

    let err = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap_err();
    assert_eq!(err, StoryError::NoActiveCallFrame { node: id(1) });
    assert_eq!(state.state_hash(), before_hash);
    assert!(!state.contains(x));
}

#[test]
fn phase3_hostile_param_mismatch_and_label_def_validation_at_build_time() {
    let mut interner = Interner::new();
    let p1 = interner.intern("p1");
    let p2 = interner.intern("p2");

    // 1. Call with too few args -> ParamMismatch
    let err_few = ProgramBuilder::new(id(720))
        .label_with_params(id(100), id(20), vec![p1, p2])
        .node(
            id(10),
            Instruction::Call {
                target: id(100),
                args: vec![parse("1", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(id(11), Instruction::End)
        .node(id(20), Instruction::Return)
        .build()
        .unwrap_err();
    assert_eq!(
        err_few,
        ProgramError::ParamMismatch {
            node: Some(id(10)),
            label: id(100),
            expected: 2,
            provided: 1,
        }
    );

    // 2. Call with too many args -> ParamMismatch
    let err_many = ProgramBuilder::new(id(720))
        .label(id(100), id(20))
        .node(
            id(10),
            Instruction::Call {
                target: id(100),
                args: vec![parse("1", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(id(11), Instruction::End)
        .node(id(20), Instruction::Return)
        .build()
        .unwrap_err();
    assert_eq!(
        err_many,
        ProgramError::ParamMismatch {
            node: Some(id(10)),
            label: id(100),
            expected: 0,
            provided: 1,
        }
    );

    // 3. Jump to parameterized label -> ParamMismatch
    let err_jump = ProgramBuilder::new(id(720))
        .label_def(LabelDef::with_params(id(100), id(20), vec![p1]))
        .node(id(10), Instruction::Jump { target: id(100) })
        .node(id(20), Instruction::End)
        .build()
        .unwrap_err();
    assert_eq!(
        err_jump,
        ProgramError::ParamMismatch {
            node: Some(id(10)),
            label: id(100),
            expected: 1,
            provided: 0,
        }
    );

    // 4. Entry label with params -> ParamMismatch (node: None)
    let err_entry = ProgramBuilder::new(id(720))
        .entry_label(id(100))
        .label_with_params(id(100), id(10), vec![p1])
        .node(id(10), Instruction::End)
        .build()
        .unwrap_err();
    assert_eq!(
        err_entry,
        ProgramError::ParamMismatch {
            node: None,
            label: id(100),
            expected: 1,
            provided: 0,
        }
    );

    // 5. Duplicate param on LabelDef -> DuplicateParam
    let err_dup = ProgramBuilder::new(id(720))
        .label_with_params(id(100), id(10), vec![p1, p1])
        .node(id(10), Instruction::End)
        .build()
        .unwrap_err();
    assert_eq!(
        err_dup,
        ProgramError::DuplicateParam {
            label: id(100),
            param: p1,
        }
    );

    // 6. Invalid Id(0) in LabelDef params -> InvalidId
    let err_zero = ProgramBuilder::new(id(720))
        .label_with_params(id(100), id(10), vec![Id::INVALID])
        .node(id(10), Instruction::End)
        .build()
        .unwrap_err();
    assert_eq!(
        err_zero,
        ProgramError::InvalidId {
            field: "label.param",
            node: None,
        }
    );
}

#[test]
fn phase3_hostile_preserve_stage_snapshot_roundtrip_and_scene_cues() {
    use std::collections::BTreeMap;
    use vn_state::{GameStateSnapshot, StageActor};

    let bg_cafe = id(300);
    let bg_past = id(301);
    let actor_hosny = id(400);
    let pose_cafe = id(401);
    let actor_young = id(402);
    let pose_young = id(403);
    let ch_bgm = id(500);
    let track_cafe = id(501);
    let track_past = id(502);

    let program = ProgramBuilder::new(id(730))
        .label(id(100), id(20))
        .node(id(10), Instruction::Cue(Cue::Background { asset: bg_cafe }))
        .node(
            id(11),
            Instruction::Cue(Cue::Show {
                actor: actor_hosny,
                asset: pose_cafe,
                layer: 1,
                x: 120,
                y: 0,
            }),
        )
        .node(
            id(12),
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: track_cafe,
            }),
        )
        .node(
            id(13),
            Instruction::Call {
                target: id(100),
                args: Vec::new(),
                preserve_stage: true,
            },
        )
        .node(
            id(14),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(801),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(id(15), Instruction::End)
        // Flashback subroutine: replaces background & clears actors via Cue::Scene
        .node(id(20), Instruction::Cue(Cue::Scene { asset: bg_past }))
        .node(
            id(21),
            Instruction::Cue(Cue::Show {
                actor: actor_young,
                asset: pose_young,
                layer: 2,
                x: -50,
                y: 10,
            }),
        )
        .node(
            id(22),
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: track_past,
            }),
        )
        .node(
            id(23),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(802),
                args: BTreeMap::new(),
                voice: Some(id(850)),
            },
        )
        .node(id(24), Instruction::Return)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program.clone());
    let mut state = GameState::new(10);
    let mut profile = PersistentProfile::new();

    // Step 1: runs main cues, PushStage on preserve_stage Call, Scene + Show + Audio, rests at node 23.
    let s1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(s1.frame.node, Some(id(23)));
    assert_eq!(s1.frame.voice, Some(id(850)));
    assert!(s1.cues.contains(&Cue::PushStage));
    assert!(s1.cues.contains(&Cue::Scene { asset: bg_past }));
    // Stage during flashback: bg_past, ONLY actor_young (actor_hosny cleared by Cue::Scene), track_past.
    assert_eq!(state.stage().background(), Some(bg_past));
    assert!(state.stage().actor(actor_hosny).is_none());
    assert_eq!(
        state.stage().actor(actor_young),
        Some(&StageActor {
            asset: pose_young,
            layer: 2,
            x: -50,
            y: 10
        })
    );
    assert_eq!(state.stage().audio_cue(ch_bgm), Some(track_past));

    // Snapshot roundtrip while inside preserve_stage subroutine!
    let story_snap = vm.to_snapshot();
    let state_snap = GameStateSnapshot::from_state(&state);
    assert_eq!(story_snap.call_stack.len(), 1);
    assert!(story_snap.call_stack[0].saved_stage.is_some());

    let mut restored_vm = StoryMachine::from_snapshot(program, &story_snap).unwrap();
    let mut restored_state = GameState::from_snapshot(&state_snap).unwrap();
    let reconstructed = restored_vm
        .reconstruct_frame(&restored_state)
        .unwrap()
        .unwrap();
    assert_eq!(reconstructed.node, Some(id(23)));
    assert_eq!(reconstructed.voice, Some(id(850)));

    // Advance past Return: PopStage emitted and pre-call stage restored bit-identically!
    let s2 = restored_vm
        .advance(&mut restored_state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(s2.frame.node, Some(id(14)));
    assert_eq!(s2.cues, vec![Cue::PopStage]);
    assert_eq!(restored_state.stage().background(), Some(bg_cafe));
    assert!(restored_state.stage().actor(actor_young).is_none());
    assert_eq!(
        restored_state.stage().actor(actor_hosny),
        Some(&StageActor {
            asset: pose_cafe,
            layer: 1,
            x: 120,
            y: 0
        })
    );
    assert_eq!(restored_state.stage().audio_cue(ch_bgm), Some(track_cafe));
}

#[test]
fn phase3_multi_arg_host_add_var_checked_switch_first_match_and_start_minigame() {
    use std::collections::BTreeMap;

    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let route = interner.intern("route");
    let k_item = interner.intern("item");
    let k_qty = interner.intern("qty");
    let k_diff = interner.intern("difficulty");
    let k_name = interner.intern("name");

    let program = ProgramBuilder::new(id(740))
        .label(id(100), id(20))
        .label(id(101), id(30))
        .label(id(102), id(40))
        .node(
            id(10),
            Instruction::Set {
                name: coins,
                expr: parse("10", &mut interner),
            },
        )
        .node(
            id(11),
            Instruction::AddVar {
                name: coins,
                delta: parse("5", &mut interner),
            },
        )
        .node(
            id(12),
            Instruction::Set {
                name: route,
                expr: parse("2", &mut interner),
            },
        )
        .node(
            id(13),
            Instruction::Host {
                effect: id(600),
                args: BTreeMap::from([
                    (k_item, parse("\"coffee\"", &mut interner)),
                    (k_qty, parse("coins - 10", &mut interner)),
                ]),
            },
        )
        // Switch: first match wins (arm 1 matches route==2; arm 2 has 1/0 which must NOT execute!)
        .node(
            id(14),
            Instruction::Switch {
                expr: parse("route", &mut interner),
                cases: vec![
                    SwitchCase {
                        value: parse("1", &mut interner),
                        target: id(100),
                    },
                    SwitchCase {
                        value: parse("2.0", &mut interner),
                        target: id(101),
                    },
                    SwitchCase {
                        value: parse("1 / 0", &mut interner),
                        target: id(102),
                    },
                ],
                default: Some(id(102)),
            },
        )
        .node(id(20), Instruction::End)
        // Node 30: StartMinigame blocking frame with evaluated params
        .node(
            id(30),
            Instruction::StartMinigame {
                minigame: id(650),
                params: BTreeMap::from([
                    (k_diff, parse("coins", &mut interner)),
                    (k_name, parse("\"brew\"", &mut interner)),
                ]),
            },
        )
        .node(
            id(31),
            Instruction::Say {
                speaker: Some(id(700)),
                face: None,
                text: id(800),
                args: BTreeMap::from([(k_qty, parse("coins", &mut interner))]),
                voice: Some(id(801)),
            },
        )
        .node(id(32), Instruction::End)
        .node(id(40), Instruction::End)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(program);
    let mut state = GameState::new(9);
    let mut profile = PersistentProfile::new();

    let out1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(state.get_int(coins), Ok(15));
    assert_eq!(out1.host_commands.len(), 1);
    assert_eq!(out1.host_commands[0].effect, id(600));
    assert_eq!(
        out1.host_commands[0].args.get(&k_item),
        Some(&Value::Str("coffee".to_string()))
    );
    assert_eq!(out1.host_commands[0].args.get(&k_qty), Some(&Value::Int(5)));

    // Rested on StartMinigame -> FrameKind::MinigameRequest (not marked seen)
    assert_eq!(out1.frame.kind, FrameKind::MinigameRequest);
    assert_eq!(out1.frame.node, Some(id(30)));
    assert_eq!(out1.frame.minigame, Some(id(650)));
    assert_eq!(
        out1.frame.minigame_params.get(&k_diff),
        Some(&Value::Int(15))
    );
    assert_eq!(
        out1.frame.minigame_params.get(&k_name),
        Some(&Value::Str("brew".to_string()))
    );
    assert!(!profile.has_seen(id(740), id(30)));

    // Wrong input Choose(0) on MinigameRequest is rejected.
    assert!(matches!(
        vm.advance(&mut state, &mut profile, Input::Choose(0)),
        Err(StoryError::InvalidInput {
            node: Some(n),
            expected: "Continue",
            received: "Choose",
        }) if n == id(30)
    ));

    // reconstruct_frame while resting on MinigameRequest reproduces params.
    let rec = vm.reconstruct_frame(&state).unwrap().unwrap();
    assert_eq!(rec, out1.frame);

    // Continue advances past MinigameRequest to Say with args+voice.
    let out2 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(out2.frame.kind, FrameKind::Say);
    assert_eq!(out2.frame.text_args.get(&k_qty), Some(&Value::Int(15)));
    assert_eq!(out2.frame.voice, Some(id(801)));

    // Checked AddVar overflow error test (leaves state unchanged).
    let overflow_prog = ProgramBuilder::new(id(741))
        .node(
            id(1),
            Instruction::AddVar {
                name: coins,
                delta: parse("1", &mut interner),
            },
        )
        .node(id(2), Instruction::End)
        .build()
        .unwrap();
    let mut ov_vm = StoryMachine::new(overflow_prog);
    let mut ov_state = GameState::new(1);
    ov_state.set(coins, Value::Int(i64::MAX)).unwrap();
    let err = ov_vm
        .advance(&mut ov_state, &mut profile, Input::Continue)
        .unwrap_err();
    assert_eq!(
        err,
        StoryError::Eval {
            node: id(1),
            source: CoreError::IntegerOverflow,
        }
    );
    assert_eq!(ov_state.get_int(coins), Ok(i64::MAX));
}

#[test]
fn phase3_hostile_read_write_var_separation() {
    use std::collections::BTreeMap;

    let mut interner = Interner::new();
    let w_only = interner.intern("w_only");
    let r_cond = interner.intern("r_cond");
    let r_say = interner.intern("r_say");
    let r_host = interner.intern("r_host");
    let r_mg = interner.intern("r_mg");
    let r_delta = interner.intern("r_delta");
    let rw_add = interner.intern("rw_add");
    let local_let = interner.intern("local_let");
    let r_let = interner.intern("r_let");

    let prog = ProgramBuilder::new(id(750))
        .label(id(100), id(20))
        .node(
            id(10),
            Instruction::Set {
                name: w_only,
                expr: parse("100", &mut interner),
            },
        )
        .node(
            id(11),
            Instruction::AddVar {
                name: rw_add,
                delta: parse("r_delta", &mut interner),
            },
        )
        .node(
            id(12),
            Instruction::Let {
                name: local_let,
                expr: parse("r_let + 1", &mut interner),
            },
        )
        .node(
            id(13),
            Instruction::JumpIf {
                condition: parse("r_cond > 0", &mut interner),
                target: id(100),
            },
        )
        .node(
            id(14),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(800),
                args: BTreeMap::from([(id(900), parse("r_say", &mut interner))]),
                voice: None,
            },
        )
        .node(
            id(15),
            Instruction::Host {
                effect: id(600),
                args: BTreeMap::from([(id(901), parse("r_host", &mut interner))]),
            },
        )
        .node(
            id(16),
            Instruction::StartMinigame {
                minigame: id(650),
                params: BTreeMap::from([(id(902), parse("r_mg", &mut interner))]),
            },
        )
        .node(id(20), Instruction::End)
        .build()
        .unwrap();

    // Written vars: ONLY global writes (w_only, rw_add). NOT local_let, NOT any read-only vars!
    let mut expected_written = vec![w_only, rw_add];
    expected_written.sort();
    assert_eq!(prog.written_vars(), expected_written);
    assert!(!prog.written_vars().contains(&local_let));
    assert!(!prog.written_vars().contains(&r_cond));
    assert!(!prog.written_vars().contains(&r_delta));

    // Read vars: all read vars + rw_add (AddVar reads before writing). NOT w_only, NOT local_let!
    let mut expected_read = vec![r_cond, r_say, r_host, r_mg, r_delta, rw_add, r_let];
    expected_read.sort();
    assert_eq!(prog.read_vars(), expected_read);
    assert!(!prog.read_vars().contains(&w_only));
    assert!(!prog.read_vars().contains(&local_let));

    // referenced_vars() is the exact sorted union of written_vars() and read_vars().
    let mut expected_ref = vec![w_only, r_cond, r_say, r_host, r_mg, r_delta, rw_add, r_let];
    expected_ref.sort();
    assert_eq!(prog.referenced_vars(), expected_ref);
}

#[test]
fn phase3_hostile_patched_validate_compatible_accepts_patch_and_rejects_deleted_return() {
    use std::collections::BTreeMap;

    let mut interner = Interner::new();
    let p = interner.intern("p");

    let prog_id = id(760);
    let lbl_sub = id(100);
    let n_call = id(10);
    let n_after = id(11);
    let n_end = id(12);
    let n_sub_say = id(20);
    let n_sub_ret = id(21);

    let v1 = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_sub, n_sub_say, vec![p])
        .node(
            n_call,
            Instruction::Call {
                target: lbl_sub,
                args: vec![parse("7", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(
            n_after,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(800),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_sub_say,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(801),
                args: BTreeMap::from([(id(900), parse("p", &mut interner))]),
                voice: None,
            },
        )
        .node(n_sub_ret, Instruction::Return)
        .build()
        .unwrap();

    let mut vm = StoryMachine::new(v1.clone());
    let mut state = GameState::new(3);
    let mut profile = PersistentProfile::new();

    // Advance into subroutine: resting on n_sub_say, call_stack = [CallFrame { return_node: Some(n_after), locals: [(p, 7)] }]
    let o1 = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o1.frame.node, Some(n_sub_say));
    let snap = vm.to_snapshot();

    // Patched program v2: inserts a new Say node n_extra after n_after (changes content_hash, keeps n_after + n_sub_say).
    let n_extra = id(15);
    let v2_patched = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_sub, n_sub_say, vec![p])
        .node(
            n_call,
            Instruction::Call {
                target: lbl_sub,
                args: vec![parse("7", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(
            n_after,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(800),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_extra,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(802),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_sub_say,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(801),
                args: BTreeMap::from([(id(900), parse("p", &mut interner))]),
                voice: None,
            },
        )
        .node(n_sub_ret, Instruction::Return)
        .build()
        .unwrap();
    assert_ne!(v1.content_hash(), v2_patched.content_hash());

    // Strict validate rejects hash mismatch.
    assert!(matches!(
        snap.validate(&v2_patched, 256),
        Err(StoryError::ProgramHashMismatch { .. })
    ));
    assert!(matches!(
        StoryMachine::from_snapshot(v2_patched.clone(), &snap),
        Err(StoryError::ProgramHashMismatch { .. })
    ));

    // Patch-tolerant validate_compatible ACCEPTS and resumes cleanly through Return -> n_after -> n_extra!
    let frames = snap.validate_compatible(&v2_patched, 256).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].return_node, Some(n_after.raw()));
    let mut vm_v2 = StoryMachine::from_snapshot_compatible(v2_patched, &snap).unwrap();
    let rec = vm_v2.reconstruct_frame(&state).unwrap().unwrap();
    assert_eq!(rec.text_args.get(&id(900)), Some(&Value::Int(7)));
    let o2 = vm_v2
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o2.frame.node, Some(n_after));
    let o3 = vm_v2
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    assert_eq!(o3.frame.node, Some(n_extra));

    // Patched program v3: DELETES the return node `n_after` -> validate_compatible MUST REJECT!
    let v3_deleted_return = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_sub, n_sub_say, vec![p])
        .node(
            n_call,
            Instruction::Call {
                target: lbl_sub,
                args: vec![parse("7", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_sub_say,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(801),
                args: BTreeMap::from([(id(900), parse("p", &mut interner))]),
                voice: None,
            },
        )
        .node(n_sub_ret, Instruction::Return)
        .build()
        .unwrap();

    assert_eq!(
        snap.validate_compatible(&v3_deleted_return, 256),
        Err(StoryError::UnknownNode { node: n_after })
    );
    assert_eq!(
        StoryMachine::from_snapshot_compatible(v3_deleted_return, &snap).unwrap_err(),
        StoryError::UnknownNode { node: n_after }
    );

    // Hostile snapshot: duplicate local variable ID in CallFrame.locals rejected.
    let mut dup_snap = snap.clone();
    dup_snap.call_stack[0]
        .locals
        .push((p.raw(), Value::Int(99)));
    assert_eq!(
        dup_snap.validate_compatible(&v1, 256),
        Err(StoryError::DuplicateSnapshotLocal {
            frame_index: 0,
            var: p,
        })
    );
}

#[test]
fn phase5_fix_program_local_vars_collects_let_targets_and_label_params_only() {
    let mut interner = Interner::new();
    let v_global = interner.intern("v_global");
    let v_read = interner.intern("v_read");
    let v_let = interner.intern("v_let");
    let p_alpha = interner.intern("p_alpha");
    let p_beta = interner.intern("p_beta");

    let lbl_sub = id(100);
    let lbl_done = id(101);
    let prog = ProgramBuilder::new(id(770))
        .label_with_params(lbl_sub, id(20), vec![p_beta, p_alpha])
        .label(lbl_done, id(30))
        .node(
            id(10),
            Instruction::Call {
                target: lbl_sub,
                args: vec![parse("1", &mut interner), parse("2", &mut interner)],
                preserve_stage: false,
            },
        )
        .node(id(11), Instruction::Jump { target: lbl_done })
        .node(
            id(20),
            Instruction::Let {
                name: v_let,
                expr: parse("p_alpha + p_beta + v_read", &mut interner),
            },
        )
        .node(
            id(21),
            Instruction::Set {
                name: v_global,
                expr: parse("v_let", &mut interner),
            },
        )
        .node(id(22), Instruction::Return)
        .node(id(30), Instruction::End)
        .build()
        .unwrap();

    let mut expected_locals = vec![v_let, p_alpha, p_beta];
    expected_locals.sort();
    assert_eq!(prog.local_vars(), expected_locals);
    assert!(!prog.local_vars().contains(&v_global));
    assert!(!prog.local_vars().contains(&v_read));
    assert_eq!(prog.written_vars(), vec![v_global]);
}
