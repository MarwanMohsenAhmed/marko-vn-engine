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

#[test]
fn rng_range_full_i64_and_extreme_bounds_never_div_zero_or_overflow() {
    let snap = ScriptSnapshot {
        rng_seed: 0xCAFE_BABE_1234_5678,
        ..Default::default()
    };

    // Full i64::MIN..=i64::MAX previously truncated span (2^64) to 0u64 -> div-by-zero panic.
    let full_src = "rng_range(-9223372036854775808, 9223372036854775807)";
    let a = eval_script(full_src, &snap).expect("full i64 range must not panic");
    let b = eval_script(full_src, &snap).expect("full i64 range must be deterministic");
    assert_eq!(a, b);
    assert!(matches!(a.value, ScriptValue::Int(_)));

    // Spans exceeding i64::MAX must stay within [min, max] without negative-wrap saturation.
    let neg_half = eval_script("rng_range(-9223372036854775808, 0)", &snap)
        .expect("i64::MIN..=0 must not panic");
    assert!(matches!(neg_half.value, ScriptValue::Int(v) if v <= 0));

    let pos_half = eval_script("rng_range(-1, 9223372036854775807)", &snap)
        .expect("-1..=i64::MAX must not panic");
    assert!(matches!(pos_half.value, ScriptValue::Int(v) if v >= -1));

    // Degenerate / inverted bounds return min cleanly.
    let eq = eval_script("rng_range(7, 7)", &snap).expect("equal bounds");
    assert_eq!(eq.value, ScriptValue::Int(7));
    let inv = eval_script("rng_range(10, 3)", &snap).expect("inverted bounds");
    assert_eq!(inv.value, ScriptValue::Int(10));
}

#[test]
fn print_debug_are_noops_and_eval_is_disabled() {
    let snap = ScriptSnapshot::default();

    // `print` and `debug` are silenced no-ops (no stdout side effects).
    let out = eval_script(
        r#"
        print("should_not_emit_stdout");
        debug("should_not_emit_debug");
        42
    "#,
        &snap,
    )
    .expect("print/debug no-ops should succeed cleanly");
    assert_eq!(out.value, ScriptValue::Int(42));
    assert!(out.mutations.is_empty());

    // `eval` is disabled at compile time.
    let eval_err = eval_script(r#"eval("1 + 1")"#, &snap).expect_err("eval must be disabled");
    assert!(
        matches!(eval_err, ScriptError::Compile(_)),
        "expected compile error for disabled eval, got {eval_err:?}"
    );
}
