//! Acceptance and hostile-input test suite for `vn-story`.

use vn_core::{Error as CoreError, Expr, Id, Interner, Value};
use vn_state::{GameState, PersistentProfile, Rollback};
use vn_story::{
    Cue, Effect, Frame, FrameKind, FrameOption, HostCommand, Input, Instruction, MenuOption, Node,
    Program, ProgramBuilder, ProgramError, StepOutcome, StoryError, StoryMachine, StorySnapshot,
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
            },
        )
        .node(n_end_ferry, Instruction::End)
        .node(
            n_say_work,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt_work,
            },
        )
        .node(n_end_work, Instruction::End)
        .node(
            n_say_leave,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt_leave,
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
            },
        )
        .node(
            n_opt1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(701),
            },
        )
        .node(
            n_opt2,
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(702),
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
                                arg: Some(parse("gold * 2", &mut interner)),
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
            },
        )
        .node(
            n_target,
            Instruction::Host {
                effect: eff_banner,
                arg: None,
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
                arg: Some(Value::Int(40)),
            },
            HostCommand {
                effect: eff_banner,
                arg: None,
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
        .node(id(10), Instruction::Call { target: id(100) })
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
            },
        )
        .node(id(13), Instruction::Return) // empty stack -> ends program
        .node(
            id(14),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(502), // true branch
            },
        )
        .node(id(15), Instruction::Return) // empty stack -> ends program
        // sub_outer
        .node(id(30), Instruction::Call { target: id(101) })
        .node(
            id(31),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(503), // after inner return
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
        .node(id(10), Instruction::Call { target: id(200) })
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
            .node(id(10), Instruction::Call { target: id(100) })
            .node(
                id(11),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(503),
                },
            )
            .node(id(12), Instruction::End)
            .node(id(20), Instruction::Call { target: id(101) })
            .node(
                id(21),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(502),
                },
            )
            .node(id(22), Instruction::Return)
            .node(
                id(30),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: inner_text,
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
    assert_eq!(vm.call_stack(), &[id(11), id(21)]);

    let snap = vm.to_snapshot();
    assert_eq!(snap.program, 7);
    assert_eq!(snap.program_hash, program.content_hash());
    assert_eq!(snap.call_stack, vec![11, 21]);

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
        call_stack: vec![11, 0],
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
        call_stack: vec![11, 9999],
        ..snap.clone()
    };
    assert_eq!(
        StoryMachine::from_snapshot(program.clone(), &unknown_node).unwrap_err(),
        StoryError::UnknownNode { node: id(9999) }
    );

    // Hostile import: over-deep call stack.
    let over_deep = StorySnapshot {
        call_stack: vec![11; 300],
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
    assert_eq!(live_vm.call_stack(), &[id(11), id(21)]);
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
                arg: Some(parse("d * 2", &mut interner)),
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
                            arg: Some(parse("g", &mut interner)),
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
                                arg: Some(parse("score", &mut interner)),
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
        .node(id(10), Instruction::Call { target: id(100) })
        .node(
            id(11),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(502),
            },
        )
        .node(id(12), Instruction::End)
        .node(
            id(20),
            Instruction::Say {
                speaker: None,
                face: None,
                text: id(501),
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
    assert_eq!(vm.call_stack(), &[id(11)]);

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
    assert_eq!(vm.call_stack(), &[id(11)]);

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
            },
        )
        .node(id(11), Instruction::Return)
        .node(id(20), Instruction::Call { target: id(101) })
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
