//! Phase B regression tests for `vn-runtime`: backlog persistence across
//! Save/Load, backlog capacity clamping, rollback barrier enforcement after Load,
//! and clean failure on corrupted saves without mutating live state.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Expr, Interner};
use vn_runtime::{ContentBundle, Engine, EngineCommand, EngineConfig, RuntimeError};
use vn_save::SaveStore;
use vn_story::{Instruction, ProgramBuilder};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!(
            "vn_runtime_phase_b_{tag}_{}_{n}",
            std::process::id()
        ));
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

fn build_story_bundle() -> ContentBundle {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.backlog");
    let n1 = i.intern("n1");
    let n2 = i.intern("n2");
    let n3 = i.intern("n3");
    let n_end = i.intern("n_end");
    let speaker = i.intern("actor.nadia");
    let face = i.intern("face.happy");
    let voice = i.intern("vo.line2");
    let arg_k = i.intern("name");

    let mut args2 = BTreeMap::new();
    args2.insert(arg_k, Expr::parse("\"Tariq\"", &mut i).unwrap());

    let prog = ProgramBuilder::new(prog_id)
        .node(
            n1,
            Instruction::Say {
                speaker: Some(speaker),
                face: None,
                text: i.intern("t.1"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n2,
            Instruction::Say {
                speaker: Some(speaker),
                face: Some(face),
                text: i.intern("t.2"),
                args: args2,
                voice: Some(voice),
            },
        )
        .node(
            n3,
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t.3"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(n_end, Instruction::End)
        .build()
        .unwrap();

    ContentBundle::builder(prog, i).build()
}

#[test]
fn save_load_persists_backlog_enforces_rollback_barrier_and_clamps_capacity() {
    let dir = TempDir::new("backlog_barrier");
    let store = SaveStore::open(&dir.0).unwrap();
    let mut eng =
        Engine::with_save_store(build_story_bundle(), EngineConfig::default(), 99, store).unwrap();

    eng.step(EngineCommand::Continue).unwrap(); // n1
    eng.step(EngineCommand::Continue).unwrap(); // n2
    eng.step(EngineCommand::Continue).unwrap(); // n3
    assert_eq!(eng.backlog_len(), 3);
    let expected_backlog: Vec<_> = eng.backlog().iter().cloned().collect();
    let saved_hash = eng.state_hash();

    eng.step(EngineCommand::Save { slot: 1 }).unwrap();

    // Load into a brand-new engine: backlog must be preserved, rollback must be cleared (barrier).
    let store2 = SaveStore::open(&dir.0).unwrap();
    let mut eng2 =
        Engine::with_save_store(build_story_bundle(), EngineConfig::default(), 99, store2).unwrap();
    let ld = eng2.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert_eq!(ld.state_hash, saved_hash);
    assert_eq!(eng2.backlog_len(), 3);
    let restored_backlog: Vec<_> = eng2.backlog().iter().cloned().collect();
    assert_eq!(restored_backlog, expected_backlog);

    // Rollback barrier: Undo immediately after Load fails cleanly with NothingToUndo.
    assert!(matches!(
        eng2.step(EngineCommand::Undo),
        Err(RuntimeError::NothingToUndo)
    ));
    assert_eq!(eng2.backlog_len(), 3);

    // Load into an engine with smaller backlog_capacity (2): keeps newest 2 entries (t.2, t.3).
    let store3 = SaveStore::open(&dir.0).unwrap();
    let cfg = EngineConfig {
        backlog_capacity: 2,
        ..EngineConfig::default()
    };
    let mut eng3 = Engine::with_save_store(build_story_bundle(), cfg, 99, store3).unwrap();
    eng3.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert_eq!(eng3.backlog_len(), 2);
    assert_eq!(eng3.backlog()[0], expected_backlog[1]);
    assert_eq!(eng3.backlog()[1], expected_backlog[2]);

    // Corrupt slot 1 primary + delete backup -> Load fails cleanly, live state and backlog unchanged.
    fs::write(dir.0.join("slot-1.sav"), b"corrupt truncated data").unwrap();
    let _ = fs::remove_file(dir.0.join("slot-1.sav.bak"));
    let pre_hash = eng3.state_hash();
    let pre_len = eng3.backlog_len();
    assert!(eng3.step(EngineCommand::Load { slot: 1 }).is_err());
    assert_eq!(eng3.state_hash(), pre_hash);
    assert_eq!(eng3.backlog_len(), pre_len);
}
