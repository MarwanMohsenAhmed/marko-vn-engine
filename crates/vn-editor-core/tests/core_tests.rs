//! Integration tests for `vn-editor-core` against `examples/last-night-cafe-slice`.

use std::path::PathBuf;

use vn_editor_core::{EditorCommand, I18nDoc, I18nFilter, I18nRowStatus, PlaySession, Workspace};
use vn_i18n::Direction;

fn slice_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("last-night-cafe-slice")
}

#[test]
fn opens_slice_supports_multilingual_locales_and_undo_redo() {
    let mut ws = Workspace::open(slice_dir()).expect("open slice");
    assert_eq!(ws.summary().game_id, "last_night_cafe_slice");
    assert_eq!(ws.diagnostics().error_count(), 0);
    assert!(ws.i18n().locales().contains(&"ar".to_string()));
    assert!(ws.i18n().locales().contains(&"en".to_string()));

    // Add French and Simplified Chinese dynamically (beyond AR/EN).
    assert!(ws.add_locale("fr").expect("add fr"));
    assert!(ws.add_locale("zh-Hans").expect("add zh-Hans"));
    assert_eq!(I18nDoc::direction_for("ar"), Direction::Rtl);
    assert_eq!(I18nDoc::direction_for("fr"), Direction::Ltr);
    assert_eq!(I18nDoc::direction_for("zh-Hans"), Direction::Ltr);

    // Reject path-traversal locale codes.
    assert!(ws.add_locale("../evil").is_err());

    // Edit French cell and verify undo/redo symmetry.
    let key = ws.i18n().keys()[0].clone();
    ws.execute(EditorCommand::EditI18nCell {
        key: key.clone(),
        locale: "fr".to_string(),
        before: None,
        after: Some("Bonjour {player}".to_string()),
    })
    .unwrap();
    assert_eq!(ws.i18n().get(&key, "fr"), Some("Bonjour {player}"));

    ws.undo().unwrap();
    assert_eq!(ws.i18n().get(&key, "fr"), None);
    ws.redo().unwrap();
    assert_eq!(ws.i18n().get(&key, "fr"), Some("Bonjour {player}"));

    // Missing filter finds keys lacking zh-Hans translations.
    let missing = ws.i18n().filtered_rows(&I18nFilter {
        only_missing: true,
        ..I18nFilter::default()
    });
    assert!(!missing.is_empty());
    assert!(missing.iter().all(|r| r.status == I18nRowStatus::Missing));
}

#[test]
fn play_session_runs_and_switches_locales_with_draw_list() {
    let ws = Workspace::open(slice_dir()).expect("open slice");
    let compiled = ws.compile().expect("compile slice");
    let mut session =
        PlaySession::from_compiled(&compiled, ws.i18n().to_localizer(), "ar", 1).expect("boot");

    assert_eq!(session.direction(), Direction::Rtl);
    let (_bg_ar, cmds_ar) = session.render_draw_list(1280.0, 720.0);
    assert!(!cmds_ar.is_empty());

    // Opening Say frame must resolve speaker key and interpolate `{player}` (no raw placeholders).
    let texts: Vec<&str> = cmds_ar
        .iter()
        .filter_map(|c| match c {
            vn_ui::DrawCmd::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        !texts.iter().any(|t| t.contains("actor.hosny.name")),
        "speaker key must be localized, got {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("Nadia")) && !texts.iter().any(|t| t.contains("{player}")),
        "dialogue placeholder {{player}} must be interpolated, got {texts:?}"
    );

    // Sprint 1: Register real WebP/OGG assets and verify live scene background + speaker doll.
    session.register_project_assets(&slice_dir());
    assert_eq!(
        session.active_background_asset().as_deref(),
        Some("bg_cafe_day")
    );
    assert_eq!(
        session.active_speaker_asset().as_deref(),
        Some("hosny_neutral")
    );
    assert_eq!(session.active_image_assets().len(), 2);
    let (_bg_img, cmds_with_art) = session.render_draw_list(1280.0, 720.0);
    let image_count = cmds_with_art
        .iter()
        .filter(|c| matches!(c, vn_ui::DrawCmd::Image { .. }))
        .count();
    assert_eq!(image_count, 2, "expected BG + speaker doll DrawCmd::Image");

    // Switching to French updates direction to LTR without resetting GameState.
    let hash_before = session.engine().state_hash();
    session.set_locale("fr");
    assert_eq!(session.direction(), Direction::Ltr);
    assert_eq!(session.engine().state_hash(), hash_before);
    let (_bg_fr, cmds_fr) = session.render_draw_list(1280.0, 720.0);
    assert!(!cmds_fr.is_empty());

    // Stepping and rollback work cleanly.
    let _ = session.continue_step().expect("continue");
    assert!(session.engine().can_undo());
    let _ = session.undo().expect("undo");
    session.rollback_barrier();
    assert!(!session.engine().can_undo());
}

#[test]
fn graph_doc_loads_slice_story_and_virtual_fs_overlay_validates() {
    let mut ws = Workspace::open(slice_dir()).expect("open slice");
    let graph = ws.graph();
    assert!(
        graph.nodes.len() >= 15,
        "expected full slice story nodes, got {}",
        graph.nodes.len()
    );
    assert!(!graph.edges.is_empty(), "expected directed story edges");
    assert!(
        graph.warnings.is_empty(),
        "unexpected graph warnings: {:?}",
        graph.warnings
    );

    // Deterministic layout export JSON contains node positions.
    let layout_json = graph.export_layout_json();
    assert!(layout_json.contains("n_open_say"));

    // Interactive graph CRUD + deterministic graph.json serialization.
    let mut editable = ws.graph().clone();
    let new_id = editable.add_node(vn_editor_core::GraphNode {
        id: "n_added".to_string(),
        kind: "say".to_string(),
        primary: "story.new".to_string(),
        secondary: String::new(),
        text_key: Some("story.new".to_string()),
        option_keys: Vec::new(),
        x: 100.0,
        y: 200.0,
        comment: "draft node".to_string(),
        raw_fields: std::collections::BTreeMap::new(),
    });
    assert_eq!(new_id, "n_added");
    editable.connect_edge(
        "n_added",
        vn_editor_core::GraphPort::Next,
        "n_end",
        String::new(),
    );
    let graph_json = editable.to_graph_json();
    assert!(vn_tools::json::parse_json_str("graph.json", &graph_json).is_ok());
    assert!(editable.delete_node("n_added"));
    assert!(editable.warnings.is_empty());

    // Phase 3 content_hash parity: story.json -> GraphDoc -> graph.json -> compile_project_overlay
    // must produce the exact same `vn-story::Program::content_hash()`.
    let root = slice_dir();
    let story_compiled = vn_tools::compile_project(&root).expect("baseline story.json compiles");
    let baseline_hash = story_compiled.program.content_hash();

    let exported_graph_json = ws.graph().to_graph_json();
    let project_json = ws
        .text_buffers()
        .get("project.json")
        .cloned()
        .expect("project.json loaded")
        .replace(
            "\"story_file\": \"story.json\"",
            "\"graph_file\": \"graph.json\"",
        );
    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("project.json".to_string(), project_json.into_bytes());
    overrides.insert("graph.json".to_string(), exported_graph_json.into_bytes());
    let graph_compiled = vn_tools::compile_project_overlay(&root, &overrides)
        .expect("exported graph.json compiles cleanly");
    assert_eq!(
        graph_compiled.program.content_hash(),
        baseline_hash,
        "story.json -> graph.json round-trip must preserve Program::content_hash()"
    );

    // VirtualFs overlay detects an unsaved broken JSON edit without writing to disk.
    let orig = ws
        .text_buffers()
        .get("project.json")
        .cloned()
        .expect("project.json loaded");
    ws.execute(EditorCommand::EditTextBuffer {
        rel_path: "project.json".to_string(),
        before: orig,
        after: "{ broken json".to_string(),
    })
    .unwrap();
    let diags = ws.revalidate();
    assert!(
        diags.has_errors(),
        "overlay validation must report broken in-memory project.json"
    );
}

#[test]
fn rhai_host_executes_deterministically_and_rolls_back_on_error() {
    use std::collections::BTreeMap;
    use vn_core::{Expr, Interner};
    use vn_runtime::{ContentBundle, Engine, EngineCommand, EngineConfig, HostRegistry};
    use vn_story::{Instruction, Node, Program};

    let run_once = |seed: u64, code: &str| -> (u64, Result<(u64, u64, u64), String>) {
        let mut interner = Interner::new();
        let entry = interner.intern("start");
        let n_init_score = interner.intern("init_score");
        let n_init_roll = interner.intern("init_roll");
        let n_say_before = interner.intern("before");
        let n_rhai = interner.intern("run_script");
        let n_say_after = interner.intern("after");
        let n_end = interner.intern("end");
        let v_score = interner.intern("score");
        let v_roll = interner.intern("roll");
        let t_hi = interner.intern("hi");
        let t_done = interner.intern("done");
        let effect = interner.intern(vn_editor_core::STD_RUN_RHAI);
        let k_script = interner.intern("script");

        let mut scripts = BTreeMap::new();
        scripts.insert("bonus".to_string(), code.to_string());
        let mut hosts = HostRegistry::new();
        vn_editor_core::register_rhai_host(&mut hosts, &mut interner, scripts)
            .expect("register rhai host");

        let e_bonus = Expr::parse("\"bonus\"", &mut interner).expect("bonus expr");
        let e_ten = Expr::parse("10", &mut interner).expect("10 expr");
        let e_zero = Expr::parse("0", &mut interner).expect("0 expr");
        let mut args = BTreeMap::new();
        args.insert(k_script, e_bonus);

        let program = Program::new(
            entry,
            vec![
                Node::new(
                    n_init_score,
                    Instruction::Set {
                        name: v_score,
                        expr: e_ten,
                    },
                ),
                Node::new(
                    n_init_roll,
                    Instruction::Set {
                        name: v_roll,
                        expr: e_zero,
                    },
                ),
                Node::new(
                    n_say_before,
                    Instruction::Say {
                        speaker: None,
                        face: None,
                        voice: None,
                        text: t_hi,
                        args: BTreeMap::new(),
                    },
                ),
                Node::new(n_rhai, Instruction::Host { effect, args }),
                Node::new(
                    n_say_after,
                    Instruction::Say {
                        speaker: None,
                        face: None,
                        voice: None,
                        text: t_done,
                        args: BTreeMap::new(),
                    },
                ),
                Node::new(n_end, Instruction::End),
            ],
            Vec::new(),
        )
        .expect("build program");

        let bundle = ContentBundle::builder(program, interner)
            .host_registry(hosts)
            .build();

        let mut engine = Engine::new(bundle, EngineConfig::default(), seed).expect("engine init");
        engine.step(EngineCommand::Continue).expect("step to say1");
        let pre_hash = engine.state_hash();

        match engine.step(EngineCommand::Continue) {
            Ok(_) => {
                let post_hash = engine.state_hash();
                engine.step(EngineCommand::Undo).expect("undo");
                let undo_hash = engine.state_hash();
                engine.step(EngineCommand::Redo).expect("redo");
                let redo_hash = engine.state_hash();
                (pre_hash, Ok((post_hash, undo_hash, redo_hash)))
            }
            Err(e) => {
                let after_err_hash = engine.state_hash();
                assert_eq!(
                    after_err_hash, pre_hash,
                    "failed Rhai node must leave GameState completely unchanged"
                );
                (pre_hash, Err(e.to_string()))
            }
        }
    };

    let good_script = r#"
        let r = rng_range(1, 6);
        set_var("roll", r);
        add_var("score", r * 10);
        r
    "#;
    let (pre1, res1) = run_once(1337, good_script);
    let (pre2, res2) = run_once(1337, good_script);
    let (post1, undo1, redo1) = res1.expect("good script succeeds");
    let (post2, undo2, redo2) = res2.expect("good script succeeds");
    assert_eq!(post1, post2, "same seed must produce identical state_hash");
    assert_eq!(undo1, pre1, "undo must restore exact pre-script state_hash");
    assert_eq!(undo2, pre2);
    assert_eq!(redo1, post1, "redo must reproduce exact post-script hash");
    assert_eq!(redo2, post2);
    assert_ne!(post1, pre1, "script should have mutated state");

    // Hostile infinite loop must fail cleanly with zero partial mutation.
    let (_pre, err) = run_once(1337, r#"add_var("score", 999); loop {}"#);
    assert!(err.is_err(), "infinite loop must trigger op limit");
}

#[test]
fn play_session_eval_rhai_is_transactional() {
    let ws = Workspace::open(slice_dir()).expect("open slice");
    let compiled = ws.compile().expect("compile slice");
    let mut session = PlaySession::from_compiled(&compiled, ws.i18n().to_localizer(), "en", 42)
        .expect("boot play session");

    let initial_hash = session.engine().state_hash();
    // Missing target variable must fail atomically without touching `egp_bal`.
    let err = session.eval_rhai(
        r#"add_currency("egp", 50); set_var("nonexistent_var", 1);"#,
        true,
    );
    assert!(err.is_err());
    assert_eq!(session.engine().state_hash(), initial_hash);

    // Valid script mutates `served_cups` and `egp_bal` atomically.
    let ok = session
        .eval_rhai(
            r#"add_currency("egp", 25); add_var("served_cups", 2);"#,
            true,
        )
        .expect("valid script commits");
    assert_eq!(ok.mutations.len(), 2);
    assert_ne!(session.engine().state_hash(), initial_hash);
}

#[test]
fn ui_doc_roundtrip_rtl_mirror_and_tree_ops() {
    use vn_editor_core::{UiDoc, WIDGET_KINDS};
    use vn_ui::Direction;

    let mut doc = UiDoc::default_dialogue_screen();
    let new_btn = doc.add_child("header_row", "button");
    assert!(doc.find(&new_btn).is_some());
    assert!(doc.move_sibling(&new_btn, -1));
    assert!(doc.reparent_node(&new_btn, "dialogue_panel"));
    // Cycle guard: refusing to reparent container into itself.
    assert!(!doc.reparent_node("dialogue_panel", &new_btn));
    assert!(doc.remove_node(&new_btn));
    assert!(doc.find(&new_btn).is_none());

    // Round-trip JSON preserves structure & all widget kinds are known.
    let raw = doc.to_json();
    let parsed = UiDoc::from_json("dialogue.json", &raw).expect("parse exported ui json");
    assert_eq!(parsed.root.kind, "container");
    assert!(WIDGET_KINDS.contains(&parsed.root.kind.as_str()));
    assert_eq!(parsed.root.children.len(), doc.root.children.len());
    assert!(vn_tools::json::parse_json_str("ui/screens/dialogue.json", &raw).is_ok());

    // RTL mirroring reverses horizontal row child order relative to LTR.
    let identity = |s: &str| s.to_string();
    let (_bg_l, _cmds_l, placed_ltr) =
        doc.render_draw_list(1280.0, 720.0, Direction::Ltr, &identity);
    let (_bg_r, _cmds_r, placed_rtl) =
        doc.render_draw_list(1280.0, 720.0, Direction::Rtl, &identity);
    let log_ltr = placed_ltr.iter().find(|p| p.id == "btn_log").unwrap();
    let save_ltr = placed_ltr.iter().find(|p| p.id == "btn_save").unwrap();
    let log_rtl = placed_rtl.iter().find(|p| p.id == "btn_log").unwrap();
    let save_rtl = placed_rtl.iter().find(|p| p.id == "btn_save").unwrap();
    assert!(
        log_ltr.rect.x < save_ltr.rect.x,
        "LTR row places Log left of Save"
    );
    assert!(
        log_rtl.rect.x > save_rtl.rect.x,
        "RTL row mirrors Log right of Save"
    );

    // ThemeDoc round-trip + validate_ui_dir check via OverlayFs.
    let theme = vn_editor_core::ThemeDoc {
        accent: [220, 120, 40, 255],
        border_width: 2.5,
        ..Default::default()
    };
    let theme_json = theme.to_json();
    let theme_parsed = vn_editor_core::ThemeDoc::from_json(&theme_json).expect("parse theme.json");
    assert_eq!(theme_parsed.accent, [220, 120, 40, 255]);
    assert_eq!(theme_parsed.border_width, 2.5);

    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("ui/theme.json".to_string(), theme_json.into_bytes());
    overrides.insert("ui/screens/dialogue.json".to_string(), raw.into_bytes());
    let vfs = vn_tools::vfs::OverlayFs::new(&overrides);
    let mut diags = vn_tools::Diagnostics::default();
    vn_tools::validate_ui_dir(&slice_dir(), &vfs, &mut diags);
    assert!(
        !diags.has_errors(),
        "exported ui/theme.json + dialogue.json must validate cleanly: {diags:?}"
    );
}
