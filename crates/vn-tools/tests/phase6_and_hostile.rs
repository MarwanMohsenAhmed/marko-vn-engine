//! Phase 6 feature & hostile test suite for `vn-tools` + `vn-i18n` integration.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::Value;
use vn_tools::cli::{execute_cli, parse_args, CliCommand, EXIT_SUCCESS, EXIT_VALIDATION_FAILURE};
use vn_tools::{
    code, compile_project, decoded_rgba_ram_bytes, export_voice_csv, pack_assets,
    parse_image_dimensions, run_playthrough, run_playthrough_update_hashes, validate_project,
    AssetKind, Gender, Locale, Severity,
};

static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let pid = std::process::id();
        let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("vn-tools-p6-{label}-{pid}-{seq}"));
        if path.exists() {
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(&full, bytes).expect("write file");
}

/// Builds a minimal valid PNG header with exact `(width, height)`.
fn make_png(width: u32, height: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0]);
    b
}

/// Builds a minimal valid JPEG header with SOF0 marker and exact `(width, height)`.
fn make_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&[1, 1, 0x11, 0]);
    b
}

/// Builds a minimal valid BMP header with exact `(width, height)`.
fn make_bmp(width: i32, height: i32) -> Vec<u8> {
    let mut b = vec![b'B', b'M'];
    b.extend_from_slice(&[0u8; 12]); // file size + reserved + offset
    b.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b
}

/// Builds a minimal valid GIF89a header with exact `(width, height)`.
fn make_gif(width: u16, height: u16) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b
}

/// Builds a minimal valid WebP VP8X header with exact `(width, height)`.
fn make_webp_vp8x(width: u32, height: u32) -> Vec<u8> {
    let w = width - 1;
    let h = height - 1;
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&22u32.to_le_bytes());
    b.extend_from_slice(b"WEBP");
    b.extend_from_slice(b"VP8X");
    b.extend_from_slice(&10u32.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0, 0]); // flags
    b.push((w & 0xFF) as u8);
    b.push(((w >> 8) & 0xFF) as u8);
    b.push(((w >> 16) & 0xFF) as u8);
    b.push((h & 0xFF) as u8);
    b.push(((h >> 8) & 0xFF) as u8);
    b.push(((h >> 16) & 0xFF) as u8);
    b
}

/// Builds a minimal valid Phase 6 project with clean staging and configurable extra files.
fn build_minimal_project(root: &Path) {
    write_file(
        root,
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "p6_demo",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "locales": ["en", "ar"],
  "default_locale": "en",
  "asset_root": "assets"
}
"#,
    );
    write_file(
        root,
        "story.json",
        br#"{
  "labels": { "start": "n_bg" },
  "nodes": [
    { "id": "n_bg", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_say", "kind": "say", "text": "line.hello" },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    );
    write_file(
        root,
        "i18n/en.json",
        br#"{
  "game.title": "Phase 6 Demo",
  "line.hello": "Welcome to the cafe."
}
"#,
    );
    write_file(
        root,
        "i18n/ar.json",
        "{\n  \"game.title\": \"\u{0639}\u{0631}\u{0636}\",\n  \"line.hello\": \"\u{0623}\u{0647}\u{0644}\u{0627}\"\n}\n"
            .as_bytes(),
    );
    write_file(
        root,
        "assets/assets.json",
        br#"{
  "assets": [
    { "id": "bg_cafe", "kind": "background", "path": "bg_cafe.png" }
  ]
}
"#,
    );
    write_file(root, "assets/bg_cafe.png", &make_png(64, 32));
}

// ---------------------------------------------------------------------------
// 1. Image header dimensions + decoded RGBA RAM budget + auto asset manifest
// ---------------------------------------------------------------------------

#[test]
fn image_dimensions_parser_all_formats_and_hostile_inputs() {
    assert_eq!(
        parse_image_dimensions(&make_png(1920, 1080)),
        Some((1920, 1080))
    );
    assert_eq!(
        parse_image_dimensions(&make_jpeg(800, 600)),
        Some((800, 600))
    );
    assert_eq!(
        parse_image_dimensions(&make_bmp(320, -240)),
        Some((320, 240))
    );
    assert_eq!(parse_image_dimensions(&make_gif(128, 64)), Some((128, 64)));
    assert_eq!(
        parse_image_dimensions(&make_webp_vp8x(512, 256)),
        Some((512, 256))
    );

    assert_eq!(decoded_rgba_ram_bytes(1920, 1080), 1920 * 1080 * 4);
    // Overflow safety: never panics or wraps.
    assert_eq!(decoded_rgba_ram_bytes(u32::MAX, u32::MAX), u64::MAX);

    // Hostile truncated / corrupted / zero-dimension inputs must return None without panicking.
    assert_eq!(parse_image_dimensions(b""), None);
    assert_eq!(parse_image_dimensions(b"\x89PNG\r\n\x1a\n"), None);
    assert_eq!(parse_image_dimensions(&make_png(0, 100)), None);
    assert_eq!(parse_image_dimensions(&make_jpeg(0, 10)), None);
    assert_eq!(parse_image_dimensions(b"\xFF\xD8\xFF\xE0\x00\x00"), None);
    assert_eq!(parse_image_dimensions(b"RIFF\x04\x00\x00\x00WEBP"), None);
    assert_eq!(parse_image_dimensions(b"BM\x00\x00"), None);
    assert_eq!(parse_image_dimensions(b"GIF89a\x00"), None);
    assert_eq!(parse_image_dimensions(b"not an image at all"), None);
}

#[test]
fn auto_asset_manifest_and_ram_budget_enforcement() {
    let dir = TempDir::new("auto_assets_ram");
    build_minimal_project(dir.path());
    // Delete assets/assets.json to trigger auto asset discovery!
    fs::remove_file(dir.path().join("assets/assets.json")).expect("remove assets.json");
    write_file(dir.path(), "assets/bg_cafe.png", &make_png(100, 50));
    write_file(dir.path(), "assets/voice/line1.ogg", b"OggS-fake-audio");

    // Configure strict RAM budget + max_texture_dim that passes for 100x50 (20,000 bytes).
    write_file(
        dir.path(),
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "p6_auto",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "locales": ["en", "ar"],
  "default_locale": "en",
  "asset_root": "assets",
  "asset_budgets": {
    "policy": "error",
    "total_max_decoded_ram_bytes": 25000,
    "per_kind_max_decoded_ram_bytes": { "background": 25000 },
    "max_texture_dim": 128
  }
}
"#,
    );
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": { "start": "n_bg" },
  "nodes": [
    { "id": "n_bg", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_say", "kind": "say", "text": "line.hello", "voice": "voice/line1" },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    );

    let compiled = compile_project(dir.path()).expect("auto_assets should compile cleanly");
    assert_eq!(compiled.assets.assets.len(), 2);
    assert_eq!(compiled.assets.total_decoded_ram_bytes, 100 * 50 * 4);
    assert_eq!(
        compiled
            .assets
            .per_kind_decoded_ram_bytes
            .get(&AssetKind::Background),
        Some(&(100 * 50 * 4))
    );
    let bg = compiled
        .assets
        .assets
        .iter()
        .find(|a| a.id == "bg_cafe")
        .expect("bg_cafe auto-discovered");
    assert_eq!(bg.width, Some(100));
    assert_eq!(bg.height, Some(50));
    assert_eq!(bg.decoded_ram_bytes, 20_000);

    // Hostile: replace bg_cafe.png with 256x256 (262,144 bytes RAM, dim 256 > 128) -> errors!
    write_file(dir.path(), "assets/bg_cafe.png", &make_png(256, 256));
    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    let ram_errors: Vec<_> = diags
        .items()
        .iter()
        .filter(|d| d.code == code::ASSET_RAM_BUDGET_EXCEEDED && d.severity == Severity::Error)
        .collect();
    assert!(
        ram_errors.len() >= 3,
        "expected total RAM, per-kind RAM, and max_texture_dim errors, got {ram_errors:?}"
    );

    // Pack manifest JSON includes decoded RAM fields.
    write_file(dir.path(), "assets/bg_cafe.png", &make_png(64, 32));
    let packed = pack_assets(dir.path(), None).expect("pack_assets succeeds");
    let json = packed.manifest.to_json();
    assert!(json.contains("\"total_decoded_ram_bytes\":8192"));
    assert!(json.contains("\"width\":64"));
    assert!(json.contains("\"height\":32"));
}

// ---------------------------------------------------------------------------
// 2. vars defaults (project.json#vars + vars.json) & collision checks
// ---------------------------------------------------------------------------

#[test]
fn var_defaults_synthesize_entry_sets_and_reject_collisions() {
    let dir = TempDir::new("var_defaults");
    build_minimal_project(dir.path());
    write_file(
        dir.path(),
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "p6_vars",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "locales": ["en", "ar"],
  "default_locale": "en",
  "asset_root": "assets",
  "vars": {
    "player_name": "Nadia",
    "coffee_cups": 2,
    "is_vip": true
  }
}
"#,
    );
    write_file(
        dir.path(),
        "vars.json",
        br#"{
  "tip_ratio": 0.15,
  "active_note": null
}
"#,
    );
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": { "start": "n_bg", "vip_path": "n_vip", "done": "n_end" },
  "nodes": [
    { "id": "n_bg", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_chk", "kind": "jump_if", "condition": "is_vip && coffee_cups == 2", "target": "vip_path" },
    { "id": "n_jmp_done", "kind": "jump", "target": "done" },
    { "id": "n_vip", "kind": "say", "text": "line.hello", "args": { "name": "player_name" } },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/en.json",
        br#"{
  "game.title": "Vars Demo",
  "line.hello": "Welcome {{literal}}, {name}!"
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/ar.json",
        "{\n  \"game.title\": \"\u{0639}\u{0631}\u{0636}\",\n  \"line.hello\": \"\u{0623}\u{0647}\u{0644}\u{0627} {{literal}}, {name}!\"\n}\n"
            .as_bytes(),
    );

    let compiled = compile_project(dir.path()).expect("var_defaults project compiles");
    assert_eq!(compiled.var_defaults.len(), 5);
    let cups_id = compiled
        .interner
        .get("coffee_cups")
        .expect("coffee_cups id");
    assert_eq!(compiled.var_defaults.get(&cups_id), Some(&Value::Int(2)));

    // Execute playthrough: verifies synthesized entry Sets ran BEFORE `start`, so `is_vip && coffee_cups == 2` is true and lands on `n_vip`!
    write_file(
        dir.path(),
        "play.json",
        br#"{
  "seed": 7,
  "steps": [
    { "command": "continue", "expect": { "frame_kind": "say", "frame_node": "n_vip" } },
    { "command": "continue", "expect": { "frame_kind": "end" } }
  ]
}
"#,
    );
    let trace = run_playthrough(dir.path(), &dir.path().join("play.json"))
        .expect("var_defaults playthrough passes");
    assert_eq!(trace.steps.len(), 2);

    // Hostile: collision between vars.json and project.json#vars -> MANIFEST_DUPLICATE_ENTRY
    write_file(dir.path(), "vars.json", br#"{ "coffee_cups": 9 }"#);
    let diags = validate_project(dir.path());
    assert!(
        diags
            .items()
            .iter()
            .any(|d| d.code == code::MANIFEST_DUPLICATE_ENTRY),
        "expected duplicate var_defaults diagnostic, got {diags:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Phase 6 schema: std.* builtins, recipes, clues, Switch, Call params, AddVar, Let, pose_templates
// ---------------------------------------------------------------------------

#[test]
fn phase6_schema_builtins_recipes_clues_switch_call_and_pose_templates() {
    let dir = TempDir::new("p6_schema");
    write_file(
        dir.path(),
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "p6_full",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "locales": ["en"],
  "default_locale": "en",
  "asset_root": "assets",
  "auto_assets": true,
  "vars": { "score": 0 }
}
"#,
    );
    write_file(dir.path(), "assets/bg_cafe.png", &make_png(64, 32));
    write_file(
        dir.path(),
        "assets/actors/layla/neutral.png",
        &make_png(32, 64),
    );
    write_file(
        dir.path(),
        "assets/actors/layla/smile.png",
        &make_png(33, 64),
    );
    write_file(
        dir.path(),
        "assets/actors/layla/custom_angry.png",
        &make_png(34, 64),
    );
    write_file(
        dir.path(),
        "assets/actors/layla/apron.png",
        &make_png(35, 64),
    );

    write_file(
        dir.path(),
        "catalogs/actors.json",
        br#"{
  "pose_templates": {
    "standard": {
      "asset_pattern": "actors/{actor}/{pose}",
      "poses": ["neutral", "smile", "angry"]
    }
  },
  "actors": [
    {
      "id": "layla",
      "name_key": "actor.layla",
      "outfit_var": "layla_outfit",
      "pose_var": "layla_pose",
      "default_outfit": "apron",
      "default_pose": "neutral",
      "pose_template": "standard",
      "poses": [
        { "id": "angry", "asset": "actors/layla/custom_angry" }
      ],
      "outfits": [
        { "id": "apron", "layers": [{ "slot": "body", "asset": "actors/layla/apron", "z": 1 }] }
      ],
      "stats": [
        { "id": "bond", "var": "layla_bond", "min": 0, "max": 100, "default": 5 }
      ]
    }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "catalogs/world.json",
        br#"{
  "clues": [
    {
      "id": "clue_receipt",
      "title_key": "clue.receipt.title",
      "body_key": "clue.receipt.body",
      "tags": ["cafe", "night"]
    }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "catalogs/sim.json",
        br#"{
  "currencies": [
    { "id": "egp", "name_key": "cur.egp", "balance_var": "bal_egp", "default_balance": 100, "max_balance": 9999 }
  ],
  "items": [
    { "id": "beans", "name_key": "item.beans", "count_var": "inv_beans", "default_count": 2, "max_stack": 50, "sell_permille": 500 },
    { "id": "espresso", "name_key": "item.espresso", "count_var": "inv_espresso", "default_count": 0, "max_stack": 50, "sell_permille": 500 }
  ],
  "recipes": [
    {
      "id": "brew_espresso",
      "inputs": [{ "item": "beans", "qty": 1 }],
      "currency_costs": [{ "currency": "egp", "amount": 5 }],
      "outputs": [{ "item": "espresso", "qty": 1 }],
      "time_cost": 3
    }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/en.json",
        br#"{
  "game.title": "Full P6",
  "actor.layla": "Layla",
  "clue.receipt.title": "Receipt",
  "clue.receipt.body": "Stamped at 11pm.",
  "cur.egp": "EGP",
  "item.beans": "Beans",
  "item.espresso": "Espresso",
  "line.high": "High score: {s}",
  "line.sub": "Bonus {x}"
}
"#,
    );
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": {
    "start": "n_scene",
    "sub_bonus": { "target": "n_sub_let", "params": ["bonus"] },
    "branch_high": "n_say_high",
    "branch_end": "n_end"
  },
  "nodes": [
    { "id": "n_scene", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_add", "kind": "add_var", "name": "score", "delta": "10" },
    { "id": "n_craft", "kind": "host", "effect": "std.craft", "args": { "recipe": "@brew_espresso" } },
    { "id": "n_clue", "kind": "host", "effect": "std.discover_clue", "args": { "clue": "@clue_receipt" } },
    { "id": "n_stat", "kind": "host", "effect": "std.add_stat", "args": { "actor": "@layla", "stat": "@bond", "delta": "5" } },
    { "id": "n_time", "kind": "host", "effect": "std.advance_time", "args": { "minutes": "15" } },
    { "id": "n_call", "kind": "call", "target": "sub_bonus", "args": ["5"], "preserve_stage": true },
    {
      "id": "n_sw",
      "kind": "switch",
      "expr": "score",
      "cases": [{ "value": "15", "target": "branch_high" }],
      "default": "branch_end"
    },
    { "id": "n_say_high", "kind": "say", "speaker": "actor.layla", "text": "line.high", "args": { "s": "score" } },
    { "id": "n_end", "kind": "end" },
    { "id": "n_sub_let", "kind": "let", "name": "doubled", "expr": "bonus * 1" },
    { "id": "n_sub_add", "kind": "add_var", "name": "score", "delta": "doubled" },
    { "id": "n_sub_say", "kind": "say", "speaker": "actor.layla", "text": "line.sub", "args": { "x": "doubled" } },
    { "id": "n_sub_ret", "kind": "return" }
  ]
}
"#,
    );

    let compiled = compile_project(dir.path()).expect("full phase 6 project compiles cleanly");
    assert_eq!(
        compiled.warnings.warning_count(),
        0,
        "warnings: {:?}",
        compiled.warnings
    );

    // Execute end-to-end!
    write_file(
        dir.path(),
        "play.json",
        br#"{
  "seed": 42,
  "steps": [
    {
      "command": "continue",
      "expect": {
        "frame_kind": "say",
        "frame_node": "n_sub_say",
        "events": ["CraftCompleted", "ClueDiscovered", "ActorStatChanged", "ClockAdvanced"]
      }
    },
    {
      "command": "continue",
      "expect": { "frame_kind": "say", "frame_node": "n_say_high" }
    },
    {
      "command": "continue",
      "expect": { "frame_kind": "end" }
    }
  ]
}
"#,
    );
    let trace = run_playthrough(dir.path(), &dir.path().join("play.json"))
        .expect("full phase 6 playthrough succeeds");
    assert_eq!(trace.steps.len(), 3);
}

#[test]
fn hostile_schema_call_arity_empty_switch_and_bad_std_args() {
    let dir = TempDir::new("hostile_schema");
    build_minimal_project(dir.path());
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": {
    "start": "n_bg",
    "helper": { "target": "n_ret", "params": ["a", "b"] }
  },
  "nodes": [
    { "id": "n_bg", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_bad_call", "kind": "call", "target": "helper", "args": ["1"] },
    { "id": "n_bad_std1", "kind": "host", "effect": "std.add_currency", "args": { "currency": "@gold" } },
    { "id": "n_bad_std2", "kind": "host", "effect": "std.advance_time", "args": { "minutes": "5", "to_minute": "10" } },
    { "id": "n_bad_sw", "kind": "switch", "expr": "1", "cases": [] },
    { "id": "n_say", "kind": "say", "text": "line.hello" },
    { "id": "n_end", "kind": "end" },
    { "id": "n_ret", "kind": "return" }
  ]
}
"#,
    );

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STORY_CALL_ARITY_MISMATCH));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STORY_EMPTY_SWITCH));
    assert!(
        diags
            .items()
            .iter()
            .filter(|d| d.code == code::HOST_ARG_MISMATCH)
            .count()
            >= 2
    );
}

// ---------------------------------------------------------------------------
// 4. CFG staging scanner warnings
// ---------------------------------------------------------------------------

#[test]
fn cfg_staging_scanner_detects_all_four_presentation_warnings() {
    let dir = TempDir::new("staging_scan");
    build_minimal_project(dir.path());
    write_file(dir.path(), "assets/hero.png", &make_png(32, 64));
    write_file(
        dir.path(),
        "assets/assets.json",
        br#"{
  "assets": [
    { "id": "bg_cafe", "kind": "background", "path": "bg_cafe.png" },
    { "id": "hero", "kind": "doll_layer", "path": "hero.png" }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": {
    "start": "n_say_no_bg",
    "branch_show": "n_show_hero",
    "merge": "n_merge_say"
  },
  "nodes": [
    { "id": "n_say_no_bg", "kind": "say", "text": "line.hello" },
    { "id": "n_hide_ghost", "kind": "cue", "cue_kind": "hide", "actor": "ghost" },
    { "id": "n_stop_silent", "kind": "cue", "cue_kind": "stop_audio", "channel": "bgm" },
    { "id": "n_bg", "kind": "cue", "cue_kind": "background", "asset": "bg_cafe" },
    { "id": "n_flag", "kind": "set", "name": "f", "expr": "true" },
    { "id": "n_branch", "kind": "jump_if", "condition": "f", "target": "branch_show" },
    { "id": "n_to_merge", "kind": "jump", "target": "merge" },
    { "id": "n_show_hero", "kind": "cue", "cue_kind": "show", "actor": "hero", "asset": "hero", "layer": 1, "x": 0, "y": 0 },
    { "id": "n_merge_say", "kind": "say", "text": "line.hello" },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    );

    let diags = validate_project(dir.path());
    assert!(
        !diags.has_errors(),
        "staging defects are warnings, not errors: {diags:?}"
    );
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STAGE_NO_BACKGROUND));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STAGE_HIDE_NOT_SHOWN));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STAGE_STOP_AUDIO_NOT_PLAYING));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STAGE_BRANCH_MISMATCH));
}

// ---------------------------------------------------------------------------
// 5. voice-export CSV subcommand & library API
// ---------------------------------------------------------------------------

#[test]
fn voice_export_csv_escaping_locale_and_cli() {
    let dir = TempDir::new("voice_export");
    build_minimal_project(dir.path());
    write_file(dir.path(), "assets/vo_1.ogg", b"OggS-voice");
    write_file(
        dir.path(),
        "assets/assets.json",
        br#"{
  "assets": [
    { "id": "bg_cafe", "kind": "background", "path": "bg_cafe.png" },
    { "id": "vo_1", "kind": "audio", "path": "vo_1.ogg" }
  ]
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/en.json",
        br#"{
  "game.title": "Voice Demo",
  "spk.a": "Amina",
  "line.hello": "Hello, \"friend\"! Welcome, {name}.",
  "line.two": "Second line"
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/ar.json",
        "{\n  \"game.title\": \"\u{0639}\u{0631}\u{0636}\",\n  \"spk.a\": \"\u{0623}\u{0645}\u{064a}\u{0646}\u{0629}\",\n  \"line.hello\": \"\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}, {name}\",\n  \"line.two\": \"\u{0633}\u{0637}\u{0631}\"\n}\n"
            .as_bytes(),
    );
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": { "start": "n_bg" },
  "nodes": [
    { "id": "n_bg", "kind": "cue", "cue_kind": "scene", "asset": "bg_cafe" },
    { "id": "n_1", "kind": "say", "speaker": "spk.a", "face": "smile", "voice": "vo_1", "text": "line.hello", "args": { "name": "\"Sam\"" } },
    { "id": "n_2", "kind": "say", "text": "line.two" },
    { "id": "n_end", "kind": "end" }
  ]
}
"#,
    );

    let report = export_voice_csv(dir.path(), None).expect("voice export succeeds");
    assert_eq!(report.locale, "en");
    assert_eq!(report.total_lines, 2);
    assert_eq!(report.voiced_lines, 1);
    assert_eq!(report.unvoiced_lines, 1);
    assert!(report
        .csv
        .starts_with("node_id,speaker,face,voice_id,text_key,locale,text,placeholders\n"));
    // Verify RFC 4180 double-quote escaping.
    assert!(report
        .csv
        .contains("\"Hello, \"\"friend\"\"! Welcome, {name}.\""));
    assert_eq!(report.rows[0].placeholders, "name");

    // CLI invocation with `--locale ar --out` and `--json`.
    let out_csv = dir.path().join("voices_ar.csv");
    let cmd = parse_args([
        "voice-export",
        dir.path().to_str().expect("utf8"),
        "--locale",
        "ar",
        "--out",
        out_csv.to_str().expect("utf8"),
        "--json",
    ])
    .expect("parse voice-export args");
    assert!(matches!(cmd, CliCommand::VoiceExport { .. }));
    let outcome = execute_cli(&cmd);
    assert_eq!(outcome.exit_code, EXIT_SUCCESS);
    assert!(outcome.stdout.contains("\"locale\":\"ar\""));
    let written = fs::read_to_string(&out_csv).expect("read written csv");
    assert!(written.contains("\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}, {name}"));
}

// ---------------------------------------------------------------------------
// 6. play --update-hashes (happy path + hostile non-hash failure preserves file)
// ---------------------------------------------------------------------------

#[test]
fn play_update_hashes_rewrites_atomically_and_preserves_on_non_hash_failure() {
    let dir = TempDir::new("update_hashes");
    build_minimal_project(dir.path());
    let script_path = dir.path().join("script.json");

    // Write script with intentionally stale state_hash.
    write_file(
        dir.path(),
        "script.json",
        br#"{
  "seed": 1,
  "steps": [
    { "command": "continue", "expect": { "frame_kind": "say", "state_hash": "0x0000000000000001" } },
    { "command": "continue", "expect": { "frame_kind": "end", "state_hash": "0x0000000000000002" } }
  ]
}
"#,
    );

    // Normal play must fail on stale hash.
    assert!(run_playthrough(dir.path(), &script_path).is_err());

    // `--update-hashes` via CLI must succeed and rewrite the script atomically.
    let cmd = parse_args([
        "play",
        dir.path().to_str().expect("utf8"),
        "--script",
        script_path.to_str().expect("utf8"),
        "--update-hashes",
        "--json",
    ])
    .expect("parse play --update-hashes");
    let outcome = execute_cli(&cmd);
    assert_eq!(outcome.exit_code, EXIT_SUCCESS, "stderr={}", outcome.stderr);
    assert!(outcome.stdout.contains("\"hashes_updated\":true"));

    // Now normal `run_playthrough` MUST pass with the updated hashes!
    let trace = run_playthrough(dir.path(), &script_path).expect("updated script now passes");
    assert_eq!(trace.steps.len(), 2);

    // Hostile: stale hash + WRONG frame_kind -> MUST fail AND MUST NOT overwrite script on disk!
    let hostile_bytes = br#"{
  "seed": 1,
  "steps": [
    { "command": "continue", "expect": { "frame_kind": "end", "state_hash": "0xdeadbeefdeadbeef" } }
  ]
}
"#;
    write_file(dir.path(), "script.json", hostile_bytes);
    let err = run_playthrough_update_hashes(dir.path(), &script_path);
    assert!(err.is_err());
    let after = fs::read(&script_path).expect("read script after failed update");
    assert_eq!(
        after, hostile_bytes,
        "script file must not be modified when a non-hash expectation fails"
    );

    // Also verify CLI returns EXIT_VALIDATION_FAILURE on non-hash failure with --update-hashes.
    let outcome2 = execute_cli(&cmd);
    assert_eq!(outcome2.exit_code, EXIT_VALIDATION_FAILURE);
}

// ---------------------------------------------------------------------------
// 7. CompiledProject::i18n uses vn-i18n Localizer with configurable default locale
// ---------------------------------------------------------------------------

#[test]
fn compiled_project_exposes_vn_i18n_localizer_with_gendered_plural_and_bidi() {
    let dir = TempDir::new("i18n_localizer");
    build_minimal_project(dir.path());
    write_file(
        dir.path(),
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "p6_i18n",
  "title_key": "game.title",
  "entry_label": "start",
  "story_file": "story.json",
  "locales": ["ar-EG", "en"],
  "default_locale": "ar-EG",
  "asset_root": "assets"
}
"#,
    );
    write_file(
        dir.path(),
        "i18n/ar-EG.json",
        "{\n  \"game.title\": \"\u{0645}\u{0642}\u{0647}\u{0649}\",\n  \"line.hello\": \"\u{0623}\u{0647}\u{0644}\u{0627}\",\n  \"greet.fem.one\": \"\u{0623}\u{0647}\u{0644}\u{0627} {name} ({count})\"\n}\n"
            .as_bytes(),
    );
    write_file(
        dir.path(),
        "i18n/en.json",
        br#"{
  "game.title": "Cafe",
  "line.hello": "Hello",
  "greet.fem.one": "Welcome {name} ({count})"
}
"#,
    );

    let mut compiled = compile_project(dir.path()).expect("ar-EG default locale compiles");
    assert_eq!(compiled.i18n.default_locale(), &Locale::new("ar-EG"));
    compiled.i18n.set_locale(Locale::new("ar-EG"));
    let formatted = compiled.i18n.gendered_plural_format(
        "greet",
        Gender::Fem,
        1,
        &[("name", "Alex"), ("count", "1")],
    );
    // LTR value "Alex" and digit "1" inside RTL base get wrapped in LRI (\u{2066}) ... PDI (\u{2069}).
    assert!(formatted.contains('\u{2066}'));
    assert!(formatted.contains('\u{2069}'));
}
