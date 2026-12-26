//! Sprint 3 tests for the `.mvn` prose DSL compiler.

use vn_tools::mvn::compile_mvn_to_story_json;

#[test]
fn mvn_prose_script_compiles_to_valid_story_json() {
    let script = r#"
# Opening scene
label vs_d1_open:
    scene bg_cafe_day
    play bgm bgm_corniche
    actor.hosny.name "story.open.greeting"
    menu "story.open.prompt":
        "story.open.opt_market" -> vs_d1_market
        "story.open.opt_stay" -> vs_d1_end

label vs_d1_market:
    scene bg_market_day
    set visited_market = true
    add served_cups += 1
    host grant_first_cup_bonus
    jump vs_d1_end

label vs_d1_end:
    end
"#;

    let out = compile_mvn_to_story_json(script).expect("compile .mvn");
    assert_eq!(out.label_count, 3);
    assert_eq!(out.node_count, 10);
    let parsed = vn_tools::json::parse_json_str("story.json", &out.story_json)
        .expect("output must be strict valid JSON");
    let obj = parsed.as_object().unwrap();
    assert!(obj.contains_key("labels"));
    assert!(obj.contains_key("nodes"));
    assert!(out.story_json.contains("\"bg_cafe_day\""));
    assert!(out.story_json.contains("\"story.open.opt_market\""));
}

#[test]
fn mvn_rejects_dangling_label_and_bad_menu() {
    assert!(compile_mvn_to_story_json("label orphan:").is_err());
    assert!(
        compile_mvn_to_story_json("label a:\n  menu \"q\":\n    \"opt_no_arrow\"\n  end").is_err()
    );
}

#[test]
fn mvn_rejects_reversed_nested_and_stray_label_parentheses() {
    let malformed = [
        "label foo)(bar:\n  end",
        "label )(:\n  end",
        "label foo):\n  end",
        "label foo((a)):\n  end",
        "label foo(a) trailing:\n  end",
        "label foo(a:\n  end",
    ];
    for script in malformed {
        assert!(
            compile_mvn_to_story_json(script).is_err(),
            "malformed .mvn header must error without panic: {script:?}"
        );
    }

    // Valid parameterized label still compiles cleanly.
    let ok = compile_mvn_to_story_json("label sub_serve(cup, sugar):\n  return\n")
        .expect("valid parameterized label");
    assert_eq!(ok.label_count, 1);
    assert!(ok.story_json.contains("\"cup\""));
    assert!(ok.story_json.contains("\"sugar\""));
}
