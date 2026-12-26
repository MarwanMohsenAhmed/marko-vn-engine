//! Phase 7 playthrough parity & Phase 8a weak-device export budget gate tests.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use vn_editor_core::{
    audit_project_assets, export_windows_bundle, read_png_ihdr_dims, BudgetLimits, Workspace,
};

fn slice_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/last-night-cafe-slice")
        .canonicalize()
        .expect("slice directory exists")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vn-editor-{label}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn make_fake_png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = Vec::with_capacity(24);
    b.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b
}

#[test]
fn slice_passes_budget_gate_and_exports_windows_folder() {
    let ws = Workspace::open(slice_dir()).expect("open slice");
    let report = audit_project_assets(ws.root(), &BudgetLimits::default());
    assert!(
        report.passed(),
        "unexpected budget violations: {:?}",
        report.violations
    );
    assert!(report.assets.len() >= 15);

    let out = temp_dir("export-ok");
    let exported = export_windows_bundle(&ws, &out, None, &BudgetLimits::default())
        .expect("export windows bundle");
    assert!(exported.bundles.bundle_path.is_file());
    assert!(exported.bundles.pak_path.is_file());
    assert!(exported.report_path.is_file());
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn budget_gate_blocks_4k_background_and_7_layer_doll() {
    let root = temp_dir("budget-fail");
    let assets_dir = root.join("assets");
    let catalogs_dir = root.join("catalogs");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::create_dir_all(&catalogs_dir).unwrap();

    // 4096x4096 PNG header background.
    let big_png = make_fake_png_header(4096, 4096);
    assert_eq!(read_png_ihdr_dims(&big_png), Some((4096, 4096)));
    std::fs::write(assets_dir.join("bg_huge.png"), &big_png).unwrap();

    // 7-layer doll outfit exceeding the 6-layer weak-Android cap.
    std::fs::write(
        catalogs_dir.join("actors.json"),
        r#"{
  "actors": [{
    "id": "hero",
    "name_key": "actor.hero.name",
    "outfit_var": "hero_o",
    "pose_var": "hero_p",
    "location_var": "hero_l",
    "default_outfit": "o1",
    "default_pose": "p1",
    "default_location": "l1",
    "outfits": [{
      "id": "o1",
      "layers": [
        {"slot": "s1", "asset": "a1", "z": 1},
        {"slot": "s2", "asset": "a2", "z": 2},
        {"slot": "s3", "asset": "a3", "z": 3},
        {"slot": "s4", "asset": "a4", "z": 4},
        {"slot": "s5", "asset": "a5", "z": 5},
        {"slot": "s6", "asset": "a6", "z": 6},
        {"slot": "s7", "asset": "a7", "z": 7}
      ]
    }],
    "poses": [],
    "stats": []
  }]
}"#,
    )
    .unwrap();

    let report = audit_project_assets(&root, &BudgetLimits::default());
    assert!(!report.passed(), "budget gate must block violations");
    assert!(
        report.violations.iter().any(|v| v.contains("4096x4096")),
        "expected 4096x4096 violation, got {:?}",
        report.violations
    );
    assert!(
        report.violations.iter().any(|v| v.contains("7 layers")),
        "expected 7-layer doll violation, got {:?}",
        report.violations
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn slice_playthrough_hits_exact_baseline_state_hash() {
    let root = slice_dir();
    let trace = vn_tools::play::run_playthrough(&root, &root.join("playthrough.json"))
        .expect("run 17-step slice playthrough");
    assert_eq!(trace.steps.len(), 17);
    assert_eq!(trace.final_state_hash, 0xf08197584eda9d7c);
}

#[test]
fn project_watcher_detects_modified_and_added_files() {
    use std::time::Duration;
    use vn_editor_core::ProjectWatcher;

    let root = temp_dir("watcher");
    std::fs::create_dir_all(root.join("i18n")).unwrap();
    std::fs::write(root.join("project.json"), "{}").unwrap();
    std::fs::write(root.join("i18n/en.json"), "{\"a\":\"1\"}").unwrap();

    let mut watcher = ProjectWatcher::new(&root, Duration::from_millis(10));
    assert!(watcher.poll_now().is_empty());

    std::fs::write(root.join("i18n/en.json"), "{\"a\":\"updated\"}").unwrap();
    std::fs::write(root.join("i18n/fr.json"), "{\"a\":\"bonjour\"}").unwrap();
    let changed = watcher.poll_now();
    assert!(changed.contains(&"i18n/en.json".to_string()));
    assert!(changed.contains(&"i18n/fr.json".to_string()));
    assert!(watcher.poll_now().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
