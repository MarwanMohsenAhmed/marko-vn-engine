//! Phase 7 end-to-end tests for `vn-tools compile --bundle` and `vn-tools pack --archive`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_bundle::{fnv1a64, read_bundle_file, PakArchive};
use vn_tools::cli::{parse_args, run_from_args, CliCommand, EXIT_SUCCESS, EXIT_USAGE_OR_IO};
use vn_tools::{compile_project, pack_assets_archive, ToolError};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_temp_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("vn_tools_p7_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn minimal_png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&width.to_be_bytes());
    png.extend_from_slice(&height.to_be_bytes());
    png.extend_from_slice(&[8, 6, 0, 0, 0]);
    png.extend_from_slice(&[0, 0, 0, 0]);
    png.extend_from_slice(&0u32.to_be_bytes());
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&[0xAE, 0x42, 0x60, 0x82]);
    png
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, bytes).unwrap();
}

fn create_phase7_fixture(root: &Path) {
    write_file(
        root,
        "project.json",
        br#"{
            "format_version": 1,
            "game_id": "phase7_cli_demo",
            "title_key": "game.title",
            "entry_label": "start",
            "default_locale": "en",
            "locales": ["en"],
            "asset_root": "assets",
            "vars": {
                "flag_seen": false
            }
        }"#,
    );
    write_file(
        root,
        "story.json",
        br#"{
            "labels": {
                "start": "n0"
            },
            "nodes": [
                { "id": "n0", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
                { "id": "n1", "kind": "say", "speaker": "nadia", "text": "dlg.hello" },
                { "id": "n2", "kind": "set", "name": "flag_seen", "expr": "true" },
                { "id": "n3", "kind": "end" }
            ]
        }"#,
    );
    write_file(
        root,
        "catalogs/actors.json",
        br#"{
            "actors": [
                {
                    "id": "nadia",
                    "name_key": "actor.nadia",
                    "outfit_var": "nadia_outfit",
                    "pose_var": "nadia_pose",
                    "default_outfit": "apron",
                    "default_pose": "idle",
                    "outfits": [
                        { "id": "apron", "layers": [{ "slot": "base", "asset": "sp_nadia", "z": 0 }] }
                    ],
                    "poses": [
                        { "id": "idle", "asset": "sp_nadia" }
                    ],
                    "stats": [
                        { "id": "trust", "var": "nadia_trust", "min": 0, "max": 100, "default": 10 }
                    ]
                }
            ]
        }"#,
    );
    write_file(
        root,
        "catalogs/world.json",
        br#"{
            "location_var": "player_loc",
            "default_location": "cafe",
            "locations": [
                { "id": "cafe", "name_key": "loc.cafe", "background_asset": "bg_cafe", "exits": [] }
            ]
        }"#,
    );
    write_file(
        root,
        "catalogs/sim.json",
        br#"{
            "currencies": [
                { "id": "egp", "name_key": "cur.egp", "balance_var": "bal_egp", "default_balance": 100, "max_balance": 9999 }
            ]
        }"#,
    );
    write_file(
        root,
        "i18n/en.json",
        br#"{
            "game.title": "Phase 7 Demo",
            "dlg.hello": "Good evening.",
            "actor.nadia": "Nadia",
            "nadia": "Nadia",
            "loc.cafe": "Last Night Cafe",
            "cur.egp": "EGP"
        }"#,
    );
    write_file(
        root,
        "assets/assets.json",
        br#"{
            "assets": [
                { "id": "bg_cafe", "path": "bg_cafe.png", "kind": "background" },
                { "id": "sp_nadia", "path": "sp_nadia.png", "kind": "background" }
            ]
        }"#,
    );
    write_file(root, "assets/bg_cafe.png", &minimal_png_bytes(64, 36));
    write_file(root, "assets/sp_nadia.png", &minimal_png_bytes(32, 48));
}

#[test]
fn cli_parses_compile_bundle_and_pack_archive_and_rejects_misuse() {
    let cmd = parse_args(["compile", "proj", "--bundle", "out.vnbundle", "--json"]).unwrap();
    assert_eq!(
        cmd,
        CliCommand::Compile {
            project_dir: PathBuf::from("proj"),
            out: None,
            bundle: Some(PathBuf::from("out.vnbundle")),
            json: true,
        }
    );

    let cmd = parse_args([
        "pack",
        "proj",
        "--out",
        "manifest.json",
        "--archive",
        "assets.vnpak",
    ])
    .unwrap();
    assert_eq!(
        cmd,
        CliCommand::Pack {
            project_dir: PathBuf::from("proj"),
            out: Some(PathBuf::from("manifest.json")),
            archive: Some(PathBuf::from("assets.vnpak")),
            json: false,
        }
    );

    // Misplaced flags rejected with Usage error.
    assert!(matches!(
        parse_args(["compile", "proj", "--archive", "a.vnpak"]),
        Err(ToolError::Usage { .. })
    ));
    assert!(matches!(
        parse_args(["pack", "proj", "--bundle", "a.vnbundle"]),
        Err(ToolError::Usage { .. })
    ));
    assert!(matches!(
        parse_args(["validate", "proj", "--bundle", "a.vnbundle"]),
        Err(ToolError::Usage { .. })
    ));
    assert!(matches!(
        parse_args(["compile", "proj", "--bundle"]),
        Err(ToolError::Usage { .. })
    ));
    assert!(matches!(
        parse_args(["pack", "proj", "--archive"]),
        Err(ToolError::Usage { .. })
    ));

    let bad = run_from_args(["compile", "proj", "--bundle"]);
    assert_eq!(bad.exit_code, EXIT_USAGE_OR_IO);
}

#[test]
fn compile_bundle_and_pack_archive_roundtrip_deterministic() {
    let root = fresh_temp_dir("roundtrip");
    let proj = root.join("proj");
    create_phase7_fixture(&proj);

    let out_dir = root.join("out");
    let bundle_1 = out_dir.join("game1.vnbundle");
    let bundle_2 = out_dir.join("game2.vnbundle");
    let report_path = out_dir.join("report.json");
    let manifest_path = out_dir.join("manifest.json");
    let archive_1 = out_dir.join("assets1.vnpak");
    let archive_2 = out_dir.join("assets2.vnpak");

    // 1. CLI `compile --bundle --out --json`
    let c1 = run_from_args([
        "compile",
        proj.to_str().unwrap(),
        "--out",
        report_path.to_str().unwrap(),
        "--bundle",
        bundle_1.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        c1.exit_code, EXIT_SUCCESS,
        "stdout={} stderr={}",
        c1.stdout, c1.stderr
    );
    assert!(c1.stdout.contains("\"bundle\":{"));

    let c2 = run_from_args([
        "compile",
        proj.to_str().unwrap(),
        "--bundle",
        bundle_2.to_str().unwrap(),
    ]);
    assert_eq!(c2.exit_code, EXIT_SUCCESS, "stderr={}", c2.stderr);
    assert!(c2.stdout.contains("vnbundle="));

    // Determinism: two independent compilations produce identical `.vnbundle` bytes & hash.
    let b1 = std::fs::read(&bundle_1).unwrap();
    let b2 = std::fs::read(&bundle_2).unwrap();
    assert_eq!(b1, b2);
    assert_eq!(fnv1a64(&b1), fnv1a64(&b2));

    // Loaded `.vnbundle` preserves every catalog & program content hash identically.
    let compiled = compile_project(&proj).unwrap();
    let loaded = read_bundle_file(&bundle_1).unwrap();
    assert_eq!(loaded.game_id, compiled.game_id);
    assert_eq!(
        loaded.content.program.content_hash(),
        compiled.report.program_hash
    );
    assert_eq!(
        loaded.content.actors.content_hash(),
        compiled.report.actors_hash
    );
    assert_eq!(
        loaded.content.world.content_hash(),
        compiled.report.world_hash
    );
    assert_eq!(loaded.content.sim.content_hash(), compiled.report.sim_hash);

    // 2. CLI `pack --archive --out --json`
    let p1 = run_from_args([
        "pack",
        proj.to_str().unwrap(),
        "--out",
        manifest_path.to_str().unwrap(),
        "--archive",
        archive_1.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        p1.exit_code, EXIT_SUCCESS,
        "stdout={} stderr={}",
        p1.stdout, p1.stderr
    );
    assert!(p1.stdout.contains("\"archive\":{"));

    let packed = pack_assets_archive(&proj, None, Some(&archive_2)).unwrap();
    let summary = packed.archive.expect("archive summary present");
    assert_eq!(summary.entry_count, packed.manifest.assets.len());

    // Determinism: two independent packs produce identical `.vnpak` bytes & hash.
    let a1 = std::fs::read(&archive_1).unwrap();
    let a2 = std::fs::read(&archive_2).unwrap();
    assert_eq!(a1, a2);
    assert_eq!(fnv1a64(&a1), fnv1a64(&a2));

    // Every packed asset is readable from both file-backed and bytes-backed PakArchive.
    let disk_pak = PakArchive::open(&archive_1).unwrap();
    let mem_pak = PakArchive::from_bytes(a1).unwrap();
    assert_eq!(disk_pak.len(), packed.manifest.assets.len());
    for asset in &packed.manifest.assets {
        let on_disk = std::fs::read(proj.join(&asset.path)).unwrap();
        assert_eq!(disk_pak.read_entry(&asset.id).unwrap(), on_disk);
        assert_eq!(mem_pak.read_entry(&asset.id).unwrap(), on_disk);
    }

    let _ = std::fs::remove_dir_all(&root);
}
