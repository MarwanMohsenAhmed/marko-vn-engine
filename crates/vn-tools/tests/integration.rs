//! End-to-end integration and acceptance tests for `vn-tools`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_tools::cli::{
    parse_args, CliCommand, EXIT_SUCCESS, EXIT_USAGE_OR_IO, EXIT_VALIDATION_FAILURE,
};
use vn_tools::json::{parse_json_bytes, MAX_JSON_BYTES, MAX_JSON_DEPTH};
use vn_tools::{
    code, compile_project, pack_assets, run_playthrough, run_playthrough_with_options,
    validate_project, PlayOptions, Severity, ToolError,
};

// ---------------------------------------------------------------------------
// Temp directory helper (no external crates, deterministic unique paths)
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("vn_tools_test_{pid}_{n}_{label}"));
        let _ = fs::remove_dir_all(&path);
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
    fs::write(&full, bytes).expect("write fixture file");
}

// ---------------------------------------------------------------------------
// Rich fixture builder (two scenes, menu, actor, world, sim, achievements,
// en + ar i18n with placeholders, real asset files on disk)
// ---------------------------------------------------------------------------

fn build_rich_fixture(root: &Path) {
    // Real asset files on disk (distinct deterministic bytes so no accidental dupes).
    write_file(root, "assets/bg_plaza.png", b"PNG_FAKE_BG_PLAZA_0001");
    write_file(root, "assets/bg_market.png", b"PNG_FAKE_BG_MARKET_0002");
    write_file(root, "assets/maya_casual.png", b"PNG_FAKE_MAYA_CASUAL_0003");
    write_file(root, "assets/maya_formal.png", b"PNG_FAKE_MAYA_FORMAL_0004");
    write_file(
        root,
        "assets/maya_neutral.png",
        b"PNG_FAKE_MAYA_NEUTRAL_0005",
    );
    write_file(root, "assets/maya_happy.png", b"PNG_FAKE_MAYA_HAPPY_0006");
    write_file(root, "assets/bgm_town.ogg", b"OGG_FAKE_BGM_TOWN_0007");
    write_file(root, "assets/icon_tea.png", b"PNG_FAKE_ICON_TEA_0008");
    write_file(root, "assets/icon_badge.png", b"PNG_FAKE_ICON_BADGE_0009");

    // project.json
    write_file(
        root,
        "project.json",
        br#"{
  "format_version": 1,
  "game_id": "neon_tea_house",
  "title_key": "game.title",
  "entry_label": "scene_intro",
  "story_file": "story.json",
  "external_vars": ["player_vip"],
  "required_effects": [
    {
      "id": "grant_bonus_gold",
      "arg_kind": "none",
      "builtin": {
        "kind": "add_currency_fixed",
        "currency": "gold",
        "amount": 50
      }
    },
    {
      "id": "grant_welcome_badge",
      "arg_kind": "none",
      "builtin": {
        "kind": "give_item_fixed",
        "item": "badge",
        "qty": 1
      }
    }
  ],
  "locales": ["en", "ar"],
  "default_locale": "en",
  "asset_root": "assets",
  "asset_budgets": {
    "policy": "error",
    "total_max_bytes": 65536,
    "per_kind_max_bytes": {
      "background": 16384,
      "doll_layer": 16384,
      "audio": 16384,
      "other": 16384
    }
  }
}
"#,
    );

    // story.json (two scenes, menu branch changing a variable, host effect, cues)
    write_file(
        root,
        "story.json",
        br#"{
  "labels": {
    "scene_intro": "n_init",
    "scene_market": "n_bg_market",
    "scene_end": "n_end"
  },
  "nodes": [
    {
      "id": "n_init",
      "kind": "set",
      "name": "visited_market",
      "expr": "false"
    },
    {
      "id": "n_bg_plaza",
      "kind": "cue",
      "cue_kind": "background",
      "asset": "bg_plaza"
    },
    {
      "id": "n_bgm",
      "kind": "cue",
      "cue_kind": "audio",
      "channel": "bgm",
      "cue": "bgm_town"
    },
    {
      "id": "n_intro_say",
      "kind": "say",
      "speaker": "actor.maya.name",
      "face": "neutral",
      "text": "story.intro.greeting",
      "args": { "player": "\"Hero\"" }
    },
    {
      "id": "n_intro_menu",
      "kind": "menu",
      "text": "story.intro.prompt",
      "options": [
        {
          "label_key": "story.intro.opt_market",
          "effects": [
            {
              "kind": "set",
              "name": "visited_market",
              "expr": "true"
            }
          ],
          "target": "scene_market"
        },
        {
          "label_key": "story.intro.opt_stay",
          "condition": "gold_bal >= 0 || player_vip == true",
          "effects": [
            {
              "kind": "set",
              "name": "visited_market",
              "expr": "false"
            }
          ],
          "target": "scene_end"
        }
      ]
    },
    {
      "id": "n_bg_market",
      "kind": "cue",
      "cue_kind": "background",
      "asset": "bg_market"
    },
    {
      "id": "n_bonus_gold",
      "kind": "host",
      "effect": "grant_bonus_gold"
    },
    {
      "id": "n_market_say",
      "kind": "say",
      "speaker": "actor.maya.name",
      "text": "story.market.welcome",
      "args": { "player": "\"Hero\"", "count": "1" }
    },
    {
      "id": "n_end",
      "kind": "end"
    }
  ]
}
"#,
    );

    // catalogs/actors.json
    write_file(
        root,
        "catalogs/actors.json",
        br#"{
  "actors": [
    {
      "id": "maya",
      "name_key": "actor.maya.name",
      "outfit_var": "maya_outfit",
      "pose_var": "maya_pose",
      "location_var": "maya_loc",
      "default_outfit": "casual",
      "default_pose": "neutral",
      "default_location": "plaza",
      "outfits": [
        {
          "id": "casual",
          "layers": [
            { "slot": "body", "asset": "maya_casual", "z": 1 }
          ]
        },
        {
          "id": "formal",
          "layers": [
            { "slot": "body", "asset": "maya_formal", "z": 1 }
          ]
        }
      ],
      "poses": [
        { "id": "neutral", "asset": "maya_neutral" },
        { "id": "happy", "asset": "maya_happy" }
      ],
      "stats": [
        { "id": "trust", "var": "maya_trust", "min": 0, "max": 100, "default": 10 }
      ]
    }
  ]
}
"#,
    );

    // catalogs/world.json
    write_file(
        root,
        "catalogs/world.json",
        br#"{
  "location_var": "player_loc",
  "default_location": "plaza",
  "locations": [
    {
      "id": "plaza",
      "name_key": "loc.plaza.name",
      "background_asset": "bg_plaza",
      "exits": [
        { "to": "market", "minutes": 15 }
      ]
    },
    {
      "id": "market",
      "name_key": "loc.market.name",
      "background_asset": "bg_market",
      "exits": [
        { "to": "plaza", "minutes": 15 }
      ]
    }
  ],
  "schedules": [
    {
      "actor": "maya",
      "location": "market",
      "start_minute": 480,
      "end_minute": 1020,
      "days": [0, 1, 2, 3, 4]
    }
  ],
  "quests": [
    {
      "id": "q_welcome",
      "title_key": "quest.welcome.title",
      "stage_var": "q_welcome_stage",
      "entry_stage": "start",
      "stages": [
        {
          "id": "start",
          "title_key": "quest.welcome.start.title",
          "objective_key": "quest.welcome.start.obj",
          "next": ["done"]
        },
        {
          "id": "done",
          "title_key": "quest.welcome.done.title",
          "objective_key": "quest.welcome.done.obj",
          "next": []
        }
      ]
    }
  ],
  "triggers": [
    {
      "id": "t_market_welcome",
      "condition": "visited_market == true",
      "once": true,
      "fired_var": "t_market_welcome_fired",
      "cooldown_minutes": 0,
      "command": "grant_welcome_badge"
    }
  ]
}
"#,
    );

    // catalogs/sim.json
    write_file(
        root,
        "catalogs/sim.json",
        br#"{
  "currencies": [
    {
      "id": "gold",
      "name_key": "cur.gold.name",
      "balance_var": "gold_bal",
      "default_balance": 100,
      "max_balance": 999999
    }
  ],
  "items": [
    {
      "id": "tea",
      "name_key": "item.tea.name",
      "description_key": "item.tea.desc",
      "icon_asset": "icon_tea",
      "count_var": "tea_count",
      "default_count": 0,
      "max_stack": 99,
      "base_price": 20,
      "sell_permille": 500
    },
    {
      "id": "badge",
      "name_key": "item.badge.name",
      "description_key": "item.badge.desc",
      "icon_asset": "icon_badge",
      "count_var": "badge_count",
      "default_count": 0,
      "max_stack": 10,
      "base_price": 100,
      "sell_permille": 500
    }
  ],
  "shops": [
    {
      "id": "tea_shop",
      "name_key": "shop.tea_shop.name",
      "currency": "gold",
      "entries": [
        {
          "item": "tea",
          "stock": {
            "kind": "limited",
            "stock_var": "tea_shop_tea_stock",
            "default_stock": 5,
            "max_stock": 10
          }
        }
      ]
    }
  ],
  "loot_tables": [
    {
      "id": "daily_crate",
      "entries": [
        {
          "kind": "item",
          "item": "tea",
          "min_qty": 1,
          "max_qty": 2,
          "weight": 10
        },
        {
          "kind": "currency",
          "currency": "gold",
          "min_qty": 5,
          "max_qty": 15,
          "weight": 10
        }
      ]
    }
  ]
}
"#,
    );

    // catalogs/achievements.json
    write_file(
        root,
        "catalogs/achievements.json",
        br#"{
  "achievements": [
    {
      "id": "ach_first_cup",
      "title_key": "ach.first_cup.title",
      "condition": "tea_count >= 1",
      "reward": [
        { "kind": "currency", "currency": "gold", "amount": 25 }
      ]
    }
  ]
}
"#,
    );

    // assets.json
    write_file(
        root,
        "assets/assets.json",
        br#"{
  "assets": [
    { "id": "bg_plaza", "path": "bg_plaza.png", "kind": "background" },
    { "id": "bg_market", "path": "bg_market.png", "kind": "background" },
    { "id": "maya_casual", "path": "maya_casual.png", "kind": "doll_layer" },
    { "id": "maya_formal", "path": "maya_formal.png", "kind": "doll_layer" },
    { "id": "maya_neutral", "path": "maya_neutral.png", "kind": "doll_layer" },
    { "id": "maya_happy", "path": "maya_happy.png", "kind": "doll_layer" },
    { "id": "bgm_town", "path": "bgm_town.ogg", "kind": "audio" },
    { "id": "icon_tea", "path": "icon_tea.png", "kind": "other" },
    { "id": "icon_badge", "path": "icon_badge.png", "kind": "other" }
  ]
}
"#,
    );

    // i18n/en.json
    write_file(
        root,
        "i18n/en.json",
        br#"{
  "game.title": "Neon Tea House",
  "actor.maya.name": "Maya",
  "story.intro.greeting": "Hello {player}, welcome to the plaza!",
  "story.intro.prompt": "Where would you like to go?",
  "story.intro.opt_market": "Visit the market",
  "story.intro.opt_stay": "Stay here",
  "story.market.welcome": "Fresh tea awaits, {player}! ({count} cups)",
  "loc.plaza.name": "Central Plaza",
  "loc.market.name": "Tea Market",
  "quest.welcome.title": "A Warm Welcome",
  "quest.welcome.start.title": "Explore the Market",
  "quest.welcome.start.obj": "Head over to the Tea Market.",
  "quest.welcome.done.title": "Settled In",
  "quest.welcome.done.obj": "You found the Tea Market.",
  "cur.gold.name": "Gold",
  "item.tea.name": "Mint Tea",
  "item.tea.desc": "A refreshing cup of mint tea.",
  "item.badge.name": "Welcome Badge",
  "item.badge.desc": "A token of friendship.",
  "shop.tea_shop.name": "Maya's Tea Stall",
  "ach.first_cup.title": "First Cup"
}
"#,
    );

    // i18n/ar.json (UTF-8 Arabic with identical {player} and {count} placeholders)
    write_file(
        root,
        "i18n/ar.json",
        "{\n\
  \"game.title\": \"\u{0628}\u{064a}\u{062a} \u{0627}\u{0644}\u{0634}\u{0627}\u{064a} \u{0627}\u{0644}\u{0646}\u{064a}\u{0648}\u{0646}\",\n\
  \"actor.maya.name\": \"\u{0645}\u{0627}\u{064a}\u{0627}\",\n\
  \"story.intro.greeting\": \"\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}\u{064b} {player}\u{060c} \u{0623}\u{0647}\u{0644}\u{0627}\u{064b} \u{0628}\u{0643} \u{0641}\u{064a} \u{0627}\u{0644}\u{0633}\u{0627}\u{062d}\u{0629}!\",\n\
  \"story.intro.prompt\": \"\u{0625}\u{0644}\u{0649} \u{0623}\u{064a}\u{0646} \u{062a}\u{0631}\u{064a}\u{062f} \u{0627}\u{0644}\u{0630}\u{0647}\u{0627}\u{0628}\u{061f}\",\n\
  \"story.intro.opt_market\": \"\u{0632}\u{064a}\u{0627}\u{0631}\u{0629} \u{0627}\u{0644}\u{0633}\u{0648}\u{0642}\",\n\
  \"story.intro.opt_stay\": \"\u{0627}\u{0644}\u{0628}\u{0642}\u{0627}\u{0621} \u{0647}\u{0646}\u{0627}\",\n\
  \"story.market.welcome\": \"\u{0634}\u{0627}\u{064a} \u{0637}\u{0627}\u{0632}\u{062c} \u{0628}\u{0627}\u{0646}\u{062a}\u{0638}\u{0627}\u{0631}\u{0643} \u{064a}\u{0627} {player}! ({count} \u{0623}\u{0643}\u{0648}\u{0627}\u{0628})\",\n\
  \"loc.plaza.name\": \"\u{0627}\u{0644}\u{0633}\u{0627}\u{062d}\u{0629} \u{0627}\u{0644}\u{0645}\u{0631}\u{0643}\u{0632}\u{064a}\u{0629}\",\n\
  \"loc.market.name\": \"\u{0633}\u{0648}\u{0642} \u{0627}\u{0644}\u{0634}\u{0627}\u{064a}\",\n\
  \"quest.welcome.title\": \"\u{062a}\u{0631}\u{062d}\u{064a}\u{0628} \u{062d}\u{0627}\u{0631}\",\n\
  \"quest.welcome.start.title\": \"\u{0627}\u{0633}\u{062a}\u{0643}\u{0634}\u{0641} \u{0627}\u{0644}\u{0633}\u{0648}\u{0642}\",\n\
  \"quest.welcome.start.obj\": \"\u{062a}\u{0648}\u{062c}\u{0651}\u{0647} \u{0625}\u{0644}\u{0649} \u{0633}\u{0648}\u{0642} \u{0627}\u{0644}\u{0634}\u{0627}\u{064a}.\",\n\
  \"quest.welcome.done.title\": \"\u{0627}\u{0633}\u{062a}\u{0642}\u{0631}\u{0627}\u{0631}\",\n\
  \"quest.welcome.done.obj\": \"\u{0644}\u{0642}\u{062f} \u{0648}\u{062c}\u{062f}\u{062a} \u{0633}\u{0648}\u{0642} \u{0627}\u{0644}\u{0634}\u{0627}\u{064a}.\",\n\
  \"cur.gold.name\": \"\u{0630}\u{0647}\u{0628}\",\n\
  \"item.tea.name\": \"\u{0634}\u{0627}\u{064a} \u{0628}\u{0627}\u{0644}\u{0646}\u{0639}\u{0646}\u{0627}\u{0639}\",\n\
  \"item.tea.desc\": \"\u{0643}\u{0648}\u{0628} \u{0645}\u{0646}\u{0639}\u{0634} \u{0645}\u{0646} \u{0627}\u{0644}\u{0634}\u{0627}\u{064a} \u{0628}\u{0627}\u{0644}\u{0646}\u{0639}\u{0646}\u{0627}\u{0639}.\",\n\
  \"item.badge.name\": \"\u{0634}\u{0627}\u{0631}\u{0629} \u{0627}\u{0644}\u{062a}\u{0631}\u{062d}\u{064a}\u{0628}\",\n\
  \"item.badge.desc\": \"\u{0631}\u{0645}\u{0632} \u{0644}\u{0644}\u{0635}\u{062f}\u{0627}\u{0642}\u{0629}.\",\n\
  \"shop.tea_shop.name\": \"\u{0643}\u{0634}\u{0643} \u{0634}\u{0627}\u{064a} \u{0645}\u{0627}\u{064a}\u{0627}\",\n\
  \"ach.first_cup.title\": \"\u{0627}\u{0644}\u{0643}\u{0648}\u{0628} \u{0627}\u{0644}\u{0623}\u{0648}\u{0644}\"\n\
}\n"
        .as_bytes(),
    );
}

// ---------------------------------------------------------------------------
// 1. Clean fixture validation & compilation
// ---------------------------------------------------------------------------

#[test]
fn rich_fixture_validates_and_compiles_cleanly() {
    let dir = TempDir::new("rich_clean");
    build_rich_fixture(dir.path());

    let diags = validate_project(dir.path());
    assert!(
        !diags.has_errors(),
        "expected zero errors, got:\n{}",
        diags.to_human_string()
    );
    assert_eq!(
        diags.warning_count(),
        0,
        "expected zero warnings, got:\n{}",
        diags.to_human_string()
    );

    let compiled = compile_project(dir.path()).expect("rich fixture must compile");
    let r = &compiled.report;
    assert_eq!(r.game_id, "neon_tea_house");
    assert_eq!(r.node_count, 9);
    assert_eq!(r.actor_count, 1);
    assert_eq!(r.location_count, 2);
    assert_eq!(r.quest_count, 1);
    assert_eq!(r.item_count, 2);
    assert_eq!(r.asset_count, 9);
    assert_eq!(r.i18n_keys_per_locale.get("en"), Some(&21));
    assert_eq!(r.i18n_keys_per_locale.get("ar"), Some(&21));
    assert_ne!(r.bundle_hash, 0);
    assert_ne!(r.program_hash, 0);
}

// ---------------------------------------------------------------------------
// 2. Collect-all diagnostics with exact file/line/column and stable codes
// ---------------------------------------------------------------------------

#[test]
fn collect_all_diagnostics_with_exact_spans_and_codes() {
    let dir = TempDir::new("collect_all");
    build_rich_fixture(dir.path());

    // Inject multiple independent defects across story.json, assets.json, and i18n/ar.json:
    // - broken i18n key (`story.missing.key`)
    // - broken variable name (`no_such_var`)
    // - unknown host effect (`nonexistent_effect`)
    // - dangling label (`missing_scene`)
    // - duplicate node ID (`n_intro_say`)
    // - zero-visible-option menu (`false` condition on sole option)
    // - unreachable node (`n_orphan`)
    write_file(
        dir.path(),
        "story.json",
        br#"{
  "labels": {
    "scene_intro": "n_intro_say",
    "scene_market": "n_market_say"
  },
  "nodes": [
    {
      "id": "n_intro_say",
      "kind": "say",
      "text": "story.missing.key"
    },
    {
      "id": "n_intro_say",
      "kind": "host",
      "effect": "nonexistent_effect"
    },
    {
      "id": "n_bad_var",
      "kind": "jump_if",
      "condition": "no_such_var > 0",
      "target": "missing_scene"
    },
    {
      "id": "n_empty_menu",
      "kind": "menu",
      "options": [
        {
          "label_key": "story.intro.opt_stay",
          "condition": "false",
          "target": "scene_market"
        }
      ]
    },
    {
      "id": "n_market_say",
      "kind": "say",
      "text": "story.market.welcome"
    },
    {
      "id": "n_end",
      "kind": "end"
    },
    {
      "id": "n_orphan",
      "kind": "end"
    }
  ]
}
"#,
    );

    // Inject missing asset file + path traversal in assets.json.
    write_file(
        dir.path(),
        "assets/assets.json",
        br#"{
  "assets": [
    { "id": "bg_plaza", "path": "does_not_exist.png", "kind": "background" },
    { "id": "bg_market", "path": "../escape.png", "kind": "background" },
    { "id": "maya_casual", "path": "maya_casual.png", "kind": "doll_layer" },
    { "id": "maya_formal", "path": "maya_formal.png", "kind": "doll_layer" },
    { "id": "maya_neutral", "path": "maya_neutral.png", "kind": "doll_layer" },
    { "id": "maya_happy", "path": "maya_happy.png", "kind": "doll_layer" },
    { "id": "bgm_town", "path": "bgm_town.ogg", "kind": "audio" },
    { "id": "icon_tea", "path": "icon_tea.png", "kind": "other" },
    { "id": "icon_badge", "path": "icon_badge.png", "kind": "other" }
  ]
}
"#,
    );

    // Inject placeholder mismatch + missing non-default key in i18n/ar.json.
    write_file(
        dir.path(),
        "i18n/ar.json",
        br#"{
  "game.title": "title",
  "story.intro.greeting": "Hello {wrong_placeholder}!"
}
"#,
    );

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());

    let find = |c: &str| diags.items().iter().find(|d| d.code == c);

    // Broken i18n key at story.json line 10
    let d_i18n = find(code::I18N_MISSING_KEY).expect("I18N_MISSING_KEY");
    assert_eq!(d_i18n.file, "story.json");
    assert_eq!(d_i18n.line, 10);
    assert!(d_i18n.column >= 1);

    // Duplicate node ID at story.json line 13
    let d_dup = find(code::STORY_DUPLICATE_NODE).expect("STORY_DUPLICATE_NODE_ID");
    assert_eq!(d_dup.file, "story.json");
    assert_eq!(d_dup.line, 13);

    // Unknown host effect at story.json
    let d_host = find(code::HOST_UNDECLARED_EFFECT).expect("HOST_EFFECT_UNKNOWN");
    assert_eq!(d_host.file, "story.json");

    // Broken variable name
    let d_var = diags
        .items()
        .iter()
        .find(|d| d.code == code::VAR_UNDECLARED && d.file == "story.json")
        .expect("VAR_UNDECLARED in story.json");
    assert_eq!(d_var.file, "story.json");
    assert!(d_var.message.contains("no_such_var"));

    // Dangling label
    let d_lbl = find(code::STORY_DANGLING_LABEL).expect("STORY_DANGLING_LABEL");
    assert_eq!(d_lbl.file, "story.json");
    assert!(d_lbl.message.contains("missing_scene"));

    // Zero-visible-option menu
    let d_menu = find(code::STORY_MENU_ALWAYS_EMPTY).expect("STORY_MENU_ALWAYS_EMPTY");
    assert_eq!(d_menu.severity, Severity::Error);
    assert_eq!(d_menu.file, "story.json");

    // Missing asset file
    let d_missing = find(code::ASSET_MISSING_FILE).expect("ASSET_MISSING_FILE");
    assert_eq!(d_missing.file, "assets/assets.json");
    assert_eq!(d_missing.line, 3);

    // Path traversal
    let d_escape = find(code::ASSET_PATH_ESCAPE).expect("ASSET_PATH_ESCAPE");
    assert_eq!(d_escape.file, "assets/assets.json");
    assert_eq!(d_escape.line, 4);

    // Placeholder mismatch
    let d_ph = find(code::I18N_PLACEHOLDER_MISMATCH).expect("I18N_PLACEHOLDER_MISMATCH");
    assert_eq!(d_ph.file, "i18n/ar.json");
    assert_eq!(d_ph.line, 3);

    // Missing non-default locale translation warning
    let d_nondef = find(code::I18N_MISSING_TRANSLATION).expect("I18N_NON_DEFAULT_MISSING");
    assert_eq!(d_nondef.severity, Severity::Warning);

    // Deterministic sorting check: calling validate_project twice yields identical JSON bytes.
    let diags2 = validate_project(dir.path());
    assert_eq!(diags.to_json_array(), diags2.to_json_array());
}

// ---------------------------------------------------------------------------
// 3. Compile determinism & graph-vs-story program hash parity
// ---------------------------------------------------------------------------

#[test]
fn compile_determinism_across_key_order_whitespace_and_file_order() {
    let dir_a = TempDir::new("det_a");
    build_rich_fixture(dir_a.path());
    let comp_a = compile_project(dir_a.path()).expect("compile dir_a");

    // Build dir_b with reversed file creation order, shuffled JSON keys, and compact whitespace.
    let dir_b = TempDir::new("det_b");
    build_rich_fixture(dir_b.path());
    // Rewrite project.json with shuffled key order and compact formatting.
    write_file(
        dir_b.path(),
        "project.json",
        br#"{"default_locale":"en","locales":["en","ar"],"asset_budgets":{"per_kind_max_bytes":{"other":16384,"audio":16384,"doll_layer":16384,"background":16384},"total_max_bytes":65536,"policy":"error"},"asset_root":"assets","required_effects":[{"builtin":{"amount":50,"currency":"gold","kind":"add_currency_fixed"},"arg_kind":"none","id":"grant_bonus_gold"},{"builtin":{"qty":1,"item":"badge","kind":"give_item_fixed"},"arg_kind":"none","id":"grant_welcome_badge"}],"external_vars":["player_vip"],"story_file":"story.json","entry_label":"scene_intro","title_key":"game.title","game_id":"neon_tea_house","format_version":1}"#,
    );
    // Rewrite i18n/en.json with reversed key order.
    write_file(
        dir_b.path(),
        "i18n/en.json",
        br#"{"ach.first_cup.title":"First Cup","shop.tea_shop.name":"Maya's Tea Stall","item.badge.desc":"A token of friendship.","item.badge.name":"Welcome Badge","item.tea.desc":"A refreshing cup of mint tea.","item.tea.name":"Mint Tea","cur.gold.name":"Gold","quest.welcome.done.obj":"You found the Tea Market.","quest.welcome.done.title":"Settled In","quest.welcome.start.obj":"Head over to the Tea Market.","quest.welcome.start.title":"Explore the Market","quest.welcome.title":"A Warm Welcome","loc.market.name":"Tea Market","loc.plaza.name":"Central Plaza","story.market.welcome":"Fresh tea awaits, {player}! ({count} cups)","story.intro.opt_stay":"Stay here","story.intro.opt_market":"Visit the market","story.intro.prompt":"Where would you like to go?","story.intro.greeting":"Hello {player}, welcome to the plaza!","actor.maya.name":"Maya","game.title":"Neon Tea House"}"#,
    );

    let comp_b = compile_project(dir_b.path()).expect("compile dir_b");

    assert_eq!(comp_a.report.bundle_hash, comp_b.report.bundle_hash);
    assert_eq!(comp_a.report.program_hash, comp_b.report.program_hash);
    assert_eq!(comp_a.report.to_json(), comp_b.report.to_json());
}

#[test]
fn graph_and_equivalent_story_compile_to_equal_program_hash() {
    let dir_story = TempDir::new("story_equiv");
    build_rich_fixture(dir_story.path());
    let comp_story = compile_project(dir_story.path()).expect("compile story");

    let dir_graph = TempDir::new("graph_equiv");
    build_rich_fixture(dir_graph.path());
    fs::remove_file(dir_graph.path().join("story.json")).expect("remove story.json");

    // Switch project.json to graph_file.
    let proj = fs::read_to_string(dir_graph.path().join("project.json"))
        .expect("read project.json")
        .replace(
            "\"story_file\": \"story.json\"",
            "\"graph_file\": \"graph.json\"",
        );
    write_file(dir_graph.path(), "project.json", proj.as_bytes());

    // Author equivalent graph.json with editor-only x/y/comment fields and shuffled node order!
    let make_graph = |x_offset: i64, comment: &str| {
        format!(
            r#"{{
  "labels": {{
    "scene_intro": "n_init",
    "scene_market": "n_bg_market",
    "scene_end": "n_end"
  }},
  "nodes": [
    {{ "id": "n_end", "kind": "end", "x": {}, "y": 900, "comment": "{comment}" }},
    {{ "id": "n_market_say", "kind": "say", "speaker": "actor.maya.name", "text": "story.market.welcome", "args": {{ "player": "\"Hero\"", "count": "1" }}, "x": {}, "y": 600 }},
    {{ "id": "n_bonus_gold", "kind": "host", "effect": "grant_bonus_gold", "x": {}, "y": 500 }},
    {{ "id": "n_bg_market", "kind": "cue", "cue_kind": "background", "asset": "bg_market", "x": {}, "y": 400 }},
    {{ "id": "n_intro_menu", "kind": "menu", "text": "story.intro.prompt", "x": {}, "y": 300 }},
    {{ "id": "n_intro_say", "kind": "say", "speaker": "actor.maya.name", "face": "neutral", "text": "story.intro.greeting", "args": {{ "player": "\"Hero\"" }}, "x": {}, "y": 200 }},
    {{ "id": "n_bgm", "kind": "cue", "cue_kind": "audio", "channel": "bgm", "cue": "bgm_town", "x": {}, "y": 100 }},
    {{ "id": "n_bg_plaza", "kind": "cue", "cue_kind": "background", "asset": "bg_plaza", "x": {}, "y": 0, "comment": "{comment}" }},
    {{ "id": "n_init", "kind": "set", "name": "visited_market", "expr": "false", "x": 0, "y": -100 }}
  ],
  "edges": [
    {{ "from": "n_init", "from_port": "next", "to": "n_bg_plaza", "to_port": "in" }},
    {{ "from": "n_bg_plaza", "from_port": "next", "to": "n_bgm", "to_port": "in" }},
    {{ "from": "n_bgm", "from_port": "next", "to": "n_intro_say", "to_port": "in" }},
    {{ "from": "n_intro_say", "from_port": "next", "to": "n_intro_menu", "to_port": "in" }},
    {{
      "from": "n_intro_menu",
      "from_port": "option",
      "to": "n_bg_market",
      "to_port": "in",
      "label_key": "story.intro.opt_market",
      "effects": [{{ "kind": "set", "name": "visited_market", "expr": "true" }}],
      "target_label": "scene_market",
      "comment": "go to market"
    }},
    {{
      "from": "n_intro_menu",
      "from_port": "option",
      "to": "n_end",
      "to_port": "in",
      "label_key": "story.intro.opt_stay",
      "condition": "gold_bal >= 0 || player_vip == true",
      "effects": [{{ "kind": "set", "name": "visited_market", "expr": "false" }}],
      "target_label": "scene_end"
    }},
    {{ "from": "n_bg_market", "from_port": "next", "to": "n_bonus_gold", "to_port": "in" }},
    {{ "from": "n_bonus_gold", "from_port": "next", "to": "n_market_say", "to_port": "in" }},
    {{ "from": "n_market_say", "from_port": "next", "to": "n_end", "to_port": "in" }}
  ]
}}"#,
            x_offset + 10,
            x_offset + 20,
            x_offset + 30,
            x_offset + 40,
            x_offset + 50,
            x_offset + 60,
            x_offset + 70,
            x_offset + 80,
        )
    };

    write_file(
        dir_graph.path(),
        "graph.json",
        make_graph(0, "initial layout").as_bytes(),
    );
    let comp_graph1 = compile_project(dir_graph.path()).expect("compile graph1");

    // Exact Program::content_hash() parity with linear story.json!
    assert_eq!(
        comp_story.report.program_hash, comp_graph1.report.program_hash,
        "graph and equivalent linear story must produce identical Program::content_hash()"
    );
    assert_eq!(
        comp_story.report.bundle_hash, comp_graph1.report.bundle_hash,
        "graph and equivalent linear story must produce identical bundle_hash"
    );

    // Moving node x/y positions and changing comments must not change hashes.
    write_file(
        dir_graph.path(),
        "graph.json",
        make_graph(5000, "rearranged layout").as_bytes(),
    );
    let comp_graph2 = compile_project(dir_graph.path()).expect("compile graph2");
    assert_eq!(
        comp_graph1.report.program_hash,
        comp_graph2.report.program_hash
    );
    assert_eq!(
        comp_graph1.report.bundle_hash,
        comp_graph2.report.bundle_hash
    );
}

// ---------------------------------------------------------------------------
// 4. Graph diagnostics (duplicate node, dangling edge, cycle, missing option, merge)
// ---------------------------------------------------------------------------

#[test]
fn graph_diagnostics_catch_structural_errors() {
    let dir = TempDir::new("graph_errors");
    build_rich_fixture(dir.path());
    fs::remove_file(dir.path().join("story.json")).expect("remove story.json");
    let proj = fs::read_to_string(dir.path().join("project.json"))
        .expect("read project.json")
        .replace(
            "\"story_file\": \"story.json\"",
            "\"graph_file\": \"graph.json\"",
        );
    write_file(dir.path(), "project.json", proj.as_bytes());

    write_file(
        dir.path(),
        "graph.json",
        br#"{
  "labels": {
    "scene_intro": "a"
  },
  "nodes": [
    { "id": "a", "kind": "say", "text": "story.intro.greeting" },
    { "id": "a", "kind": "say", "text": "story.intro.greeting" },
    { "id": "b", "kind": "say", "text": "story.market.welcome" },
    { "id": "m", "kind": "menu" },
    { "id": "c1", "kind": "say", "text": "story.intro.greeting" },
    { "id": "c2", "kind": "say", "text": "story.intro.greeting" },
    { "id": "merge_target", "kind": "end" }
  ],
  "edges": [
    { "from": "a", "from_port": "next", "to": "b", "to_port": "in" },
    { "from": "b", "from_port": "next", "to": "a", "to_port": "in" },
    { "from": "c1", "from_port": "next", "to": "merge_target", "to_port": "in" },
    { "from": "c2", "from_port": "next", "to": "merge_target", "to_port": "in" },
    { "from": "c1", "from_port": "option", "to": "c2", "to_port": "in", "label_key": "story.intro.opt_stay" },
    { "from": "c2", "from_port": "next", "to": "ghost_node", "to_port": "in" }
  ]
}
"#,
    );

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    let codes: Vec<&str> = diags.items().iter().map(|d| d.code.as_str()).collect();
    assert!(
        codes.contains(&code::GRAPH_DUPLICATE_NODE),
        "codes: {codes:?}"
    );
    assert!(codes.contains(&code::GRAPH_CYCLE), "codes: {codes:?}");
    assert!(
        codes.contains(&code::GRAPH_DANGLING_EDGE),
        "codes: {codes:?}"
    );
    assert!(
        codes.contains(&code::GRAPH_INVALID_PORT),
        "codes: {codes:?}"
    );
    assert!(
        codes.contains(&code::GRAPH_MISSING_OR_DUPLICATE_EDGE),
        "codes: {codes:?}"
    );
    assert!(
        codes.contains(&code::GRAPH_MERGE_REQUIRES_JUMP),
        "codes: {codes:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Headless playthrough runner: full session, pinned trace, replay, mismatch, custom handler
// ---------------------------------------------------------------------------

#[test]
fn playthrough_full_session_replay_and_mismatch() {
    let dir = TempDir::new("playthrough");
    build_rich_fixture(dir.path());

    // Step 0: continue (starts at n_intro_say -> advances to n_intro_menu)
    // Step 1: choose 0 (sets visited_market=true, jumps to scene_market, runs grant_bonus_gold,
    //                   fires trigger t_market_welcome -> grant_welcome_badge, lands on n_market_say)
    // Step 2: travel to market
    // Step 3: buy 2 tea from tea_shop (unlocks achievement ach_first_cup -> +25 gold!)
    // Step 4: sell 1 tea to tea_shop
    // Step 5: transact (buy 1 tea)
    // Step 6: roll_loot daily_crate
    // Step 7: restock tea_shop
    // Step 8: advance_quest q_welcome -> done
    // Step 9: set_outfit maya -> formal
    // Step 10: set_pose maya -> happy
    // Step 11: save slot 1
    // Step 12: undo
    // Step 13: redo
    // Step 14: load slot 1
    // Step 15: continue (reaches n_end)
    let script_path = dir.path().join("play.json");
    write_file(
        dir.path(),
        "play.json",
        br#"{
  "seed": 42,
  "steps": [
    { "command": "continue", "expect": { "mode": "story", "frame_kind": "say", "frame_node": "n_intro_say" } },
    { "command": "continue", "expect": { "mode": "story", "frame_kind": "menu", "frame_node": "n_intro_menu" } },
    { "command": "choose", "index": 0, "expect": { "mode": "story", "frame_kind": "say", "frame_node": "n_market_say" } },
    { "command": "travel", "to": "market" },
    { "command": "buy", "shop": "tea_shop", "item": "tea", "qty": 2, "expect": { "events": ["AchievementUnlocked"] } },
    { "command": "sell", "shop": "tea_shop", "item": "tea", "qty": 1 },
    { "command": "transact", "shop": "tea_shop", "lines": [{ "kind": "buy", "item": "tea", "qty": 1 }] },
    { "command": "roll_loot", "table": "daily_crate" },
    { "command": "restock", "shop": "tea_shop" },
    { "command": "advance_quest", "quest": "q_welcome", "to_stage": "done" },
    { "command": "set_outfit", "actor": "maya", "outfit": "formal" },
    { "command": "set_pose", "actor": "maya", "pose": "happy" },
    { "command": "save", "slot": 1 },
    { "command": "undo" },
    { "command": "redo" },
    { "command": "load", "slot": 1 },
    { "command": "continue", "expect": { "mode": "story", "frame_kind": "end" } }
  ]
}
"#,
    );

    let trace1 = run_playthrough(dir.path(), &script_path).expect("playthrough 1 succeeds");
    assert_eq!(trace1.steps.len(), 17);
    assert_eq!(trace1.seed, 42);
    // Save slot 1 state hash (step 11) must equal load slot 1 state hash (step 14).
    assert_eq!(trace1.steps[12].state_hash, trace1.steps[15].state_hash);
    // Undo (step 12) + Redo (step 13) returns to step 11's state hash.
    assert_eq!(trace1.steps[12].state_hash, trace1.steps[14].state_hash);

    // Replay is byte-identical.
    let trace2 = run_playthrough(dir.path(), &script_path).expect("playthrough 2 succeeds");
    assert_eq!(trace1.to_json(), trace2.to_json());

    // Pin the exact state_hash from step 3 in a new script and verify it passes,
    // then corrupt it by +1 and verify PLAY_EXPECTATION_MISMATCH.
    let pinned_hash = trace1.steps[4].state_hash;
    let pinned_script = dir.path().join("pinned.json");
    write_file(
        dir.path(),
        "pinned.json",
        format!(
            r#"{{
  "seed": 42,
  "steps": [
    {{ "command": "continue" }},
    {{ "command": "continue" }},
    {{ "command": "choose", "index": 0 }},
    {{ "command": "travel", "to": "market" }},
    {{ "command": "buy", "shop": "tea_shop", "item": "tea", "qty": 2, "expect": {{ "state_hash": "{pinned_hash}" }} }}
  ]
}}"#
        )
        .as_bytes(),
    );
    run_playthrough(dir.path(), &pinned_script).expect("pinned state_hash matches");

    let bad_hash = pinned_hash.wrapping_add(1);
    let bad_script = dir.path().join("bad_expect.json");
    write_file(
        dir.path(),
        "bad_expect.json",
        format!(
            r#"{{
  "seed": 42,
  "steps": [
    {{ "command": "continue" }},
    {{ "command": "continue" }},
    {{ "command": "choose", "index": 0 }},
    {{ "command": "travel", "to": "market" }},
    {{ "command": "buy", "shop": "tea_shop", "item": "tea", "qty": 2, "expect": {{ "state_hash": "{bad_hash}" }} }}
  ]
}}"#
        )
        .as_bytes(),
    );
    let err = run_playthrough(dir.path(), &bad_script).expect_err("mismatch must fail");
    match err {
        ToolError::Diagnostics(diags) => {
            let d = diags
                .items()
                .iter()
                .find(|d| d.code == code::PLAY_EXPECTATION_MISMATCH)
                .expect("PLAY_EXPECTATION_MISMATCH");
            assert!(d.message.contains("step 4"), "msg: {}", d.message);
            assert!(
                d.message.contains(&format!("{bad_hash:016x}")),
                "msg: {}",
                d.message
            );
            assert!(
                d.message.contains(&format!("{pinned_hash:016x}")),
                "msg: {}",
                d.message
            );
        }
        other => panic!("expected ToolError::Diagnostics, got {other:?}"),
    }
}

#[test]
fn playthrough_custom_host_effect_diagnostic_and_options_api() {
    let dir = TempDir::new("custom_host");
    build_rich_fixture(dir.path());

    // Remove `builtin` from `grant_bonus_gold` so it becomes a custom host effect.
    let proj = fs::read_to_string(dir.path().join("project.json"))
        .expect("read project.json")
        .replace(
            r#""builtin": {
        "kind": "add_currency_fixed",
        "currency": "gold",
        "amount": 50
      }"#,
            "",
        )
        .replace(
            "\"arg_kind\": \"none\",\n      \n    }",
            "\"arg_kind\": \"none\"\n    }",
        );
    write_file(dir.path(), "project.json", proj.as_bytes());

    let script_path = dir.path().join("s.json");
    write_file(
        dir.path(),
        "s.json",
        br#"{ "seed": 1, "steps": [{ "command": "continue" }] }"#,
    );

    // Without custom handler -> PLAY_UNBOUND_HOST_EFFECT.
    let err = run_playthrough(dir.path(), &script_path).expect_err("unbound custom effect fails");
    match err {
        ToolError::Diagnostics(diags) => {
            assert!(
                diags
                    .items()
                    .iter()
                    .any(|d| d.code == code::PLAY_UNBOUND_HOST_EFFECT),
                "diags: {}",
                diags.to_human_string()
            );
        }
        other => panic!("expected Diagnostics, got {other:?}"),
    }

    // With custom handler via PlayOptions -> succeeds!
    struct NoopHandler;
    impl vn_runtime::HostHandler for NoopHandler {
        fn arg_kind(&self) -> vn_runtime::ArgKind {
            vn_runtime::ArgKind::None
        }
        fn execute(
            &self,
            _ctx: &mut vn_runtime::HostContext<'_>,
            _effect: vn_core::Id,
            _arg: Option<vn_core::Value>,
        ) -> Result<Vec<vn_runtime::EngineEvent>, vn_runtime::RuntimeError> {
            Ok(Vec::new())
        }
    }
    let mut opts = PlayOptions::new();
    opts.register_handler("grant_bonus_gold", NoopHandler);
    let trace = run_playthrough_with_options(dir.path(), &script_path, opts)
        .expect("custom handler succeeds");
    assert_eq!(trace.steps.len(), 1);
}

// ---------------------------------------------------------------------------
// 6. Hostile inputs: JSON edge cases, caps, precision, symlink escape, budgets, dupes
// ---------------------------------------------------------------------------

#[test]
fn hostile_json_parser_edge_cases_no_panics() {
    // Duplicate keys rejected.
    let err = parse_json_bytes("dup.json", br#"{"a": 1, "a": 2}"#).unwrap_err();
    assert_eq!(err.code, code::JSON_DUPLICATE_KEY);

    // Depth cap exceeded (> MAX_JSON_DEPTH).
    let deep = format!(
        "{}{}",
        "[".repeat(MAX_JSON_DEPTH + 2),
        "]".repeat(MAX_JSON_DEPTH + 2)
    );
    let err = parse_json_bytes("deep.json", deep.as_bytes()).unwrap_err();
    assert_eq!(err.code, code::JSON_DEPTH_LIMIT);

    // Size cap exceeded (> MAX_JSON_BYTES).
    let huge = vec![b' '; MAX_JSON_BYTES + 1];
    let err = parse_json_bytes("huge.json", &huge).unwrap_err();
    assert_eq!(err.code, code::JSON_SIZE_LIMIT);

    // Invalid escape sequence.
    let err = parse_json_bytes("esc.json", br#""\q""#).unwrap_err();
    assert_eq!(err.code, code::JSON_SYNTAX);

    // Lone UTF-16 high surrogate & lone low surrogate.
    let err = parse_json_bytes("surr_hi.json", br#""\uD800""#).unwrap_err();
    assert_eq!(err.code, code::JSON_SYNTAX);
    let err = parse_json_bytes("surr_lo.json", br#""\uDC00""#).unwrap_err();
    assert_eq!(err.code, code::JSON_SYNTAX);

    // Valid UTF-16 surrogate pair (U+1F600 grinning face) decodes cleanly.
    let ok = parse_json_bytes("surr_ok.json", br#""\uD83D\uDE00""#).expect("valid surrogate pair");
    assert_eq!(ok.as_str(), Some("\u{1F600}"));

    // i64 / u64 precision edges: decimal strings > 2^53 decode exactly; overflow fails cleanly.
    let exact_u64 = parse_json_bytes("u64.json", br#""18446744073709551615""#).unwrap();
    assert_eq!(exact_u64.decode_u64().unwrap(), u64::MAX);
    let exact_i64 = parse_json_bytes("i64.json", br#""-9223372036854775808""#).unwrap();
    assert_eq!(exact_i64.decode_i64().unwrap(), i64::MIN);
    let overflow = parse_json_bytes("ovf.json", br#""99999999999999999999999""#).unwrap();
    assert!(overflow.decode_u64().is_err());
    let float_val = parse_json_bytes("flt.json", b"1.5").unwrap();
    assert!(float_val.decode_i64().is_err());
}

#[test]
fn hostile_unknown_field_rejected_with_path() {
    let dir = TempDir::new("unknown_field");
    build_rich_fixture(dir.path());
    let proj = fs::read_to_string(dir.path().join("project.json"))
        .expect("read project.json")
        .replace(
            "\"game_id\": \"neon_tea_house\",",
            "\"game_id\": \"neon_tea_house\",\n  \"typo_field\": 123,",
        );
    write_file(dir.path(), "project.json", proj.as_bytes());

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    let d = diags
        .items()
        .iter()
        .find(|d| d.code == code::SCHEMA_UNKNOWN_FIELD)
        .expect("SCHEMA_UNKNOWN_FIELD");
    assert_eq!(d.file, "project.json");
    assert_eq!(d.path, "project.typo_field");
}

#[cfg(unix)]
#[test]
fn hostile_symlink_escape_rejected() {
    use std::os::unix::fs::symlink;

    let outside = TempDir::new("outside_secret");
    write_file(outside.path(), "secret.png", b"TOP_SECRET");

    let dir = TempDir::new("symlink_proj");
    build_rich_fixture(dir.path());
    let link_path = dir.path().join("assets/bg_plaza.png");
    fs::remove_file(&link_path).expect("remove original bg_plaza.png");
    symlink(outside.path().join("secret.png"), &link_path).expect("create escape symlink");

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    assert!(
        diags
            .items()
            .iter()
            .any(|d| d.code == code::ASSET_PATH_ESCAPE),
        "expected ASSET_SYMLINK_ESCAPE, got:\n{}",
        diags.to_human_string()
    );
}

#[test]
fn asset_budget_breach_duplicate_detection_and_atomic_pack() {
    let dir = TempDir::new("budgets_and_pack");
    build_rich_fixture(dir.path());

    // Make bg_market identical to bg_plaza so duplicate-content detection triggers.
    write_file(
        dir.path(),
        "assets/bg_market.png",
        b"PNG_FAKE_BG_PLAZA_0001",
    );

    // Set total_max_bytes to 10 with policy: "error" -> compile must fail.
    let proj_err = fs::read_to_string(dir.path().join("project.json"))
        .expect("read project.json")
        .replace("\"total_max_bytes\": 65536", "\"total_max_bytes\": 10");
    write_file(dir.path(), "project.json", proj_err.as_bytes());

    let diags = validate_project(dir.path());
    assert!(diags.has_errors());
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::ASSET_BUDGET_EXCEEDED && d.severity == Severity::Error));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::ASSET_DUPLICATE_CONTENT && d.severity == Severity::Warning));

    // Switch policy to "warning" -> pack_assets succeeds, writes manifest atomically, reports duplicates.
    let proj_warn = proj_err.replace("\"policy\": \"error\"", "\"policy\": \"warning\"");
    write_file(dir.path(), "project.json", proj_warn.as_bytes());

    let out_manifest = dir.path().join("out/manifest.json");
    let packed = pack_assets(dir.path(), Some(&out_manifest)).expect("pack_assets succeeds");
    assert!(out_manifest.is_file());
    assert_eq!(packed.manifest.duplicate_groups.len(), 1);
    assert_eq!(
        packed.manifest.duplicate_groups[0].asset_ids,
        vec!["bg_market".to_string(), "bg_plaza".to_string()]
    );
    assert!(packed
        .warnings
        .items()
        .iter()
        .any(|d| d.code == code::ASSET_BUDGET_EXCEEDED && d.severity == Severity::Warning));

    // Verify no leftover .tmp files in out/.
    let entries: Vec<_> = fs::read_dir(dir.path().join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["manifest.json".to_string()]);
}

// ---------------------------------------------------------------------------
// 7. CLI argument parser unit tests & binary exit-code / --json tests
// ---------------------------------------------------------------------------

#[test]
fn cli_argument_parser_handles_valid_and_invalid_invocations() {
    let cmd = parse_args(["validate", "proj", "--json"]).unwrap();
    assert_eq!(
        cmd,
        CliCommand::Validate {
            project_dir: PathBuf::from("proj"),
            json: true,
        }
    );

    let cmd = parse_args(["compile", "proj", "--out", "rep.json"]).unwrap();
    assert_eq!(
        cmd,
        CliCommand::Compile {
            project_dir: PathBuf::from("proj"),
            out: Some(PathBuf::from("rep.json")),
            bundle: None,
            json: false,
        }
    );

    let cmd = parse_args(["play", "proj", "--script", "s.json", "--json"]).unwrap();
    assert_eq!(
        cmd,
        CliCommand::Play {
            project_dir: PathBuf::from("proj"),
            script: PathBuf::from("s.json"),
            out: None,
            update_hashes: false,
            json: true,
        }
    );

    // Missing subcommand -> Usage error.
    assert!(matches!(
        parse_args([] as [&str; 0]),
        Err(ToolError::Usage { .. })
    ));
    // Unknown subcommand -> Usage error.
    assert!(matches!(
        parse_args(["bogus", "proj"]),
        Err(ToolError::Usage { .. })
    ));
    // Missing --script for play -> Usage error.
    assert!(matches!(
        parse_args(["play", "proj"]),
        Err(ToolError::Usage { .. })
    ));
}

#[test]
fn cli_binary_exit_codes_and_json_output() {
    let bin = env!("CARGO_BIN_EXE_vn-tools");
    let dir = TempDir::new("cli_bin");
    build_rich_fixture(dir.path());

    // 1. validate --json on valid project -> exit 0, valid JSON with ok: true.
    let out = Command::new(bin)
        .args(["validate", dir.path().to_str().unwrap(), "--json"])
        .output()
        .expect("run vn-tools validate");
    assert_eq!(out.status.code(), Some(EXIT_SUCCESS));
    let parsed = parse_json_bytes("stdout", &out.stdout).expect("stdout is valid JSON");
    assert_eq!(
        parsed
            .as_object()
            .unwrap()
            .get("ok")
            .unwrap()
            .value
            .as_bool(),
        Some(true)
    );

    // 2. compile --json -> exit 0, valid JSON with bundle_hash.
    let out = Command::new(bin)
        .args(["compile", dir.path().to_str().unwrap(), "--json"])
        .output()
        .expect("run vn-tools compile");
    assert_eq!(out.status.code(), Some(EXIT_SUCCESS));
    let parsed = parse_json_bytes("stdout", &out.stdout).expect("compile stdout is valid JSON");
    assert!(parsed
        .as_object()
        .unwrap()
        .get("report")
        .unwrap()
        .value
        .as_object()
        .unwrap()
        .get("hashes")
        .unwrap()
        .value
        .as_object()
        .unwrap()
        .contains_key("bundle"));

    // 3. pack --out --json -> exit 0, writes manifest file.
    let manifest_out = dir.path().join("packed.json");
    let out = Command::new(bin)
        .args([
            "pack",
            dir.path().to_str().unwrap(),
            "--out",
            manifest_out.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vn-tools pack");
    assert_eq!(out.status.code(), Some(EXIT_SUCCESS));
    assert!(manifest_out.is_file());

    // 4. play --script --json -> exit 0, valid JSON trace.
    let script = dir.path().join("cli_play.json");
    write_file(
        dir.path(),
        "cli_play.json",
        br#"{ "seed": 7, "steps": [{ "command": "continue" }] }"#,
    );
    let out = Command::new(bin)
        .args([
            "play",
            dir.path().to_str().unwrap(),
            "--script",
            script.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vn-tools play");
    assert_eq!(out.status.code(), Some(EXIT_SUCCESS));
    let parsed = parse_json_bytes("stdout", &out.stdout).expect("play stdout is valid JSON");
    assert!(parsed
        .as_object()
        .unwrap()
        .get("trace")
        .unwrap()
        .value
        .as_object()
        .unwrap()
        .contains_key("steps"));

    // 5. Usage error -> exit 2.
    let out = Command::new(bin)
        .args(["unknown_cmd"])
        .output()
        .expect("run vn-tools unknown_cmd");
    assert_eq!(out.status.code(), Some(EXIT_USAGE_OR_IO));

    // 6. Validation failure -> exit 1 with JSON diagnostics.
    write_file(dir.path(), "assets/bg_plaza.png", b""); // still exists; delete it instead
    fs::remove_file(dir.path().join("assets/bg_plaza.png")).expect("remove asset");
    let out = Command::new(bin)
        .args(["validate", dir.path().to_str().unwrap(), "--json"])
        .output()
        .expect("run vn-tools validate broken");
    assert_eq!(out.status.code(), Some(EXIT_VALIDATION_FAILURE));
    let parsed = parse_json_bytes("stdout", &out.stdout).expect("broken validate stdout JSON");
    assert_eq!(
        parsed
            .as_object()
            .unwrap()
            .get("ok")
            .unwrap()
            .value
            .as_bool(),
        Some(false)
    );
}

// ---------------------------------------------------------------------------
// 8. Additional edge-case coverage: i18n escapes, menu warnings, quest stages,
//    host arg mismatch, manifest errors, ToolError::source() chaining
// ---------------------------------------------------------------------------

#[test]
fn i18n_placeholder_escaping_and_invalid_syntax() {
    use vn_tools::extract_placeholders;

    let ok = extract_placeholders("Hello {{literal}} {player} and {count}!").unwrap();
    assert!(ok.contains("player"));
    assert!(ok.contains("count"));
    assert_eq!(ok.len(), 2);

    assert!(extract_placeholders("Broken {unclosed").is_err());
    assert!(extract_placeholders("Broken }stray").is_err());
    assert!(extract_placeholders("Empty {}").is_err());
    assert!(extract_placeholders("Bad {123}").is_err());
}

#[test]
fn menu_all_conditional_warning_and_unreachable_quest_stage_warning() {
    let dir = TempDir::new("warnings_extra");
    build_rich_fixture(dir.path());

    // Make both menu options conditional (neither statically false) -> STORY_MENU_ALL_CONDITIONAL warning.
    let story = fs::read_to_string(dir.path().join("story.json"))
        .unwrap()
        .replace(
        "\"label_key\": \"story.intro.opt_market\",",
        "\"label_key\": \"story.intro.opt_market\",\n          \"condition\": \"gold_bal >= 10\",",
    );
    write_file(dir.path(), "story.json", story.as_bytes());

    // Add an unreachable stage `hidden` to quest `q_welcome` -> WORLD_UNREACHABLE_QUEST_STAGE warning.
    let world = fs::read_to_string(dir.path().join("catalogs/world.json"))
        .unwrap()
        .replace(
            r#"        {
          "id": "done",
          "title_key": "quest.welcome.done.title",
          "objective_key": "quest.welcome.done.obj",
          "next": []
        }"#,
            r#"        {
          "id": "done",
          "title_key": "quest.welcome.done.title",
          "objective_key": "quest.welcome.done.obj",
          "next": []
        },
        {
          "id": "hidden",
          "title_key": "quest.welcome.done.title",
          "objective_key": "quest.welcome.done.obj",
          "next": []
        }"#,
        );
    write_file(dir.path(), "catalogs/world.json", world.as_bytes());

    let diags = validate_project(dir.path());
    assert!(
        !diags.has_errors(),
        "unexpected errors:\n{}",
        diags.to_human_string()
    );
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::STORY_MENU_ALL_CONDITIONAL && d.severity == Severity::Warning));
    assert!(diags
        .items()
        .iter()
        .any(|d| d.code == code::WORLD_UNREACHABLE_QUEST_STAGE && d.severity == Severity::Warning));
}

#[test]
fn host_arg_mismatch_and_manifest_version_and_ambiguous_source_errors() {
    // 1. HOST_ARG_MISMATCH: passing an argument to `grant_bonus_gold` (which has arg_kind: "none").
    let dir1 = TempDir::new("host_arg");
    build_rich_fixture(dir1.path());
    let story = fs::read_to_string(dir1.path().join("story.json"))
        .unwrap()
        .replace(
            "\"effect\": \"grant_bonus_gold\"",
            "\"effect\": \"grant_bonus_gold\",\n      \"arg\": \"10\"",
        );
    write_file(dir1.path(), "story.json", story.as_bytes());
    let d1 = validate_project(dir1.path());
    assert!(d1.items().iter().any(|d| d.code == code::HOST_ARG_MISMATCH));

    // 2. MANIFEST_UNSUPPORTED_VERSION + MANIFEST_AMBIGUOUS_STORY_SOURCE.
    let dir2 = TempDir::new("manifest_err");
    build_rich_fixture(dir2.path());
    let proj = fs::read_to_string(dir2.path().join("project.json"))
        .unwrap()
        .replace("\"format_version\": 1,", "\"format_version\": 99,")
        .replace(
            "\"story_file\": \"story.json\",",
            "\"story_file\": \"story.json\",\n  \"graph_file\": \"graph.json\",",
        );
    write_file(dir2.path(), "project.json", proj.as_bytes());
    let d2 = validate_project(dir2.path());
    assert!(d2
        .items()
        .iter()
        .any(|d| d.code == code::MANIFEST_UNSUPPORTED_VERSION));
    assert!(d2
        .items()
        .iter()
        .any(|d| d.code == code::MANIFEST_AMBIGUOUS_STORY_SOURCE));
}

#[test]
fn tool_error_source_chaining() {
    use std::error::Error as StdError;

    let io_err = ToolError::Io {
        path: PathBuf::from("missing.json"),
        operation: "read",
        source: std::io::Error::new(std::io::ErrorKind::NotFound, "not found"),
    };
    assert!(io_err.source().is_some());
    assert!(io_err.to_string().contains("missing.json"));

    let usage_err = ToolError::Usage {
        message: "bad flag".to_string(),
    };
    assert!(usage_err.source().is_none());
}
