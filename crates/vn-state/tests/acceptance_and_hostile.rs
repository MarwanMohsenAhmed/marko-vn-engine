//! Acceptance, determinism, hostile-input, and vn-core integration tests for `vn-state`.

use vn_core::{Error, Expr, Id, Interner, Value};
use vn_state::{
    GameState, GameStateSnapshot, PersistentProfile, PersistentProfileSnapshot, Rollback,
    MAX_ROLLBACK_CAPACITY,
};

fn id(raw: u32) -> Id {
    Id::from_raw(raw).unwrap()
}

#[test]
fn acceptance_atomic_rollback_restores_all_fields_and_rng_stream() {
    let mut state = GameState::new(0xDEAD_BEEF);
    let mut rollback = Rollback::new();

    let gold = id(1);
    let scene_a = id(10);
    let anchor_a = id(11);
    let anchor_b = id(12);

    state.set(gold, Value::Int(100)).unwrap();
    state.set_position(Some(scene_a), Some(anchor_a)).unwrap();
    state.clock_mut().advance(45).unwrap();

    // Checkpoint before mutating all four subsystems.
    rollback.checkpoint(&state);
    let hash_before = state.state_hash();

    // Mutate variable, clock, RNG, and anchor.
    state.add_int(gold, -35).unwrap();
    state.clock_mut().advance(90).unwrap();
    let first_draw = state.rng_mut().next_u64();
    let second_draw = state.rng_mut().next_u64();
    state.set_anchor(Some(anchor_b)).unwrap();
    let hash_after = state.state_hash();
    assert_ne!(hash_before, hash_after);

    // Undo restores all four atomically.
    assert!(rollback.undo(&mut state));
    assert_eq!(state.state_hash(), hash_before);
    assert_eq!(state.get_int(gold), Ok(100));
    assert_eq!(state.clock().total_minutes(), 45);
    assert_eq!(state.scene(), Some(scene_a));
    assert_eq!(state.anchor(), Some(anchor_a));

    // Next RNG outputs repeat identically after undo.
    assert_eq!(state.rng_mut().next_u64(), first_draw);
    assert_eq!(state.rng_mut().next_u64(), second_draw);

    // Redo restores the mutated post-step state cleanly.
    assert!(rollback.redo(&mut state));
    assert_eq!(state.state_hash(), hash_after);
    assert_eq!(state.get_int(gold), Ok(65));
    assert_eq!(state.clock().total_minutes(), 135);
    assert_eq!(state.anchor(), Some(anchor_b));
}

#[test]
fn acceptance_redo_cleared_ring_eviction_and_oldest_boundary() {
    let mut rb = Rollback::with_capacity(3).unwrap();
    let mut state = GameState::new(7);
    let turn = id(1);

    // Push 5 checkpoints into capacity 3 -> evicts 0 and 1, retains 2, 3, 4.
    for i in 0..5 {
        state.set(turn, Value::Int(i)).unwrap();
        rb.checkpoint(&state);
        assert!(rb.undo_len() + rb.redo_len() <= rb.capacity());
    }
    state.set(turn, Value::Int(5)).unwrap();

    assert_eq!(rb.undo_len(), 3);
    assert_eq!(rb.redo_len(), 0);

    // Walk back to oldest retained snapshot (turn == 2).
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(turn), Ok(4));
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(turn), Ok(3));
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(turn), Ok(2));
    assert_eq!(rb.undo_len() + rb.redo_len(), 3);

    // Further undo returns false without corrupting state.
    let oldest_hash = state.state_hash();
    assert!(!rb.can_undo());
    assert!(!rb.undo(&mut state));
    assert_eq!(state.state_hash(), oldest_hash);
    assert_eq!(state.get_int(turn), Ok(2));

    // New checkpoint after undo clears redo stack.
    assert!(rb.can_redo());
    state.set(turn, Value::Int(99)).unwrap();
    rb.checkpoint(&state);
    assert!(!rb.can_redo());
    assert_eq!(rb.redo_len(), 0);
    assert_eq!(rb.undo_len(), 1);
    assert!(rb.undo_len() + rb.redo_len() <= rb.capacity());

    // Capacity bounds 1 and MAX_ROLLBACK_CAPACITY both work cleanly.
    let mut rb_one = Rollback::with_capacity(1).unwrap();
    rb_one.checkpoint(&state);
    state.set(turn, Value::Int(100)).unwrap();
    rb_one.checkpoint(&state);
    assert_eq!(rb_one.undo_len(), 1);

    let rb_max = Rollback::with_capacity(MAX_ROLLBACK_CAPACITY).unwrap();
    assert_eq!(rb_max.capacity(), 64);
}

#[test]
fn acceptance_profile_is_untouched_by_rollback_undo_and_redo() {
    let mut state = GameState::new(123);
    let mut profile = PersistentProfile::new();
    let mut rb = Rollback::new();

    let coins = id(1);
    let anchor_shop = id(20);
    let ach_big_spender = id(30);
    let meta_flag = id(40);

    state.set(coins, Value::Int(500)).unwrap();
    rb.checkpoint(&state);

    // Player spends coins, sees anchor, unlocks achievement, sets persistent var.
    state.add_int(coins, -500).unwrap();
    profile.mark_seen(anchor_shop).unwrap();
    profile.unlock_achievement(ach_big_spender).unwrap();
    profile.set(meta_flag, Value::Bool(true)).unwrap();
    profile.record_completed_playthrough().unwrap();
    let profile_hash_after_unlock = profile.profile_hash();

    // Rollback restores coins in GameState, but PersistentProfile is untouched.
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(coins), Ok(500));
    assert!(profile.has_seen(anchor_shop));
    assert!(profile.has_achievement(ach_big_spender));
    assert_eq!(profile.get_bool(meta_flag), Ok(true));
    assert_eq!(profile.completed_playthroughs(), 1);
    assert_eq!(profile.profile_hash(), profile_hash_after_unlock);

    // Redo also leaves PersistentProfile untouched.
    assert!(rb.redo(&mut state));
    assert_eq!(state.get_int(coins), Ok(0));
    assert_eq!(profile.profile_hash(), profile_hash_after_unlock);
}

#[test]
fn acceptance_hash_determinism_and_per_field_sensitivity() {
    // Identical state built with different variable insertion orders -> identical hash.
    let mut a = GameState::new(55);
    a.set(id(3), Value::Str("dawn".to_string())).unwrap();
    a.set(id(1), Value::Int(2)).unwrap();
    a.set(id(2), Value::Bool(false)).unwrap();
    a.clock_mut().advance(60).unwrap();
    a.set_position(Some(id(10)), Some(id(20))).unwrap();

    let mut b = GameState::new(55);
    b.set(id(1), Value::Int(2)).unwrap();
    b.set(id(2), Value::Bool(false)).unwrap();
    b.set(id(3), Value::Str("dawn".to_string())).unwrap();
    b.clock_mut().advance(60).unwrap();
    b.set_position(Some(id(10)), Some(id(20))).unwrap();

    let base_hash = a.state_hash();
    assert_eq!(base_hash, b.state_hash());

    // 1. Variable value change.
    let mut diff_val = a.clone();
    diff_val.set(id(1), Value::Int(3)).unwrap();
    assert_ne!(diff_val.state_hash(), base_hash);

    // 2. Variable type change: Int(2) vs Float(2.0).
    let mut diff_type = a.clone();
    diff_type.set(id(1), Value::float(2.0).unwrap()).unwrap();
    assert_ne!(diff_type.state_hash(), base_hash);

    // 3. Variable presence vs Value::Null.
    let mut with_null = a.clone();
    with_null.set(id(4), Value::Null).unwrap();
    assert_ne!(with_null.state_hash(), base_hash);

    // 4. Clock change.
    let mut diff_clock = a.clone();
    diff_clock.clock_mut().advance(1).unwrap();
    assert_ne!(diff_clock.state_hash(), base_hash);

    // 5. RNG state change.
    let mut diff_rng = a.clone();
    let _ = diff_rng.rng_mut().next_u64();
    assert_ne!(diff_rng.state_hash(), base_hash);

    // 6. Scene change.
    let mut diff_scene = a.clone();
    diff_scene.set_scene(Some(id(11))).unwrap();
    assert_ne!(diff_scene.state_hash(), base_hash);

    // 7. Anchor change.
    let mut diff_anchor = a.clone();
    diff_anchor.set_anchor(Some(id(21))).unwrap();
    assert_ne!(diff_anchor.state_hash(), base_hash);

    // 8. Scene vs Anchor swap sensitivity.
    let mut only_scene = GameState::new(55);
    only_scene.set_scene(Some(id(10))).unwrap();
    let mut only_anchor = GameState::new(55);
    only_anchor.set_anchor(Some(id(10))).unwrap();
    assert_ne!(only_scene.state_hash(), only_anchor.state_hash());

    // 9. Profile hash determinism & sensitivity across every field.
    let mut p_base = PersistentProfile::new();
    p_base.mark_seen(id(5)).unwrap();
    p_base.unlock_achievement(id(8)).unwrap();
    p_base.set(id(1), Value::Int(2)).unwrap();
    p_base.record_completed_playthrough().unwrap();
    let p_hash = p_base.profile_hash();

    let mut p_seen = p_base.clone();
    p_seen.mark_seen(id(6)).unwrap();
    assert_ne!(p_seen.profile_hash(), p_hash);

    let mut p_ach = p_base.clone();
    p_ach.unlock_achievement(id(9)).unwrap();
    assert_ne!(p_ach.profile_hash(), p_hash);

    let mut p_var_type = p_base.clone();
    p_var_type.set(id(1), Value::float(2.0).unwrap()).unwrap();
    assert_ne!(p_var_type.profile_hash(), p_hash);

    let mut p_runs = p_base.clone();
    p_runs.record_completed_playthrough().unwrap();
    assert_ne!(p_runs.profile_hash(), p_hash);

    // Domain separation between GameState and PersistentProfile.
    assert_ne!(
        GameState::new(0).state_hash(),
        PersistentProfile::new().profile_hash()
    );
}

#[test]
fn acceptance_hostile_snapshot_imports_error_without_panicking() {
    let valid_rng = GameState::new(1).rng().state();

    // 1. All-zero RNG state.
    let zero_rng = GameStateSnapshot {
        variables: vec![],
        clock_minutes: 0,
        rng_state: [0, 0, 0, 0],
        scene: 0,
        anchor: 0,
    };
    assert!(matches!(
        GameState::from_snapshot(&zero_rng),
        Err(Error::InvalidArgument { .. })
    ));

    // 2. Variable ID 0.
    let zero_var_id = GameStateSnapshot {
        variables: vec![(0, Value::Int(1))],
        clock_minutes: 0,
        rng_state: valid_rng,
        scene: 0,
        anchor: 0,
    };
    assert!(matches!(
        GameState::from_snapshot(&zero_var_id),
        Err(Error::InvalidArgument { .. })
    ));

    // 3. Duplicate variable IDs.
    let dup_var_id = GameStateSnapshot {
        variables: vec![(5, Value::Int(1)), (5, Value::Int(2))],
        clock_minutes: 0,
        rng_state: valid_rng,
        scene: 1,
        anchor: 2,
    };
    assert!(matches!(
        GameState::from_snapshot(&dup_var_id),
        Err(Error::InvalidArgument { .. })
    ));

    // 4. Profile: zero ID in seen_anchors, achievements, variables.
    let zero_seen = PersistentProfileSnapshot {
        seen_anchors: vec![1, 0],
        achievements: vec![],
        variables: vec![],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&zero_seen),
        Err(Error::InvalidArgument { .. })
    ));

    let zero_ach = PersistentProfileSnapshot {
        seen_anchors: vec![],
        achievements: vec![0],
        variables: vec![],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&zero_ach),
        Err(Error::InvalidArgument { .. })
    ));

    let zero_prof_var = PersistentProfileSnapshot {
        seen_anchors: vec![],
        achievements: vec![],
        variables: vec![(0, Value::Bool(true))],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&zero_prof_var),
        Err(Error::InvalidArgument { .. })
    ));

    // 5. Profile: duplicate IDs in seen_anchors, achievements, variables.
    let dup_seen = PersistentProfileSnapshot {
        seen_anchors: vec![7, 3, 7],
        achievements: vec![],
        variables: vec![],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&dup_seen),
        Err(Error::InvalidArgument { .. })
    ));

    let dup_ach = PersistentProfileSnapshot {
        seen_anchors: vec![],
        achievements: vec![4, 4],
        variables: vec![],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&dup_ach),
        Err(Error::InvalidArgument { .. })
    ));

    let dup_prof_var = PersistentProfileSnapshot {
        seen_anchors: vec![],
        achievements: vec![],
        variables: vec![(2, Value::Int(1)), (2, Value::Int(2))],
        completed_playthroughs: 0,
    };
    assert!(matches!(
        PersistentProfile::from_snapshot(&dup_prof_var),
        Err(Error::InvalidArgument { .. })
    ));

    // 6. Roundtrip hash preservation with unset (0) scene/anchor and populated fields.
    let mut state = GameState::new(42);
    state.set(id(10), Value::Int(-5)).unwrap();
    state.set(id(2), Value::float(-0.0).unwrap()).unwrap();
    let restored = GameState::from_snapshot(&state.to_snapshot()).unwrap();
    assert_eq!(restored.scene(), None);
    assert_eq!(restored.anchor(), None);
    assert_eq!(restored.state_hash(), state.state_hash());
}

#[test]
fn acceptance_expression_integration_via_var_lookup() {
    let mut interner = Interner::new();
    let expr = Expr::parse("gold >= 100 && morale > 50 && !is_tired", &mut interner).unwrap();

    let gold = interner.get("gold").unwrap();
    let morale = interner.get("morale").unwrap();
    let is_tired = interner.get("is_tired").unwrap();

    let mut state = GameState::new(1);
    state.set(gold, Value::Int(80)).unwrap();
    state.set(morale, Value::Int(70)).unwrap();
    state.set(is_tired, Value::Bool(false)).unwrap();

    assert_eq!(expr.eval_bool(&state), Ok(false));

    // Mutate gold via add_int and re-evaluate.
    state.add_int(gold, 25).unwrap();
    assert_eq!(expr.eval_bool(&state), Ok(true));

    // Remove a referenced variable -> UnknownVariable error.
    state.remove(is_tired);
    assert_eq!(
        expr.eval_bool(&state),
        Err(Error::UnknownVariable { id: is_tired })
    );

    // PersistentProfile also implements VarLookup.
    let profile_expr = Expr::parse("ng_plus_bonus * 2 == 10", &mut interner).unwrap();
    let bonus = interner.get("ng_plus_bonus").unwrap();
    let mut profile = PersistentProfile::new();
    profile.set(bonus, Value::Int(5)).unwrap();
    assert_eq!(profile_expr.eval_bool(&profile), Ok(true));
}

#[test]
fn rollback_interleaved_undo_redo_and_capacity_one_stress() {
    let mut rb = Rollback::with_capacity(4).unwrap();
    let mut state = GameState::new(314);
    let step = id(1);

    for i in 0..10 {
        state.set(step, Value::Int(i)).unwrap();
        rb.checkpoint(&state);
        assert!(rb.undo_len() + rb.redo_len() <= rb.capacity());
    }
    state.set(step, Value::Int(10)).unwrap();

    // Undo 2, redo 1, undo 3, redo 4, verify invariant at every step.
    assert!(rb.undo(&mut state));
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(step), Ok(8));
    assert_eq!(rb.undo_len() + rb.redo_len(), 4);

    assert!(rb.redo(&mut state));
    assert_eq!(state.get_int(step), Ok(9));
    assert_eq!(rb.undo_len() + rb.redo_len(), 4);

    assert!(rb.undo(&mut state));
    assert!(rb.undo(&mut state));
    assert!(rb.undo(&mut state));
    assert_eq!(state.get_int(step), Ok(6));
    assert!(!rb.can_undo());
    assert_eq!(rb.redo_len(), 4);

    for expected in [7, 8, 9, 10] {
        assert!(rb.redo(&mut state));
        assert_eq!(state.get_int(step), Ok(expected));
        assert_eq!(rb.undo_len() + rb.redo_len(), 4);
    }
    assert!(!rb.can_redo());

    // Capacity 1 boundary: undo and redo still swap cleanly.
    let mut rb1 = Rollback::with_capacity(1).unwrap();
    state.set(step, Value::Int(100)).unwrap();
    rb1.checkpoint(&state);
    state.set(step, Value::Int(200)).unwrap();
    assert!(rb1.undo(&mut state));
    assert_eq!(state.get_int(step), Ok(100));
    assert!(!rb1.undo(&mut state));
    assert!(rb1.redo(&mut state));
    assert_eq!(state.get_int(step), Ok(200));
    assert!(!rb1.redo(&mut state));
}

#[test]
fn profile_typed_helpers_errors_and_from_parts_validation() {
    use std::collections::{BTreeMap, BTreeSet};

    let mut profile = PersistentProfile::new();
    let k_int = id(1);
    let k_bool = id(2);
    let k_float = id(3);
    let k_str = id(4);
    let missing = id(99);

    profile.set(k_int, Value::Int(i64::MIN)).unwrap();
    profile.set(k_bool, Value::Bool(false)).unwrap();
    profile.set(k_float, Value::float(3.5).unwrap()).unwrap();
    profile.set(k_str, Value::Str("end_a".to_string())).unwrap();

    assert_eq!(profile.get_int(k_int), Ok(i64::MIN));
    assert_eq!(profile.get_bool(k_bool), Ok(false));
    assert_eq!(profile.get_float(k_float), Ok(3.5));
    assert_eq!(profile.get_str(k_str), Ok("end_a"));

    assert_eq!(
        profile.get_int(missing),
        Err(Error::UnknownVariable { id: missing })
    );
    assert!(matches!(
        profile.get_int(k_str),
        Err(Error::TypeMismatch {
            expected: "Int",
            found: "Str",
            ..
        })
    ));
    assert_eq!(profile.add_int(k_int, -1), Err(Error::IntegerOverflow));
    assert_eq!(profile.get_int(k_int), Ok(i64::MIN));
    assert_eq!(profile.remove(k_str), Some(Value::Str("end_a".to_string())));
    assert!(!profile.contains(k_str));

    // from_parts rejects Id::INVALID in every collection.
    let mut bad_seen = BTreeSet::new();
    bad_seen.insert(Id::INVALID);
    assert!(matches!(
        PersistentProfile::from_parts(bad_seen, BTreeSet::new(), BTreeMap::new(), 0),
        Err(Error::InvalidArgument { .. })
    ));

    let mut bad_ach = BTreeSet::new();
    bad_ach.insert(Id::INVALID);
    assert!(matches!(
        PersistentProfile::from_parts(BTreeSet::new(), bad_ach, BTreeMap::new(), 0),
        Err(Error::InvalidArgument { .. })
    ));

    let mut bad_vars = BTreeMap::new();
    bad_vars.insert(Id::INVALID, Value::Null);
    assert!(matches!(
        PersistentProfile::from_parts(BTreeSet::new(), BTreeSet::new(), bad_vars, 0),
        Err(Error::InvalidArgument { .. })
    ));
}

#[test]
fn snapshot_vn_scale_500_variables_roundtrip_preserves_hash() {
    let mut state = GameState::new(2026);
    for raw in (1u32..=500).rev() {
        let val = match raw % 4 {
            0 => Value::Int(i64::from(raw) * 10),
            1 => Value::Bool(raw % 2 == 1),
            2 => Value::float(f64::from(raw) * 0.25).unwrap(),
            _ => Value::Str(format!("var_{raw}")),
        };
        state.set(id(raw), val).unwrap();
    }
    state.clock_mut().advance(1_440 * 7 + 525).unwrap();
    state.set_position(Some(id(700)), Some(id(701))).unwrap();

    let snap = state.to_snapshot();
    assert_eq!(snap.variables.len(), 500);
    // Verify exported variables are strictly sorted ascending by raw ID.
    assert!(snap.variables.windows(2).all(|w| w[0].0 < w[1].0));

    let restored = GameState::from_snapshot(&snap).unwrap();
    assert_eq!(restored, state);
    assert_eq!(restored.state_hash(), state.state_hash());
}
