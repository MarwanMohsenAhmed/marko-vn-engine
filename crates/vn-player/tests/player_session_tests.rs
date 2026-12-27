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

fn create_bilingual_project(label: &str) -> PathBuf {
    let dir = temp_dir(label);
    std::fs::create_dir_all(dir.join("i18n")).expect("mkdir i18n");
    std::fs::create_dir_all(dir.join("assets")).expect("mkdir assets");

    std::fs::write(
        dir.join("project.json"),
        r#"{
  "format_version": 1,
  "game_id": "bilingual_rtl_test",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "vars": { "score": 0 },
  "locales": ["ar", "en"],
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
      "speaker": "actor.host",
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
      "speaker": "actor.host",
      "text": "story.res_a"
    },
    {
      "id": "n_b",
      "kind": "say",
      "speaker": "actor.host",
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
  "game.title": "Bilingual Test",
  "actor.host": "Hosny",
  "story.open": "Welcome to the cafe.",
  "story.prompt": "Choose a drink:",
  "story.opt_a": "Turkish Coffee",
  "story.opt_b": "Mint Tea",
  "story.res_a": "One coffee coming up.",
  "story.res_b": "One mint tea coming up."
}
"#,
    )
    .expect("write en.json");

    // Arabic strings written via JSON \uXXXX escapes (zero raw Arabic literals in .rs).
    std::fs::write(
        dir.join("i18n/ar.json"),
        r#"{
  "game.title": "\u0627\u062e\u062a\u0628\u0627\u0631",
  "actor.host": "\u062d\u0633\u0646\u064a",
  "story.open": "\u0623\u0647\u0644\u0627 \u0641\u064a \u0627\u0644\u0645\u0642\u0647\u0649.",
  "story.prompt": "\u0627\u062e\u062a\u0631 \u0645\u0634\u0631\u0648\u0628\u0627:",
  "story.opt_a": "\u0642\u0647\u0648\u0629 \u062a\u0631\u0643\u064a",
  "story.opt_b": "\u0634\u0627\u064a \u0628\u0627\u0644\u0646\u0639\u0646\u0627\u0639",
  "story.res_a": "\u0642\u0647\u0648\u0629 \u0639\u0644\u0649 \u0627\u0644\u0646\u0627\u0631.",
  "story.res_b": "\u0634\u0627\u064a \u0628\u0627\u0644\u0646\u0639\u0646\u0627\u0639 \u062d\u0627\u0644\u0627."
}
"#,
    )
    .expect("write ar.json");

    std::fs::write(dir.join("assets/assets.json"), "{ \"assets\": [] }\n")
        .expect("write assets.json");
    dir
}

#[test]
fn phase_d_rtl_mirrors_name_box_dialogue_choices_and_backlog_while_ltr_unchanged() {
    let proj = create_bilingual_project("rtl-mirror");
    let mut session = PlaySession::open_project(&proj, Some("en"), 1).expect("open bilingual");

    // 1. Say frame: name box mirrors from left (LTR) to right (RTL).
    let (_bg_ltr, cmds_ltr) = session.render_draw_list(1280.0, 720.0);
    let spk_ltr = cmds_ltr
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text {
                text,
                rect,
                direction,
                ..
            } if text == "Hosny" => Some((*rect, *direction)),
            _ => None,
        })
        .expect("LTR speaker text");
    assert_eq!(spk_ltr.1, vn_ui::Direction::Ltr);
    assert!(
        spk_ltr.0.x < 100.0,
        "LTR name box must sit on left edge, got {:?}",
        spk_ltr.0
    );

    session.set_locale("ar");
    let (_bg_rtl, cmds_rtl) = session.render_draw_list(1280.0, 720.0);
    let spk_rtl = cmds_rtl
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text {
                text,
                rect,
                direction,
                ..
            } if text == "\u{062d}\u{0633}\u{0646}\u{064a}" => Some((*rect, *direction)),
            _ => None,
        })
        .expect("RTL speaker text");
    assert_eq!(spk_rtl.1, vn_ui::Direction::Rtl);
    assert!(
        spk_rtl.0.right() > 1180.0,
        "RTL name box must mirror to right edge, got {:?}",
        spk_rtl.0
    );

    // 2. Advance to Menu frame: choices carry RTL direction in Arabic, LTR in English.
    session.continue_step().expect("step to menu");
    let (_, menu_rtl) = session.render_draw_list(1280.0, 720.0);
    assert!(menu_rtl.iter().any(|c| matches!(
        c,
        vn_ui::DrawCmd::Text {
            direction: vn_ui::Direction::Rtl,
            ..
        }
    )));

    // 3. Backlog overlay: header title & close button mirror cleanly in RTL vs LTR.
    session.set_locale("en");
    let (_, bl_ltr) = session.render_backlog_draw_list_scaled(1280.0, 720.0, 1.0, 0.0, None);
    let bl_title_ltr = bl_ltr
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text { text, rect, .. } if text == "Backlog" => Some(*rect),
            _ => None,
        })
        .expect("LTR backlog title");
    let bl_close_ltr = bl_ltr
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text { text, rect, .. } if text == "Close" => Some(*rect),
            _ => None,
        })
        .expect("LTR backlog close");
    assert!(bl_title_ltr.x < bl_close_ltr.x, "LTR title left of Close");

    session.set_locale("ar");
    let (_, bl_rtl) = session.render_backlog_draw_list_scaled(1280.0, 720.0, 1.0, 0.0, None);
    let bl_title_rtl = bl_rtl
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text { text, rect, .. } if text == "Backlog" => Some(*rect),
            _ => None,
        })
        .expect("RTL backlog title");
    let bl_close_rtl = bl_rtl
        .iter()
        .find_map(|c| match c {
            vn_ui::DrawCmd::Text { text, rect, .. } if text == "Close" => Some(*rect),
            _ => None,
        })
        .expect("RTL backlog close");
    assert!(
        bl_title_rtl.x > bl_close_rtl.x,
        "RTL title must mirror right of Close"
    );

    let _ = std::fs::remove_dir_all(&proj);
}

#[test]
fn phase_d_dpi_scale_consistency_editor_preview_vs_player_canonical_path() {
    let proj = create_bilingual_project("dpi-scale");
    let mut session = PlaySession::open_project(&proj, Some("ar"), 1).expect("open bilingual");

    // Editor preview (960x540 @ 0.75), standard player (1280x720 @ 1.0), HiDPI player (2560x1440 @ 2.0).
    let (_, cmds_preview) =
        session.render_draw_list_scaled(960.0, 540.0, 0.75, &vn_ui::UiState::default(), None);
    let (_, cmds_1x) =
        session.render_draw_list_scaled(1280.0, 720.0, 1.0, &vn_ui::UiState::default(), None);
    let (_, cmds_2x) =
        session.render_draw_list_scaled(2560.0, 1440.0, 2.0, &vn_ui::UiState::default(), None);

    assert_eq!(cmds_preview.len(), cmds_1x.len());
    assert_eq!(cmds_1x.len(), cmds_2x.len());

    // Every Text command must have identical normalized logical geometry and font size.
    for ((cp, c1), c2) in cmds_preview.iter().zip(&cmds_1x).zip(&cmds_2x) {
        if let (
            vn_ui::DrawCmd::Text {
                rect: rp, size: sp, ..
            },
            vn_ui::DrawCmd::Text {
                rect: r1, size: s1, ..
            },
            vn_ui::DrawCmd::Text {
                rect: r2, size: s2, ..
            },
        ) = (cp, c1, c2)
        {
            assert!((rp.x / 0.75 - r1.x).abs() < 0.05);
            assert!((rp.w / 0.75 - r1.w).abs() < 0.05);
            assert!((sp / 0.75 - s1).abs() < 0.05);
            assert!((r2.x / 2.0 - r1.x).abs() < 0.05);
            assert!((r2.w / 2.0 - r1.w).abs() < 0.05);
            assert!((s2 / 2.0 - s1).abs() < 0.05);
        }
    }

    // Menu hit-testing at 2.0x HiDPI matches 1.0x logical coordinates.
    session.continue_step().expect("advance to menu");
    let mut matched = 0usize;
    for y in (0..720).step_by(8) {
        let hit_1x = session.hit_test_menu_choice_scaled(640.0, y as f32, 1280.0, 720.0, 1.0);
        let hit_2x =
            session.hit_test_menu_choice_scaled(1280.0, (y * 2) as f32, 2560.0, 1440.0, 2.0);
        assert_eq!(hit_1x, hit_2x, "scaled hit test mismatch at y={y}");
        if hit_1x.is_some() {
            matched += 1;
        }
    }
    assert!(matched > 0, "expected menu hits across scaled viewports");

    let _ = std::fs::remove_dir_all(&proj);
}

#[test]
fn typewriter_reveal_progresses_by_clusters_advance_completes_and_full_equals_original() {
    let proj = create_bilingual_project("typewriter_reveal");
    let mut session = PlaySession::open_project(&proj, Some("ar"), 1).expect("open bilingual");
    let hash_before = session.engine().state_hash();

    // Configure deterministic speed: 10 clusters/sec.
    session.set_typewriter_speed(10.0);
    let total = session.reveal_total_clusters();
    assert!(
        total >= 4,
        "expected Arabic Say line with >= 4 clusters, got {total}"
    );
    assert!(!session.is_reveal_complete());
    assert_eq!(session.current_reveal_clusters(), Some(0));

    let dialogue_cmd = |s: &PlaySession| -> (String, Option<usize>) {
        let (_bg, cmds) = s.render_draw_list(1280.0, 720.0);
        // Dialogue label is the last Text command on a Say frame (after speaker label).
        cmds.into_iter()
            .filter_map(|c| match c {
                vn_ui::DrawCmd::Text {
                    text,
                    reveal_clusters,
                    ..
                } => Some((text, reveal_clusters)),
                _ => None,
            })
            .next_back()
            .expect("dialogue DrawCmd::Text")
    };

    // At t=0, full text is preserved for shaping while reveal_clusters == Some(0).
    let (full_text, rev0) = dialogue_cmd(&session);
    assert_eq!(rev0, Some(0));
    assert!(!full_text.is_empty());

    // Advance 0.2s -> 2 clusters revealed.
    assert!(session.tick_typewriter(0.2));
    let (text2, rev2) = dialogue_cmd(&session);
    assert_eq!(
        text2, full_text,
        "typewriter must never slice raw text before shaping"
    );
    assert_eq!(rev2, Some(2));

    // Advance another 0.2s -> 4 clusters revealed.
    assert!(session.tick_typewriter(0.2));
    let (_text4, rev4) = dialogue_cmd(&session);
    assert_eq!(rev4, Some(4.min(total)).filter(|&n| n < total));

    // First click/advance completes the current Say line without stepping to Menu.
    let stepped_first = session.advance_or_complete().expect("complete line");
    assert!(
        !stepped_first,
        "first advance must complete reveal before stepping"
    );
    assert!(session.is_reveal_complete());
    assert_eq!(
        session.engine().current_frame().map(|f| f.kind),
        Some(vn_story::FrameKind::Say)
    );
    let full_after_complete = session.render_draw_list(1280.0, 720.0);

    // Compare against an instant-reveal session (speed = 0.0): must be identical.
    let mut instant = PlaySession::open_project(&proj, Some("ar"), 1).expect("open instant");
    instant.set_typewriter_speed(0.0);
    assert!(instant.is_reveal_complete());
    let instant_draw = instant.render_draw_list(1280.0, 720.0);
    assert_eq!(
        full_after_complete, instant_draw,
        "fully revealed draw list must equal original instant draw list"
    );

    // Presentation-only typewriter state must never alter deterministic GameState hash.
    assert_eq!(session.engine().state_hash(), hash_before);

    // Second click/advance steps to the next frame (Menu).
    let stepped_second = session.advance_or_complete().expect("step to menu");
    assert!(
        stepped_second,
        "second advance after full reveal must step story"
    );
    assert_eq!(
        session.engine().current_frame().map(|f| f.kind),
        Some(vn_story::FrameKind::Menu)
    );

    let _ = std::fs::remove_dir_all(&proj);
}
