//! Phase 4 (`vn-save` v2) acceptance and hostile tests:
//! - Interner-shift roundtrip across `Value::Id`, `StageState`, `clues`,
//!   `CallFrame` locals + `saved_stage`, and `seen_anchors` asserting `old != new` IDs
//!   and exact semantic equality.
//! - Corrupt `names` table indices and `Id(0)` rejected across all surfaces with zero
//!   `Interner` pollution (trial `Interner` guarantee).
//! - Real `v1 -> v2` migration through `MigrationChain::standard()` on committed golden v1 fixtures.
//! - `SaveMeta` slot listing/inspection/deletion without full deserialization, including
//!   corrupt primary + valid backup fallback.
//! - Cross-instance directory lock registry serialization across independent `SaveStore::open` calls.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Id, Interner, Value};
use vn_save::{
    deserialize_profile, deserialize_run, format_envelope, serialize_profile, serialize_run,
    LoadSource, SaveError, SaveKind, SaveMeta, SaveStore, SchemaErrorKind, SlotTarget,
    CURRENT_FORMAT_VERSION,
};
use vn_state::{GameState, PersistentProfile, StageActor, StageActorSnapshot, StageStateSnapshot};
use vn_story::{CallFrame, StorySnapshot};

static PHASE4_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn id(raw: u32) -> Id {
    Id::from_raw(raw).unwrap()
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = PHASE4_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("vn_save_p4_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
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

#[test]
fn phase4_interner_shift_roundtrip_assert_old_ne_new_ids_and_semantic_equal() {
    assert_eq!(CURRENT_FORMAT_VERSION, 2);

    // Interner A: original ID assignment.
    let mut int_a = Interner::new();
    let var_equipped_a = int_a.intern("var.equipped");
    let var_mood_a = int_a.intern("var.mood");
    let var_gold_a = int_a.intern("var.gold");
    let sym_lantern_a = int_a.intern("item.lantern");
    let sym_calm_a = int_a.intern("mood.calm");

    let bg_cafe_a = int_a.intern("bg.cafe_night");
    let actor_hosny_a = int_a.intern("actor.hosny");
    let pose_hosny_a = int_a.intern("pose.hosny_smile");
    let actor_nadia_a = int_a.intern("actor.nadia");
    let pose_nadia_a = int_a.intern("pose.nadia_serious");
    let ch_bgm_a = int_a.intern("audio.bgm");
    let cue_jazz_a = int_a.intern("cue.night_jazz");
    let ch_amb_a = int_a.intern("audio.amb");
    let cue_rain_a = int_a.intern("cue.rain_loop");

    let clue_receipt_a = int_a.intern("clue.torn_receipt");
    let clue_key_a = int_a.intern("clue.brass_key");

    let local_target_a = int_a.intern("local.target");
    let local_count_a = int_a.intern("local.count");
    let sym_suspect_a = int_a.intern("actor.suspect");
    let saved_bg_a = int_a.intern("bg.street_rain");
    let saved_actor_a = int_a.intern("actor.waiter");
    let saved_pose_a = int_a.intern("pose.waiter_idle");
    let saved_ch_a = int_a.intern("audio.sfx");
    let saved_cue_a = int_a.intern("cue.bell");

    let prog_ch1_a = int_a.intern("prog.ch1");
    let anc_intro_a = int_a.intern("anc.intro");
    let anc_twist_a = int_a.intern("anc.twist");
    let prof_fav_a = int_a.intern("prof.favorite_route");
    let sym_route_a = int_a.intern("route.mystery");

    // Build rich GameState with Value::Id, StageState, and clues.
    let mut state_a = GameState::new(777);
    state_a.set_id(var_equipped_a, sym_lantern_a).unwrap();
    state_a.set_id(var_mood_a, sym_calm_a).unwrap();
    state_a.set(var_gold_a, Value::Int(125)).unwrap();
    state_a.clock_mut().advance(915).unwrap();
    let _ = state_a.rng_mut().next_u64();
    state_a.set_position(Some(id(50)), Some(id(51))).unwrap();

    state_a.stage_mut().set_background(Some(bg_cafe_a)).unwrap();
    state_a
        .stage_mut()
        .show_actor(
            actor_hosny_a,
            StageActor::new(pose_hosny_a, 2, -140, 30).unwrap(),
        )
        .unwrap();
    state_a
        .stage_mut()
        .show_actor(
            actor_nadia_a,
            StageActor::new(pose_nadia_a, 1, 220, 0).unwrap(),
        )
        .unwrap();
    state_a.stage_mut().set_audio(ch_bgm_a, cue_jazz_a).unwrap();
    state_a.stage_mut().set_audio(ch_amb_a, cue_rain_a).unwrap();
    state_a.add_clue(clue_receipt_a).unwrap();
    state_a.add_clue(clue_key_a).unwrap();

    // Build rich StorySnapshot with CallFrame locals (including Value::Id), saved_stage, and tail call.
    let saved_stage_a = StageStateSnapshot {
        background: saved_bg_a.raw(),
        actors: vec![StageActorSnapshot {
            actor: saved_actor_a.raw(),
            asset: saved_pose_a.raw(),
            layer: -3,
            x: 15,
            y: -25,
        }],
        audio: vec![(saved_ch_a.raw(), saved_cue_a.raw())],
    };
    let story_a = StorySnapshot {
        program: 50,
        program_hash: 0x1122_3344_5566_7788,
        call_stack: vec![
            CallFrame::new(
                Some(500),
                vec![
                    (local_target_a.raw(), Value::Id(sym_suspect_a)),
                    (local_count_a.raw(), Value::Int(3)),
                ],
                Some(saved_stage_a),
            ),
            CallFrame::new(
                None, // tail call frame with empty preserved stage
                vec![(local_count_a.raw(), Value::Bool(true))],
                Some(StageStateSnapshot::default()),
            ),
        ],
        ended: false,
    };

    // Build rich PersistentProfile with seen_anchors and Value::Id.
    let mut profile_a = PersistentProfile::new();
    profile_a.mark_seen(prog_ch1_a, anc_intro_a).unwrap();
    profile_a.mark_seen(prog_ch1_a, anc_twist_a).unwrap();
    profile_a.unlock_achievement(id(9001)).unwrap();
    profile_a.set_id(prof_fav_a, sym_route_a).unwrap();
    profile_a.record_completed_playthrough().unwrap();

    let run_bytes = serialize_run(11, &state_a, &story_a, &int_a).unwrap();
    let profile_bytes = serialize_profile(6, &profile_a, &int_a).unwrap();

    // Confirm v2 envelope header and that Value::Id is serialized via names index (not raw Id).
    let run_text = std::str::from_utf8(&run_bytes).unwrap();
    assert!(run_text.starts_with("marko-vn-save v2 run gen=11 fnv1a64="));
    let prof_text = std::str::from_utf8(&profile_bytes).unwrap();
    assert!(prof_text.starts_with("marko-vn-save v2 profile gen=6 fnv1a64="));

    // Interner B: deliberately shift EVERY ID by inserting unrelated prefix strings + reversed order.
    let mut int_b = Interner::new();
    for k in 0..40 {
        let _ = int_b.intern(&format!("shift_noise_{k:02}"));
    }
    // Pre-intern a subset in reversed order; let the remaining names be interned on load.
    let _ = int_b.intern("cue.rain_loop");
    let _ = int_b.intern("clue.brass_key");
    let _ = int_b.intern("item.lantern");
    let _ = int_b.intern("actor.hosny");
    let _ = int_b.intern("anc.twist");

    let loaded_run = deserialize_run(&run_bytes, &mut int_b).unwrap();
    let loaded_prof = deserialize_profile(&profile_bytes, &mut int_b).unwrap();

    assert_eq!(loaded_run.source_version, 2);
    assert_eq!(loaded_run.generation, 11);
    assert_eq!(loaded_prof.source_version, 2);
    assert_eq!(loaded_prof.generation, 6);

    // Assert EVERY SINGLE remapped ID shifted (old_id != new_id)!
    let pairs = [
        ("var.equipped", var_equipped_a),
        ("var.mood", var_mood_a),
        ("var.gold", var_gold_a),
        ("item.lantern", sym_lantern_a),
        ("mood.calm", sym_calm_a),
        ("bg.cafe_night", bg_cafe_a),
        ("actor.hosny", actor_hosny_a),
        ("pose.hosny_smile", pose_hosny_a),
        ("actor.nadia", actor_nadia_a),
        ("pose.nadia_serious", pose_nadia_a),
        ("audio.bgm", ch_bgm_a),
        ("cue.night_jazz", cue_jazz_a),
        ("audio.amb", ch_amb_a),
        ("cue.rain_loop", cue_rain_a),
        ("clue.torn_receipt", clue_receipt_a),
        ("clue.brass_key", clue_key_a),
        ("local.target", local_target_a),
        ("local.count", local_count_a),
        ("actor.suspect", sym_suspect_a),
        ("bg.street_rain", saved_bg_a),
        ("actor.waiter", saved_actor_a),
        ("pose.waiter_idle", saved_pose_a),
        ("audio.sfx", saved_ch_a),
        ("cue.bell", saved_cue_a),
        ("prog.ch1", prog_ch1_a),
        ("anc.intro", anc_intro_a),
        ("anc.twist", anc_twist_a),
        ("prof.favorite_route", prof_fav_a),
        ("route.mystery", sym_route_a),
    ];
    for (name, old_id) in pairs {
        let new_id = int_b
            .get(name)
            .unwrap_or_else(|| panic!("missing remapped name {name:?}"));
        assert_ne!(
            old_id, new_id,
            "interner shift must assign a different ID for {name:?}"
        );
    }

    // Build expected GameState & PersistentProfile natively in Interner B and assert exact equality!
    let b = |name: &str| int_b.get(name).unwrap();

    let mut expected_state = GameState::new(777);
    expected_state
        .set_id(b("var.equipped"), b("item.lantern"))
        .unwrap();
    expected_state
        .set_id(b("var.mood"), b("mood.calm"))
        .unwrap();
    expected_state.set(b("var.gold"), Value::Int(125)).unwrap();
    *expected_state.clock_mut() = *state_a.clock();
    *expected_state.rng_mut() = state_a.rng().clone();
    expected_state
        .set_position(Some(id(50)), Some(id(51)))
        .unwrap();
    expected_state
        .stage_mut()
        .set_background(Some(b("bg.cafe_night")))
        .unwrap();
    expected_state
        .stage_mut()
        .show_actor(
            b("actor.hosny"),
            StageActor::new(b("pose.hosny_smile"), 2, -140, 30).unwrap(),
        )
        .unwrap();
    expected_state
        .stage_mut()
        .show_actor(
            b("actor.nadia"),
            StageActor::new(b("pose.nadia_serious"), 1, 220, 0).unwrap(),
        )
        .unwrap();
    expected_state
        .stage_mut()
        .set_audio(b("audio.bgm"), b("cue.night_jazz"))
        .unwrap();
    expected_state
        .stage_mut()
        .set_audio(b("audio.amb"), b("cue.rain_loop"))
        .unwrap();
    expected_state.add_clue(b("clue.torn_receipt")).unwrap();
    expected_state.add_clue(b("clue.brass_key")).unwrap();

    assert_eq!(loaded_run.data.state, expected_state);
    assert_eq!(
        loaded_run.data.state.state_hash(),
        expected_state.state_hash()
    );
    assert_ne!(loaded_run.data.state.state_hash(), state_a.state_hash());

    // Verify CallFrames (return_node, locals including Value::Id, saved_stage, and tail call).
    assert_eq!(loaded_run.data.story.call_stack.len(), 2);
    let f0 = &loaded_run.data.story.call_stack[0];
    assert_eq!(f0.return_node, Some(500));
    let mut expected_f0_locals = vec![
        (b("local.target").raw(), Value::Id(b("actor.suspect"))),
        (b("local.count").raw(), Value::Int(3)),
    ];
    expected_f0_locals.sort_by_key(|(k, _)| *k);
    assert_eq!(f0.locals, expected_f0_locals);
    let f0_stage = f0.saved_stage.as_ref().expect("saved_stage must survive");
    assert_eq!(f0_stage.background, b("bg.street_rain").raw());
    assert_eq!(
        f0_stage.actors,
        vec![StageActorSnapshot {
            actor: b("actor.waiter").raw(),
            asset: b("pose.waiter_idle").raw(),
            layer: -3,
            x: 15,
            y: -25,
        }]
    );
    assert_eq!(
        f0_stage.audio,
        vec![(b("audio.sfx").raw(), b("cue.bell").raw())]
    );

    let f1 = &loaded_run.data.story.call_stack[1];
    assert_eq!(f1.return_node, None);
    assert_eq!(f1.locals, vec![(b("local.count").raw(), Value::Bool(true))]);
    assert_eq!(f1.saved_stage, Some(StageStateSnapshot::default()));

    // Verify PersistentProfile semantic equality in Interner B.
    let mut expected_prof = PersistentProfile::new();
    expected_prof
        .mark_seen(b("prog.ch1"), b("anc.intro"))
        .unwrap();
    expected_prof
        .mark_seen(b("prog.ch1"), b("anc.twist"))
        .unwrap();
    expected_prof.unlock_achievement(id(9001)).unwrap();
    expected_prof
        .set_id(b("prof.favorite_route"), b("route.mystery"))
        .unwrap();
    expected_prof.record_completed_playthrough().unwrap();

    assert_eq!(loaded_prof.data, expected_prof);
    assert_eq!(
        loaded_prof.data.profile_hash(),
        expected_prof.profile_hash()
    );
    assert_ne!(loaded_prof.data.profile_hash(), profile_a.profile_hash());
}

#[test]
fn phase4_hostile_corrupt_index_and_id0_rejected_without_interner_pollution() {
    let mut base_interner = Interner::new();
    let _ = base_interner.intern("preexisting_sentinel");
    let baseline_entries: Vec<String> = base_interner.entries().map(str::to_string).collect();

    let assert_run_err_no_pollution = |payload: &str, pred: fn(&SaveError) -> bool, label: &str| {
        let bytes = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 1, payload);
        let mut trial = base_interner.clone();
        let err =
            deserialize_run(&bytes, &mut trial).expect_err(&format!("run case {label} must fail"));
        assert!(pred(&err), "run case {label}: unexpected error {err:?}");
        let after: Vec<String> = trial.entries().map(str::to_string).collect();
        assert_eq!(
            after, baseline_entries,
            "run case {label}: corrupt save polluted caller Interner!"
        );
    };

    let assert_profile_err_no_pollution =
        |payload: &str, pred: fn(&SaveError) -> bool, label: &str| {
            let bytes = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Profile, 1, payload);
            let mut trial = base_interner.clone();
            let err = deserialize_profile(&bytes, &mut trial)
                .expect_err(&format!("profile case {label} must fail"));
            assert!(pred(&err), "profile case {label}: unexpected error {err:?}");
            let after: Vec<String> = trial.entries().map(str::to_string).collect();
            assert_eq!(
                after, baseline_entries,
                "profile case {label}: corrupt save polluted caller Interner!"
            );
        };

    // 1. Out-of-bounds Value::Id index in vars (names has brand-new "pollute_me" that must NOT leak).
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_me"],"vars":[[0,{"t":"id","v":1}]],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "vars.value.v",
                    index: 1,
                    table_len: 1
                })
            )
        },
        "oob_value_id_in_vars",
    );

    // 2. Out-of-bounds stage background index.
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_bg"],"vars":[],"clues":[],"stage":{"background":5,"actors":[],"audio":[]}}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "background",
                    index: 5,
                    table_len: 1
                })
            )
        },
        "oob_stage_background",
    );

    // 3. Out-of-bounds stage actor/asset/audio indices.
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_actor"],"vars":[],"clues":[],"stage":{"background":null,"actors":[[0,2,"0","0","0"]],"audio":[]}}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "actors",
                    index: 2,
                    table_len: 1
                })
            )
        },
        "oob_stage_actor_asset",
    );
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_audio"],"vars":[],"clues":[],"stage":{"background":null,"actors":[],"audio":[[0,9]]}}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "audio",
                    index: 9,
                    table_len: 1
                })
            )
        },
        "oob_stage_audio_cue",
    );

    // 4. Out-of-bounds clue index & duplicate clue.
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_clue"],"vars":[],"clues":[1]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "clues",
                    index: 1,
                    table_len: 1
                })
            )
        },
        "oob_clue",
    );
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_dup_clue"],"vars":[],"clues":[0,0]}"#,
        |e| matches!(e, SaveError::StateValidation { .. }),
        "dup_clue_no_pollution",
    );

    // 5. Out-of-bounds CallFrame local key & Value::Id & saved_stage index, plus duplicate local.
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[{"return_node":5,"locals":[[3,{"t":"int","v":"1"}]]}],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_local"],"vars":[],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "locals",
                    index: 3,
                    table_len: 1
                })
            )
        },
        "oob_call_frame_local_key",
    );
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[{"return_node":5,"locals":[[0,{"t":"id","v":7}]]}],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_local_val"],"vars":[],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "vars.value.v",
                    index: 7,
                    table_len: 1
                })
            )
        },
        "oob_call_frame_local_value_id",
    );
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[{"return_node":5,"locals":[],"saved_stage":{"background":4,"actors":[],"audio":[]}}],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_saved_stage"],"vars":[],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "background",
                    index: 4,
                    table_len: 1
                })
            )
        },
        "oob_call_frame_saved_stage",
    );
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[{"return_node":5,"locals":[[0,{"t":"int","v":"1"}],[0,{"t":"int","v":"2"}]]}],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_dup_local"],"vars":[],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::DuplicateVarId { raw_id: 0 })
            )
        },
        "dup_call_frame_local",
    );

    // 6. Negative index in names-indexed field.
    assert_run_err_no_pollution(
        r#"{"version":2,"kind":"run","generation":"1","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["pollute_neg"],"vars":[[0,{"t":"id","v":-1}]],"clues":[]}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::IntegerOverflow {
                    field: "vars.value.v"
                })
            )
        },
        "negative_value_id_index",
    );

    // 7. Profile out-of-bounds seen_anchors and Value::Id, plus Id(0) in achievements.
    assert_profile_err_no_pollution(
        r#"{"version":2,"kind":"profile","generation":"1","seen":[[0,2]],"achievements":[],"names":["pollute_seen"],"vars":[],"completed_playthroughs":0}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
                    field: "seen",
                    index: 2,
                    table_len: 1
                })
            )
        },
        "oob_profile_seen",
    );
    assert_profile_err_no_pollution(
        r#"{"version":2,"kind":"profile","generation":"1","seen":[],"achievements":[0],"names":["pollute_ach"],"vars":[],"completed_playthroughs":0}"#,
        |e| {
            matches!(
                e,
                SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                    field: "achievements"
                })
            )
        },
        "zero_profile_achievement",
    );

    // 8. Id(0) rejected on serialize_run for program, call_stack return_node, CallFrame local Value::Id, and saved_stage.
    let mut ser_int = Interner::new();
    let local_k = ser_int.intern("k");
    let state = GameState::new(1);

    let zero_prog = StorySnapshot {
        program: 0,
        program_hash: 1,
        call_stack: vec![],
        ended: false,
    };
    assert!(matches!(
        serialize_run(1, &state, &zero_prog, &ser_int),
        Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "program"
        }))
    ));

    let zero_ret = StorySnapshot {
        program: 1,
        program_hash: 1,
        call_stack: vec![CallFrame::return_only(0)],
        ended: false,
    };
    assert!(matches!(
        serialize_run(1, &state, &zero_ret, &ser_int),
        Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "call_stack"
        }))
    ));

    let zero_local_val = StorySnapshot {
        program: 1,
        program_hash: 1,
        call_stack: vec![CallFrame::new(
            Some(5),
            vec![(local_k.raw(), Value::Id(Id::INVALID))],
            None,
        )],
        ended: false,
    };
    assert!(matches!(
        serialize_run(1, &state, &zero_local_val, &ser_int),
        Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "call_stack.locals.value"
        }))
    ));

    let zero_saved_stage = StorySnapshot {
        program: 1,
        program_hash: 1,
        call_stack: vec![CallFrame::new(
            Some(5),
            vec![],
            Some(StageStateSnapshot {
                background: 0,
                actors: vec![StageActorSnapshot {
                    actor: 0,
                    asset: local_k.raw(),
                    layer: 0,
                    x: 0,
                    y: 0,
                }],
                audio: vec![],
            }),
        )],
        ended: false,
    };
    assert!(matches!(
        serialize_run(1, &state, &zero_saved_stage, &ser_int),
        Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "call_stack.saved_stage"
        }))
    ));
}

#[test]
fn phase4_real_v1_to_v2_migration_on_committed_golden_fixtures() {
    // 1. Committed golden v1 run fixture with Value::Id, stage, call_stack, ended, and vars.
    let golden_v1 = include_bytes!("fixtures/run_v1_golden.sav");
    let mut int_g = Interner::new();
    let _ = int_g.intern("shift_before_v1_load");
    let loaded = deserialize_run(golden_v1, &mut int_g).unwrap();

    assert_eq!(loaded.source_version, 1);
    assert_eq!(loaded.generation, 5);
    assert_eq!(loaded.data.story.program, 100);
    assert_eq!(loaded.data.story.program_hash, 9_876_543_210_987_654_321);
    assert_eq!(
        loaded.data.story.call_stack,
        vec![CallFrame::return_only(1002), CallFrame::return_only(1005)]
    );
    assert!(!loaded.data.story.ended);
    assert_eq!(loaded.data.state.clock().total_minutes(), 2040);

    let coins_id = int_g.get("coins").unwrap();
    let eq_id = int_g.get("equipped_item").unwrap();
    let lantern_id = int_g.get("item_lantern").unwrap();
    assert_eq!(loaded.data.state.get_int(coins_id), Ok(42));
    assert_eq!(loaded.data.state.get_id(eq_id), Ok(lantern_id));
    assert!(loaded.data.state.stage().background().is_some());
    assert_eq!(loaded.data.state.stage().actors().len(), 1);
    assert_eq!(loaded.data.state.stage().audio().len(), 1);

    // Re-serializing produces a canonical v2 save that roundtrips cleanly at version 2.
    let v2_bytes = serialize_run(6, &loaded.data.state, &loaded.data.story, &int_g).unwrap();
    let mut int_v2 = Interner::new();
    let re_loaded = deserialize_run(&v2_bytes, &mut int_v2).unwrap();
    assert_eq!(re_loaded.source_version, 2);
    assert_eq!(re_loaded.generation, 6);
    assert_eq!(
        re_loaded
            .data
            .state
            .get_id(int_v2.get("equipped_item").unwrap()),
        Ok(int_v2.get("item_lantern").unwrap())
    );

    // 2. Existing committed v1 native run & profile fixtures migrate cleanly via standard chain.
    let v1_run = include_bytes!("fixtures/run_v1_native.sav");
    let mut int_r = Interner::new();
    let r = deserialize_run(v1_run, &mut int_r).unwrap();
    assert_eq!(r.source_version, 1);
    assert_eq!(r.generation, 3);
    assert_eq!(r.data.state.get_int(int_r.get("coins").unwrap()), Ok(7));
    assert_eq!(
        r.data.state.get_bool(int_r.get("has_ticket").unwrap()),
        Ok(true)
    );

    let v1_prof = include_bytes!("fixtures/profile_v1_native.sav");
    let mut int_p = Interner::new();
    let p = deserialize_profile(v1_prof, &mut int_p).unwrap();
    assert_eq!(p.source_version, 1);
    assert_eq!(p.generation, 2);
    assert_eq!(p.data.seen_count(), 3);
    assert_eq!(p.data.completed_playthroughs(), 2);
    assert_eq!(p.data.get_int(int_p.get("best_score").unwrap()), Ok(9999));
}

#[test]
fn phase4_save_meta_list_delete_without_full_deserialize_and_corrupt_primary_valid_backup() {
    let tmp = TempDir::new("meta_list_delete");
    let store = SaveStore::open(tmp.path()).unwrap();

    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let story = StorySnapshot {
        program: 10,
        program_hash: 42,
        call_stack: vec![],
        ended: false,
    };

    // Initially empty.
    assert!(store.list_slots().unwrap().is_empty());
    assert!(matches!(
        store.slot_meta(0),
        Err(SaveError::NotFound {
            target: SlotTarget::Run(0)
        })
    ));
    assert!(!store.delete_slot(0).unwrap());

    // Populate slot 5 (gen 1) and slot 2 (gen 1 -> gen 2 so backup=gen 1, primary=gen 2).
    let mut st1 = GameState::new(1);
    st1.set(coins, Value::Int(10)).unwrap();
    let mut st2 = GameState::new(2);
    st2.set(coins, Value::Int(20)).unwrap();
    store.save_run(5, 1, &st1, &story, &interner).unwrap();
    store.save_run(2, 1, &st1, &story, &interner).unwrap();
    store.save_run(2, 2, &st2, &story, &interner).unwrap();

    // Also save a profile and place unrelated/temp files to confirm list_slots ignores them.
    let prof = PersistentProfile::new();
    store.save_profile(1, &prof, &interner).unwrap();
    fs::write(tmp.path().join("README.txt"), b"ignore me").unwrap();
    fs::write(tmp.path().join("slot-01.sav"), b"leading zero ignored").unwrap();

    // Proof of NO full deserialize: slot 9 has a valid v2 envelope + valid FNV-1a checksum
    // around a payload that is NOT a valid v2 run schema. load_run fails, but list_slots & slot_meta succeed!
    let header_only_bytes = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Run,
        7,
        r#"{"not_a_valid_run_schema":true}"#,
    );
    fs::write(store.slot_path(9), &header_only_bytes).unwrap();
    let mut load_int = Interner::new();
    assert!(store.load_run(9, &mut load_int).is_err());

    // Hostile: corrupt slot 2 primary (leaving valid gen 1 backup intact!).
    fs::write(store.slot_path(2), b"corrupt primary garbage bytes").unwrap();

    // Hostile: slot 4 has corrupt primary AND corrupt backup -> skipped by list_slots, BothSlotsCorrupt in slot_meta.
    fs::write(store.slot_path(4), b"bad primary").unwrap();
    fs::write(store.slot_backup_path(4), b"bad backup").unwrap();

    let listed = store.list_slots().unwrap();
    assert_eq!(listed.len(), 3, "expected slots 2 (backup), 5, and 9");

    // Slot 2: fell back to valid backup (gen 1)!
    assert_eq!(
        listed[0],
        SaveMeta {
            slot: 2,
            version: CURRENT_FORMAT_VERSION,
            generation: 1,
            source: LoadSource::Backup,
            fell_back: true,
            size_bytes: fs::metadata(store.slot_backup_path(2)).unwrap().len(),
        }
    );
    assert_eq!(store.slot_meta(2).unwrap(), listed[0]);

    // Slot 5: valid primary (gen 1).
    assert_eq!(listed[1].slot, 5);
    assert_eq!(listed[1].generation, 1);
    assert_eq!(listed[1].source, LoadSource::Primary);
    assert!(!listed[1].fell_back);

    // Slot 9: header-only valid envelope succeeded without full deserialize!
    assert_eq!(
        listed[2],
        SaveMeta {
            slot: 9,
            version: CURRENT_FORMAT_VERSION,
            generation: 7,
            source: LoadSource::Primary,
            fell_back: false,
            size_bytes: header_only_bytes.len() as u64,
        }
    );
    assert_eq!(store.slot_meta(9).unwrap(), listed[2]);

    // Slot 4: BothSlotsCorrupt on direct slot_meta.
    assert!(matches!(
        store.slot_meta(4),
        Err(SaveError::BothSlotsCorrupt {
            target: SlotTarget::Run(4),
            ..
        })
    ));

    // Corrupt primary via bit-flip (checksum mismatch) + valid backup also falls back in list_slots!
    let mut flipped = fs::read(store.slot_path(5)).unwrap();
    let bak_copy = flipped.clone();
    fs::write(store.slot_backup_path(5), &bak_copy).unwrap();
    let last = flipped.len() - 1;
    flipped[last] ^= 0x01;
    fs::write(store.slot_path(5), &flipped).unwrap();
    let meta5 = store.slot_meta(5).unwrap();
    assert_eq!(meta5.source, LoadSource::Backup);
    assert!(meta5.fell_back);
    assert_eq!(meta5.generation, 1);

    // delete_slot removes both primary & backup without deserializing (even corrupt/unparseable slots).
    assert!(store.delete_slot(4).unwrap());
    assert!(!store.delete_slot(4).unwrap());
    assert!(!store.slot_path(4).exists());
    assert!(!store.slot_backup_path(4).exists());

    assert!(store.delete_slot(2).unwrap());
    assert!(!store.slot_path(2).exists());
    assert!(!store.slot_backup_path(2).exists());
    assert_eq!(
        store
            .list_slots()
            .unwrap()
            .into_iter()
            .map(|m| m.slot)
            .collect::<Vec<_>>(),
        vec![5, 9]
    );

    // delete_profile removes profile files idempotently.
    assert!(store.has_profile());
    assert!(store.delete_profile().unwrap());
    assert!(!store.has_profile());
    assert!(!store.delete_profile().unwrap());
}

#[test]
fn phase4_cross_instance_lock_registry_serializes_independent_stores() {
    let tmp = TempDir::new("cross_instance_lock");

    let mut interner = Interner::new();
    let coins = interner.intern("coins");
    let story = StorySnapshot {
        program: 100,
        program_hash: 999,
        call_stack: vec![],
        ended: false,
    };

    // Seed gen 1 via one store instance.
    {
        let seed_store = SaveStore::open(tmp.path()).unwrap();
        let mut st = GameState::new(1);
        st.set(coins, Value::Int(1)).unwrap();
        seed_store.save_run(0, 1, &st, &story, &interner).unwrap();
    }

    let thread_count = 8usize;
    let per_thread = 4u64;
    let max_gen = 1 + (thread_count as u64) * per_thread;

    let mut handles = Vec::new();
    for t in 0..thread_count {
        // Alternate path spellings (`dir` vs `dir/.`) to prove canonical lock sharing!
        let root_path = if t % 2 == 0 {
            tmp.path().to_path_buf()
        } else {
            tmp.path().join(".")
        };
        let story_clone = story.clone();
        let interner_clone = interner.clone();
        handles.push(std::thread::spawn(move || {
            // Independent SaveStore::open() per thread (NOT store.clone()).
            let store = SaveStore::open(&root_path).unwrap();
            for k in 0..per_thread {
                let gen = 2 + (k * (thread_count as u64)) + (t as u64);
                let mut st = GameState::new(gen);
                st.set(coins, Value::Int(gen as i64)).unwrap();
                match store.save_run(0, gen, &st, &story_clone, &interner_clone) {
                    Ok(()) | Err(SaveError::GenerationRegression { .. }) => {}
                    Err(other) => panic!("unexpected cross-instance save error: {other}"),
                }
                let meta = store
                    .slot_meta(0)
                    .expect("cross-instance slot_meta must never observe torn file");
                assert!(meta.generation >= 1);
                let mut load_int = Interner::new();
                let loaded = store
                    .load_run(0, &mut load_int)
                    .expect("cross-instance load_run must never observe torn file");
                assert!(loaded.generation >= 1);
            }
        }));
    }

    for h in handles {
        h.join().expect("worker thread must not panic");
    }

    assert_eq!(count_temp_files(tmp.path()), 0);

    let verify_store = SaveStore::open(tmp.path()).unwrap();
    let final_meta = verify_store.slot_meta(0).unwrap();
    assert_eq!(final_meta.source, LoadSource::Primary);
    assert!(!final_meta.fell_back);
    assert_eq!(final_meta.generation, max_gen);

    let mut final_int = Interner::new();
    let final_load = verify_store.load_run(0, &mut final_int).unwrap();
    assert_eq!(final_load.generation, max_gen);
    assert_eq!(final_load.source, LoadSource::Primary);
}
