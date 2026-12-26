//! Phase B integrity & Rhai parity regression tests for `vn-editor-core`.
//!
//! Covers:
//! 1. Lossless `story.json` <-> `GraphDoc` <-> `to_story_json` / `to_graph_json` round-trips
//!    (including `x`/`y`/`comment`, fallthrough & targeted menu choices, conditions, effects)
//!    and canonical `Workspace::save_graph()` (no side `.vn-editor/graph-export.json`).
//! 2. Deterministic JSON writers, non-finite float sanitization, and `I18nDoc::save_dirty`
//!    round-trips across locales, keys, and CLDR plural forms (using `\u{...}` escapes).
//! 3. Rhai parity between editor `PlaySession` and standalone `vn-app` boot path, including
//!    `std.run_rhai` inline `code` + named `script`, `SimCatalog` snapshot & mutations,
//!    cumulative `add_var`, and transactional rollback on error.
//! 4. Phase A leftover: `CatalogsDoc::load_from_project` & `load_project_rhai_scripts`
//!    rejecting symlink/path traversal outside the project root.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::Value;
use vn_editor_core::{
    audit_project_assets, load_project_rhai_scripts, BudgetLimits, CatalogsDoc, GraphDoc,
    GraphEdge, GraphPort, I18nDoc, PlaySession, ThemeDoc, UiDoc, Workspace,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!(
            "vn_editor_phase_b_{tag}_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_file(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(p, body).unwrap();
}

#[test]
fn story_json_graph_doc_roundtrip_is_lossless_and_preserves_hashes() {
    let story_json = r#"{
  "labels": {
    "start": "start",
    "branch_a": "branch_a",
    "done": "done"
  },
  "nodes": [
    {
      "id": "start",
      "kind": "say",
      "speaker": "nadia",
      "text": "line.start",
      "x": 120.5,
      "y": 48.25,
      "comment": "Opening beat"
    },
    {
      "id": "choice_node",
      "kind": "menu",
      "x": 360,
      "y": 80,
      "comment": "Branch point",
      "options": [
        {
          "label_key": "opt.go_branch",
          "target": "branch_a",
          "condition": "flag_ok == true",
          "effects": [
            { "kind": "set", "name": "picked", "expr": "1" }
          ]
        },
        {
          "label_key": "opt.fallthrough",
          "condition": "flag_ok == false",
          "effects": [
            { "kind": "set", "name": "picked", "expr": "2" }
          ]
        }
      ]
    },
    {
      "id": "after_menu",
      "kind": "say",
      "text": "line.after",
      "x": 600,
      "y": 140
    },
    {
      "id": "done",
      "kind": "end",
      "x": 840,
      "y": 140
    },
    {
      "id": "branch_a",
      "kind": "say",
      "text": "line.branch_a",
      "x": 600,
      "y": 20,
      "comment": "Targeted branch"
    },
    {
      "id": "branch_jump",
      "kind": "jump",
      "target": "done",
      "x": 840,
      "y": 20
    }
  ]
}"#;

    let g1 = GraphDoc::from_source_json("story.json", story_json, "start").expect("parse story");
    assert_eq!(g1.nodes.len(), 6);
    assert_eq!(g1.nodes[0].x, 120.5);
    assert_eq!(g1.nodes[0].y, 48.25);
    assert_eq!(g1.nodes[0].comment, "Opening beat");

    // Verify both targeted and fallthrough menu options preserved with condition & effects.
    let menu_edges: Vec<&GraphEdge> = g1
        .edges
        .iter()
        .filter(|e| e.from == "choice_node")
        .collect();
    assert_eq!(menu_edges.len(), 2);
    assert_eq!(menu_edges[0].from_port, GraphPort::Option(0));
    assert_eq!(menu_edges[0].to, "branch_a");
    assert!(menu_edges[0].raw_fields.contains_key("condition"));
    assert!(menu_edges[0].raw_fields.contains_key("effects"));
    assert_eq!(menu_edges[1].from_port, GraphPort::Option(1));
    assert_eq!(menu_edges[1].to, "after_menu");
    assert!(menu_edges[1].raw_fields.contains_key("condition"));
    assert!(menu_edges[1].raw_fields.contains_key("effects"));

    // Round-trip via to_story_json -> GraphDoc again -> byte-identical deterministic JSON.
    let out1 = g1.to_story_json();
    let g2 = GraphDoc::from_source_json("story.json", &out1, "start")
        .expect("re-parse exported story.json");
    let out2 = g2.to_story_json();
    assert_eq!(out1, out2, "to_story_json must be deterministic");
    assert_eq!(g2.nodes.len(), g1.nodes.len());
    assert_eq!(g2.nodes[0].x, 120.5);
    assert_eq!(g2.nodes[0].y, 48.25);
    assert_eq!(g2.nodes[0].comment, "Opening beat");

    // Compile both original and round-tripped story.json -> identical content_hash!
    let dir_a = TempDir::new("hash_a");
    let dir_b = TempDir::new("hash_b");
    let manifest = r#"{"format_version":1,"game_id":"demo","title_key":"line.start","entry_label":"start","default_locale":"en","locales":["en"],"story_file":"story.json","external_vars":["flag_ok","picked"]}"#;
    let i18n_en = r#"{"nadia":"Nadia","line.start":"Start","opt.go_branch":"Go","opt.fallthrough":"Stay","line.after":"After","line.branch_a":"Branch"}"#;

    for (d, story_src) in [(dir_a.path(), story_json), (dir_b.path(), out1.as_str())] {
        write_file(d, "project.json", manifest);
        write_file(d, "story.json", story_src);
        write_file(d, "i18n/en.json", i18n_en);
    }

    let comp_a = vn_tools::compile_project(dir_a.path()).expect("compile original");
    let comp_b = vn_tools::compile_project(dir_b.path()).expect("compile roundtripped");
    assert_eq!(
        comp_a.program.content_hash(),
        comp_b.program.content_hash(),
        "editor x/y/comment metadata must not alter Program::content_hash"
    );
}

#[test]
fn workspace_save_graph_writes_canonical_file_not_side_export() {
    let dir = TempDir::new("canonical_save");
    write_file(
        dir.path(),
        "project.json",
        r#"{"format_version":1,"game_id":"canon","title_key":"t1","entry_label":"start","default_locale":"en","locales":["en"],"story_file":"story.json"}"#,
    );
    write_file(
        dir.path(),
        "story.json",
        r#"{"labels":{"start":"n1"},"nodes":[{"id":"n1","kind":"say","text":"t1"},{"id":"n2","kind":"end"}]}"#,
    );
    write_file(dir.path(), "i18n/en.json", r#"{"t1":"Hello"}"#);

    let mut ws = Workspace::open(dir.path()).expect("open workspace");
    assert!(!ws.summary().is_graph_file);
    ws.graph_mut().set_node_pos("n1", 250.0, 90.0);
    if let Some(node) = ws.graph_mut().nodes.iter_mut().find(|n| n.id == "n1") {
        node.comment = "Moved in editor".into();
    }

    let saved_path = ws.save_graph().expect("save_graph");
    assert_eq!(saved_path, dir.path().join("story.json"));
    assert!(
        !dir.path().join(".vn-editor/graph-export.json").exists(),
        "save_graph must write canonical story file, not side export"
    );

    let ws2 = Workspace::open(dir.path()).expect("reopen workspace");
    let n1 = ws2.graph().nodes.iter().find(|n| n.id == "n1").unwrap();
    assert_eq!(n1.x, 250.0);
    assert_eq!(n1.y, 90.0);
    assert_eq!(n1.comment, "Moved in editor");
    assert!(ws2.compile().is_ok());
}

#[test]
fn graph_json_roundtrip_preserves_edge_comments_and_non_finite_sanitization() {
    let graph_json = r#"{
  "labels": [
    { "name": "z_label", "target": "end_node" },
    { "name": "a_label", "target": "start" }
  ],
  "nodes": [
    { "id": "start", "kind": "say", "text": "t.start", "x": 10, "y": 20, "comment": "Hi" },
    { "id": "end_node", "kind": "end", "x": 300, "y": 20 }
  ],
  "edges": [
    { "from": "start", "to": "end_node", "comment": "Main flow" }
  ]
}"#;

    let mut g =
        GraphDoc::from_source_json("graph.json", graph_json, "a_label").expect("parse graph.json");
    assert!(g.edges[0].raw_fields.contains_key("comment"));

    // Inject non-finite coordinates and verify JSON writer sanitizes cleanly.
    g.nodes[0].x = f32::NAN;
    g.nodes[0].y = f32::INFINITY;
    let exported = g.to_graph_json();
    let reloaded = GraphDoc::from_source_json("graph.json", &exported, "a_label")
        .expect("re-parse sanitized graph");
    assert_eq!(reloaded.nodes[0].x, 0.0);
    assert_eq!(reloaded.nodes[0].y, 0.0);
    assert!(reloaded.edges[0].raw_fields.contains_key("comment"));
    assert_eq!(reloaded.labels[0].name, "a_label");
    assert_eq!(reloaded.labels[1].name, "z_label");

    // Also verify ThemeDoc & UiDoc sanitize non-finite floats into valid parseable JSON.
    let theme = ThemeDoc {
        border_width: f32::NAN,
        ..ThemeDoc::default()
    };
    let theme_json = theme.to_json();
    assert!(ThemeDoc::from_json(&theme_json).is_ok());

    let mut ui = UiDoc::default_dialogue_screen();
    ui.root.padding = f32::NEG_INFINITY;
    let ui_json = ui.to_json();
    assert!(UiDoc::from_json("dialogue.json", &ui_json).is_ok());
}

#[test]
fn i18n_save_dirty_preserves_locales_plurals_and_rejects_corrupt_or_invalid_tags() {
    let dir = TempDir::new("i18n_roundtrip");
    let manifest_locales = vec!["en".to_string(), "ar".to_string()];
    write_file(dir.path(), "i18n/en.json", r#"{"greeting":"Hello"}"#);
    // Use Unicode escapes only (zero raw Arabic characters in .rs files).
    write_file(
        dir.path(),
        "i18n/ar.json",
        "{\"greeting\":\"\\u0645\\u0631\\u062d\\u0628\\u0627\"}",
    );

    let mut doc = I18nDoc::load_from_dir(dir.path(), "en", &manifest_locales).expect("load i18n");

    // Add all 6 CLDR plural forms for `ar` + `one`/`other` for `en`.
    doc.set("apples.one", "en", Some("{n} apple".into()));
    doc.set("apples.other", "en", Some("{n} apples".into()));
    doc.set(
        "apples.zero",
        "ar",
        Some("\u{0644}\u{0627} \u{062a}\u{0641}\u{0627}\u{062d}".into()),
    );
    doc.set(
        "apples.one",
        "ar",
        Some("\u{062a}\u{0641}\u{0627}\u{062d}\u{0629}".into()),
    );
    doc.set(
        "apples.two",
        "ar",
        Some("\u{062a}\u{0641}\u{0627}\u{062d}\u{062a}\u{0627}\u{0646}".into()),
    );
    doc.set(
        "apples.few",
        "ar",
        Some("{n} \u{062a}\u{0641}\u{0627}\u{062d}\u{0627}\u{062a}".into()),
    );
    doc.set(
        "apples.many",
        "ar",
        Some("{n} \u{062a}\u{0641}\u{0627}\u{062d}\u{0629}".into()),
    );
    doc.set(
        "apples.other",
        "ar",
        Some("{n} \u{062a}\u{0641}\u{0627}\u{062d}".into()),
    );

    let written = doc.save_dirty(dir.path()).expect("save_dirty");
    assert_eq!(written, 2);

    // Pre-validation: if a dirty batch contains an invalid locale tag, save_dirty must fail
    // with InvalidLocale before writing any file (zero partial writes).
    let mut bad_doc = I18nDoc::empty("en", vec!["en".to_string(), "../escape".to_string()]);
    bad_doc.set("k", "en", Some("changed".into()));
    bad_doc.set("evil", "../escape", Some("nope".into()));
    assert!(bad_doc.save_dirty(dir.path()).is_err());
    assert!(!dir.path().join("escape.json").exists());

    // Reload and verify lossless round-trip of all locales, keys, and plural suffixes.
    let reloaded = I18nDoc::load_from_dir(dir.path(), "en", &manifest_locales).expect("reload");
    assert_eq!(reloaded.get("apples.one", "en"), Some("{n} apple"));
    assert_eq!(reloaded.get("apples.other", "en"), Some("{n} apples"));
    assert_eq!(
        reloaded.get("apples.two", "ar"),
        Some("\u{062a}\u{0641}\u{0627}\u{062d}\u{062a}\u{0627}\u{0646}")
    );
    assert_eq!(
        reloaded.get("apples.few", "ar"),
        Some("{n} \u{062a}\u{0641}\u{0627}\u{062d}\u{0627}\u{062a}")
    );

    // Corrupt extra locale file must surface an error instead of being silently dropped.
    write_file(dir.path(), "i18n/fr.json", "{ broken json");
    assert!(
        I18nDoc::load_from_dir(dir.path(), "en", &manifest_locales).is_err(),
        "corrupt extra locale file must propagate error"
    );
}

#[test]
fn rhai_parity_and_transactional_eval_with_sim_catalog() {
    let dir = TempDir::new("rhai_parity");
    write_file(
        dir.path(),
        "project.json",
        r#"{
  "format_version": 1,
  "game_id": "rhai_demo",
  "title_key": "t.intro",
  "entry_label": "start",
  "default_locale": "en",
  "locales": ["en"],
  "story_file": "story.json",
  "required_effects": [{"id": "std.run_rhai", "arg_kind": "named"}]
}"#,
    );
    write_file(
        dir.path(),
        "catalogs/sim.json",
        r#"{
  "currencies": [
    {
      "id": "gold",
      "name_key": "cur.gold",
      "balance_var": "wallet_gold",
      "default_balance": 100,
      "max_balance": 500
    }
  ],
  "items": [
    {
      "id": "ticket",
      "name_key": "item.ticket",
      "count_var": "inv_ticket",
      "default_count": 0,
      "max_stack": 5,
      "sell_permille": 500
    }
  ]
}"#,
    );
    write_file(
        dir.path(),
        "scripts/bonus.rhai",
        r#"
let cur = currency("gold");
let roll = rng_range(1, 10);
add_currency("gold", 25);
give_item("ticket", 2);
set_var("score", cur + roll);
cur + roll
"#,
    );
    write_file(
        dir.path(),
        "story.json",
        r#"{
  "labels": { "start": "init" },
  "nodes": [
    { "id": "init", "kind": "set", "name": "score", "expr": "0" },
    { "id": "intro", "kind": "say", "text": "t.intro" },
    {
      "id": "run_named",
      "kind": "host",
      "effect": "std.run_rhai",
      "args": { "script": "\"bonus\"" }
    },
    {
      "id": "run_inline",
      "kind": "host",
      "effect": "std.run_rhai",
      "args": { "code": "\"if has_item(\\\"ticket\\\") { add_var(\\\"score\\\", item_count(\\\"ticket\\\") * 10); }\"" }
    },
    { "id": "outro", "kind": "say", "text": "t.outro" },
    { "id": "done", "kind": "end" }
  ]
}"#,
    );
    write_file(
        dir.path(),
        "i18n/en.json",
        r#"{"t.intro":"Intro","t.outro":"Outro","cur.gold":"Gold","item.ticket":"Ticket"}"#,
    );

    let ws = Workspace::open(dir.path()).expect("open workspace");
    let compiled = ws.compile().expect("compile");
    let scripts = load_project_rhai_scripts(dir.path()).expect("load scripts");
    assert!(scripts.contains_key("bonus"));

    // Boot two independent sessions (editor PlaySession & standalone vn-app share this exact path).
    let mut editor_session = PlaySession::from_compiled_with_scripts(
        &compiled,
        ws.i18n().to_localizer(),
        "en",
        42,
        scripts.clone(),
    )
    .expect("boot editor session");
    let mut app_session = PlaySession::from_compiled_with_scripts(
        &compiled,
        ws.i18n().to_localizer(),
        "en",
        42,
        scripts,
    )
    .expect("boot app session");

    editor_session.continue_step().expect("editor step");
    app_session.continue_step().expect("app step");

    assert_eq!(
        editor_session.engine().state_hash(),
        app_session.engine().state_hash(),
        "editor and standalone sessions must produce identical state_hash"
    );

    let interner = editor_session.engine().interner();
    let gold_id = interner.get("gold").unwrap();
    let ticket_id = interner.get("ticket").unwrap();
    let score_id = interner.get("score").unwrap();

    assert_eq!(
        editor_session
            .engine()
            .sim()
            .balance(editor_session.engine().state(), gold_id)
            .unwrap(),
        125
    );
    assert_eq!(
        editor_session
            .engine()
            .sim()
            .count(editor_session.engine().state(), ticket_id)
            .unwrap(),
        2
    );
    let score_val = editor_session.engine().state().get(score_id).unwrap();
    // 100 (initial gold) + roll in [1..=10] + 20 (2 tickets * 10) => [121..=130]
    let Value::Int(s) = *score_val else {
        panic!("expected int score");
    };
    assert!((121..=130).contains(&s), "unexpected score {s}");

    // Test eval_rhai cumulative mutations + SimCatalog custom balance_var/count_var.
    editor_session
        .eval_rhai(
            r#"
            add_var("score", 5);
            add_var("score", 7);
            add_currency("gold", 50);
            give_item("ticket", 1);
            "#,
            true,
        )
        .expect("cumulative eval_rhai");
    assert_eq!(
        editor_session.engine().state().get(score_id),
        Some(&Value::Int(s + 12))
    );
    assert_eq!(
        editor_session
            .engine()
            .sim()
            .balance(editor_session.engine().state(), gold_id)
            .unwrap(),
        175
    );
    assert_eq!(
        editor_session
            .engine()
            .sim()
            .count(editor_session.engine().state(), ticket_id)
            .unwrap(),
        3
    );

    // Transactional rollback on SimCatalog cap violation (max_balance = 500):
    // first mutation (`add_var`) must NOT leak when second (`add_currency`) fails!
    let pre_hash = editor_session.engine().state_hash();
    assert!(editor_session
        .eval_rhai(
            r#"
            add_var("score", 999);
            add_currency("gold", 10000);
            "#,
            true,
        )
        .is_err());
    assert_eq!(
        editor_session.engine().state_hash(),
        pre_hash,
        "failed eval_rhai must leave GameState 100% untouched"
    );

    // Transactional rollback on op-limit exceeded:
    assert!(editor_session
        .eval_rhai(
            r#"
            set_var("score", -1);
            let i = 0;
            while i < 1000000 { i += 1; }
            "#,
            true,
        )
        .is_err());
    assert_eq!(editor_session.engine().state_hash(), pre_hash);
}

#[cfg(unix)]
#[test]
fn catalogs_doc_and_rhai_scripts_reject_symlink_escape() {
    use std::os::unix::fs::symlink;

    let outside = TempDir::new("outside_secret");
    let project = TempDir::new("project_jail");
    fs::write(outside.path().join("actors.json"), r#"{"actors":[]}"#).unwrap();
    fs::write(outside.path().join("evil.rhai"), "set_var(\"x\", 1);").unwrap();

    fs::create_dir_all(project.path().join("catalogs")).unwrap();
    fs::create_dir_all(project.path().join("scripts")).unwrap();
    symlink(
        outside.path().join("actors.json"),
        project.path().join("catalogs/actors.json"),
    )
    .unwrap();
    symlink(
        outside.path().join("evil.rhai"),
        project.path().join("scripts/evil.rhai"),
    )
    .unwrap();

    assert!(
        CatalogsDoc::load_from_project(project.path()).is_err(),
        "CatalogsDoc::load_from_project must reject symlink escaping project root"
    );
    assert!(
        load_project_rhai_scripts(project.path()).is_err(),
        "load_project_rhai_scripts must reject symlink escaping project root"
    );

    // audit_project_assets must also report the unsafe catalog read as a budget violation.
    let report = audit_project_assets(project.path(), &BudgetLimits::default());
    assert!(
        !report.passed(),
        "audit_project_assets must fail budget gate when catalogs/ has symlink escape"
    );
}

#[test]
fn cue_show_stage_coords_survive_roundtrip_drag_save_and_other_nodes_auto_layout() {
    let dir = TempDir::new("cue_show_coords");
    write_file(
        dir.path(),
        "project.json",
        r#"{
  "format_version": 1,
  "game_id": "cue_coords_demo",
  "title_key": "line.hello",
  "entry_label": "start",
  "default_locale": "en",
  "locales": ["en"],
  "story_file": "story.json"
}"#,
    );
    // Minimal 1x1 valid PNG so asset existence check passes.
    let png_path = dir.path().join("assets/nadia.png");
    fs::create_dir_all(png_path.parent().unwrap()).unwrap();
    fs::write(
        &png_path,
        [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
    )
    .unwrap();

    write_file(dir.path(), "i18n/en.json", r#"{"line.hello":"Hello"}"#);
    write_file(
        dir.path(),
        "story.json",
        r#"{
  "labels": { "start": "n_show" },
  "nodes": [
    {
      "id": "n_show",
      "kind": "cue",
      "cue_kind": "show",
      "actor": "nadia",
      "asset": "assets/nadia",
      "layer": 1,
      "x": 640,
      "y": 360
    },
    {
      "id": "n_say",
      "kind": "say",
      "text": "line.hello"
    },
    {
      "id": "n_end",
      "kind": "end"
    }
  ]
}"#,
    );

    let baseline = vn_tools::compile_project(dir.path()).expect("baseline compiles");
    let baseline_hash = baseline.program.content_hash();

    // Open in Workspace: cue:show gameplay x/y must NOT suppress auto_layout for the graph.
    let mut ws = Workspace::open(dir.path()).expect("open workspace");
    let n_show = ws.graph().nodes.iter().find(|n| n.id == "n_show").unwrap();
    let n_say = ws.graph().nodes.iter().find(|n| n.id == "n_say").unwrap();
    let n_end = ws.graph().nodes.iter().find(|n| n.id == "n_end").unwrap();

    assert_eq!(n_show.raw_fields.get("x").map(String::as_str), Some("640"));
    assert_eq!(n_show.raw_fields.get("y").map(String::as_str), Some("360"));
    assert!(
        n_say.x > 0.0 && n_end.x > n_say.x,
        "other nodes must auto-layout horizontally instead of stacking at (0,0): show=({},{}) say=({},{}) end=({},{})",
        n_show.x, n_show.y, n_say.x, n_say.y, n_end.x, n_end.y
    );

    // Drag cue:show node to fractional float canvas coordinates and save_graph().
    ws.graph_mut().set_node_pos("n_show", 425.75, 180.25);
    let saved_path = ws.save_graph().expect("save_graph");
    assert_eq!(saved_path, dir.path().join("story.json"));

    let saved_src = fs::read_to_string(&saved_path).unwrap();
    assert!(
        saved_src.contains("\"editor_x\": 425.75") && saved_src.contains("\"editor_y\": 180.25"),
        "saved story must namespace canvas coords as editor_x/editor_y: {saved_src}"
    );
    assert!(
        saved_src.contains("\"x\": 640") && saved_src.contains("\"y\": 360"),
        "saved story must keep integer cue:show gameplay x/y intact: {saved_src}"
    );

    // Re-compile after drag + save: must succeed with identical content_hash and stage coords.
    let after = vn_tools::compile_project(dir.path()).expect("re-compile after drag/save");
    assert_eq!(
        after.program.content_hash(),
        baseline_hash,
        "dragging cue:show must not change Program::content_hash"
    );
    let parsed_saved = vn_tools::json::parse_json_str("story.json", &saved_src).unwrap();
    let show_obj = parsed_saved
        .as_object()
        .unwrap()
        .get("nodes")
        .unwrap()
        .value
        .as_array()
        .unwrap()[0]
        .as_object()
        .unwrap();
    assert!(matches!(
        show_obj.get("x").unwrap().value.value,
        vn_tools::json::JsonValue::Number(
            vn_tools::json::JsonNumber::Int(640) | vn_tools::json::JsonNumber::UInt(640)
        )
    ));
    assert!(matches!(
        show_obj.get("y").unwrap().value.value,
        vn_tools::json::JsonValue::Number(
            vn_tools::json::JsonNumber::Int(360) | vn_tools::json::JsonNumber::UInt(360)
        )
    ));

    // Re-open Workspace: dragged canvas position and gameplay coords must both round-trip.
    let ws2 = Workspace::open(dir.path()).expect("reopen workspace");
    let n_show2 = ws2.graph().nodes.iter().find(|n| n.id == "n_show").unwrap();
    assert_eq!((n_show2.x, n_show2.y), (425.75, 180.25));
    assert_eq!(n_show2.raw_fields.get("x").map(String::as_str), Some("640"));
    assert_eq!(n_show2.raw_fields.get("y").map(String::as_str), Some("360"));

    // Graph JSON export must also compile with identical content_hash.
    let graph_json = ws2.graph().to_graph_json();
    let project_graph = fs::read_to_string(dir.path().join("project.json"))
        .unwrap()
        .replace(
            "\"story_file\": \"story.json\"",
            "\"graph_file\": \"graph.json\"",
        );
    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("project.json".to_string(), project_graph.into_bytes());
    overrides.insert("graph.json".to_string(), graph_json.into_bytes());
    let compiled_graph =
        vn_tools::compile_project_overlay(dir.path(), &overrides).expect("graph.json compiles");
    assert_eq!(compiled_graph.program.content_hash(), baseline_hash);

    // Schema must type-check editor_x / editor_y and reject non-numeric values.
    let bad_story = saved_src.replace("\"editor_x\": 425.75", "\"editor_x\": \"not_a_number\"");
    let mut bad_overrides = std::collections::BTreeMap::new();
    bad_overrides.insert("story.json".to_string(), bad_story.into_bytes());
    assert!(
        vn_tools::compile_project_overlay(dir.path(), &bad_overrides).is_err(),
        "schema must reject non-numeric editor_x"
    );
}

#[test]
fn i18n_rejects_non_object_root_and_non_string_values() {
    let manifest_locales = vec!["en".to_string()];

    // 1. Declared locale with JSON array root must return Err(Parse).
    let d_arr = TempDir::new("i18n_arr_root");
    write_file(d_arr.path(), "i18n/en.json", r#"["not","an","object"]"#);
    let err = I18nDoc::load_from_dir(d_arr.path(), "en", &manifest_locales)
        .expect_err("array root must fail");
    assert!(
        matches!(err, vn_editor_core::EditorError::Parse(_)),
        "expected EditorError::Parse, got {err:?}"
    );

    // 2. Declared locale with non-string value inside object must return Err(Parse).
    let d_num = TempDir::new("i18n_non_str");
    write_file(d_num.path(), "i18n/en.json", r#"{"ok":"hi","bad":123}"#);
    let err = I18nDoc::load_from_dir(d_num.path(), "en", &manifest_locales)
        .expect_err("non-string value must fail");
    assert!(
        matches!(err, vn_editor_core::EditorError::Parse(_)),
        "expected EditorError::Parse, got {err:?}"
    );

    // 3. Extra discovered locale with non-object root must return Err(Parse).
    let d_extra_arr = TempDir::new("i18n_extra_arr");
    write_file(d_extra_arr.path(), "i18n/en.json", r#"{"ok":"hi"}"#);
    write_file(
        d_extra_arr.path(),
        "i18n/fr.json",
        r#"["not","an","object"]"#,
    );
    let err = I18nDoc::load_from_dir(d_extra_arr.path(), "en", &manifest_locales)
        .expect_err("extra locale array root must fail");
    assert!(
        matches!(err, vn_editor_core::EditorError::Parse(_)),
        "expected EditorError::Parse, got {err:?}"
    );

    // 4. Extra discovered locale with non-string value must return Err(Parse).
    let d_extra_val = TempDir::new("i18n_extra_non_str");
    write_file(d_extra_val.path(), "i18n/en.json", r#"{"ok":"hi"}"#);
    write_file(d_extra_val.path(), "i18n/fr.json", r#"{"ok":true}"#);
    let err = I18nDoc::load_from_dir(d_extra_val.path(), "en", &manifest_locales)
        .expect_err("extra locale non-string value must fail");
    assert!(
        matches!(err, vn_editor_core::EditorError::Parse(_)),
        "expected EditorError::Parse, got {err:?}"
    );
}

#[test]
fn unresolved_menu_option_surfaces_warning_instead_of_silent_drop() {
    let story_json = r#"{
  "labels": { "start": "m1", "done": "n_end" },
  "nodes": [
    {
      "id": "m1",
      "kind": "menu",
      "options": [
        { "label_key": "opt.valid", "target": "done" },
        { "label_key": "opt.broken", "target": "missing_label" }
      ]
    },
    { "id": "n_end", "kind": "end" }
  ]
}"#;
    let mut g = GraphDoc::from_source_json("story.json", story_json, "start").expect("parse");
    assert!(
        g.warnings
            .iter()
            .any(|w| w.contains("GRAPH_UNRESOLVED_MENU_OPTION") && w.contains("missing_label")),
        "expected unresolved menu option warning, got {:?}",
        g.warnings
    );

    // Warning must persist across validate_local() until fixed.
    g.validate_local();
    assert!(g
        .warnings
        .iter()
        .any(|w| w.contains("GRAPH_UNRESOLVED_MENU_OPTION")));

    // Connecting the missing option port resolves the warning cleanly.
    g.connect_edge(
        "m1",
        GraphPort::Option(1),
        "n_end",
        "opt.broken".to_string(),
    );
    assert!(
        !g.warnings
            .iter()
            .any(|w| w.contains("GRAPH_UNRESOLVED_MENU_OPTION")),
        "connecting option edge should clear warning, got {:?}",
        g.warnings
    );

    // Fallthrough menu at end of story (no next node) must also surface a warning.
    let tail_menu = r#"{
  "labels": { "start": "m_tail" },
  "nodes": [
    {
      "id": "m_tail",
      "kind": "menu",
      "options": [
        { "label_key": "opt.fallthrough_eof" }
      ]
    }
  ]
}"#;
    let g_tail = GraphDoc::from_source_json("story.json", tail_menu, "start").expect("parse");
    assert!(
        g_tail
            .warnings
            .iter()
            .any(|w| w.contains("GRAPH_UNRESOLVED_MENU_OPTION")),
        "fallthrough menu at EOF must emit warning, got {:?}",
        g_tail.warnings
    );
}
