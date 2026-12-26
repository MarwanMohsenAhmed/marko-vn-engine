//! Phase B regression tests for `vn-save`: slot metadata, corrupted/truncated
//! save handling without interner pollution, v1->v2 migration, and backlog persistence.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Id, Interner, Value};
use vn_save::{
    deserialize_run, format_envelope, serialize_run, serialize_run_with_backlog, LoadSource,
    SaveKind, SaveStore, SavedBacklogEntry,
};
use vn_state::GameState;
use vn_story::{CallFrame, StorySnapshot};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("vn_save_phase_b_{tag}_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample_run(interner: &mut Interner) -> (GameState, StorySnapshot) {
    let mut state = GameState::new(77);
    let score = interner.intern("score");
    let hero = interner.intern("hero");
    state.set(score, Value::Int(42)).unwrap();
    state
        .set(hero, Value::Id(interner.intern("nadia")))
        .unwrap();
    let story = StorySnapshot {
        program: interner.intern("prog.main").raw(),
        program_hash: 0x1234_5678_9abc_def0,
        call_stack: vec![CallFrame::new(None, Vec::new(), None)],
        ended: false,
    };
    (state, story)
}

#[test]
fn empty_backlog_is_byte_identical_to_serialize_run_and_non_empty_roundtrips() {
    let mut interner = Interner::new();
    let (state, story) = sample_run(&mut interner);

    let plain = serialize_run(1, &state, &story, &interner).unwrap();
    let with_empty = serialize_run_with_backlog(1, &state, &story, &[], &interner).unwrap();
    assert_eq!(
        plain, with_empty,
        "empty backlog must omit field for byte-identical v2 output"
    );

    let mut args = BTreeMap::new();
    args.insert(interner.intern("player"), Value::Str("Tariq".into()));
    args.insert(interner.intern("npc"), Value::Id(interner.intern("nadia")));
    let backlog = vec![
        SavedBacklogEntry {
            node: Id::from_raw(10).unwrap(),
            speaker: Some(interner.intern("actor.nadia")),
            face: Some(interner.intern("face.smile")),
            text: interner.intern("line.hello"),
            text_args: args,
            voice: Some(interner.intern("vo.01")),
        },
        SavedBacklogEntry {
            node: Id::from_raw(11).unwrap(),
            speaker: None,
            face: None,
            text: interner.intern("line.narrate"),
            text_args: BTreeMap::new(),
            voice: None,
        },
    ];

    let bytes = serialize_run_with_backlog(2, &state, &story, &backlog, &interner).unwrap();

    // Decode into a fresh interner with reversed initial IDs to prove full names-table remapping.
    let mut fresh = Interner::new();
    let _ = fresh.intern("unrelated_padding_symbol");
    let parsed = deserialize_run(&bytes, &mut fresh).unwrap();
    assert_eq!(parsed.generation, 2);
    assert_eq!(parsed.data.backlog.len(), 2);

    let e0 = &parsed.data.backlog[0];
    assert_eq!(e0.node, Id::from_raw(10).unwrap());
    assert_eq!(fresh.resolve(e0.speaker.unwrap()), Some("actor.nadia"));
    assert_eq!(fresh.resolve(e0.face.unwrap()), Some("face.smile"));
    assert_eq!(fresh.resolve(e0.text), Some("line.hello"));
    assert_eq!(fresh.resolve(e0.voice.unwrap()), Some("vo.01"));
    assert_eq!(
        e0.text_args.get(&fresh.get("player").unwrap()),
        Some(&Value::Str("Tariq".into()))
    );
    assert_eq!(
        e0.text_args.get(&fresh.get("npc").unwrap()),
        Some(&Value::Id(fresh.get("nadia").unwrap()))
    );

    let e1 = &parsed.data.backlog[1];
    assert_eq!(e1.node, Id::from_raw(11).unwrap());
    assert_eq!(e1.speaker, None);
    assert_eq!(fresh.resolve(e1.text), Some("line.narrate"));
}

#[test]
fn save_store_slot_metadata_and_corrupted_truncated_rejection_without_interner_pollution() {
    let dir = TempDir::new("meta_corrupt");
    let store = SaveStore::open(&dir.0).unwrap();
    let mut interner = Interner::new();
    let (state, story) = sample_run(&mut interner);

    store
        .save_run_with_backlog(3, 1, &state, &story, &[], &interner)
        .unwrap();
    store
        .save_run_with_backlog(1, 2, &state, &story, &[], &interner)
        .unwrap();

    let metas = store.list_slots().unwrap();
    assert_eq!(metas.len(), 2);
    assert_eq!(metas[0].slot, 1);
    assert_eq!(metas[0].generation, 2);
    assert_eq!(metas[0].source, LoadSource::Primary);
    assert!(!metas[0].fell_back);
    assert_eq!(metas[1].slot, 3);
    assert_eq!(metas[1].generation, 1);

    let meta1 = store.slot_meta(1).unwrap();
    assert_eq!(meta1.generation, 2);
    assert!(meta1.size_bytes > 0);

    // Truncate slot 3 primary file -> fails cleanly, zero panic, zero interner pollution.
    let slot3_path = store.slot_path(3);
    let raw = fs::read(&slot3_path).unwrap();
    fs::write(&slot3_path, &raw[..raw.len() / 2]).unwrap();

    let mut clean_interner = Interner::new();
    let _ = clean_interner.intern("existing_only");
    let len_before = clean_interner.len();

    assert!(store.load_run(3, &mut clean_interner).is_err());
    assert_eq!(
        clean_interner.len(),
        len_before,
        "truncated save must never pollute caller interner"
    );

    // Corrupt with valid envelope checksum but invalid backlog schema -> fails cleanly, zero pollution.
    let bad_payload = r#"{"version":2,"kind":"run","generation":"9","program":1,"program_hash":"1","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"0","rng":"xoshiro256ss-v1","rng_state":["1","2","3","4"],"names":["poison_name"],"vars":[],"clues":[],"backlog":[{"node":0,"text":0}]}"#;
    let bad_bytes = format_envelope(2, SaveKind::Run, 9, bad_payload);
    assert!(deserialize_run(&bad_bytes, &mut clean_interner).is_err());
    assert_eq!(
        clean_interner.len(),
        len_before,
        "schema-invalid backlog save must never pollute caller interner"
    );
    assert!(clean_interner.get("poison_name").is_none());
}

#[test]
fn v1_to_v2_migration_remains_intact_with_empty_backlog() {
    let v1_payload = r#"{"version":1,"kind":"run","generation":"5","program":1,"program_hash":"99","call_stack":[],"ended":false,"scene":0,"anchor":0,"clock_minutes":"120","rng":"xoshiro256ss-v1","rng_state":["11","22","33","44"],"names":[[1,"score"]],"vars":[[1,{"t":"int","v":"7"}]]}"#;
    let v1_bytes = format_envelope(1, SaveKind::Run, 5, v1_payload);

    let mut interner = Interner::new();
    let parsed = deserialize_run(&v1_bytes, &mut interner).unwrap();
    assert_eq!(parsed.source_version, 1);
    assert_eq!(parsed.generation, 5);
    assert!(parsed.data.backlog.is_empty());
    let score_id = interner.get("score").unwrap();
    assert_eq!(parsed.data.state.get(score_id), Some(&Value::Int(7)));
}
