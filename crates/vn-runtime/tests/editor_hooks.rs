//! Integration tests for editor/debugger hooks and `GAP-1` rollback barrier on `vn-runtime`.

use std::collections::BTreeMap;

use vn_core::{Interner, Value};
use vn_runtime::{ContentBundle, Engine, EngineCommand, EngineConfig};
use vn_story::{Instruction, Node, Program};

#[test]
fn rollback_barrier_var_override_jump_and_hot_reload() {
    let mut interner = Interner::new();
    let prog_id = interner.intern("scene.editor_hooks");
    let var_flag = interner.intern("debug_flag");
    let line1 = interner.intern("line.1");
    let line2 = interner.intern("line.2");
    let line3 = interner.intern("line.3");
    let n1 = interner.intern("n.1");
    let n2 = interner.intern("n.2");
    let n3 = interner.intern("n.3");
    let n_end = interner.intern("n.end");

    let mk_say = |text| Instruction::Say {
        speaker: None,
        face: None,
        text,
        args: BTreeMap::new(),
        voice: None,
    };

    let program = Program::new(
        prog_id,
        vec![
            Node::new(n1, mk_say(line1)),
            Node::new(n2, mk_say(line2)),
            Node::new(n3, mk_say(line3)),
            Node::new(n_end, Instruction::End),
        ],
        Vec::new(),
    )
    .expect("valid program");

    let bundle = ContentBundle::builder(program, interner).build();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 7).expect("engine startup");

    // Advance twice so rollback stack is populated.
    let _ = engine.step(EngineCommand::Continue).unwrap();
    let _ = engine.step(EngineCommand::Continue).unwrap();
    assert!(engine.can_undo());

    // GAP-1 rollback barrier clears undo/redo stacks cleanly.
    engine.rollback_barrier();
    assert!(!engine.can_undo());
    assert!(!engine.can_redo());

    // Debugger variable overrides mutate and clear cleanly.
    engine
        .set_var_override(var_flag, Value::Int(99))
        .expect("override ok");
    assert_eq!(engine.state().get(var_flag), Some(&Value::Int(99)));
    assert_eq!(engine.clear_var_override(var_flag), Some(Value::Int(99)));
    assert_eq!(engine.state().get(var_flag), None);

    // Jumping to an unknown node returns an error without disturbing active state.
    let pre_hash = engine.state_hash();
    let mut temp_int = Interner::new();
    let missing = temp_int.intern("missing");
    assert!(engine.jump_to_node(missing).is_err());
    assert_eq!(engine.state_hash(), pre_hash);

    // Jumping to a valid node moves execution and clears rollback history.
    let jumped = engine.jump_to_node(n3).expect("jump to n3");
    assert_eq!(jumped.frame.as_ref().and_then(|f| f.text), Some(line3));
    assert!(!engine.can_undo());

    // Hot-reloading an identical program returns Ok(false).
    let same = engine.program().clone();
    assert!(!engine.hot_reload_program(same).unwrap());

    // Hot-reloading a compatible modified program preserves anchor & swaps text cleanly.
    let patched = Program::new(
        prog_id,
        vec![
            Node::new(n1, mk_say(line1)),
            Node::new(n2, mk_say(line2)),
            Node::new(n3, mk_say(line1)),
            Node::new(n_end, Instruction::End),
        ],
        Vec::new(),
    )
    .expect("patched program");
    assert!(engine.hot_reload_program(patched).unwrap());
    assert_eq!(
        engine.current_frame().as_ref().and_then(|f| f.text),
        Some(line1)
    );
}
