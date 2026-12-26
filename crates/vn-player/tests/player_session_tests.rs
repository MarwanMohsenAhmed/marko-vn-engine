//! Unit and integration tests for `vn-player` canonical playback, menu hit-testing,
//! bundle booting, and deterministic Rhai host execution.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use vn_player::PlaySession;

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vn-player-test-{label}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Writes a self-contained minimal valid VN project (no external binary assets required).
fn create_mini_project(label: &str) -> PathBuf {
    let dir = temp_dir(label);
    std::fs::create_dir_all(dir.join("i18n")).expect("mkdir i18n");
    std::fs::create_dir_all(dir.join("assets")).expect("mkdir assets");

    std::fs::write(
        dir.join("project.json"),
        r#"{
  "format_version": 1,
  "game_id": "mini_player_test",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "vars": { "player_name": "Tester", "score": 0 },
  "locales": ["en"],
  "default_locale": "en",
  "asset_root": "assets"
}
"#,
    )
    .expect("write project.json");

    std::fs::write(
        dir.join("story.json"),
        r#"{
  "labels": {
    "start": "n_open",
    "opt_a": "n_a",
    "opt_b": "n_b"
  },
  "nodes": [
    {
      "id": "n_open",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.open"
    },
    {
      "id": "n_menu",
      "kind": "menu",
      "text": "story.prompt",
      "options": [
        { "label_key": "story.opt_a", "target": "opt_a" },
        { "label_key": "story.opt_b", "target": "opt_b" }
      ]
    },
    {
      "id": "n_a",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.res_a"
    },
    {
      "id": "n_b",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.res_b"
    },
    {
      "id": "n_end",
      "kind": "end"
    }
  ]
}
"#,
    )
    .expect("write story.json");

    std::fs::write(
        dir.join("i18n/en.json"),
        r#"{
  "game.title": "Mini Player Test",
  "actor.narrator": "Narrator",
  "story.open": "Opening line.",
  "story.prompt": "Pick one:",
  "story.opt_a": "First Option",
  "story.opt_b": "Second Option",
  "story.res_a": "Picked A.",
  "story.res_b": "Picked B."
}
"#,
    )
    .expect("write i18n/en.json");

    std::fs::write(dir.join("assets/assets.json"), "{ \"assets\": [] }\n")
        .expect("write assets.json");

    dir
}

#[test]
fn menu_hit_testing_selects_distinct_options_instead_of_hardcoded_zero() {
    let proj = create_mini_project("menu-hit");
    let mut session = PlaySession::open_project(&proj, Some("en"), 1).expect("open mini project");

    // Step forward until we reach the Menu frame with 2 options.
    let mut reached_menu = false;
    for _ in 0..8 {
        if session.menu_option_count() >= 2 {
            reached_menu = true;
            break;
        }
        session.continue_step().expect("advance to menu");
    }
    assert!(
        reached_menu,
        "mini project must reach a menu with 2 options"
    );

    let (w, h) = (1280.0_f32, 720.0_f32);
    let (_bg, cmds) = session.render_draw_list(w, h);
    assert!(!cmds.is_empty());

    // Scan vertical centers across the viewport to prove distinct option indices are hit-testable.
    let mut hit_indices = std::collections::BTreeSet::new();
    let cx = w * 0.5;
    for y_step in (0..720).step_by(4) {
        if let Some(idx) = session.hit_test_menu_choice(cx, y_step as f32, w, h) {
            hit_indices.insert(idx);
        }
    }
    assert!(
        hit_indices.contains(&0) && hit_indices.contains(&1),
        "expected hit-testing to distinguish choice 0 and choice 1, got {hit_indices:?}"
    );
    assert_eq!(
        session.hit_test_menu_choice(2.0, 2.0, w, h),
        None,
        "top-left corner outside menu buttons must not hit a choice"
    );

    // Choosing option 1 must succeed and advance out of the menu.
    session.choose(1).expect("choose option 1");
    assert_eq!(session.menu_option_count(), 0);

    let _ = std::fs::remove_dir_all(&proj);
}

#[test]
fn canonical_rhai_eval_dry_run_vs_apply_is_transactional() {
    let proj = create_mini_project("rhai");
    let mut session = PlaySession::open_project(&proj, Some("en"), 1).expect("open mini project");
    let hash_before = session.engine().state_hash();

    let dry = session
        .eval_rhai("set_var(\"score\", 42); add_var(\"score\", 8); 50", false)
        .expect("dry-run eval");
    assert_eq!(dry.mutations.len(), 2);
    assert_eq!(
        session.engine().state_hash(),
        hash_before,
        "dry-run must not mutate live GameState"
    );

    let applied = session
        .eval_rhai("set_var(\"score\", 7); add_var(\"score\", 3); 10", true)
        .expect("apply eval");
    assert_eq!(applied.mutations.len(), 2);
    assert_ne!(session.engine().state_hash(), hash_before);

    let _ = std::fs::remove_dir_all(&proj);
}

#[test]
fn open_project_or_bundle_rejects_empty_directory_honestly() {
    let empty = temp_dir("empty");
    match PlaySession::open_project_or_bundle(&empty, Some("en"), 1) {
        Err(err) => assert!(!err.to_string().is_empty()),
        Ok(_) => panic!("empty dir must fail cleanly"),
    }
    let _ = std::fs::remove_dir_all(&empty);
}
