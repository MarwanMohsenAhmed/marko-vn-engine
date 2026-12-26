//! Hostile-input and determinism tests for `vn-script` sandboxed Rhai execution.

use vn_script::{eval_script, ScriptError, ScriptMutation, ScriptSnapshot, ScriptValue};

#[test]
fn infinite_loop_hits_op_limit_without_mutating_state() {
    let snap = ScriptSnapshot::default();
    let src = r#"
        add_currency("egp", 999);
        loop {}
    "#;
    let err = eval_script(src, &snap).expect_err("infinite loop must abort");
    assert!(matches!(err, ScriptError::OpLimit { .. }), "got {err:?}");
}

#[test]
fn division_by_zero_recursion_and_oversized_string_fail_cleanly() {
    let snap = ScriptSnapshot::default();

    let div0 = eval_script("1 / 0", &snap);
    assert!(matches!(div0, Err(ScriptError::Runtime(_))));

    let recur = eval_script("fn boom(n) { boom(n + 1) } boom(0)", &snap);
    assert!(matches!(
        recur,
        Err(ScriptError::Runtime(_) | ScriptError::OpLimit { .. })
    ));

    let big_str = eval_script(r#"let s = "x"; for i in 0..20 { s = s + s; } s"#, &snap);
    assert!(matches!(
        big_str,
        Err(ScriptError::Runtime(_) | ScriptError::OpLimit { .. })
    ));

    let syntax = eval_script("let = ;", &snap);
    assert!(matches!(syntax, Err(ScriptError::Compile(_))));
}

#[test]
fn deterministic_seeded_rng_and_transactional_mutations() {
    let mut snap = ScriptSnapshot::default();
    snap.currencies.insert("egp".to_string(), 100);
    snap.items.insert("coffee".to_string(), 2);
    snap.vars
        .insert("player".to_string(), ScriptValue::Str("Nadia".to_string()));
    snap.rng_seed = 42;

    let src = r#"
        let roll = rng_range(1, 6);
        let bonus = if has_item("coffee") { currency("egp") / 10 } else { 0 };
        add_currency("egp", bonus + roll);
        set_var("last_roll", roll);
        roll
    "#;

    let first = eval_script(src, &snap).expect("first eval");
    for _ in 0..50 {
        let again = eval_script(src, &snap).expect("repeat eval");
        assert_eq!(
            again, first,
            "script output and mutations must be bit-identical"
        );
    }

    assert!(matches!(first.value, ScriptValue::Int(1..=6)));
    assert_eq!(first.mutations.len(), 2);
    assert!(matches!(
        &first.mutations[0],
        ScriptMutation::AddCurrency { currency, delta } if currency == "egp" && *delta >= 11 && *delta <= 16
    ));
}
