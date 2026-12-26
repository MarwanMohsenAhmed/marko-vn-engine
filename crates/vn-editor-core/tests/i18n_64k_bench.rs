//! Phase 6 performance & correctness tests:
//! - 64,000-row multilingual `I18nDoc` filtering & editing
//! - Lossless `CatalogsDoc` loading, patching, and 6-layer doll budget audit

use std::path::PathBuf;
use std::time::Instant;

use vn_editor_core::{CatalogsDoc, I18nDoc, I18nFilter, MAX_DOLL_LAYERS};

fn slice_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/last-night-cafe-slice")
        .canonicalize()
        .expect("slice directory exists")
}

#[test]
fn i18n_64k_rows_filter_and_edit_scale_cleanly() {
    let locales = ["ar", "en", "fr", "zh-Hans", "ja"];
    let mut doc = I18nDoc::empty("en", locales.iter().map(|s| s.to_string()).collect());

    let t0 = Instant::now();
    for i in 0..64_000usize {
        let key = if i == 42_123 {
            "story.special.needle_42123".to_string()
        } else {
            format!("story.line.{i:05}")
        };
        doc.set(&key, "en", Some(format!("English line #{i}")));
        doc.set(&key, "ar", Some(format!("\u{0633}\u{0637}\u{0631} {i}")));
    }
    let load_ms = t0.elapsed().as_millis();
    assert_eq!(doc.keys().len(), 64_000);

    let t_filter = Instant::now();
    let filter = I18nFilter {
        query: "needle_42123".to_string(),
        ..I18nFilter::default()
    };
    let matches = doc.filtered_rows(&filter);
    let filter_ms = t_filter.elapsed().as_millis();

    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].key, "story.special.needle_42123");
    doc.set(&matches[0].key, "fr", Some("Ligne speciale".to_string()));
    assert_eq!(doc.get(&matches[0].key, "fr"), Some("Ligne speciale"));
    eprintln!("i18n 64k bench: load={load_ms}ms filter={filter_ms}ms");
}

#[test]
fn catalogs_doc_loads_patches_and_checks_doll_layer_budget() {
    let root = slice_dir();
    let mut cat = CatalogsDoc::load_from_project(&root).expect("load slice catalogs");
    assert_eq!(cat.actors.len(), 2);
    assert_eq!(cat.locations.len(), 2);
    assert_eq!(cat.currencies.len(), 1);
    assert!(cat.items.len() >= 4);
    assert_eq!(cat.achievements.len(), 1);
    assert!(
        cat.doll_layer_budget_warnings().is_empty(),
        "slice outfits must stay within {MAX_DOLL_LAYERS} layers"
    );

    // Patch sim.json losslessly (preserving recipes/shops/loot_tables).
    let raw_sim = std::fs::read_to_string(root.join("catalogs/sim.json")).unwrap();
    cat.currencies[0].default_balance = 300;
    cat.items[0].base_price = 15;
    let patched_sim = cat.patch_sim_json(&raw_sim).expect("patch sim.json");
    assert!(patched_sim.contains("\"default_balance\": 300"));
    assert!(patched_sim.contains("\"base_price\": 15"));
    assert!(patched_sim.contains("\"recipes\""));
    assert!(patched_sim.contains("\"shops\""));
    assert!(patched_sim.contains("\"loot_tables\""));

    // Patch achievements.json losslessly.
    let raw_ach = std::fs::read_to_string(root.join("catalogs/achievements.json")).unwrap();
    cat.achievements[0].condition = "served_cups >= 1".to_string();
    let patched_ach = cat
        .patch_achievements_json(&raw_ach)
        .expect("patch achievements.json");
    assert!(patched_ach.contains("served_cups >= 1"));
    assert!(patched_ach.contains("\"reward\""));

    // Patch actors.json losslessly (preserving outfits/poses/stats).
    let raw_actors = std::fs::read_to_string(root.join("catalogs/actors.json")).unwrap();
    cat.actors[0].default_outfit = "casual".to_string();
    let patched_actors = cat
        .patch_actors_json(&raw_actors)
        .expect("patch actors.json");
    assert!(patched_actors.contains("\"default_outfit\": \"casual\""));
    assert!(patched_actors.contains("\"outfits\""));
    assert!(patched_actors.contains("\"stats\""));

    // Patch world.json losslessly (preserving schedules/clues/triggers).
    let raw_world = std::fs::read_to_string(root.join("catalogs/world.json")).unwrap();
    cat.locations[0].background_asset = "bg_market_day".to_string();
    let patched_world = cat.patch_world_json(&raw_world).expect("patch world.json");
    assert!(patched_world.contains("\"background_asset\": \"bg_market_day\""));
    assert!(patched_world.contains("\"schedules\""));
    assert!(patched_world.contains("\"triggers\""));
}
