//! Phase A P0 security tests for `vn-editor-core`:
//! - Path traversal guards across `Workspace`, `I18nDoc`, `PlaySession`, and `export`.
//! - JSON and HTML injection escaping in Windows, Web, and Android export outputs.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_editor_core::{
    audit_project_assets, escape_html, format_android_pack_json, format_web_index_html,
    format_windows_manifest_json, is_valid_locale_tag, BudgetLimits, EditorCommand, EditorError,
    I18nDoc, Workspace,
};

static NEXT_TMP: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let id = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "vn_editor_phase_a_{tag}_{}_{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_minimal_project(project_dir: &Path, game_id: &str, story_file: &str, locales_json: &str) {
    fs::create_dir_all(project_dir.join("i18n")).expect("i18n dir");
    fs::create_dir_all(project_dir.join("assets")).expect("assets dir");
    let project_json = format!(
        r#"{{
  "format_version": 1,
  "game_id": "{game_id}",
  "title_key": "ui.title",
  "entry_label": "start",
  "default_locale": "en",
  "locales": {locales_json},
  "story_file": "{story_file}"
}}"#
    );
    fs::write(project_dir.join("project.json"), project_json).expect("project.json");
    fs::write(
        project_dir.join("story.json"),
        r#"{"labels":{"start":"n1"},"nodes":[{"id":"n1","kind":"end"}]}"#,
    )
    .expect("story.json");
    fs::write(project_dir.join("i18n/en.json"), r#"{"ui.title":"Demo"}"#).expect("en.json");
    fs::write(project_dir.join("assets/assets.json"), r#"{"assets":[]}"#).expect("assets.json");
}

#[test]
fn workspace_open_rejects_traversal_story_file_and_locale() {
    let base = temp_dir("open_traversal");
    let p1 = base.join("bad_story");
    write_minimal_project(&p1, "demo", "../../etc/passwd", r#"["en"]"#);
    let err1 = Workspace::open(&p1).expect_err("traversal story_file must be rejected");
    assert!(matches!(err1, EditorError::Io { .. }));

    let p2 = base.join("bad_locale");
    write_minimal_project(&p2, "demo", "story.json", r#"["en", "../../secret"]"#);
    let err2 = Workspace::open(&p2).expect_err("traversal locale must be rejected");
    assert!(matches!(err2, EditorError::InvalidLocale(_)));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn workspace_edit_and_export_reject_path_traversal() {
    let base = temp_dir("edit_export_traversal");
    let proj = base.join("good_proj");
    write_minimal_project(&proj, "../../evil", "story.json", r#"["en"]"#);

    let mut ws = Workspace::open(&proj).expect("open project");
    let edit_err = ws.execute(EditorCommand::EditTextBuffer {
        rel_path: "../outside.txt".to_string(),
        before: String::new(),
        after: "pwned".to_string(),
    });
    assert!(
        edit_err.is_err(),
        "EditTextBuffer must reject traversal path"
    );
    assert!(!base.join("outside.txt").exists());

    let out_dir = base.join("out");
    let export_err = ws.export_bundles(&out_dir);
    assert!(
        export_err.is_err(),
        "export_bundles must reject traversal game_id"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn i18n_doc_rejects_traversal_locales_on_load_and_save() {
    assert!(is_valid_locale_tag("en"));
    assert!(is_valid_locale_tag("ar-EG"));
    assert!(is_valid_locale_tag("zh_Hans"));
    assert!(!is_valid_locale_tag(""));
    assert!(!is_valid_locale_tag("../secret"));
    assert!(!is_valid_locale_tag("a/b"));
    assert!(!is_valid_locale_tag(r"a\b"));
    assert!(!is_valid_locale_tag("en.json"));

    let base = temp_dir("i18n_traversal");
    let err = I18nDoc::load_from_dir(&base, "en", &["../../secret".to_string()]);
    assert!(matches!(err, Err(EditorError::InvalidLocale(_))));

    let mut doc = I18nDoc::empty("en", vec!["../escape".to_string()]);
    doc.set("ui.title", "../escape", Some("owned".to_string()));
    let save_err = doc.save_dirty(&base);
    assert!(matches!(save_err, Err(EditorError::InvalidLocale(_))));
    assert!(!base.join("escape.json").exists());

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn export_audit_flags_symlink_escaping_assets_dir() {
    #[cfg(unix)]
    {
        let base = temp_dir("audit_symlink");
        let proj = base.join("proj");
        fs::create_dir_all(proj.join("assets")).expect("assets dir");
        fs::write(proj.join("assets/assets.json"), r#"{"assets":[]}"#).expect("assets.json");
        let outside = base.join("outside.png");
        fs::write(&outside, b"not-a-real-png").expect("outside file");
        std::os::unix::fs::symlink(&outside, proj.join("assets/escape.png")).expect("symlink");

        let report = audit_project_assets(&proj, &BudgetLimits::default());
        assert!(!report.passed(), "escaping symlink must fail audit");
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("escapes project assets directory")),
            "expected symlink escape violation, got {:?}",
            report.violations
        );

        let _ = fs::remove_dir_all(&base);
    }
}

#[test]
fn export_json_and_html_escape_injection_payloads() {
    let hostile_id = "cafe\"}\n{\"evil\":true}<script>alert('xss')</script>&";
    let hostile_locale = "ar\" onload=\"alert(1)";

    // 1. Windows manifest.json must remain valid JSON with exact uncorrupted game_id.
    let win_json = format_windows_manifest_json(hostile_id);
    let parsed_win = vn_tools::json::parse_json_str("manifest.json", &win_json)
        .expect("windows manifest.json must be valid JSON");
    let win_obj = parsed_win.as_object().expect("manifest object");
    assert_eq!(
        win_obj.get("game_id").and_then(|e| e.value.as_str()),
        Some(hostile_id)
    );
    assert!(
        win_obj.get("evil").is_none(),
        "JSON injection must not add keys"
    );

    // 2. Android android-pack.json must remain valid JSON with exact uncorrupted game_id.
    let android_json = format_android_pack_json(hostile_id, &BudgetLimits::default());
    let parsed_android = vn_tools::json::parse_json_str("android-pack.json", &android_json)
        .expect("android-pack.json must be valid JSON");
    let and_obj = parsed_android.as_object().expect("android object");
    assert_eq!(
        and_obj.get("game_id").and_then(|e| e.value.as_str()),
        Some(hostile_id)
    );
    assert!(
        and_obj.get("evil").is_none(),
        "JSON injection must not add keys"
    );

    // 3. Web index.html must escape all HTML/attribute injection characters.
    let html = format_web_index_html(hostile_locale, hostile_id);
    assert!(
        !html.contains("<script>"),
        "raw <script> tag must be escaped"
    );
    assert!(
        !html.contains("onload=\"alert(1)\""),
        "raw attribute breakout must be escaped"
    );
    assert!(html.contains("&lt;script&gt;alert(&#x27;xss&#x27;)&lt;/script&gt;&amp;"));
    assert!(html.contains("lang=\"ar&quot; onload=&quot;alert(1)\""));
    assert_eq!(
        escape_html(r#"<a href="x" title='y'>&</a>"#),
        "&lt;a href=&quot;x&quot; title=&#x27;y&#x27;&gt;&amp;&lt;/a&gt;"
    );
}

#[test]
fn i18n_doc_add_locale_rejects_invalid_tags_immediately() {
    let mut doc = I18nDoc::empty("en", vec!["en".to_string()]);
    assert!(!doc.add_locale("../escape"));
    assert!(!doc.add_locale("a/b"));
    assert!(!doc.add_locale("en.json"));
    assert!(!doc.add_locale(""));
    assert_eq!(doc.locales(), &["en".to_string()]);
    assert!(doc.add_locale("fr"));
    assert_eq!(doc.locales(), &["en".to_string(), "fr".to_string()]);
}

#[cfg(unix)]
#[test]
fn symlinked_assets_root_and_project_json_escape_are_rejected() {
    let base = temp_dir("symlink_subdir_root");
    let proj = base.join("proj");
    let outside_assets = base.join("outside_assets");
    fs::create_dir_all(proj.join("i18n")).expect("i18n dir");
    fs::create_dir_all(&outside_assets).expect("outside assets dir");

    // 1. Project with valid project.json/story.json, but `assets/` is a symlink outside project.
    fs::write(
        proj.join("project.json"),
        r#"{
  "format_version": 1,
  "game_id": "demo",
  "title_key": "ui.title",
  "entry_label": "start",
  "default_locale": "en",
  "locales": ["en"],
  "story_file": "story.json"
}"#,
    )
    .expect("project.json");
    fs::write(
        proj.join("story.json"),
        r#"{"labels":{"start":"n1"},"nodes":[{"id":"n1","kind":"end"}]}"#,
    )
    .expect("story.json");
    fs::write(proj.join("i18n/en.json"), r#"{"ui.title":"Demo"}"#).expect("en.json");
    fs::write(outside_assets.join("bg.png"), b"not-a-png").expect("outside bg");
    fs::write(
        outside_assets.join("assets.json"),
        r#"{"assets":[{"id":"bg","path":"bg.png"}]}"#,
    )
    .expect("outside assets.json");
    std::os::unix::fs::symlink(&outside_assets, proj.join("assets")).expect("symlink assets");

    // audit_project_assets must flag assets/ root escape and not ingest external files.
    let report = audit_project_assets(&proj, &BudgetLimits::default());
    assert!(
        !report.passed(),
        "symlinked assets/ outside project root must fail audit"
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.contains("escapes project root")),
        "expected root escape violation, got {:?}",
        report.violations
    );
    assert!(
        report.assets.is_empty(),
        "external assets must not be audited as project assets"
    );

    // PlaySession::register_project_assets must not register assets from symlinked assets/.
    let clean_proj = base.join("clean_proj");
    write_minimal_project(&clean_proj, "demo", "story.json", r#"["en"]"#);
    let ws = Workspace::open(&clean_proj).expect("open clean workspace");
    let compiled = ws.compile().expect("compile clean workspace");
    let mut session =
        vn_editor_core::PlaySession::from_compiled(&compiled, ws.i18n().to_localizer(), "en", 1)
            .expect("create session");
    session.register_project_assets(&proj);
    assert!(
        session.asset_path("bg").is_none(),
        "register_project_assets must reject symlinked assets/ outside project root"
    );

    // 2. Workspace::open must reject symlinked project.json pointing outside project root.
    let proj_bad_manifest = base.join("proj_bad_manifest");
    fs::create_dir_all(&proj_bad_manifest).expect("proj_bad_manifest");
    let outside_manifest = base.join("outside_project.json");
    fs::write(&outside_manifest, r#"{"game_id":"evil"}"#).expect("outside manifest");
    std::os::unix::fs::symlink(&outside_manifest, proj_bad_manifest.join("project.json"))
        .expect("symlink project.json");
    let err = Workspace::open(&proj_bad_manifest)
        .expect_err("symlinked project.json escaping root must be rejected");
    assert!(matches!(err, EditorError::Io { .. }));

    let _ = fs::remove_dir_all(&base);
}
