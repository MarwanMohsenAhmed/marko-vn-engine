//! Phase C verification suite covering all 5 architectural & product complaints:
//! 1. Placeholders removed or replaced with honest typed errors
//! 2. Engine separation (`vn-app` depends on `vn-player`, never `vn-editor-core` / `vn-editor-app`)
//! 3. Project creation (`Workspace::create` validates, compiles, boots, refuses non-empty/symlinks)
//! 4. Windows EXE build & packaging (`build_and_export_windows_package` with fake exe + loud failures)
//! 5. Asset import (validation, manifest update, traversal/symlink rejection) & i18n CSV/JSON round-trip

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use vn_editor_core::{
    build_and_export_windows_package, export_android_pack, export_web_pack, import_asset,
    BudgetLimits, EditorError, NewProjectOptions, PlaySession, WindowsBuildOptions, Workspace,
};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vn-phase-c-{label}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Builds a minimal valid PNG byte buffer (signature + IHDR + IEND).
fn minimal_valid_png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&[8, 6, 0, 0, 0]);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(b"IEND");
    out.extend_from_slice(&[0xAE, 0x42, 0x60, 0x82]);
    out
}

/// Builds a minimal valid OggS header buffer.
fn minimal_valid_ogg() -> Vec<u8> {
    let mut out = Vec::from(&b"OggS"[..]);
    out.extend_from_slice(&[0u8; 32]);
    out
}

#[test]
fn vn_app_manifest_never_depends_on_editor_crates() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vn-app/Cargo.toml");
    let raw = std::fs::read_to_string(&manifest_path).expect("read vn-app Cargo.toml");
    assert!(
        !raw.contains("vn-editor-core"),
        "vn-app must not depend on vn-editor-core"
    );
    assert!(
        !raw.contains("vn-editor-app"),
        "vn-app must not depend on vn-editor-app"
    );
    assert!(
        raw.contains("vn-player"),
        "vn-app must depend on shared vn-player crate"
    );
}

#[test]
fn workspace_create_story_and_graph_projects_validate_compile_and_boot() {
    for use_graph_file in [false, true] {
        let label = if use_graph_file {
            "create-graph"
        } else {
            "create-story"
        };
        let dir = temp_dir(label);
        let opts = NewProjectOptions {
            game_id: format!("starter_{}", if use_graph_file { "graph" } else { "story" }),
            title: "Starter Project".to_string(),
            default_locale: "en".to_string(),
            extra_locales: vec!["fr".to_string()],
            use_graph_file,
            overwrite: false,
        };

        let mut ws = Workspace::create(&dir, &opts).expect("create workspace");
        assert!(dir.join("project.json").is_file());
        assert!(dir.join("assets/assets.json").is_file());
        assert!(dir.join("i18n/en.json").is_file());
        assert!(dir.join("i18n/fr.json").is_file());
        assert!(dir.join("ui/theme.json").is_file());
        assert!(dir.join("ui/screens/dialogue.json").is_file());
        assert!(dir.join("scripts/sample.rhai").is_file());
        if use_graph_file {
            assert!(dir.join("graph.json").is_file());
        } else {
            assert!(dir.join("story.json").is_file());
        }

        let diags = ws.revalidate();
        assert!(
            !diags.has_errors(),
            "created project must validate with 0 errors: {diags:?}"
        );

        let compiled = ws.compile().expect("created project must compile");
        let mut session = PlaySession::from_compiled(&compiled, ws.i18n().to_localizer(), "en", 1)
            .expect("boot created project");
        assert!(session
            .last_output()
            .and_then(|o| o.frame.as_ref())
            .is_some());
        session.continue_step().expect("advance opening frame");

        // Refusing non-empty directory without overwrite=true
        let err = Workspace::create(&dir, &opts)
            .expect_err("must refuse non-empty dir without overwrite");
        assert!(matches!(err, EditorError::TargetNotEmpty { .. }));

        // Succeeding with overwrite=true
        let mut overwrite_opts = opts.clone();
        overwrite_opts.overwrite = true;
        Workspace::create(&dir, &overwrite_opts).expect("overwrite=true succeeds");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn workspace_create_rejects_unsafe_game_id_locale_and_symlink_target() {
    let dir = temp_dir("create-bad");
    let bad_id = NewProjectOptions {
        game_id: "../escape".to_string(),
        ..NewProjectOptions::default()
    };
    assert!(Workspace::create(&dir, &bad_id).is_err());

    let bad_loc = NewProjectOptions {
        default_locale: "../etc".to_string(),
        ..NewProjectOptions::default()
    };
    assert!(Workspace::create(&dir, &bad_loc).is_err());

    #[cfg(unix)]
    {
        let real_target = temp_dir("symlink-real");
        let link_path = dir.join("linked-project");
        std::os::unix::fs::symlink(&real_target, &link_path).expect("create symlink");
        let err = Workspace::create(&link_path, &NewProjectOptions::default())
            .expect_err("must reject symlinked target dir");
        assert!(err.to_string().to_lowercase().contains("symlink"));
        let _ = std::fs::remove_dir_all(&real_target);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn windows_package_export_with_fake_exe_creates_bootable_folder_and_fails_loudly_on_bad_build() {
    let proj_dir = temp_dir("win-proj");
    let out_dir = temp_dir("win-out");
    let fake_exe_dir = temp_dir("win-exe");
    let fake_exe = fake_exe_dir.join("vn-app.exe");
    std::fs::write(&fake_exe, b"MZ-FAKE-VN-APP-BINARY-FOR-PACKAGING-TEST").expect("write fake exe");

    let ws = Workspace::create(&proj_dir, &NewProjectOptions::default()).expect("create project");
    // Import a valid PNG asset so assets/ and .vnpak are non-empty.
    let src_png = fake_exe_dir.join("bg_cafe.png");
    std::fs::write(&src_png, minimal_valid_png(1280, 720)).expect("write png");
    import_asset(
        &proj_dir,
        &src_png,
        Some("bg_cafe"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect("import valid png");

    let opts = WindowsBuildOptions {
        cargo_manifest_dir: None,
        prebuilt_exe: Some(fake_exe.clone()),
        release: true,
        target: None,
        include_assets_dir: true,
    };
    let report = build_and_export_windows_package(&ws, &out_dir, &opts, &BudgetLimits::default())
        .expect("package windows folder");

    assert!(out_dir.join("vn-app.exe").is_file());
    assert!(report.exe_path.as_deref() == Some(out_dir.join("vn-app.exe").as_path()));
    assert!(report.bundles.bundle_path.is_file());
    assert!(report.bundles.pak_path.is_file());
    assert!(report.report_path.is_file());
    assert!(report.readme_path.is_file());
    assert!(out_dir.join("manifest.json").is_file());
    assert!(out_dir.join("launch.bat").is_file());
    assert!(out_dir.join("assets/bg_cafe.png").is_file());

    // Prove the exported Windows folder is actually bootable by vn-player!
    let booted = PlaySession::open_bundle_dir(&out_dir, Some("en"), 1)
        .expect("exported windows bundle folder must boot in vn-player");
    assert!(booted
        .last_output()
        .and_then(|o| o.frame.as_ref())
        .is_some());
    let png_bytes = booted
        .read_asset_bytes("bg_cafe")
        .expect("read packaged asset from bundle dir");
    assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    // Missing prebuilt exe must fail loudly.
    let bad_prebuilt = WindowsBuildOptions {
        prebuilt_exe: Some(fake_exe_dir.join("does-not-exist.exe")),
        ..opts.clone()
    };
    let err =
        build_and_export_windows_package(&ws, &out_dir, &bad_prebuilt, &BudgetLimits::default())
            .expect_err("missing prebuilt exe must fail loudly");
    assert!(matches!(err, EditorError::ExportBuildFailed { .. }));

    // Empty 0-byte exe must fail loudly.
    let empty_exe = fake_exe_dir.join("empty.exe");
    std::fs::write(&empty_exe, b"").expect("write 0-byte exe");
    let zero_prebuilt = WindowsBuildOptions {
        prebuilt_exe: Some(empty_exe),
        ..opts
    };
    let err =
        build_and_export_windows_package(&ws, &out_dir, &zero_prebuilt, &BudgetLimits::default())
            .expect_err("empty exe must fail loudly");
    assert!(matches!(err, EditorError::ExportBuildFailed { .. }));

    // Failing cargo build (non-cargo manifest dir) must fail loudly.
    let bad_cargo = WindowsBuildOptions {
        cargo_manifest_dir: Some(fake_exe_dir.clone()),
        prebuilt_exe: None,
        release: false,
        target: None,
        include_assets_dir: true,
    };
    let err = build_and_export_windows_package(&ws, &out_dir, &bad_cargo, &BudgetLimits::default())
        .expect_err("failed cargo build must fail loudly");
    assert!(matches!(err, EditorError::ExportBuildFailed { .. }));

    let _ = std::fs::remove_dir_all(&proj_dir);
    let _ = std::fs::remove_dir_all(&out_dir);
    let _ = std::fs::remove_dir_all(&fake_exe_dir);
}

#[test]
fn asset_import_validates_headers_budget_manifest_and_blocks_escapes() {
    let proj_dir = temp_dir("asset-proj");
    let src_dir = temp_dir("asset-src");
    let _ws = Workspace::create(&proj_dir, &NewProjectOptions::default()).expect("create project");

    // 1. Valid PNG + valid OGG
    let png = src_dir.join("hero_bg.png");
    std::fs::write(&png, minimal_valid_png(1280, 720)).expect("write png");
    let imported_png = import_asset(
        &proj_dir,
        &png,
        Some("bg_hero"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect("import png");
    assert_eq!(imported_png.id, "bg_hero");
    assert_eq!(imported_png.rel_path, "assets/hero_bg.png");
    assert_eq!(imported_png.dimensions, Some((1280, 720)));
    assert!(proj_dir.join("assets/hero_bg.png").is_file());

    let ogg = src_dir.join("cafe_theme.ogg");
    std::fs::write(&ogg, minimal_valid_ogg()).expect("write ogg");
    let imported_ogg =
        import_asset(&proj_dir, &ogg, None, None, &BudgetLimits::default()).expect("import ogg");
    assert_eq!(imported_ogg.kind, "audio");
    assert_eq!(imported_ogg.rel_path, "assets/cafe_theme.ogg");

    // Manifest updated with both entries
    let manifest_raw =
        std::fs::read_to_string(proj_dir.join("assets/assets.json")).expect("read assets.json");
    assert!(manifest_raw.contains("bg_hero"));
    assert!(manifest_raw.contains("cafe_theme"));

    // 2. Spoofed PNG header rejected
    let fake_png = src_dir.join("spoof.png");
    std::fs::write(&fake_png, b"NOT_A_PNG_AT_ALL_1234567890").expect("write spoof");
    let err = import_asset(&proj_dir, &fake_png, None, None, &BudgetLimits::default())
        .expect_err("spoofed png must be rejected");
    assert!(matches!(err, EditorError::InvalidAsset(_)));

    // 3. Oversized 4K background rejected by weak-device budget cap
    let huge_bg = src_dir.join("huge_4k.png");
    std::fs::write(&huge_bg, minimal_valid_png(3840, 2160)).expect("write 4k png");
    let err = import_asset(
        &proj_dir,
        &huge_bg,
        Some("bg_4k"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect_err("4K background must be rejected");
    assert!(matches!(err, EditorError::InvalidAsset(_)));

    // 4. Unsupported extension rejected
    let exe = src_dir.join("malware.exe");
    std::fs::write(&exe, b"MZ...").expect("write exe");
    let err = import_asset(&proj_dir, &exe, None, None, &BudgetLimits::default())
        .expect_err("unsupported extension must be rejected");
    assert!(matches!(err, EditorError::InvalidAsset(_)));

    // 5. Symlink source rejected
    #[cfg(unix)]
    {
        let link_png = src_dir.join("link.png");
        std::os::unix::fs::symlink(&png, &link_png).expect("create symlink");
        let err = import_asset(&proj_dir, &link_png, None, None, &BudgetLimits::default())
            .expect_err("symlink source must be rejected");
        assert!(matches!(err, EditorError::InvalidAsset(_)));
    }

    let _ = std::fs::remove_dir_all(&proj_dir);
    let _ = std::fs::remove_dir_all(&src_dir);
}

#[test]
fn i18n_csv_and_json_roundtrip_is_lossless_and_reports_missing_extra_keys() {
    let proj_dir = temp_dir("i18n-rt");
    let opts = NewProjectOptions {
        default_locale: "en".to_string(),
        extra_locales: vec!["ar".to_string()],
        ..NewProjectOptions::default()
    };
    let mut ws = Workspace::create(&proj_dir, &opts).expect("create project");

    // Populate values with commas, quotes, newlines, placeholders, and Unicode (\u{...} escapes only).
    let arabic_greeting = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}, {player}!\n\"Line 2\"";
    ws.i18n_mut().set(
        "line.greeting",
        "en",
        Some("Hello, {player}!\n\"Welcome\"".to_string()),
    );
    ws.i18n_mut()
        .set("line.greeting", "ar", Some(arabic_greeting.to_string()));

    // 1. Lossless CSV export -> edit -> import
    let csv = ws.i18n().export_csv();
    let edited_csv = csv.replace("My Visual Novel", "Edited Title")
        + "extra.csv_key,\"Extra EN\",\"\u{0625}\u{0636}\u{0627}\u{0641}\u{064a}\"\n";
    // Drop one existing key row to test missing_keys reporting
    let edited_csv: String = edited_csv
        .lines()
        .filter(|l| !l.starts_with("story.choice.finish,"))
        .map(|l| format!("{l}\n"))
        .collect();

    let csv_report = ws
        .i18n_mut()
        .import_csv(&edited_csv)
        .expect("import edited csv");
    assert!(csv_report.extra_keys.contains(&"extra.csv_key".to_string()));
    assert!(csv_report
        .missing_keys
        .contains(&"story.choice.finish".to_string()));
    assert_eq!(
        ws.i18n().get("line.greeting", "en"),
        Some("Hello, {player}!\n\"Welcome\"")
    );
    assert_eq!(ws.i18n().get("line.greeting", "ar"), Some(arabic_greeting));

    // 2. Lossless JSON bundle export -> edit (add new locale `fr` + missing placeholder warning) -> import
    let json_bundle = ws.i18n().export_bundle_json();
    let fr_addition = r#""fr": { "game.title": "Projet Modifie", "line.greeting": "Bonjour sans placeholder" }, "#;
    let needle = "\"locales\": {";
    let pos = json_bundle
        .find(needle)
        .expect("exported bundle must contain locales object")
        + needle.len();
    let mut edited_json = String::with_capacity(json_bundle.len() + fr_addition.len());
    edited_json.push_str(&json_bundle[..pos]);
    edited_json.push_str(fr_addition);
    edited_json.push_str(&json_bundle[pos..]);

    let json_report = ws
        .i18n_mut()
        .import_bundle_json(&edited_json)
        .expect("import edited json");
    assert!(json_report.added_locales.contains(&"fr".to_string()));
    assert_eq!(ws.i18n().get("game.title", "fr"), Some("Projet Modifie"));
    assert!(
        !json_report.placeholder_warnings.is_empty(),
        "missing {{player}} placeholder in fr must produce a warning"
    );

    let _ = std::fs::remove_dir_all(&proj_dir);
}

#[test]
fn unsupported_web_and_android_exports_emit_no_files_even_on_fresh_project() {
    let proj_dir = temp_dir("unsup-proj");
    let out_web = temp_dir("unsup-web");
    let out_android = temp_dir("unsup-android");
    let ws = Workspace::create(&proj_dir, &NewProjectOptions::default()).expect("create project");

    assert!(matches!(
        export_web_pack(&ws, &out_web, &BudgetLimits::default()),
        Err(EditorError::UnsupportedExport { .. })
    ));
    assert!(matches!(
        export_android_pack(&ws, &out_android, &BudgetLimits::default()),
        Err(EditorError::UnsupportedExport { .. })
    ));
    assert_eq!(count_files(&out_web), 0);
    assert_eq!(count_files(&out_android), 0);

    let _ = std::fs::remove_dir_all(&proj_dir);
    let _ = std::fs::remove_dir_all(&out_web);
    let _ = std::fs::remove_dir_all(&out_android);
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| rd.count())
        .unwrap_or_default()
}

/// Builds a minimal valid baseline JPEG (SOI + APP0 + SOF0 + EOI) with the given dimensions.
fn minimal_valid_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8]; // SOI
                                    // APP0 (JFIF) segment of length 16
    out.extend_from_slice(&[
        0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00,
        0x01, 0x00, 0x00,
    ]);
    // SOF0 segment: length = 11 (2 len + 1 precision + 2 height + 2 width + 1 components + 3 comp info)
    out.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x01, 0x11, 0x00]);
    out.extend_from_slice(&[0xFF, 0xD9]); // EOI
    out
}

/// Builds a minimal valid VP8X WebP header with the given dimensions.
fn minimal_valid_webp_vp8x(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(30);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8X");
    out.extend_from_slice(&10u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]); // flags
    let w_minus_1 = (width - 1).to_le_bytes();
    let h_minus_1 = (height - 1).to_le_bytes();
    out.extend_from_slice(&w_minus_1[..3]);
    out.extend_from_slice(&h_minus_1[..3]);
    out
}

#[test]
fn packaged_bundle_boots_with_std_run_rhai_and_required_effects_and_mutates_state() {
    // 1. Project using `std.run_rhai` with a packaged `scripts/bonus.rhai` file.
    let rhai_proj = temp_dir("bundle-rhai-proj");
    let rhai_out = temp_dir("bundle-rhai-out");
    std::fs::create_dir_all(rhai_proj.join("i18n")).expect("mkdir i18n");
    std::fs::create_dir_all(rhai_proj.join("assets")).expect("mkdir assets");
    std::fs::create_dir_all(rhai_proj.join("scripts")).expect("mkdir scripts");

    std::fs::write(
        rhai_proj.join("project.json"),
        r#"{
  "format_version": 1,
  "game_id": "rhai_bundle_game",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "vars": { "score": 10 },
  "required_effects": [
    { "id": "std.run_rhai", "arg_kind": "named" }
  ],
  "locales": ["en"],
  "default_locale": "en",
  "asset_root": "assets"
}
"#,
    )
    .expect("write project.json");
    std::fs::write(
        rhai_proj.join("story.json"),
        r#"{
  "labels": { "start": "n_open" },
  "nodes": [
    {
      "id": "n_open",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.open"
    },
    {
      "id": "n_script",
      "kind": "host",
      "effect": "std.run_rhai",
      "args": { "script": "\"bonus\"" }
    },
    {
      "id": "n_after",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.after"
    },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    )
    .expect("write story.json");
    std::fs::write(
        rhai_proj.join("i18n/en.json"),
        r#"{
  "game.title": "Rhai Bundle Game",
  "actor.narrator": "Narrator",
  "story.open": "Before script.",
  "story.after": "After script."
}
"#,
    )
    .expect("write i18n");
    std::fs::write(rhai_proj.join("assets/assets.json"), "{ \"assets\": [] }\n")
        .expect("write assets.json");
    std::fs::write(
        rhai_proj.join("scripts/bonus.rhai"),
        "add_var(\"score\", 32);\n",
    )
    .expect("write bonus.rhai");

    // Source boot baseline
    let mut src_session = PlaySession::open_project(&rhai_proj, Some("en"), 7)
        .expect("source boot with std.run_rhai");
    src_session
        .continue_step()
        .expect("step through rhai node in source");
    let src_score_id = src_session
        .engine()
        .interner()
        .get("score")
        .expect("score id");
    assert_eq!(
        src_session.engine().state().get(src_score_id),
        Some(&vn_core::Value::Int(42))
    );

    // Package into bundle directory & boot from bundle
    let ws = Workspace::open(&rhai_proj).expect("open rhai workspace");
    vn_editor_core::export_windows_bundle(&ws, &rhai_out, None, &BudgetLimits::default())
        .expect("export windows bundle for rhai project");
    assert!(rhai_out.join("scripts/bonus.rhai").is_file());

    let mut bundle_session = PlaySession::open_bundle_dir(&rhai_out, Some("en"), 7)
        .expect("packaged bundle with std.run_rhai must boot");
    bundle_session
        .continue_step()
        .expect("step through packaged rhai node");
    let b_score_id = bundle_session
        .engine()
        .interner()
        .get("score")
        .expect("score id in bundle");
    assert_eq!(
        bundle_session.engine().state().get(b_score_id),
        Some(&vn_core::Value::Int(42)),
        "packaged bundle must execute scripts/bonus.rhai and mutate score to 42"
    );
    assert_eq!(
        bundle_session.engine().state_hash(),
        src_session.engine().state_hash(),
        "source boot and bundle boot must produce identical deterministic state hash"
    );

    // 2. Project with built-in `required_effects` (add_currency_fixed) boots & executes from bundle.
    let eff_proj = temp_dir("bundle-eff-proj");
    let eff_out = temp_dir("bundle-eff-out");
    std::fs::create_dir_all(eff_proj.join("i18n")).expect("mkdir i18n");
    std::fs::create_dir_all(eff_proj.join("assets")).expect("mkdir assets");
    std::fs::create_dir_all(eff_proj.join("catalogs")).expect("mkdir catalogs");

    std::fs::write(
        eff_proj.join("project.json"),
        r#"{
  "format_version": 1,
  "game_id": "eff_bundle_game",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "required_effects": [
    {
      "id": "grant_bonus_gold",
      "arg_kind": "none",
      "builtin": {
        "kind": "add_currency_fixed",
        "currency": "gold",
        "amount": 25
      }
    }
  ],
  "locales": ["en"],
  "default_locale": "en",
  "asset_root": "assets"
}
"#,
    )
    .expect("write project.json");
    std::fs::write(
        eff_proj.join("catalogs/sim.json"),
        r#"{
  "currencies": [
    {
      "id": "gold",
      "name_key": "currency.gold",
      "balance_var": "cur_gold",
      "default_balance": 100,
      "max_balance": 10000
    }
  ],
  "items": [],
  "shops": [],
  "loot_tables": [],
  "recipes": []
}
"#,
    )
    .expect("write sim.json");
    std::fs::write(
        eff_proj.join("story.json"),
        r#"{
  "labels": { "start": "n_open" },
  "nodes": [
    {
      "id": "n_open",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.open"
    },
    {
      "id": "n_bonus",
      "kind": "host",
      "effect": "grant_bonus_gold"
    },
    {
      "id": "n_done",
      "kind": "say",
      "speaker": "actor.narrator",
      "text": "story.after"
    },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    )
    .expect("write story.json");
    std::fs::write(
        eff_proj.join("i18n/en.json"),
        r#"{
  "game.title": "Eff Bundle Game",
  "currency.gold": "Gold",
  "actor.narrator": "Narrator",
  "story.open": "Before bonus.",
  "story.after": "After bonus."
}
"#,
    )
    .expect("write i18n");
    std::fs::write(eff_proj.join("assets/assets.json"), "{ \"assets\": [] }\n")
        .expect("write assets.json");

    let ws_eff = Workspace::open(&eff_proj).expect("open eff workspace");
    vn_editor_core::export_windows_bundle(&ws_eff, &eff_out, None, &BudgetLimits::default())
        .expect("export windows bundle for required_effects project");

    let mut eff_session = PlaySession::open_bundle_dir(&eff_out, Some("en"), 1)
        .expect("packaged bundle with built-in required_effects must boot");
    eff_session
        .continue_step()
        .expect("step through built-in required_effect node");
    let gold_var = eff_session
        .engine()
        .interner()
        .get("cur_gold")
        .expect("cur_gold var id");
    assert_eq!(
        eff_session.engine().state().get(gold_var),
        Some(&vn_core::Value::Int(125)),
        "built-in add_currency_fixed required_effect must execute from bundle"
    );

    let _ = std::fs::remove_dir_all(&rhai_proj);
    let _ = std::fs::remove_dir_all(&rhai_out);
    let _ = std::fs::remove_dir_all(&eff_proj);
    let _ = std::fs::remove_dir_all(&eff_out);
}

#[test]
fn jpeg_and_webp_dimension_caps_reject_oversized_or_malformed_and_accept_valid() {
    let proj_dir = temp_dir("bg-cap-proj");
    let src_dir = temp_dir("bg-cap-src");
    let _ws = Workspace::create(&proj_dir, &NewProjectOptions::default()).expect("create project");

    // 1. Oversized JPEG (3840x2160) rejected
    let huge_jpg = src_dir.join("bg_huge.jpg");
    std::fs::write(&huge_jpg, minimal_valid_jpeg(3840, 2160)).expect("write huge jpg");
    let err = import_asset(
        &proj_dir,
        &huge_jpg,
        Some("bg_huge_jpg"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect_err("oversized jpg background must be rejected");
    assert!(matches!(err, EditorError::InvalidAsset(_)));

    // 2. Malformed WebP (RIFF....WEBP without valid VP8/VP8L/VP8X chunk) rejected
    let bad_webp = src_dir.join("bg_bad.webp");
    std::fs::write(
        &bad_webp,
        b"RIFF\x20\x00\x00\x00WEBPJUNK00000000000000000000",
    )
    .expect("write malformed webp");
    let err = import_asset(
        &proj_dir,
        &bad_webp,
        Some("bg_bad_webp"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect_err("malformed webp without valid VP8/VP8L/VP8X chunk must be rejected");
    assert!(matches!(err, EditorError::InvalidAsset(_)));

    // 3. Valid JPEG (1280x720) accepted with parsed dimensions
    let ok_jpg = src_dir.join("bg_ok.jpeg");
    std::fs::write(&ok_jpg, minimal_valid_jpeg(1280, 720)).expect("write valid jpeg");
    let imported_jpg = import_asset(
        &proj_dir,
        &ok_jpg,
        Some("bg_ok_jpg"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect("valid 1280x720 jpeg must be accepted");
    assert_eq!(imported_jpg.dimensions, Some((1280, 720)));

    // 4. Valid WebP (1280x720 VP8X) accepted with parsed dimensions
    let ok_webp = src_dir.join("bg_ok.webp");
    std::fs::write(&ok_webp, minimal_valid_webp_vp8x(1280, 720)).expect("write valid webp");
    let imported_webp = import_asset(
        &proj_dir,
        &ok_webp,
        Some("bg_ok_webp"),
        Some("background"),
        &BudgetLimits::default(),
    )
    .expect("valid 1280x720 webp must be accepted");
    assert_eq!(imported_webp.dimensions, Some((1280, 720)));

    // 5. audit_project_assets passes for valid assets and flags malformed webp if dropped directly
    let ok_report = vn_editor_core::audit_project_assets(&proj_dir, &BudgetLimits::default());
    assert!(
        ok_report.passed(),
        "valid jpg+webp must pass audit: {:?}",
        ok_report.violations
    );
    std::fs::write(
        proj_dir.join("assets/bg_corrupt.webp"),
        b"RIFF\x20\x00\x00\x00WEBPJUNK00000000000000000000",
    )
    .expect("write corrupt webp directly");
    let bad_report = vn_editor_core::audit_project_assets(&proj_dir, &BudgetLimits::default());
    assert!(
        !bad_report.passed(),
        "audit_project_assets must reject background with unknown/unreadable dimensions"
    );

    let _ = std::fs::remove_dir_all(&proj_dir);
    let _ = std::fs::remove_dir_all(&src_dir);
}

#[test]
fn cargo_target_dir_helper_honors_env_and_symlinked_exe_is_rejected() {
    let ws_root = PathBuf::from("/workspace/demo");
    assert_eq!(
        vn_editor_core::resolve_cargo_target_dir(&ws_root, None),
        ws_root.join("target")
    );
    assert_eq!(
        vn_editor_core::resolve_cargo_target_dir(&ws_root, Some(std::ffi::OsStr::new(""))),
        ws_root.join("target")
    );
    assert_eq!(
        vn_editor_core::resolve_cargo_target_dir(
            &ws_root,
            Some(std::ffi::OsStr::new("custom-target"))
        ),
        ws_root.join("custom-target")
    );
    assert_eq!(
        vn_editor_core::resolve_cargo_target_dir(
            &ws_root,
            Some(std::ffi::OsStr::new("/var/tmp/cargo-target"))
        ),
        PathBuf::from("/var/tmp/cargo-target")
    );

    #[cfg(unix)]
    {
        let proj_dir = temp_dir("sym-exe-proj");
        let out_dir = temp_dir("sym-exe-out");
        let exe_dir = temp_dir("sym-exe-bin");
        let real_exe = exe_dir.join("real-vn-app.exe");
        let link_exe = exe_dir.join("linked-vn-app.exe");
        std::fs::write(&real_exe, b"MZ-REAL-FAKE-EXE").expect("write real exe");
        std::os::unix::fs::symlink(&real_exe, &link_exe).expect("create symlink exe");

        let ws = Workspace::create(&proj_dir, &NewProjectOptions::default()).expect("create ws");
        let err1 = vn_editor_core::export_windows_bundle(
            &ws,
            &out_dir,
            Some(&link_exe),
            &BudgetLimits::default(),
        )
        .expect_err("export_windows_bundle must reject symlinked exe");
        assert!(matches!(err1, EditorError::ExportBuildFailed { .. }));

        let opts = WindowsBuildOptions {
            prebuilt_exe: Some(link_exe),
            ..WindowsBuildOptions::default()
        };
        let err2 = build_and_export_windows_package(&ws, &out_dir, &opts, &BudgetLimits::default())
            .expect_err("build_and_export_windows_package must reject symlinked prebuilt_exe");
        assert!(matches!(err2, EditorError::ExportBuildFailed { .. }));

        let _ = std::fs::remove_dir_all(&proj_dir);
        let _ = std::fs::remove_dir_all(&out_dir);
        let _ = std::fs::remove_dir_all(&exe_dir);
    }
}
