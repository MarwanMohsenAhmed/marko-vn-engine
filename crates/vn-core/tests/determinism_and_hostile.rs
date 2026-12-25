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
