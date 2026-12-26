//! Comprehensive acceptance, migration, atomic store, and hostile-input tests for `vn-save`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Expr, FiniteF64, Id, Interner, Value};
use vn_save::{
    deserialize_profile, deserialize_run, deserialize_run_with_migrations, format_envelope,
    serialize_profile, serialize_run, EnvelopeHeader, JsonValue, LoadOutcome, LoadSource,
    MigrationChain, ParseErrorKind, ParsedSave, RunSaveData, SaveError, SaveKind, SaveMeta,
    SaveStore, SchemaErrorKind, SlotTarget, CURRENT_FORMAT_VERSION, MAX_SAVE_BYTES,
};
use vn_state::{GameState, PersistentProfile};
use vn_story::{
    CallFrame, Cue, Effect, Input, Instruction, MenuOption, Program, ProgramBuilder, StoryMachine,
    StorySnapshot,
};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn id(raw: u32) -> Id {
    Id::from_raw(raw).unwrap()
}

fn parse_expr(source: &str, interner: &mut Interner) -> Expr {
    Expr::parse(source, interner).expect("valid test expression")
}

/// RAII temporary directory under `std::env::temp_dir()` for portable store tests.
struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("vn_save_test_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn count_temp_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|name| name.contains(".tmp."))
        })
        .count()
}

fn build_demo_program(interner: &mut Interner) -> (Program, Id, Id, Id) {
    let coins = interner.intern("coins");
    let has_ticket = interner.intern("has_ticket");
    let fare_mult = interner.intern("fare_mult");

    let prog_id = interner.intern("prog.harbor");
    let lbl_start = interner.intern("lbl.start");
    let lbl_sub_buy = interner.intern("lbl.sub_buy");
    let lbl_ferry = interner.intern("lbl.ferry");

    let bg_harbor = interner.intern("bg.harbor");
    let spk_guide = interner.intern("spk.guide");
    let txt_welcome = interner.intern("txt.welcome");
    let txt_menu = interner.intern("txt.menu");
    let opt_buy = interner.intern("opt.buy");
    let txt_sub = interner.intern("txt.sub");
    let txt_after = interner.intern("txt.after");

    let n_bg = interner.intern("n.bg");
    let n_set_coins = interner.intern("n.set_coins");
    let n_set_mult = interner.intern("n.set_mult");
    let n_say_welcome = interner.intern("n.say_welcome");
    let n_menu = interner.intern("n.menu");
    let n_call_buy = interner.intern("n.call_buy");
    let n_after_buy = interner.intern("n.after_buy");
    let n_end = interner.intern("n.end");
    let n_sub_say = interner.intern("n.sub_say");
    let n_sub_ret = interner.intern("n.sub_ret");

    let program = ProgramBuilder::new(prog_id)
        .label(lbl_start, n_bg)
        .label(lbl_sub_buy, n_sub_say)
        .label(lbl_ferry, n_call_buy)
        .node(n_bg, Instruction::Cue(Cue::Background { asset: bg_harbor }))
        .node(
            n_set_coins,
            Instruction::Set {
                name: coins,
                expr: parse_expr("12", interner),
            },
        )
        .node(
            n_set_mult,
            Instruction::Set {
                name: fare_mult,
                expr: parse_expr("1.25", interner),
            },
        )
        .node(
            n_say_welcome,
            Instruction::Say {
                speaker: Some(spk_guide),
                face: None,
                text: txt_welcome,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n_menu,
            Instruction::Menu {
                text: Some(txt_menu),
                options: vec![MenuOption {
                    label: opt_buy,
                    condition: Some(parse_expr("coins >= 5", interner)),
                    effects: vec![
                        Effect::Set {
                            name: coins,
                            expr: parse_expr("coins - 5", interner),
                        },
                        Effect::Set {
                            name: has_ticket,
                            expr: parse_expr("true", interner),
                        },
                    ],
                    target: Some(lbl_ferry),
                }],
            },
        )
        .node(
            n_call_buy,
            Instruction::Call {
                target: lbl_sub_buy,
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(
            n_after_buy,
            Instruction::Say {
                speaker: Some(spk_guide),
                face: None,
                text: txt_after,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_sub_say,
            Instruction::Say {
                speaker: Some(spk_guide),
                face: None,
                text: txt_sub,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_sub_ret, Instruction::Return)
        .build()
        .expect("valid demo program");

    (program, coins, has_ticket, fare_mult)
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SaveError>();
    assert_send_sync::<ParseErrorKind>();
    assert_send_sync::<SchemaErrorKind>();
    assert_send_sync::<SlotTarget>();
    assert_send_sync::<SaveKind>();
    assert_send_sync::<EnvelopeHeader>();
    assert_send_sync::<JsonValue>();
    assert_send_sync::<MigrationChain>();
    assert_send_sync::<RunSaveData>();
    assert_send_sync::<ParsedSave<RunSaveData>>();
    assert_send_sync::<LoadSource>();
    assert_send_sync::<LoadOutcome<RunSaveData>>();
    assert_send_sync::<SaveMeta>();
    assert_send_sync::<SaveStore>();
}

#[test]
fn roundtrip_run_and_profile_across_different_and_matching_interners() {
    let mut interner_a = Interner::new();
    let (program, coins_a, has_ticket_a, fare_mult_a) = build_demo_program(&mut interner_a);
    let note_a = interner_a.intern("captain_note");
    let empty_a = interner_a.intern("unset_slot");

    let mut vm = StoryMachine::new(program.clone());
    let mut state = GameState::new(42);
    let mut profile = PersistentProfile::new();

    // Advance through Say -> Menu -> Choose(0) -> Call(subroutine) -> Say inside subroutine.
    let _ = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    let _ = vm
        .advance(&mut state, &mut profile, Input::Continue)
        .unwrap();
    let _ = vm
        .advance(&mut state, &mut profile, Input::Choose(0))
        .unwrap();

    // Mutate clock, RNG, and extra typed variables.
    state.clock_mut().advance(1_535).unwrap();
    let _ = state.rng_mut().next_u64();
    state
        .set(note_a, Value::Str("Harbor ferry ready".to_string()))
        .unwrap();
    state.set(empty_a, Value::Null).unwrap();

    // Populate persistent profile.
    profile.unlock_achievement(id(7001)).unwrap();
    profile.unlock_achievement(id(7002)).unwrap();
    let prof_var_a = interner_a.intern("total_tickets");
    profile.set(prof_var_a, Value::Int(3)).unwrap();
    profile.record_completed_playthrough().unwrap();

    let story_snap = vm.to_snapshot();
    assert!(
        !story_snap.call_stack.is_empty(),
        "demo flow should be inside subroutine with non-empty call stack"
    );

    let run_bytes = serialize_run(7, &state, &story_snap, &interner_a).unwrap();
    let profile_bytes = serialize_profile(4, &profile, &interner_a).unwrap();

    // Case 1: Fresh Interner with DIFFERENT ID assignment.
    let mut interner_b = Interner::new();
    let _ = interner_b.intern("unrelated_prefix_1");
    let _ = interner_b.intern("unrelated_prefix_2");
    let has_ticket_b = interner_b.intern("has_ticket");
    let coins_b = interner_b.intern("coins");
    assert_ne!(coins_a, coins_b);
    assert_ne!(has_ticket_a, has_ticket_b);

    let loaded_run = deserialize_run(&run_bytes, &mut interner_b).unwrap();
    assert_eq!(loaded_run.generation, 7);
    assert_eq!(loaded_run.source_version, CURRENT_FORMAT_VERSION);
    assert_eq!(loaded_run.data.story, story_snap);
    assert_eq!(loaded_run.data.state.clock(), state.clock());
    assert_eq!(loaded_run.data.state.rng(), state.rng());
    assert_eq!(loaded_run.data.state.scene(), state.scene());
    assert_eq!(loaded_run.data.state.anchor(), state.anchor());

    // Every variable resolves identically by name in the new Interner.
    let fare_mult_b = interner_b.get("fare_mult").unwrap();
    let note_b = interner_b.get("captain_note").unwrap();
    let empty_b = interner_b.get("unset_slot").unwrap();
    assert_eq!(loaded_run.data.state.get_int(coins_b), Ok(7));
    assert_eq!(loaded_run.data.state.get_bool(has_ticket_b), Ok(true));
    assert_eq!(loaded_run.data.state.get_float(fare_mult_b), Ok(1.25));
    assert_eq!(
        loaded_run.data.state.get_str(note_b),
        Ok("Harbor ferry ready")
    );
    assert_eq!(loaded_run.data.state.get(empty_b), Some(&Value::Null));

    // Verify RNG continues identically after restore.
    let mut orig_rng = state.rng().clone();
    let mut restored_rng = loaded_run.data.state.rng().clone();
    for _ in 0..16 {
        assert_eq!(orig_rng.next_u64(), restored_rng.next_u64());
    }

    // Verify StoryMachine::from_snapshot pairs cleanly with the restored StorySnapshot.
    let restored_vm = StoryMachine::from_snapshot(program, &loaded_run.data.story).unwrap();
    assert_eq!(restored_vm.to_snapshot(), story_snap);

    // Note on state_hash(): because GameState::state_hash() hashes raw Id::raw() integers,
    // a remapped Interner produces the hash of the equivalent state built with interner_b IDs.
    let mut expected_remapped = GameState::new(42);
    *expected_remapped.clock_mut() = *state.clock();
    *expected_remapped.rng_mut() = state.rng().clone();
    expected_remapped
        .set_position(state.scene(), state.anchor())
        .unwrap();
    let bg_harbor_b = interner_b.get("bg.harbor").unwrap();
    expected_remapped
        .stage_mut()
        .set_background(Some(bg_harbor_b))
        .unwrap();
    expected_remapped.set(coins_b, Value::Int(7)).unwrap();
    expected_remapped
        .set(has_ticket_b, Value::Bool(true))
        .unwrap();
    expected_remapped
        .set(fare_mult_b, Value::float(1.25).unwrap())
        .unwrap();
    expected_remapped
        .set(note_b, Value::Str("Harbor ferry ready".to_string()))
        .unwrap();
    expected_remapped.set(empty_b, Value::Null).unwrap();
    assert_eq!(
        loaded_run.data.state.state_hash(),
        expected_remapped.state_hash()
    );
    assert_ne!(loaded_run.data.state.state_hash(), state.state_hash());

    // Profile roundtrip into interner_b (different ID for "total_tickets").
    let loaded_prof = deserialize_profile(&profile_bytes, &mut interner_b).unwrap();
    assert_eq!(loaded_prof.generation, 4);
    let prof_var_b = interner_b.get("total_tickets").unwrap();
    assert_ne!(prof_var_a, prof_var_b);
    assert_eq!(loaded_prof.data.get_int(prof_var_b), Ok(3));
    assert_eq!(
        loaded_prof.data.completed_playthroughs(),
        profile.completed_playthroughs()
    );
    let orig_seen_names: std::collections::BTreeSet<(&str, &str)> = profile
        .seen_anchors()
        .map(|(p, a)| {
            (
                interner_a.resolve(p).unwrap(),
                interner_a.resolve(a).unwrap(),
            )
        })
        .collect();
    let rest_seen_names: std::collections::BTreeSet<(&str, &str)> = loaded_prof
        .data
        .seen_anchors()
        .map(|(p, a)| {
            (
                interner_b.resolve(p).unwrap(),
                interner_b.resolve(a).unwrap(),
            )
        })
        .collect();
    assert_eq!(rest_seen_names, orig_seen_names);
    let orig_ach: Vec<Id> = profile.achievements().collect();
    let rest_ach: Vec<Id> = loaded_prof.data.achievements().collect();
    assert_eq!(rest_ach, orig_ach);

    // Case 2: Fresh Interner preserving identical ID assignment -> state_hash() & profile_hash() match verbatim.
    let mut interner_same = Interner::from_entries(interner_a.entries()).unwrap();
    let loaded_run_same = deserialize_run(&run_bytes, &mut interner_same).unwrap();
    assert_eq!(loaded_run_same.data.state, state);
    assert_eq!(loaded_run_same.data.state.state_hash(), state.state_hash());

    let loaded_prof_same = deserialize_profile(&profile_bytes, &mut interner_same).unwrap();
    assert_eq!(loaded_prof_same.data, profile);
    assert_eq!(loaded_prof_same.data.profile_hash(), profile.profile_hash());
    let _ = fare_mult_a;
}

#[test]
fn serialization_is_byte_deterministic_and_insertion_order_independent() {
    let mut int1 = Interner::new();
    let a = int1.intern("alpha");
    let b = int1.intern("beta");
    let c = int1.intern("gamma");

    let mut s1 = GameState::new(99);
    s1.set(c, Value::Int(3)).unwrap();
    s1.set(a, Value::Int(1)).unwrap();
    s1.set(b, Value::Int(2)).unwrap();
    s1.set_position(Some(id(10)), Some(id(20))).unwrap();

    let mut s2 = GameState::new(99);
    s2.set(a, Value::Int(1)).unwrap();
    s2.set(b, Value::Int(2)).unwrap();
    s2.set(c, Value::Int(3)).unwrap();
    s2.set_position(Some(id(10)), Some(id(20))).unwrap();

    let story = StorySnapshot {
        program: 10,
        program_hash: 0xdead_beef_cafe_babe,
        call_stack: vec![CallFrame::return_only(101), CallFrame::return_only(102)],
        ended: false,
    };

    let bytes1 = serialize_run(1, &s1, &story, &int1).unwrap();
    let bytes2 = serialize_run(1, &s1, &story, &int1).unwrap();
    let bytes3 = serialize_run(1, &s2, &story, &int1).unwrap();
    assert_eq!(bytes1, bytes2);
    assert_eq!(bytes1, bytes3);

    // Verify canonical field order on the wire.
    let text = std::str::from_utf8(&bytes1).unwrap();
    let payload = text.split_once('\n').unwrap().1;
    let keys = [
        "\"version\":2,",
        "\"kind\":\"run\",",
        "\"generation\":\"1\",",
        "\"program\":10,",
        "\"program_hash\":\"16045690984503098046\",",
        "\"call_stack\":[{\"return_node\":101,\"locals\":[]},{\"return_node\":102,\"locals\":[]}],",
        "\"ended\":false,",
        "\"scene\":10,",
        "\"anchor\":20,",
        "\"clock_minutes\":\"0\",",
        "\"rng\":\"xoshiro256ss-v1\",",
        "\"rng_state\":[",
        "\"names\":[\"alpha\",\"beta\",\"gamma\"],",
        "\"vars\":[[0,{\"t\":\"int\",\"v\":\"1\"}],[1,{\"t\":\"int\",\"v\":\"2\"}],[2,{\"t\":\"int\",\"v\":\"3\"}]],",
        "\"clues\":[]",
    ];
    let mut last_idx = 0;
    for needle in keys {
        let idx = payload
            .find(needle)
            .unwrap_or_else(|| panic!("missing expected fragment {needle} in {payload}"));
        assert!(idx >= last_idx, "field order violation near {needle}");
        last_idx = idx;
    }

    // Profile insertion-order independence.
    let prog_seen = int1.intern("prog.main");
    let anc_10 = int1.intern("anc.10");
    let anc_30 = int1.intern("anc.30");
    let mut p1 = PersistentProfile::new();
    p1.mark_seen(prog_seen, anc_30).unwrap();
    p1.mark_seen(prog_seen, anc_10).unwrap();
    p1.unlock_achievement(id(9)).unwrap();
    p1.unlock_achievement(id(2)).unwrap();
    p1.set(b, Value::Bool(false)).unwrap();
    p1.set(a, Value::Int(5)).unwrap();

    let mut p2 = PersistentProfile::new();
    p2.mark_seen(prog_seen, anc_10).unwrap();
    p2.mark_seen(prog_seen, anc_30).unwrap();
    p2.unlock_achievement(id(2)).unwrap();
    p2.unlock_achievement(id(9)).unwrap();
    p2.set(a, Value::Int(5)).unwrap();
    p2.set(b, Value::Bool(false)).unwrap();

    assert_eq!(
        serialize_profile(1, &p1, &int1).unwrap(),
        serialize_profile(1, &p2, &int1).unwrap()
    );
}

#[test]
fn float_bit_exactness_and_non_finite_rejection() {
    let mut interner = Interner::new();
    let mut state = GameState::new(7);

    let cases: [(&str, f64); 8] = [
        ("tenth", 0.1),
        ("neg_zero", -0.0),
        ("pos_zero", 0.0),
        ("min_pos", f64::MIN_POSITIVE),
        ("max", f64::MAX),
        ("min", f64::MIN),
        ("subnormal", f64::from_bits(1)),
        ("pi", std::f64::consts::PI),
    ];

    for (name, val) in cases {
        let vid = interner.intern(name);
        state.set(vid, Value::float(val).unwrap()).unwrap();
    }

    let story = StorySnapshot {
        program: 1,
        program_hash: 1,
        call_stack: vec![],
        ended: false,
    };

    let bytes = serialize_run(1, &state, &story, &interner).unwrap();
    let mut fresh = Interner::new();
    let loaded = deserialize_run(&bytes, &mut fresh).unwrap();

    for (name, val) in cases {
        let vid = fresh.get(name).unwrap();
        let expected = FiniteF64::new(val).unwrap();
        let actual = loaded.data.state.get(vid).unwrap();
        let Value::Float(actual_f) = actual else {
            panic!("expected float for {name}");
        };
        assert_eq!(actual_f.to_bits(), expected.to_bits());
    }

    // Hand-crafted -0.0 bit pattern (0x8000_0000_0000_0000) normalizes to +0.0.
    let neg_zero_bits = (-0.0f64).to_bits();
    let payload = format!(
        r#"{{"version":1,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":[[1,"z"]],"vars":[[1,{{"t":"float","v":"{neg_zero_bits}"}}]]}}"#
    );
    let env = format_envelope(1, SaveKind::Run, 1, &payload);
    let mut fresh2 = Interner::new();
    let res = deserialize_run(&env, &mut fresh2).unwrap();
    let zid = fresh2.get("z").unwrap();
    assert_eq!(
        res.data.state.get(zid),
        Some(&Value::Float(FiniteF64::new(0.0).unwrap()))
    );

    // Non-finite bit patterns (qNaN, sNaN, +Inf, -Inf) must be rejected.
    let bad_bits = [
        f64::NAN.to_bits(),
        0x7ff0_0000_0000_0001u64, // signaling NaN
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
    ];
    for bits in bad_bits {
        let bad_payload = format!(
            r#"{{"version":1,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":[[1,"bad"]],"vars":[[1,{{"t":"float","v":"{bits}"}}]]}}"#
        );
        let bad_env = format_envelope(1, SaveKind::Run, 1, &bad_payload);
        let mut int = Interner::new();
        let err = deserialize_run(&bad_env, &mut int).unwrap_err();
        assert!(
            matches!(
                err,
                SaveError::Schema(SchemaErrorKind::NonFiniteFloatBits { bits: b }) if b == bits
            ),
            "expected NonFiniteFloatBits for {bits:#x}, got {err:?}"
        );
        assert!(int.is_empty(), "failed load must not pollute Interner");
    }
}

#[test]
fn hostile_inputs_return_typed_errors_and_never_pollute_interner() {
    let valid_payload = r#"{"version":2,"kind":"run","generation":"1","program":100,"program_hash":"123","call_stack":[{"return_node":10,"locals":[]}],"ended":false,"scene":100,"anchor":10,"clock_minutes":"5","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["coins"],"vars":[[0,{"t":"int","v":"42"}]],"clues":[]}"#;

    let check_err = |bytes: &[u8], pred: fn(&SaveError) -> bool, label: &str| {
        let mut interner = Interner::new();
        let err = deserialize_run(bytes, &mut interner)
            .expect_err(&format!("case {label} should have failed"));
        assert!(
            pred(&err),
            "case {label}: unexpected error variant: {err:?} ({err})"
        );
        assert!(
            interner.is_empty(),
            "case {label}: failed deserialize polluted Interner"
        );
        // Exercise Display and Error::source() on every error.
        let _ = err.to_string();
        let _ = err.source();
    };

    // 1. Bad magic
    check_err(
        b"wrong-magic v1 run gen=1 fnv1a64=0000000000000000\n{}",
        |e| matches!(e, SaveError::InvalidHeader { .. }),
        "bad_magic",
    );

    // 2. Invalid UTF-8
    check_err(
        &[0xff, 0xfe, b'\n', b'{', b'}'],
        |e| matches!(e, SaveError::InvalidUtf8 { .. }),
        "invalid_utf8",
    );

    // 3. Unknown kind
    check_err(
        b"marko-vn-save v1 bogus gen=1 fnv1a64=0000000000000000\n{}",
        |e| matches!(e, SaveError::UnsupportedKind { .. }),
        "unknown_kind",
    );

    // 4. Wrong kind (profile passed to deserialize_run)
    let profile_env = format_envelope(
        1,
        SaveKind::Profile,
        1,
        r#"{"version":1,"kind":"profile","generation":"1","seen":[],"achievements":[],"names":[],"vars":[],"completed_playthroughs":0}"#,
    );
    check_err(
        &profile_env,
        |e| matches!(e, SaveError::UnexpectedKind { .. }),
        "wrong_kind_profile_as_run",
    );

    // 5. Header/payload generation mismatch
    let gen_mismatch_env = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 2, valid_payload);
    check_err(
        &gen_mismatch_env,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::GenerationMismatch {
                    header: 2,
                    payload: 1
                })
            )
        },
        "header_payload_gen_mismatch",
    );

    // 6. Checksum mismatch
    let mut bad_chk = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 1, valid_payload);
    let last = bad_chk.len() - 1;
    bad_chk[last] = b'X';
    check_err(
        &bad_chk,
        |e| matches!(e, SaveError::ChecksumMismatch { .. }),
        "checksum_mismatch",
    );

    // 7. Truncated payload (re-signed so it reaches JSON parser)
    let trunc = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload[..valid_payload.len() - 5],
    );
    check_err(
        &trunc,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::UnexpectedEof,
                    ..
                }
            )
        },
        "truncated_payload",
    );

    // 8. Trailing garbage (re-signed)
    let trailing = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &format!("{valid_payload} garbage"),
    );
    check_err(
        &trailing,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::TrailingData,
                    ..
                }
            )
        },
        "trailing_garbage",
    );

    // 9. Duplicate keys
    let dup_key = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"scene\":100,", "\"scene\":100,\"scene\":100,"),
    );
    check_err(
        &dup_key,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::DuplicateKey(_),
                    ..
                }
            )
        },
        "duplicate_key",
    );

    // 10. Unknown field
    let unknown_field = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"scene\":100,", "\"scene\":100,\"extra\":1,"),
    );
    check_err(
        &unknown_field,
        |e| matches!(e, SaveError::Schema(SchemaErrorKind::UnknownField { .. })),
        "unknown_field",
    );

    // 11. Missing field
    let missing_field = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"anchor\":10,", ""),
    );
    check_err(
        &missing_field,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::MissingField { field: "anchor" })
            )
        },
        "missing_field",
    );

    // 12. Depth bomb
    let depth_payload = format!("{}{}", "[".repeat(65), "]".repeat(65));
    let depth_env = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 1, &depth_payload);
    check_err(
        &depth_env,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::NestingLimitExceeded { limit: 64 },
                    ..
                }
            )
        },
        "depth_bomb",
    );

    // 13. Oversized input (> 16 MiB)
    let oversized = vec![b' '; MAX_SAVE_BYTES + 1];
    check_err(
        &oversized,
        |e| matches!(e, SaveError::InputTooLarge { .. }),
        "oversized_input",
    );

    // 14. Duplicate var index
    let dup_var_id = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(
            r#""vars":[[0,{"t":"int","v":"42"}]]"#,
            r#""vars":[[0,{"t":"int","v":"42"}],[0,{"t":"int","v":"43"}]]"#,
        ),
    );
    check_err(
        &dup_var_id,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::DuplicateVarId { raw_id: 0 })
            )
        },
        "duplicate_var_id",
    );

    // 15. Duplicate names
    let dup_name = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#""names":["coins"]"#, r#""names":["coins","coins"]"#),
    );
    check_err(
        &dup_name,
        |e| matches!(e, SaveError::Schema(SchemaErrorKind::DuplicateName { .. })),
        "duplicate_name",
    );

    // 16. Non-string entry in v2 names table
    let bad_name_type = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#""names":["coins"]"#, r#""names":[123]"#),
    );
    check_err(
        &bad_name_type,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::WrongType { field: "names", .. })
            )
        },
        "bad_name_type",
    );

    // 17. Var with out-of-bounds name index
    let var_no_name = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#""names":["coins"]"#, r#""names":[]"#),
    );
    check_err(
        &var_no_name,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "vars",
                    index: 0,
                    table_len: 0
                })
            )
        },
        "var_without_name",
    );

    let zero_prog = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"program\":100,", "\"program\":0,"),
    );
    check_err(
        &zero_prog,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidZeroId { field: "program" })
            )
        },
        "zero_program_id",
    );

    let zero_stack = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(
            r#"{"return_node":10,"locals":[]}"#,
            r#"{"return_node":0,"locals":[]}"#,
        ),
    );
    check_err(
        &zero_stack,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                    field: "call_stack"
                })
            )
        },
        "zero_call_stack_id",
    );

    // 19. All-zero RNG state
    let zero_rng = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#"["1","2","3","4"]"#, r#"["0","0","0","0"]"#),
    );
    check_err(
        &zero_rng,
        |e| matches!(e, SaveError::StateValidation { .. }),
        "all_zero_rng_state",
    );

    // 20. Unknown RNG tag
    let bad_rng_tag = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("xoshiro256ss-v1", "lcg-legacy-v0"),
    );
    check_err(
        &bad_rng_tag,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::UnknownRngAlgorithm { .. })
            )
        },
        "unknown_rng_tag",
    );

    // 21. Future version
    let future_ver = format_envelope(
        CURRENT_FORMAT_VERSION + 1,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"version\":2,", "\"version\":3,"),
    );
    check_err(
        &future_ver,
        |e| {
            matches!(
                e,
                SaveError::UnsupportedVersion {
                    version: 3,
                    current: 2
                }
            )
        },
        "future_version",
    );

    // 22. Lone surrogate
    let lone_surrogate = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#""coins""#, r#""bad\uD800""#),
    );
    check_err(
        &lone_surrogate,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::LoneSurrogate(0xD800),
                    ..
                }
            )
        },
        "lone_surrogate",
    );

    // 23. Integer overflow strings (i64 and u64)
    let i64_overflow = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(r#""v":"42""#, r#""v":"9223372036854775808""#),
    );
    check_err(
        &i64_overflow,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::IntegerOverflow { .. })
            )
        },
        "i64_overflow_string",
    );

    let u64_overflow = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace(
            r#""clock_minutes":"5""#,
            r#""clock_minutes":"18446744073709551616""#,
        ),
    );
    check_err(
        &u64_overflow,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::IntegerOverflow { .. })
            )
        },
        "u64_overflow_string",
    );

    // 24. Non-integer JSON number
    let non_int = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        1,
        &valid_payload.replace("\"scene\":100,", "\"scene\":100.5,"),
    );
    check_err(
        &non_int,
        |e| {
            matches!(
                e,
                SaveError::Parse {
                    kind: ParseErrorKind::NonIntegerNumber,
                    ..
                }
            )
        },
        "non_integer_json_number",
    );
}

/// Test-only synthetic v0 -> v1 migration step:
/// converts v0 `"vars": { "<name>": <typed_value>, ... }` into v1 `"names"` + `"vars"` pairs.
fn migrate_run_v0_to_v1(payload: JsonValue) -> vn_save::Result<JsonValue> {
    let JsonValue::Object(mut map) = payload else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "root",
            expected: "object",
            found: payload.type_name(),
        }));
    };

    let Some(JsonValue::Object(vars_obj)) = map.remove("vars") else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "vars",
            expected: "v0 object map",
            found: "non-object",
        }));
    };

    let mut names = Vec::with_capacity(vars_obj.len());
    let mut vars = Vec::with_capacity(vars_obj.len());
    // BTreeMap iteration is deterministic by key name.
    for (idx, (name, value)) in vars_obj.into_iter().enumerate() {
        let raw_id = (idx + 1) as i64;
        names.push(JsonValue::Array(vec![
            JsonValue::Int(raw_id),
            JsonValue::Str(name),
        ]));
        vars.push(JsonValue::Array(vec![JsonValue::Int(raw_id), value]));
    }

    map.insert("version".to_string(), JsonValue::Int(1));
    map.insert("names".to_string(), JsonValue::Array(names));
    map.insert("vars".to_string(), JsonValue::Array(vars));

    Ok(JsonValue::Object(map))
}

#[test]
fn migration_v0_fixture_matches_native_v1_fixture_and_rejects_future_fixture() {
    let v0_bytes = include_bytes!("fixtures/run_v0_synthetic.sav");
    let v1_bytes = include_bytes!("fixtures/run_v1_native.sav");
    let profile_v1_bytes = include_bytes!("fixtures/profile_v1_native.sav");
    let v99_bytes = include_bytes!("fixtures/run_v99_future.sav");

    // Production chain does NOT accept synthetic v0.
    let mut int_prod = Interner::new();
    assert!(matches!(
        deserialize_run(v0_bytes, &mut int_prod),
        Err(SaveError::UnsupportedVersion {
            version: 0,
            current: CURRENT_FORMAT_VERSION
        })
    ));

    // Register test-only v0 -> v1 migration.
    let mut chain = MigrationChain::standard();
    chain
        .register(SaveKind::Run, 0, migrate_run_v0_to_v1)
        .unwrap();

    let mut int_v0 = Interner::new();
    let migrated = deserialize_run_with_migrations(v0_bytes, &mut int_v0, &chain).unwrap();
    assert_eq!(migrated.source_version, 0);

    let mut int_v1 = Interner::new();
    let native = deserialize_run(v1_bytes, &mut int_v1).unwrap();
    assert_eq!(native.source_version, 1);

    assert_eq!(migrated.generation, native.generation);
    assert_eq!(migrated.data.story, native.data.story);
    assert_eq!(migrated.data.state, native.data.state);
    assert_eq!(
        migrated.data.state.state_hash(),
        native.data.state.state_hash()
    );

    // Native v1 profile fixture loads cleanly.
    let mut int_prof = Interner::new();
    let prof = deserialize_profile(profile_v1_bytes, &mut int_prof).unwrap();
    assert_eq!(prof.generation, 2);
    assert_eq!(prof.data.completed_playthroughs(), 2);
    assert_eq!(
        prof.data.get_int(int_prof.get("best_score").unwrap()),
        Ok(9999)
    );

    // Future version fixture is always rejected.
    let mut int_future = Interner::new();
    assert!(matches!(
        deserialize_run_with_migrations(v99_bytes, &mut int_future, &chain),
        Err(SaveError::UnsupportedVersion {
            version: 99,
            current: CURRENT_FORMAT_VERSION
        })
    ));
}

#[test]
fn store_save_load_generations_fallback_corruption_and_temp_cleanup() {
    let tmp = TempTestDir::new("store_full");
    let store = SaveStore::open(tmp.path()).unwrap();

    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let story = StorySnapshot {
        program: 100,
        program_hash: 555,
        call_stack: vec![CallFrame::return_only(1001)],
        ended: false,
    };

    // Missing slot is NotFound (distinct from corrupt).
    let mut load_int = Interner::new();
    assert!(matches!(
        store.load_run(0, &mut load_int),
        Err(SaveError::NotFound {
            target: SlotTarget::Run(0)
        })
    ));
    assert!(matches!(
        store.load_profile(&mut load_int),
        Err(SaveError::NotFound {
            target: SlotTarget::Profile
        })
    ));

    // Save 1 (gen 1).
    let mut state1 = GameState::new(11);
    state1.set(coins, Value::Int(10)).unwrap();
    let gen1 = store.next_run_generation(0).unwrap();
    assert_eq!(gen1, 1);
    store.save_run(0, gen1, &state1, &story, &interner).unwrap();
    assert_eq!(count_temp_files(tmp.path()), 0);
    assert!(store.slot_path(0).exists());
    assert!(!store.slot_backup_path(0).exists());

    // Generation regression (gen 1 <= 1 and gen 0 <= 1) must be rejected.
    assert!(matches!(
        store.save_run(0, 1, &state1, &story, &interner),
        Err(SaveError::GenerationRegression {
            target: SlotTarget::Run(0),
            provided: 1,
            existing: 1
        })
    ));
    assert!(matches!(
        store.save_run(0, 0, &state1, &story, &interner),
        Err(SaveError::GenerationRegression {
            target: SlotTarget::Run(0),
            provided: 0,
            existing: 1
        })
    ));
    assert_eq!(count_temp_files(tmp.path()), 0);

    // Save 2 (gen 2): backup now holds gen 1, primary holds gen 2.
    let mut state2 = GameState::new(11);
    state2.set(coins, Value::Int(25)).unwrap();
    let gen2 = store.next_run_generation(0).unwrap();
    assert_eq!(gen2, 2);
    store.save_run(0, gen2, &state2, &story, &interner).unwrap();
    assert_eq!(count_temp_files(tmp.path()), 0);
    assert!(store.slot_path(0).exists());
    assert!(store.slot_backup_path(0).exists());

    // Verify backup holds gen 1 directly.
    let bak_bytes = fs::read(store.slot_backup_path(0)).unwrap();
    let mut bak_int = Interner::new();
    let bak_parsed = deserialize_run(&bak_bytes, &mut bak_int).unwrap();
    assert_eq!(bak_parsed.generation, 1);
    assert_eq!(
        bak_parsed.data.state.get_int(bak_int.get("coins").unwrap()),
        Ok(10)
    );

    // Normal load returns primary (gen 2, fell_back = false).
    let mut int_ok = Interner::new();
    let outcome = store.load_run(0, &mut int_ok).unwrap();
    assert_eq!(outcome.source, LoadSource::Primary);
    assert!(!outcome.fell_back);
    assert_eq!(outcome.generation, 2);
    assert_eq!(
        outcome.data.state.get_int(int_ok.get("coins").unwrap()),
        Ok(25)
    );

    // Corrupt primary -> load falls back to backup (gen 1) and explicitly reports fell_back = true.
    fs::write(store.slot_path(0), b"corrupted primary bytes").unwrap();
    let mut int_fb = Interner::new();
    let fb_outcome = store.load_run(0, &mut int_fb).unwrap();
    assert_eq!(fb_outcome.source, LoadSource::Backup);
    assert!(fb_outcome.fell_back);
    assert_eq!(fb_outcome.generation, 1);
    assert_eq!(
        fb_outcome.data.state.get_int(int_fb.get("coins").unwrap()),
        Ok(10)
    );

    // Saving gen 3 while primary is corrupt must preserve valid .bak (gen 1) and write primary (gen 3).
    let mut state3 = GameState::new(11);
    state3.set(coins, Value::Int(50)).unwrap();
    store.save_run(0, 3, &state3, &story, &interner).unwrap();
    let bak_after_bytes = fs::read(store.slot_backup_path(0)).unwrap();
    let mut bak_after_int = Interner::new();
    let bak_after = deserialize_run(&bak_after_bytes, &mut bak_after_int).unwrap();
    assert_eq!(
        bak_after.generation, 1,
        "valid backup must not be overwritten with corrupt primary"
    );

    // Missing primary with valid backup (simulating crash between Step 3 and Step 4).
    fs::remove_file(store.slot_path(0)).unwrap();
    let mut int_missing_primary = Interner::new();
    let crash_outcome = store.load_run(0, &mut int_missing_primary).unwrap();
    assert_eq!(crash_outcome.source, LoadSource::Backup);
    assert!(crash_outcome.fell_back);
    assert_eq!(crash_outcome.generation, 1);

    // Corrupt both primary and backup -> BothSlotsCorrupt.
    fs::write(store.slot_path(0), b"bad primary").unwrap();
    fs::write(store.slot_backup_path(0), b"bad backup").unwrap();
    let mut int_both = Interner::new();
    assert!(matches!(
        store.load_run(0, &mut int_both),
        Err(SaveError::BothSlotsCorrupt {
            target: SlotTarget::Run(0),
            ..
        })
    ));

    // Single corrupt primary with no backup -> distinct from NotFound and BothSlotsCorrupt.
    fs::remove_file(store.slot_backup_path(0)).unwrap();
    let mut int_single = Interner::new();
    assert!(matches!(
        store.load_run(0, &mut int_single),
        Err(SaveError::InvalidHeader { .. })
    ));

    // Simulated failure path: target primary is a non-empty directory so rename fails;
    // TempFileGuard must clean up the temporary file so zero `.tmp.` files remain.
    let fail_slot_path = store.slot_path(9);
    fs::create_dir_all(fail_slot_path.join("blocker")).unwrap();
    let save_err = store
        .save_run(9, 1, &state1, &story, &interner)
        .unwrap_err();
    assert!(matches!(save_err, SaveError::Io { .. }));
    assert_eq!(
        count_temp_files(tmp.path()),
        0,
        "temp file must be removed on failed save"
    );
}

#[test]
fn unicode_arabic_emoji_and_escapes_roundtrip_exactly() {
    // Construct Arabic and emoji strings via Unicode escapes (no raw Arabic in source).
    let arabic_var_name =
        "\u{0627}\u{0633}\u{0645}_\u{0627}\u{0644}\u{0644}\u{0627}\u{0639}\u{0628}";
    let arabic_and_emoji_val = "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{1F680}\u{1F431} \"quoted\" \\slash\\\nline2\r\ttab\u{0008}\u{000C}\u{0001}";
    let emoji_var_name = "mood_\u{1F31F}_key\"\\";

    let mut interner = Interner::new();
    let v1 = interner.intern(arabic_var_name);
    let v2 = interner.intern(emoji_var_name);

    let mut state = GameState::new(123);
    state
        .set(v1, Value::Str(arabic_and_emoji_val.to_string()))
        .unwrap();
    state
        .set(
            v2,
            Value::Str("\u{0634}\u{0643}\u{0631}\u{0627}\u{064B}!".to_string()),
        )
        .unwrap();

    let story = StorySnapshot {
        program: 1,
        program_hash: 999,
        call_stack: vec![],
        ended: false,
    };

    let bytes = serialize_run(1, &state, &story, &interner).unwrap();

    let mut fresh = Interner::new();
    let loaded = deserialize_run(&bytes, &mut fresh).unwrap();

    let lv1 = fresh
        .get(arabic_var_name)
        .expect("arabic var name interned");
    let lv2 = fresh.get(emoji_var_name).expect("emoji var name interned");
    assert_eq!(loaded.data.state.get_str(lv1), Ok(arabic_and_emoji_val));
    assert_eq!(
        loaded.data.state.get_str(lv2),
        Ok("\u{0634}\u{0643}\u{0631}\u{0627}\u{064B}!")
    );
}

#[test]
fn profile_store_lifecycle_and_backup_newer_than_primary() {
    let tmp = TempTestDir::new("profile_store");
    let store = SaveStore::open(tmp.path()).unwrap();

    let mut interner = Interner::new();
    let best = interner.intern("best_score");
    let prog = interner.intern("prog.main");
    let anchor = interner.intern("anc.intro");

    let mut p1 = PersistentProfile::new();
    p1.mark_seen(prog, anchor).unwrap();
    p1.set(best, Value::Int(100)).unwrap();

    let g1 = store.next_profile_generation().unwrap();
    assert_eq!(g1, 1);
    store.save_profile(g1, &p1, &interner).unwrap();

    let mut p2 = p1.clone();
    p2.unlock_achievement(id(500)).unwrap();
    p2.set(best, Value::Int(250)).unwrap();
    p2.record_completed_playthrough().unwrap();

    let g2 = store.next_profile_generation().unwrap();
    assert_eq!(g2, 2);
    store.save_profile(g2, &p2, &interner).unwrap();

    // Regression rejected for profile too.
    assert!(matches!(
        store.save_profile(2, &p2, &interner),
        Err(SaveError::GenerationRegression {
            target: SlotTarget::Profile,
            provided: 2,
            existing: 2
        })
    ));

    // Normal profile load returns Primary (gen 2).
    let mut load_int = Interner::new();
    let out = store.load_profile(&mut load_int).unwrap();
    assert_eq!(out.source, LoadSource::Primary);
    assert!(!out.fell_back);
    assert_eq!(out.generation, 2);
    assert_eq!(out.data.completed_playthroughs(), 1);

    // Swap primary and backup on disk so backup has gen 2 and primary has gen 1:
    // load must pick the newest valid generation (Backup, gen 2) and report fell_back = true.
    let primary_bytes = fs::read(store.profile_path()).unwrap();
    let backup_bytes = fs::read(store.profile_backup_path()).unwrap();
    fs::write(store.profile_path(), &backup_bytes).unwrap();
    fs::write(store.profile_backup_path(), &primary_bytes).unwrap();

    let mut swap_int = Interner::new();
    let swapped = store.load_profile(&mut swap_int).unwrap();
    assert_eq!(swapped.source, LoadSource::Backup);
    assert!(swapped.fell_back);
    assert_eq!(swapped.generation, 2);
    assert_eq!(
        swapped.data.get_int(swap_int.get("best_score").unwrap()),
        Ok(250)
    );
}

#[test]
fn profile_hostile_inputs_and_serialize_missing_name_rejected() {
    // Missing variable name in Interner during serialization.
    let empty_interner = Interner::new();
    let mut state = GameState::new(1);
    state.set(id(1), Value::Int(5)).unwrap();
    let story = StorySnapshot {
        program: 1,
        program_hash: 1,
        call_stack: vec![],
        ended: false,
    };
    assert!(matches!(
        serialize_run(1, &state, &story, &empty_interner),
        Err(SaveError::MissingVariableName { id: missing }) if missing == id(1)
    ));

    // Profile hostile: ID 0 in seen, duplicate in achievements, run passed to deserialize_profile.
    let zero_seen = format_envelope(
        1,
        SaveKind::Profile,
        1,
        r#"{"version":1,"kind":"profile","generation":"1","seen":[0],"achievements":[],"names":[],"vars":[],"completed_playthroughs":0}"#,
    );
    let mut int = Interner::new();
    assert!(matches!(
        deserialize_profile(&zero_seen, &mut int),
        Err(SaveError::MigrationFailed {
            from_version: 1,
            to_version: 2,
            ..
        })
    ));

    let dup_ach = format_envelope(
        1,
        SaveKind::Profile,
        1,
        r#"{"version":1,"kind":"profile","generation":"1","seen":[],"achievements":[5,5],"names":[],"vars":[],"completed_playthroughs":0}"#,
    );
    assert!(matches!(
        deserialize_profile(&dup_ach, &mut int),
        Err(SaveError::StateValidation { .. })
    ));

    let run_as_profile = format_envelope(
        1,
        SaveKind::Run,
        1,
        r#"{"version":1,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":[],"vars":[]}"#,
    );
    assert!(matches!(
        deserialize_profile(&run_as_profile, &mut int),
        Err(SaveError::UnexpectedKind {
            expected: "profile",
            found: "run"
        })
    ));
}

// ===========================================================================
// P0 regression tests
// ===========================================================================

#[test]
fn p0_1_implicit_end_persists_through_save_load_and_old_saves_default_ended_false() {
    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let mut state = GameState::new(42);
    state.set(coins, Value::Int(5)).unwrap();
    state.set_position(Some(id(100)), None).unwrap();

    let ended_story = StorySnapshot {
        program: 100,
        program_hash: 0x1234_5678,
        call_stack: Vec::new(),
        ended: true,
    };

    let bytes = serialize_run(1, &state, &ended_story, &interner).unwrap();
    let mut fresh = Interner::new();
    let loaded = deserialize_run(&bytes, &mut fresh).unwrap();
    assert!(loaded.data.story.ended);

    // Old v1 save without "ended" field must still load with ended == false.
    let legacy_payload = r#"{"version":1,"kind":"run","generation":"1","program":100,"program_hash":"1","call_stack":[],"scene":100,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":[],"vars":[]}"#;
    let legacy_bytes = format_envelope(1, SaveKind::Run, 1, legacy_payload);
    let mut fresh2 = Interner::new();
    let legacy_loaded = deserialize_run(&legacy_bytes, &mut fresh2).unwrap();
    assert!(!legacy_loaded.data.story.ended);
}

#[test]
fn p0_5_backup_rotation_respects_generation_order_and_protects_future_and_corrupt_saves() {
    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let story = StorySnapshot {
        program: 100,
        program_hash: 777,
        call_stack: Vec::new(),
        ended: false,
    };
    let make_bytes = |gen: u64, val: i64| -> Vec<u8> {
        let mut st = GameState::new(11);
        st.set(coins, Value::Int(val)).unwrap();
        serialize_run(gen, &st, &story, &interner).unwrap()
    };

    // Case 1: primary gen 10, backup gen 5, incoming gen 11 -> backup becomes gen 10, primary becomes gen 11.
    {
        let tmp = TempTestDir::new("p0_5_case1");
        let store = SaveStore::open(tmp.path()).unwrap();
        fs::write(store.slot_path(0), make_bytes(10, 100)).unwrap();
        fs::write(store.slot_backup_path(0), make_bytes(5, 50)).unwrap();

        let mut st11 = GameState::new(11);
        st11.set(coins, Value::Int(110)).unwrap();
        store.save_run(0, 11, &st11, &story, &interner).unwrap();

        let mut int_p = Interner::new();
        let primary = deserialize_run(&fs::read(store.slot_path(0)).unwrap(), &mut int_p).unwrap();
        let mut int_b = Interner::new();
        let backup =
            deserialize_run(&fs::read(store.slot_backup_path(0)).unwrap(), &mut int_b).unwrap();
        assert_eq!(primary.generation, 11);
        assert_eq!(backup.generation, 10);
    }

    // Case 2: primary gen 5, backup gen 10, incoming gen 11 -> backup stays gen 10, primary becomes gen 11.
    {
        let tmp = TempTestDir::new("p0_5_case2");
        let store = SaveStore::open(tmp.path()).unwrap();
        fs::write(store.slot_path(0), make_bytes(5, 50)).unwrap();
        let gen10_bytes = make_bytes(10, 100);
        fs::write(store.slot_backup_path(0), &gen10_bytes).unwrap();

        let mut st11 = GameState::new(11);
        st11.set(coins, Value::Int(110)).unwrap();
        store.save_run(0, 11, &st11, &story, &interner).unwrap();

        let mut int_p = Interner::new();
        let primary = deserialize_run(&fs::read(store.slot_path(0)).unwrap(), &mut int_p).unwrap();
        assert_eq!(primary.generation, 11);
        assert_eq!(
            fs::read(store.slot_backup_path(0)).unwrap(),
            gen10_bytes,
            "newer backup (gen 10) must not be overwritten by older primary (gen 5)"
        );
    }

    // Case 3: future-version primary + valid backup -> save refused, both files byte-identical.
    {
        let tmp = TempTestDir::new("p0_5_case3");
        let store = SaveStore::open(tmp.path()).unwrap();
        let future_bytes = format_envelope(
            CURRENT_FORMAT_VERSION + 1,
            SaveKind::Run,
            5,
            r#"{"version":3,"kind":"run","generation":"5","future_field":true}"#,
        );
        let backup_bytes = make_bytes(3, 30);
        fs::write(store.slot_path(0), &future_bytes).unwrap();
        fs::write(store.slot_backup_path(0), &backup_bytes).unwrap();

        let mut st11 = GameState::new(11);
        st11.set(coins, Value::Int(110)).unwrap();
        let err = store.save_run(0, 11, &st11, &story, &interner).unwrap_err();
        assert!(matches!(
            err,
            SaveError::UnsupportedVersion {
                version: 3,
                current: 2
            }
        ));
        assert_eq!(fs::read(store.slot_path(0)).unwrap(), future_bytes);
        assert_eq!(fs::read(store.slot_backup_path(0)).unwrap(), backup_bytes);
        assert_eq!(count_temp_files(tmp.path()), 0);
    }

    // Case 4: corrupt primary + valid backup -> backup preserved, new primary valid.
    {
        let tmp = TempTestDir::new("p0_5_case4");
        let store = SaveStore::open(tmp.path()).unwrap();
        let backup_bytes = make_bytes(5, 50);
        fs::write(store.slot_path(0), b"totally corrupt garbage bytes").unwrap();
        fs::write(store.slot_backup_path(0), &backup_bytes).unwrap();

        let mut st6 = GameState::new(11);
        st6.set(coins, Value::Int(60)).unwrap();
        store.save_run(0, 6, &st6, &story, &interner).unwrap();

        let mut int_p = Interner::new();
        let primary = deserialize_run(&fs::read(store.slot_path(0)).unwrap(), &mut int_p).unwrap();
        assert_eq!(primary.generation, 6);
        assert_eq!(fs::read(store.slot_backup_path(0)).unwrap(), backup_bytes);
    }

    // Case 5: corrupt primary with readable header gen newer than incoming -> refused, both untouched.
    {
        let tmp = TempTestDir::new("p0_5_case5");
        let store = SaveStore::open(tmp.path()).unwrap();
        let corrupt_newer =
            format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 20, "{not valid json");
        let backup_bytes = make_bytes(5, 50);
        fs::write(store.slot_path(0), &corrupt_newer).unwrap();
        fs::write(store.slot_backup_path(0), &backup_bytes).unwrap();

        let mut st6 = GameState::new(11);
        st6.set(coins, Value::Int(60)).unwrap();
        let err = store.save_run(0, 6, &st6, &story, &interner).unwrap_err();
        assert!(matches!(
            err,
            SaveError::GenerationRegression {
                target: SlotTarget::Run(0),
                provided: 6,
                existing: 20,
            }
        ));
        assert_eq!(fs::read(store.slot_path(0)).unwrap(), corrupt_newer);
        assert_eq!(fs::read(store.slot_backup_path(0)).unwrap(), backup_bytes);
    }
}

#[test]
fn p0_7_concurrent_saves_and_loads_are_serialized_with_highest_gen_primary() {
    let tmp = TempTestDir::new("p0_7_concurrent");
    let store = SaveStore::open(tmp.path()).unwrap();

    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let story = StorySnapshot {
        program: 100,
        program_hash: 999,
        call_stack: Vec::new(),
        ended: false,
    };

    // Seed generation 1 so a backup is guaranteed once a higher save succeeds.
    let mut seed_state = GameState::new(1);
    seed_state.set(coins, Value::Int(1)).unwrap();
    store
        .save_run(0, 1, &seed_state, &story, &interner)
        .unwrap();

    let thread_count = 8usize;
    let per_thread = 4u64;
    let max_gen = 1 + (thread_count as u64) * per_thread;

    let mut handles = Vec::new();
    for t in 0..thread_count {
        let store_clone = store.clone();
        let story_clone = story.clone();
        let interner_clone = interner.clone();
        handles.push(std::thread::spawn(move || {
            for k in 0..per_thread {
                let gen = 2 + (k * (thread_count as u64)) + (t as u64);
                let mut st = GameState::new(gen);
                st.set(coins, Value::Int(gen as i64)).unwrap();
                match store_clone.save_run(0, gen, &st, &story_clone, &interner_clone) {
                    Ok(()) | Err(SaveError::GenerationRegression { .. }) => {}
                    Err(other) => panic!("unexpected concurrent save error: {other}"),
                }
                let mut load_int = Interner::new();
                let loaded = store_clone
                    .load_run(0, &mut load_int)
                    .expect("concurrent load must never observe torn file");
                assert!(loaded.generation >= 1);
            }
        }));
    }

    for h in handles {
        h.join().expect("worker thread must not panic");
    }

    assert_eq!(count_temp_files(tmp.path()), 0);

    let mut final_int = Interner::new();
    let final_load = store.load_run(0, &mut final_int).unwrap();
    assert_eq!(final_load.source, LoadSource::Primary);
    assert!(!final_load.fell_back);
    assert_eq!(final_load.generation, max_gen);

    // Backup must exist and be a valid save strictly older than primary.
    let bak_bytes = fs::read(store.slot_backup_path(0)).unwrap();
    let mut bak_int = Interner::new();
    let bak_parsed = deserialize_run(&bak_bytes, &mut bak_int).unwrap();
    assert!(bak_parsed.generation < max_gen);
    assert!(bak_parsed.generation >= 1);
}
