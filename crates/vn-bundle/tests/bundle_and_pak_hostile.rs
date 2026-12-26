//! Phase 7 hostile and determinism test suite for `vn-bundle` (`.vnbundle` and `.vnpak`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_actor::{ActorCatalog, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef};
use vn_bundle::{
    decode_bundle, encode_bundle, fnv1a64, load_content_bundle, load_content_bundle_file,
    read_bundle_file, validate_archive_path, write_bundle_file, BundleError, BundleSpec, Fnv1a64,
    PakArchive, PakBuilder, ProgramSource, BUNDLE_FORMAT_VERSION, BUNDLE_MAGIC, PAK_FORMAT_VERSION,
    PAK_HEADER_LEN, PAK_MAGIC,
};
use vn_core::{Expr, Id, Interner};
use vn_i18n::{Catalog, Locale, Localizer};
use vn_runtime::{AchievementDef, Engine, EngineCommand, EngineConfig};
use vn_sim::{
    CurrencyDef, Grant, ItemDef, LootEntry, LootReward, LootTableDef, RecipeCurrencyCost,
    RecipeDef, RecipeItem, ShopDef, ShopEntry, SimCatalogBuilder, Stock,
};
use vn_story::{Cue, Effect, Instruction, LabelDef, MenuOption, Node, SwitchCase};
use vn_world::{
    ClueDef, DayMask, ExitDef, LocationDef, QuestDef, QuestStage, ScheduleEntry, TriggerDef,
    WorldCatalogBuilder,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_temp_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("vn_bundle_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct RichFixture {
    interner: Interner,
    program_source: ProgramSource,
    actors: ActorCatalog,
    world: vn_world::WorldCatalog,
    sim: vn_sim::SimCatalog,
    achievements: Vec<AchievementDef>,
    external_vars: Vec<Id>,
    required_effects: Vec<Id>,
    i18n: Localizer,
}

fn build_rich_fixture() -> RichFixture {
    let mut interner = Interner::new();
    let mut id = |s: &str| interner.intern(s);

    let game_id = id("phase7_demo");
    let lbl_start = id("start");
    let lbl_helper = id("helper");
    let lbl_branch = id("branch_a");
    let param_x = id("param_x");

    let n0 = id("n0");
    let n1 = id("n1");
    let n2 = id("n2");
    let n3 = id("n3");
    let n4 = id("n4");
    let n5 = id("n5");
    let n6 = id("n6");
    let n7 = id("n7");

    let speaker = id("nadia");
    let face_smile = id("smile");
    let voice_1 = id("v_line_1");
    let txt_intro = id("dlg.intro");
    let txt_choice = id("dlg.choice_a");
    let arg_k = id("count");
    let v_flag = id("story_flag");
    let v_local = id("tmp_local");
    let bg_cafe = id("bg_cafe");
    let sp_nadia = id("sp_nadia_smile");
    let ch_bgm = id("bgm");
    let cue_night = id("track_night");

    // Actor catalog
    let a_name = id("actor.nadia");
    let a_outfit_var = id("nadia_outfit");
    let a_pose_var = id("nadia_pose");
    let a_loc_var = id("nadia_loc");
    let o_default = id("apron");
    let slot_base = id("base");
    let asset_apron = id("nadia_apron");
    let p_idle = id("idle");
    let stat_trust = id("trust");
    let stat_trust_var = id("nadia_trust");

    // World catalog
    let w_loc_var = id("player_loc");
    let loc_cafe = id("cafe");
    let loc_street = id("street");
    let loc_cafe_name = id("loc.cafe");
    let loc_street_name = id("loc.street");
    let q_id = id("q_open");
    let q_title = id("quest.open");
    let q_var = id("q_open_stage");
    let q_s0 = id("stage_0");
    let q_s1 = id("stage_1");
    let q_s0_t = id("quest.s0");
    let q_s1_t = id("quest.s1");
    let trig_id = id("t_night");
    let trig_fired = id("t_night_fired");
    let trig_cmd = id("cmd_night");
    let clue_id = id("clue_receipt");
    let clue_title = id("clue.receipt.title");
    let clue_body = id("clue.receipt.body");
    let clue_tag = id("evidence");

    // Sim catalog
    let cur_egp = id("egp");
    let cur_egp_name = id("cur.egp");
    let cur_egp_var = id("bal_egp");
    let item_beans = id("beans");
    let item_beans_name = id("item.beans");
    let item_beans_var = id("inv_beans");
    let item_coffee = id("coffee");
    let item_coffee_name = id("item.coffee");
    let item_coffee_var = id("inv_coffee");
    let shop_id = id("market");
    let shop_name = id("shop.market");
    let shop_stock_var = id("stock_beans");
    let loot_id = id("tip_jar");
    let rec_id = id("brew_coffee");

    // Achievements
    let ach_id = id("ach_first_brew");
    let ach_title = id("ach.first_brew");

    // Expressions
    let e_zero = Expr::parse("0", &mut interner).unwrap();
    let e_one = Expr::parse("1", &mut interner).unwrap();
    let e_cond = Expr::parse("story_flag >= 1 && nadia_trust >= 0", &mut interner).unwrap();
    let e_switch = Expr::parse("story_flag", &mut interner).unwrap();
    let e_param = Expr::parse("param_x + 2", &mut interner).unwrap();
    let e_ach = Expr::parse("inv_coffee >= 1", &mut interner).unwrap();
    let e_trig = Expr::parse("bal_egp >= 100", &mut interner).unwrap();

    let mut say_args = BTreeMap::new();
    say_args.insert(arg_k, e_one.clone());

    let program_source = ProgramSource {
        program_id: game_id,
        entry_label: Some(lbl_start),
        labels: vec![
            LabelDef::new(lbl_start, n0),
            LabelDef::new(lbl_branch, n5),
            LabelDef::with_params(lbl_helper, n6, vec![param_x]),
        ],
        nodes: vec![
            Node::new(
                n0,
                Instruction::Set {
                    name: v_flag,
                    expr: e_zero,
                },
            ),
            Node::new(
                n1,
                Instruction::AddVar {
                    name: v_flag,
                    delta: e_one.clone(),
                },
            ),
            Node::new(n2, Instruction::Cue(Cue::Scene { asset: bg_cafe })),
            Node::new(
                n3,
                Instruction::Cue(Cue::Show {
                    actor: speaker,
                    asset: sp_nadia,
                    layer: 1,
                    x: 100,
                    y: 200,
                }),
            ),
            Node::new(
                n4,
                Instruction::Say {
                    speaker: Some(speaker),
                    face: Some(face_smile),
                    text: txt_intro,
                    args: say_args,
                    voice: Some(voice_1),
                },
            ),
            Node::new(
                n5,
                Instruction::Switch {
                    expr: e_switch,
                    cases: vec![SwitchCase {
                        value: e_one.clone(),
                        target: lbl_branch,
                    }],
                    default: None,
                },
            ),
            Node::new(
                n6,
                Instruction::Let {
                    name: v_local,
                    expr: e_param,
                },
            ),
            Node::new(
                n7,
                Instruction::Menu {
                    text: Some(txt_intro),
                    options: vec![MenuOption {
                        label: txt_choice,
                        condition: Some(e_cond),
                        effects: vec![Effect::AddVar {
                            name: v_flag,
                            delta: e_one,
                        }],
                        target: None,
                    }],
                },
            ),
            Node::new(
                interner.intern("n8"),
                Instruction::Cue(Cue::Audio {
                    channel: ch_bgm,
                    cue: cue_night,
                }),
            ),
            Node::new(interner.intern("n9"), Instruction::End),
        ],
    };

    let actors = ActorCatalog::new(vec![ActorDef {
        id: speaker,
        name_key: a_name,
        outfit_var: a_outfit_var,
        pose_var: a_pose_var,
        location_var: Some(a_loc_var),
        default_outfit: o_default,
        default_pose: p_idle,
        default_location: Some(loc_cafe),
        outfits: vec![OutfitDef {
            id: o_default,
            layers: vec![LayerDef {
                slot: slot_base,
                asset: asset_apron,
                z: 0,
            }],
        }],
        poses: vec![PoseDef {
            id: p_idle,
            asset: sp_nadia,
        }],
        stats: vec![StatDef {
            id: stat_trust,
            var: stat_trust_var,
            min: 0,
            max: 100,
            default: 10,
        }],
    }])
    .unwrap();

    let world = WorldCatalogBuilder::new()
        .location_var(w_loc_var)
        .default_location(loc_cafe)
        .with_location(LocationDef {
            id: loc_cafe,
            name_key: loc_cafe_name,
            background_asset: Some(bg_cafe),
            exits: vec![ExitDef {
                to: loc_street,
                minutes: 5,
                condition: None,
            }],
        })
        .with_location(LocationDef {
            id: loc_street,
            name_key: loc_street_name,
            background_asset: None,
            exits: vec![],
        })
        .with_schedule(ScheduleEntry {
            actor: speaker,
            location: loc_cafe,
            start_minute: 480,
            end_minute: 1200,
            days: DayMask::ALL,
        })
        .with_quest(QuestDef {
            id: q_id,
            title_key: q_title,
            stage_var: q_var,
            entry_stage: q_s0,
            stages: vec![
                QuestStage {
                    id: q_s0,
                    title_key: q_s0_t,
                    objective_key: None,
                    next: vec![q_s1],
                },
                QuestStage {
                    id: q_s1,
                    title_key: q_s1_t,
                    objective_key: None,
                    next: vec![],
                },
            ],
        })
        .with_trigger(TriggerDef {
            id: trig_id,
            condition: e_trig,
            once: true,
            fired_var: Some(trig_fired),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: trig_cmd,
        })
        .with_clue(ClueDef {
            id: clue_id,
            title_key: clue_title,
            body_key: clue_body,
            tags: vec![clue_tag],
        })
        .build()
        .unwrap();

    let sim = SimCatalogBuilder::new()
        .with_currency(CurrencyDef {
            id: cur_egp,
            name_key: cur_egp_name,
            balance_var: cur_egp_var,
            default_balance: 50,
            max_balance: 10_000,
        })
        .with_item(ItemDef {
            id: item_beans,
            name_key: item_beans_name,
            description_key: None,
            icon_asset: None,
            count_var: item_beans_var,
            default_count: 2,
            max_stack: 99,
            base_price: Some(15),
            sell_permille: 500,
        })
        .with_item(ItemDef {
            id: item_coffee,
            name_key: item_coffee_name,
            description_key: None,
            icon_asset: None,
            count_var: item_coffee_var,
            default_count: 0,
            max_stack: 99,
            base_price: Some(30),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: shop_id,
            name_key: shop_name,
            currency: cur_egp,
            entries: vec![ShopEntry {
                item: item_beans,
                price_override: Some(12),
                stock: Stock::Limited {
                    stock_var: shop_stock_var,
                    default_stock: 10,
                    max_stock: 20,
                },
                condition: None,
            }],
        })
        .with_loot_table(LootTableDef {
            id: loot_id,
            entries: vec![
                LootEntry {
                    reward: LootReward::Currency {
                        currency: cur_egp,
                        min_qty: 5,
                        max_qty: 20,
                    },
                    weight: 3,
                },
                LootEntry {
                    reward: LootReward::Item {
                        item: item_beans,
                        min_qty: 1,
                        max_qty: 2,
                    },
                    weight: 1,
                },
            ],
        })
        .with_recipe(RecipeDef {
            id: rec_id,
            inputs: vec![RecipeItem {
                item: item_beans,
                qty: 1,
            }],
            currency_costs: vec![RecipeCurrencyCost {
                currency: cur_egp,
                amount: 2,
            }],
            outputs: vec![RecipeItem {
                item: item_coffee,
                qty: 1,
            }],
            time_cost: 5,
            condition: None,
        })
        .build()
        .unwrap();

    let achievements = vec![AchievementDef {
        id: ach_id,
        title_key: ach_title,
        condition: e_ach,
        reward: vec![
            Grant::Currency {
                currency: cur_egp,
                amount: 25,
            },
            Grant::Item {
                item: item_beans,
                qty: 1,
            },
        ],
    }];

    let mut i18n = Localizer::with_default_locale(Locale::new("en"));
    let mut cat_en = Catalog::new(Locale::new("en"));
    cat_en.insert("dlg.intro".to_string(), "Welcome ({count})".to_string());
    cat_en.insert("dlg.choice_a".to_string(), "Continue".to_string());
    i18n.add_catalog(cat_en);

    RichFixture {
        interner,
        program_source,
        actors,
        world,
        sim,
        achievements,
        external_vars: vec![v_flag],
        required_effects: vec![],
        i18n,
    }
}

#[test]
fn vnbundle_roundtrip_is_deterministic_same_hash_and_boots_engine() {
    let f = build_rich_fixture();
    let orig_program = f.program_source.build_program().unwrap();

    let spec = BundleSpec {
        game_id: "phase7_demo",
        default_locale: "en",
        interner: &f.interner,
        program: &f.program_source,
        actors: &f.actors,
        world: &f.world,
        sim: &f.sim,
        achievements: &f.achievements,
        external_vars: &f.external_vars,
        required_effects: &f.required_effects,
        builtin_effects: &[],
        i18n: Some(&f.i18n),
    };

    let bytes1 = encode_bundle(&spec).unwrap();
    let bytes2 = encode_bundle(&spec).unwrap();
    assert_eq!(bytes1, bytes2);
    assert_eq!(fnv1a64(&bytes1), fnv1a64(&bytes2));

    // Shuffled label & external_var order must still produce byte-for-byte identical output.
    let mut shuffled_source = f.program_source.clone();
    shuffled_source.labels.reverse();
    let mut shuffled_spec = spec;
    shuffled_spec.program = &shuffled_source;
    let bytes3 = encode_bundle(&shuffled_spec).unwrap();
    assert_eq!(bytes1, bytes3);

    // Decode from bytes
    let loaded = decode_bundle(&bytes1).unwrap();
    assert_eq!(loaded.format_version, BUNDLE_FORMAT_VERSION);
    assert_eq!(loaded.game_id, "phase7_demo");
    assert_eq!(
        loaded.content.program.content_hash(),
        orig_program.content_hash()
    );
    assert_eq!(
        loaded.content.actors.content_hash(),
        f.actors.content_hash()
    );
    assert_eq!(loaded.content.world.content_hash(), f.world.content_hash());
    assert_eq!(loaded.content.sim.content_hash(), f.sim.content_hash());
    assert_eq!(loaded.i18n.text("dlg.intro"), "Welcome ({count})");

    // Re-encode from LoadedBundle -> exact same bytes & hash!
    let reencoded = encode_bundle(&loaded.as_spec()).unwrap();
    assert_eq!(bytes1, reencoded);
    assert_eq!(fnv1a64(&bytes1), fnv1a64(&reencoded));

    // File roundtrip + Engine::new boot
    let dir = fresh_temp_dir("roundtrip");
    let path = dir.join("game.vnbundle");
    let summary = write_bundle_file(&path, &shuffled_spec).unwrap();
    assert_eq!(summary.total_bytes, bytes1.len() as u64);
    assert_eq!(summary.checksum, loaded.checksum);
    let from_file = read_bundle_file(&path).unwrap();
    assert_eq!(from_file.checksum, loaded.checksum);
    let mut content = load_content_bundle_file(&path).unwrap();
    let cmd_night = content.interner.get("cmd_night").unwrap();
    content
        .host_registry
        .register_fn(
            cmd_night,
            vn_runtime::ArgKind::None,
            |_ctx, _effect, _args| Ok(Vec::new()),
        )
        .unwrap();
    let mut engine = Engine::new(content, EngineConfig::default(), 42).unwrap();
    let step = engine.step(EngineCommand::Continue).unwrap();
    assert!(step.state_hash != 0);

    // Direct load_content_bundle from bytes
    let mut content2 = load_content_bundle(&bytes1).unwrap();
    content2
        .host_registry
        .register_fn(
            cmd_night,
            vn_runtime::ArgKind::None,
            |_ctx, _effect, _args| Ok(Vec::new()),
        )
        .unwrap();
    let mut engine2 = Engine::new(content2, EngineConfig::default(), 42).unwrap();
    let step2 = engine2.step(EngineCommand::Continue).unwrap();
    assert_eq!(step.state_hash, step2.state_hash);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_vnbundle_truncated_bitflip_future_trailing_typed_errors_no_panic() {
    let f = build_rich_fixture();
    let spec = BundleSpec {
        game_id: "phase7_demo",
        default_locale: "en",
        interner: &f.interner,
        program: &f.program_source,
        actors: &f.actors,
        world: &f.world,
        sim: &f.sim,
        achievements: &f.achievements,
        external_vars: &f.external_vars,
        required_effects: &f.required_effects,
        builtin_effects: &[],
        i18n: Some(&f.i18n),
    };
    let valid = encode_bundle(&spec).unwrap();

    // 1. Every single truncation prefix 0..valid.len() -> typed Truncated error, no panic.
    for cut in 0..valid.len() {
        let err = decode_bundle(&valid[..cut]).unwrap_err();
        assert!(
            matches!(err, BundleError::Truncated { .. }),
            "cut={cut} expected Truncated, got {err:?}"
        );
    }

    // 2. Single-bit flips across header, checksum, and payload -> typed error, no panic.
    for byte_idx in [
        0usize,
        7,
        8,
        12,
        16,
        20,
        27,
        28,
        valid.len() / 2,
        valid.len() - 1,
    ] {
        let mut flipped = valid.clone();
        flipped[byte_idx] ^= 0x01;
        let err = decode_bundle(&flipped).unwrap_err();
        assert!(
            matches!(
                err,
                BundleError::InvalidMagic { .. }
                    | BundleError::UnsupportedVersion { .. }
                    | BundleError::InvalidData { .. }
                    | BundleError::Truncated { .. }
                    | BundleError::TrailingBytes { .. }
                    | BundleError::ChecksumMismatch { .. }
            ),
            "bitflip at byte {byte_idx} produced unexpected error: {err:?}"
        );
    }

    // 3. Future versions and version 0 -> typed UnsupportedVersion.
    for bad_ver in [0u32, BUNDLE_FORMAT_VERSION + 1, 99, u32::MAX] {
        let mut future = valid.clone();
        future[8..12].copy_from_slice(&bad_ver.to_le_bytes());
        let err = decode_bundle(&future).unwrap_err();
        assert!(
            matches!(
                err,
                BundleError::UnsupportedVersion {
                    format: "vnbundle",
                    found,
                    ..
                } if found == bad_ver
            ),
            "version {bad_ver} expected UnsupportedVersion, got {err:?}"
        );
    }

    // 4. Trailing garbage -> typed TrailingBytes.
    let mut trailing = valid.clone();
    trailing.push(0xAA);
    assert!(matches!(
        decode_bundle(&trailing),
        Err(BundleError::TrailingBytes {
            format: "vnbundle",
            count: 1
        })
    ));

    // 5. Crafted OOM bomb with valid checksum -> typed Truncated/InvalidData, no panic/OOM.
    let mut bomb_payload = Vec::new();
    bomb_payload.extend_from_slice(&u32::MAX.to_le_bytes()); // fake huge game_id len
    let mut bomb = Vec::new();
    bomb.extend_from_slice(&BUNDLE_MAGIC);
    bomb.extend_from_slice(&BUNDLE_FORMAT_VERSION.to_le_bytes());
    bomb.extend_from_slice(&0u32.to_le_bytes());
    bomb.extend_from_slice(&(bomb_payload.len() as u32).to_le_bytes());
    let mut h = Fnv1a64::new();
    h.update(&bomb);
    h.update(&bomb_payload);
    bomb.extend_from_slice(&h.finish().to_le_bytes());
    bomb.extend_from_slice(&bomb_payload);
    let err = decode_bundle(&bomb).unwrap_err();
    assert!(matches!(
        err,
        BundleError::InvalidData { .. } | BundleError::Truncated { .. }
    ));
}

#[test]
fn vnpak_deterministic_roundtrip_file_and_bytes_and_hostile_corruption() {
    // Insertion-order independence -> byte-for-byte identical archive & hash.
    let mut b1 = PakBuilder::new();
    b1.add_bytes("bg_cafe", "assets/bg_cafe.png", b"PNG-CAFE-DATA".to_vec())
        .unwrap();
    b1.add_bytes(
        "sp_nadia",
        "assets/sprites/nadia.png",
        b"PNG-NADIA".to_vec(),
    )
    .unwrap();
    b1.add_bytes("empty", "assets/empty.bin", Vec::new())
        .unwrap();
    let pak_bytes_1 = b1.build_bytes().unwrap();

    let mut b2 = PakBuilder::new();
    b2.add_bytes("empty", "assets/empty.bin", Vec::new())
        .unwrap();
    b2.add_bytes(
        "sp_nadia",
        "assets/sprites/nadia.png",
        b"PNG-NADIA".to_vec(),
    )
    .unwrap();
    b2.add_bytes("bg_cafe", "assets/bg_cafe.png", b"PNG-CAFE-DATA".to_vec())
        .unwrap();
    let pak_bytes_2 = b2.build_bytes().unwrap();

    assert_eq!(pak_bytes_1, pak_bytes_2);
    assert_eq!(fnv1a64(&pak_bytes_1), fnv1a64(&pak_bytes_2));

    // In-memory bytes archive
    let mem = PakArchive::from_bytes(pak_bytes_1.clone()).unwrap();
    assert_eq!(mem.format_version(), PAK_FORMAT_VERSION);
    assert_eq!(mem.len(), 3);
    assert_eq!(mem.read_entry("bg_cafe").unwrap(), b"PNG-CAFE-DATA");
    assert_eq!(mem.read_entry("sp_nadia").unwrap(), b"PNG-NADIA");
    assert_eq!(mem.read_entry("empty").unwrap(), b"");
    assert!(matches!(
        mem.read_entry("missing"),
        Err(BundleError::EntryNotFound { .. })
    ));

    // File-backed archive
    let dir = fresh_temp_dir("vnpak");
    let pak_path = dir.join("assets.vnpak");
    let summary = b1.write_file(&pak_path).unwrap();
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.archive_checksum, mem.archive_checksum());

    let disk = PakArchive::open(&pak_path).unwrap();
    assert_eq!(disk.archive_checksum(), mem.archive_checksum());
    assert_eq!(disk.read_entry("bg_cafe").unwrap(), b"PNG-CAFE-DATA");

    // Tamper 1 byte of data on disk AFTER opening -> per-entry checksum catches it!
    let mut disk_bytes = std::fs::read(&pak_path).unwrap();
    let last = disk_bytes.len() - 1;
    disk_bytes[last] ^= 0x80;
    std::fs::write(&pak_path, &disk_bytes).unwrap();
    assert!(matches!(
        disk.read_entry("sp_nadia"),
        Err(BundleError::ChecksumMismatch { .. })
    ));

    // Every single truncation prefix -> typed error, no panic.
    for cut in 0..pak_bytes_1.len() {
        let err = PakArchive::from_bytes(pak_bytes_1[..cut].to_vec()).unwrap_err();
        assert!(
            matches!(
                err,
                BundleError::Truncated { .. } | BundleError::ChecksumMismatch { .. }
            ),
            "vnpak cut={cut} unexpected error: {err:?}"
        );
    }

    // Single-bit flips across header, checksum, index, data -> typed error, no panic.
    for idx in [
        0usize,
        8,
        12,
        16,
        20,
        28,
        32,
        PAK_HEADER_LEN,
        pak_bytes_1.len() - 1,
    ] {
        let mut flipped = pak_bytes_1.clone();
        flipped[idx] ^= 0x01;
        assert!(PakArchive::from_bytes(flipped).is_err());
    }

    // Future version -> UnsupportedVersion.
    let mut future = pak_bytes_1.clone();
    future[8..12].copy_from_slice(&(PAK_FORMAT_VERSION + 7).to_le_bytes());
    assert!(matches!(
        PakArchive::from_bytes(future),
        Err(BundleError::UnsupportedVersion {
            format: "vnpak",
            found: 8,
            ..
        })
    ));

    // Bad magic -> InvalidMagic.
    let mut bad_magic = pak_bytes_1.clone();
    bad_magic[0..8].copy_from_slice(&PAK_MAGIC);
    bad_magic[0] = b'X';
    assert!(matches!(
        PakArchive::from_bytes(bad_magic),
        Err(BundleError::InvalidMagic {
            format: "vnpak",
            ..
        })
    ));

    // Duplicate entry rejected.
    let mut dup = PakBuilder::new();
    dup.add_bytes("a", "assets/a.png", vec![1]).unwrap();
    assert!(matches!(
        dup.add_bytes("a", "assets/b.png", vec![2]),
        Err(BundleError::DuplicateEntry { .. })
    ));

    // Hostile Unix & Windows traversal paths rejected.
    for bad_path in [
        "",
        "../secret.png",
        "assets/../../secret.png",
        "/etc/passwd",
        "..\\secret.png",
        "assets\\bg.png",
        "\\Windows\\win.ini",
        "\\\\server\\share\\x.png",
        "C:\\Windows\\win.ini",
        "c:foo.png",
        "bad\0.png",
    ] {
        assert!(
            matches!(
                validate_archive_path(bad_path),
                Err(BundleError::InvalidPath { .. })
            ),
            "should reject `{bad_path}`"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
