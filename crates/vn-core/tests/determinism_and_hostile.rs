//! Integration tests for determinism guarantees and hostile-input resilience.

use std::collections::HashMap;

use vn_core::{
    Clock, Error, Expr, FiniteF64, Id, Interner, LimitKind, ParseLimits, Rng, StateHasher, Value,
};

#[test]
fn determinism_rng_vectors_and_save_restore() {
    let mut a = Rng::from_seed(0xdead_beef_cafe_babe);
    let mut b = Rng::from_seed(0xdead_beef_cafe_babe);

    for _ in 0..50 {
        assert_eq!(a.next_u64(), b.next_u64());
    }

    let snapshot = a.state();
    let mut restored = Rng::from_state(snapshot).unwrap();
    for _ in 0..50 {
        assert_eq!(
            a.next_range(-100, 100).unwrap(),
            restored.next_range(-100, 100).unwrap()
        );
        assert_eq!(a.next_bool(), restored.next_bool());
        assert_eq!(
            a.chance_permille(333).unwrap(),
            restored.chance_permille(333).unwrap()
        );
    }
}

#[test]
fn determinism_interner_rebuild_identity() {
    let mut first = Interner::new();
    let tokens = [
        "gold",
        "rep",
        "day",
        "scene_intro",
        "flag_met_alice",
        "ratio",
    ];
    let ids_first: Vec<Id> = tokens.iter().map(|t| first.intern(t)).collect();

    let table: Vec<String> = first.entries().map(str::to_string).collect();
    let rebuilt = Interner::from_entries(&table).unwrap();

    for (name, expected_id) in tokens.iter().zip(ids_first.iter()) {
        assert_eq!(rebuilt.get(name), Some(*expected_id));
        assert_eq!(rebuilt.resolve(*expected_id), Some(*name));
    }

    // Parsing the same expression against original and rebuilt interners yields identical ASTs.
    let mut clone_a = first;
    let mut clone_b = rebuilt;
    let expr_a = Expr::parse("gold >= 500 && rep * ratio > 12.5", &mut clone_a).unwrap();
    let expr_b = Expr::parse("gold >= 500 && rep * ratio > 12.5", &mut clone_b).unwrap();
    assert_eq!(expr_a, expr_b);
}

#[test]
fn determinism_value_hash_stability_and_prefix_separation() {
    let values = [
        Value::Null,
        Value::Bool(false),
        Value::Bool(true),
        Value::Int(0),
        Value::Int(-1),
        Value::Int(i64::MAX),
        Value::float(0.0).unwrap(),
        Value::float(-0.0).unwrap(),
        Value::float(3.25).unwrap(),
        Value::Str(String::new()),
        Value::Str("cafeteria".to_string()),
    ];

    // Repeated hashing is identical.
    let pass1: Vec<u64> = values.iter().map(Value::state_hash).collect();
    let pass2: Vec<u64> = values.iter().map(Value::state_hash).collect();
    assert_eq!(pass1, pass2);

    // +0.0 and -0.0 hash identically.
    assert_eq!(
        Value::float(0.0).unwrap().state_hash(),
        Value::float(-0.0).unwrap().state_hash()
    );

    // Length-prefixed string hashing prevents ("ab", "c") == ("a", "bc") collisions.
    let mut h1 = StateHasher::new();
    h1.write_str("ab");
    h1.write_str("c");

    let mut h2 = StateHasher::new();
    h2.write_str("a");
    h2.write_str("bc");

    assert_ne!(h1.finish(), h2.finish());
}

#[test]
fn determinism_expression_eval_repeated_runs() {
    let mut interner = Interner::new();
    let expr = Expr::parse(
        "clamp(base_pay * morale_mult + bonus, 100, max_pay) >= min_wage && !is_bankrupt",
        &mut interner,
    )
    .unwrap();

    let mut vars = HashMap::new();
    vars.insert(interner.get("base_pay").unwrap(), Value::Int(1200));
    vars.insert(
        interner.get("morale_mult").unwrap(),
        Value::float(1.25).unwrap(),
    );
    vars.insert(interner.get("bonus").unwrap(), Value::Int(150));
    vars.insert(interner.get("max_pay").unwrap(), Value::Int(2000));
    vars.insert(interner.get("min_wage").unwrap(), Value::Int(1500));
    vars.insert(interner.get("is_bankrupt").unwrap(), Value::Bool(false));

    let expected = Value::Bool(true);
    for _ in 0..100 {
        assert_eq!(expr.eval(&vars), Ok(expected.clone()));
        assert_eq!(expr.eval_bool(&vars), Ok(true));
    }
}

#[test]
fn hostile_deeply_nested_parens_unary_and_calls() {
    let mut interner = Interner::new();

    // 500 nested parens -> LimitExceeded(NestingDepth), never stack overflow.
    let parens = format!("{}1{}", "(".repeat(500), ")".repeat(500));
    let err = Expr::parse(&parens, &mut interner).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            kind: LimitKind::NestingDepth,
            span: Some(_),
            ..
        }
    ));

    // 500 chained unary `!` -> LimitExceeded(NestingDepth).
    let bangs = format!("{}true", "!".repeat(500));
    let err = Expr::parse(&bangs, &mut interner).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            kind: LimitKind::NestingDepth,
            span: Some(_),
            ..
        }
    ));

    // 200 nested calls `abs(abs(...))` -> LimitExceeded(NestingDepth).
    let calls = format!("{}1{}", "abs(".repeat(200), ")".repeat(200));
    let err = Expr::parse(&calls, &mut interner).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            kind: LimitKind::NestingDepth,
            span: Some(_),
            ..
        }
    ));
}

#[test]
fn hostile_source_length_and_ast_node_limits() {
    let mut interner = Interner::new();

    // Exceeds default 16 KiB source limit.
    let huge_source = "1+".repeat(10_000) + "1";
    let err = Expr::parse(&huge_source, &mut interner).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            kind: LimitKind::SourceLength,
            span: Some(_),
            ..
        }
    ));

    // Fits source limit, exceeds default 1024 AST node limit.
    let many_terms = "1+".repeat(600) + "1";
    let err = Expr::parse(&many_terms, &mut interner).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            kind: LimitKind::AstNodes,
            span: Some(_),
            ..
        }
    ));

    // Long left-leaning chain within limits evaluates iteratively without stack issues.
    let ok_chain = "1+".repeat(400) + "1";
    let expr = Expr::parse(&ok_chain, &mut interner).unwrap();
    let empty: HashMap<Id, Value> = HashMap::new();
    assert_eq!(expr.eval(&empty), Ok(Value::Int(401)));

    // Custom tight limits work as expected.
    let tight = ParseLimits {
        max_source_len: 10,
        max_ast_nodes: 3,
        max_depth: 2,
    };
    assert!(matches!(
        Expr::parse_with_limits("1 + 2 + 3", &mut interner, tight),
        Err(Error::LimitExceeded {
            kind: LimitKind::AstNodes,
            ..
        })
    ));
}

#[test]
fn hostile_literals_strings_and_syntax_errors_carry_spans() {
    let mut interner = Interner::new();

    let parse_error_cases = [
        "",
        "   ",
        "99999999999999999999999999999",
        "9223372036854775808",
        "1e999999",
        "1e",
        "123abc",
        "\"unterminated",
        "\"line\nbreak\"",
        "\"bad \\q escape\"",
        "\"trailing backslash\\",
        "x = 5",
        "a & b",
        "a | b",
        "evil(1)",
        "abs()",
        "abs(1, 2)",
        "min(1)",
        "clamp(1, 2)",
        "(1 + 2",
        "1 + 2)",
        "1 + @",
        "@",
        "@123",
        "@ market",
        "@@market",
        "count_true()",
    ];

    for src in parse_error_cases {
        let err = Expr::parse(src, &mut interner).unwrap_err();
        match err {
            Error::Parse { span, message } => {
                assert!(span.start <= span.end, "invalid span for {src:?}: {span}");
                assert!(
                    span.end <= src.len(),
                    "span out of bounds for {src:?}: {span}"
                );
                assert!(!message.is_empty());
            }
            other => panic!("expected Error::Parse for {src:?}, got {other:?}"),
        }
    }
}

#[test]
fn hostile_runtime_errors_never_panic() {
    let mut interner = Interner::new();
    let empty: HashMap<Id, Value> = HashMap::new();

    // Unknown variable never silently becomes Null.
    let expr = Expr::parse("missing_flag == null", &mut interner).unwrap();
    assert!(matches!(
        expr.eval(&empty),
        Err(Error::UnknownVariable { .. })
    ));

    // Non-finite float creation fails cleanly.
    assert_eq!(FiniteF64::new(f64::NAN), Err(Error::NonFiniteFloat));
    assert_eq!(Value::float(f64::INFINITY), Err(Error::NonFiniteFloat));

    // Clock overflow fails cleanly.
    let mut clock = Clock::from_total_minutes(u64::MAX);
    assert_eq!(clock.advance(1), Err(Error::IntegerOverflow));
}

#[test]
fn hostile_phase1_value_id_and_symbol_and_count_true() {
    // 1. Value::id rejects Id::INVALID.
    assert!(matches!(
        Value::id(Id::INVALID),
        Err(Error::InvalidArgument { .. })
    ));

    // 2. Value::Id vs Value::Int: strict PartialEq false, expr_eq TypeMismatch, distinct hash.
    let id1 = Id::from_raw(1).unwrap();
    let v_id = Value::id(id1).unwrap();
    let v_int = Value::Int(1);
    assert_eq!(v_id.type_name(), "Id");
    assert_ne!(v_id, v_int);
    assert_ne!(v_id.state_hash(), v_int.state_hash());
    assert!(matches!(
        v_id.expr_eq(&v_int),
        Err(Error::TypeMismatch {
            expected: "Id",
            found: "Int",
            ..
        })
    ));
    assert!(matches!(
        v_int.expr_eq(&v_id),
        Err(Error::TypeMismatch {
            expected: "Int",
            found: "Id",
            ..
        })
    ));

    // 3. SymbolLit determinism across rebuilt interners and CountTrue strict typing.
    let mut i1 = Interner::new();
    let e1 = Expr::parse(
        "count_true(loc == @market, loc != @harbor, flag_a) >= 2",
        &mut i1,
    )
    .unwrap();
    let saved: Vec<String> = i1.entries().map(str::to_string).collect();
    let mut i2 = Interner::from_entries(&saved).unwrap();
    let e2 = Expr::parse(
        "count_true(loc == @market, loc != @harbor, flag_a) >= 2",
        &mut i2,
    )
    .unwrap();
    assert_eq!(e1, e2);

    let mut vars = HashMap::new();
    vars.insert(
        i1.get("loc").unwrap(),
        Value::id(i1.get("market").unwrap()).unwrap(),
    );
    vars.insert(i1.get("flag_a").unwrap(), Value::Bool(false));
    assert_eq!(e1.eval_bool(&vars), Ok(true));

    // Non-bool argument in count_true rejects cleanly with TypeMismatch.
    let bad_ct = Expr::parse("count_true(true, @market)", &mut i1).unwrap();
    assert!(matches!(
        bad_ct.eval(&vars),
        Err(Error::TypeMismatch {
            expected: "Bool",
            found: "Id",
            ..
        })
    ));

    // CountTrue respects AST node limits.
    let many_args = format!("count_true({})", vec!["true"; 1100].join(","));
    assert!(matches!(
        Expr::parse(&many_args, &mut i1),
        Err(Error::LimitExceeded {
            kind: LimitKind::AstNodes,
            ..
        })
    ));
}

#[test]
fn hostile_invalid_id_rejected_by_expr_eq_and_eval_var() {
    let invalid = Value::Id(Id::INVALID);
    let valid = Value::id(Id::from_raw(1).unwrap()).unwrap();

    // Value::expr_eq must reject Value::Id(Id::INVALID) even against Null (both sides).
    assert!(matches!(
        invalid.expr_eq(&Value::Null),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        Value::Null.expr_eq(&invalid),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        invalid.expr_eq(&invalid),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        invalid.expr_eq(&valid),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        valid.expr_eq(&invalid),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        invalid.expr_eq(&Value::Int(1)),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        Value::Int(1).expr_eq(&invalid),
        Err(Error::InvalidArgument { .. })
    ));

    // Expr::eval must reject a VarLookup returning Value::Id(Id::INVALID).
    let mut interner = Interner::new();
    let loc_var = interner.intern("loc");
    let mut vars = HashMap::new();
    vars.insert(loc_var, Value::Id(Id::INVALID));

    for src in [
        "loc",
        "loc == null",
        "null == loc",
        "loc != null",
        "loc == @market",
        "loc != @market",
    ] {
        let expr = Expr::parse(src, &mut interner).unwrap();
        assert!(
            matches!(expr.eval(&vars), Err(Error::InvalidArgument { .. })),
            "expected InvalidArgument when evaluating {src:?} with Value::Id(Id::INVALID)"
        );
    }

    let cond = Expr::parse("loc == null", &mut interner).unwrap();
    assert!(matches!(
        cond.eval_bool(&vars),
        Err(Error::InvalidArgument { .. })
    ));
}
