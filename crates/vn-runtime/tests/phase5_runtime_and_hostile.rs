//! Phase 5 acceptance and hostile test suite for `vn-runtime`:
//! - Owned-var write protection + read typo hole fix (`written_vars` vs `read_vars`)
//! - Stale menu refresh after management step + transactional rollback on `NoVisibleOptions`
//! - `StageState` tracking + deterministic restore cues (`bg`/`actors`/`audio`) on Undo/Redo/Load
//! - `std.*` multi-arg builtins (all 13) + cap enforcement + hostile arg transactional rollback
//! - `LoadPolicy` (`Strict` vs `PatchCompatible`) + `ProgramPatched` event + deleted-node rejection
//! - `FrameKind::MinigameRequest` auto-entry, `EngineCommand::Tick { dt_ms }`, `MinigameSpec` max duration abort
//! - Dialogue backlog ring (100-entry default) + rollback synchronization + transactional error restore

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_actor::{ActorCatalog, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef};
use vn_core::{Expr, Id, Interner, Rng, Value};
use vn_runtime::host::std_builtin;
use vn_runtime::{
    BacklogEntry, ConditionOwner, ContentBundle, Engine, EngineCommand, EngineConfig, EngineEvent,
    HostRegistry, LoadPolicy, MinigameBudgetKind, MinigameError, MinigameFactory, MinigameFrame,
    MinigameInput, MinigameOutcome, MinigameRegistry, MinigameSession, MinigameSpec,
    MinigameStatus, MinigameStep, Mode, RuntimeError, StartupIssue, StepPhase,
    DEFAULT_BACKLOG_CAPACITY, MAX_BACKLOG_CAPACITY,
};
use vn_save::SaveStore;
use vn_sim::{CurrencyDef, ItemDef, RecipeDef, RecipeItem, ShopDef, ShopEntry, SimCatalog, Stock};
use vn_story::{Cue, Effect, FrameKind, Instruction, MenuOption, ProgramBuilder};
use vn_world::{ClueDef, LocationDef, QuestDef, QuestStage, WorldCatalog};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_save_dir(tag: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "vn_runtime_phase5_{tag}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ===========================================================================
// 1. Owned-var write protection + read typo hole fix
// ===========================================================================

#[test]
fn phase5_owned_var_write_protection_and_read_typo_hole_fixed() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.owned_protect");
    let cur_gold = i.intern("cur.gold");
    let v_gold = i.intern("v_gold");
    let v_typo = i.intern("v_typo");
    let v_flag = i.intern("v_flag");

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur_gold,
            name_key: i.intern("name.gold"),
            balance_var: v_gold,
            default_balance: 50,
            max_balance: 500,
        })
        .build()
        .unwrap();

    // Story directly writes `v_gold` (owned by SimCatalog) AND reads undeclared `v_typo`.
    let expr_100 = Expr::parse("100", &mut i).unwrap();
    let expr_cond = Expr::parse("v_typo > 0", &mut i).unwrap();
    let expr_true = Expr::parse("true", &mut i).unwrap();
    let lbl_end = i.intern("lbl.end");
    let n_set = i.intern("n.set_owned");
    let n_jmp = i.intern("n.read_typo");
    let n_ok = i.intern("n.ok");
    let n_end = i.intern("n.end");

    let prog = ProgramBuilder::new(prog_id)
        .label(lbl_end, n_end)
        .node(
            n_set,
            Instruction::Set {
                name: v_gold,
                expr: expr_100,
            },
        )
        .node(
            n_jmp,
            Instruction::JumpIf {
                condition: expr_cond,
                target: lbl_end,
            },
        )
        .node(
            n_ok,
            Instruction::Set {
                name: v_flag,
                expr: expr_true,
            },
        )
        .node(n_end, Instruction::End)
        .build()
        .unwrap();

    // Also attach a world exit condition referencing `v_typo`: must NOT be promoted via story read.
    let loc_a = i.intern("loc.a");
    let loc_b = i.intern("loc.b");
    let v_loc = i.intern("v_player_loc");
    let world_cond = Expr::parse("v_typo == 1", &mut i).unwrap();
    let world = WorldCatalog::builder()
        .location_var(v_loc)
        .default_location(loc_a)
        .with_location(LocationDef {
            id: loc_a,
            name_key: i.intern("name.a"),
            background_asset: None,
            exits: vec![vn_world::ExitDef {
                to: loc_b,
                minutes: 5,
                condition: Some(world_cond),
            }],
        })
        .with_location(LocationDef {
            id: loc_b,
            name_key: i.intern("name.b"),
            background_asset: None,
            exits: vec![],
        })
        .build()
        .unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .sim(sim)
        .world(world)
        .build();

    let err = Engine::new(bundle, EngineConfig::default(), 7).unwrap_err();
    let RuntimeError::StartupValidation { issues } = err else {
        panic!("expected StartupValidation, got {err:?}");
    };

    assert!(
        issues.iter().any(
            |iss| matches!(iss, StartupIssue::StoryWritesOwnedVar { var, .. } if *var == v_gold)
        ),
        "expected StoryWritesOwnedVar for v_gold, got {issues:?}"
    );
    assert!(
        issues.iter().any(|iss| matches!(
            iss,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Story
            } if *var == v_typo
        )),
        "expected Story UndeclaredConditionVar for v_typo, got {issues:?}"
    );
    assert!(
        issues.iter().any(|iss| matches!(
            iss,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::World
            } if *var == v_typo
        )),
        "expected World UndeclaredConditionVar for v_typo (not promoted by story read), got {issues:?}"
    );

    // Reading an owned var in story (without writing it) MUST succeed cleanly.
    let mut i2 = Interner::new();
    let p2 = i2.intern("prog.read_owned_ok");
    let c2 = i2.intern("cur.gold");
    let vg2 = i2.intern("v_gold");
    let sim2 = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: c2,
            name_key: i2.intern("name.gold"),
            balance_var: vg2,
            default_balance: 50,
            max_balance: 500,
        })
        .build()
        .unwrap();
    let cond_ok = Expr::parse("v_gold >= 50", &mut i2).unwrap();
    let lbl_done = i2.intern("lbl.done");
    let n1 = i2.intern("n1");
    let n2 = i2.intern("n2");
    let prog2 = ProgramBuilder::new(p2)
        .label(lbl_done, n2)
        .node(
            n1,
            Instruction::JumpIf {
                condition: cond_ok,
                target: lbl_done,
            },
        )
        .node(n2, Instruction::End)
        .build()
        .unwrap();
    let bundle2 = ContentBundle::builder(prog2, i2).sim(sim2).build();
    let mut eng = Engine::new(bundle2, EngineConfig::default(), 1).unwrap();
    let out = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out.frame.unwrap().kind, FrameKind::End);
}

// ===========================================================================
// 2. Stale menu refresh after management step + atomic rollback on NoVisibleOptions
// ===========================================================================

#[test]
fn phase5_stale_menu_refresh_and_atomic_rollback_on_empty_menu() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.menu_refresh");
    let cur_gold = i.intern("cur.gold");
    let v_gold = i.intern("v_gold");
    let item_tea = i.intern("item.tea");
    let v_tea = i.intern("v_tea");
    let shop_cafe = i.intern("shop.cafe");
    let picked = i.intern("picked");

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur_gold,
            name_key: i.intern("name.gold"),
            balance_var: v_gold,
            default_balance: 100,
            max_balance: 500,
        })
        .with_item(ItemDef {
            id: item_tea,
            name_key: i.intern("name.tea"),
            description_key: None,
            icon_asset: None,
            count_var: v_tea,
            default_count: 0,
            max_stack: 10,
            base_price: Some(60),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: shop_cafe,
            name_key: i.intern("name.shop"),
            currency: cur_gold,
            entries: vec![ShopEntry {
                item: item_tea,
                price_override: Some(60),
                stock: Stock::Unlimited,
                condition: None,
            }],
        })
        .build()
        .unwrap();

    // Menu where the ONLY option requires v_gold >= 100.
    let cond_rich = Expr::parse("v_gold >= 100", &mut i).unwrap();
    let set_one = Expr::parse("1", &mut i).unwrap();
    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n.menu"),
            Instruction::Menu {
                text: Some(i.intern("txt.menu")),
                options: vec![MenuOption {
                    label: i.intern("opt.vip_only"),
                    condition: Some(cond_rich),
                    effects: vec![Effect::Set {
                        name: picked,
                        expr: set_one,
                    }],
                    target: None,
                }],
            },
        )
        .node(i.intern("n.end"), Instruction::End)
        .build()
        .unwrap();

    let bundle = ContentBundle::builder(prog, i).sim(sim).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 42).unwrap();

    let m = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(m.frame.as_ref().unwrap().options.len(), 1);
    let hash_before = eng.state_hash();
    let undo_before = eng.undo_len();

    // Buying tea drops gold to 40, leaving 0 visible options -> must error and roll back atomically!
    let err = eng
        .step(EngineCommand::Buy {
            shop: shop_cafe,
            item: item_tea,
            qty: 1,
        })
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::Story {
            phase: StepPhase::Management,
            source: vn_story::StoryError::NoVisibleOptions { .. }
        }
    ));
    assert_eq!(eng.state_hash(), hash_before);
    assert_eq!(eng.undo_len(), undo_before);
    assert_eq!(eng.sim().balance(eng.state(), cur_gold).unwrap(), 100);
    assert_eq!(eng.sim().count(eng.state(), item_tea).unwrap(), 0);
    assert_eq!(eng.current_frame().unwrap().options.len(), 1);
}

// ===========================================================================
// 3. StageState tracking + Undo/Redo/Load restore cues (bg / actors / audio)
// ===========================================================================

#[test]
fn phase5_stage_state_tracked_and_undo_redo_load_restore_cues() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.stage");
    let bg_day = i.intern("bg.day");
    let bg_night = i.intern("bg.night");
    let actor_a = i.intern("actor.a");
    let actor_b = i.intern("actor.b");
    let spr_a1 = i.intern("spr.a1");
    let spr_b1 = i.intern("spr.b1");
    let ch_bgm = i.intern("ch.bgm");
    let ch_amb = i.intern("ch.amb");
    let trk_day = i.intern("trk.day");
    let trk_night = i.intern("trk.night");
    let trk_rain = i.intern("trk.rain");

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n1"),
            Instruction::Cue(Cue::Background { asset: bg_day }),
        )
        .node(
            i.intern("n2"),
            Instruction::Cue(Cue::Show {
                actor: actor_a,
                asset: spr_a1,
                layer: 1,
                x: 100,
                y: 200,
            }),
        )
        .node(
            i.intern("n3"),
            Instruction::Cue(Cue::Show {
                actor: actor_b,
                asset: spr_b1,
                layer: 2,
                x: 300,
                y: 200,
            }),
        )
        .node(
            i.intern("n4"),
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: trk_day,
            }),
        )
        .node(
            i.intern("n5"),
            Instruction::Cue(Cue::Audio {
                channel: ch_amb,
                cue: trk_rain,
            }),
        )
        .node(
            i.intern("n6"),
            Instruction::Say {
                speaker: Some(actor_a),
                face: None,
                text: i.intern("txt.day"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            i.intern("n7"),
            Instruction::Cue(Cue::Background { asset: bg_night }),
        )
        .node(
            i.intern("n8"),
            Instruction::Cue(Cue::Hide { actor: actor_b }),
        )
        .node(
            i.intern("n9"),
            Instruction::Cue(Cue::StopAudio { channel: ch_amb }),
        )
        .node(
            i.intern("n10"),
            Instruction::Cue(Cue::Audio {
                channel: ch_bgm,
                cue: trk_night,
            }),
        )
        .node(
            i.intern("n11"),
            Instruction::Say {
                speaker: Some(actor_a),
                face: None,
                text: i.intern("txt.night"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(i.intern("n12"), Instruction::End)
        .build()
        .unwrap();

    let dir = temp_save_dir("stage");
    let store = SaveStore::open(&dir).unwrap();
    let bundle = ContentBundle::builder(prog, i).build();
    let mut eng = Engine::with_save_store(bundle, EngineConfig::default(), 9, store).unwrap();

    // Step 1: Day stage
    let _ = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(eng.stage().background(), Some(bg_day));
    assert_eq!(eng.stage().actors().len(), 2);
    assert_eq!(eng.stage().audio_cue(ch_bgm), Some(trk_day));
    assert_eq!(eng.stage().audio_cue(ch_amb), Some(trk_rain));

    // Step 2: Night stage
    let _ = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(eng.stage().background(), Some(bg_night));
    assert_eq!(eng.stage().actors().len(), 1);
    assert_eq!(eng.stage().audio_cue(ch_bgm), Some(trk_night));
    assert_eq!(eng.stage().audio_cue(ch_amb), None);

    // Save at Night stage.
    let _ = eng.step(EngineCommand::Save { slot: 1 }).unwrap();

    // Undo back to Day stage -> must emit HideAll, Background(bg_day), Show(a & b), Audio(bgm & amb).
    let undo_out = eng.step(EngineCommand::Undo).unwrap();
    assert_eq!(eng.stage().background(), Some(bg_day));
    assert_eq!(eng.stage().actors().len(), 2);
    assert!(undo_out.cues.contains(&Cue::HideAll));
    assert!(undo_out.cues.contains(&Cue::Background { asset: bg_day }));
    assert!(undo_out.cues.contains(&Cue::Show {
        actor: actor_a,
        asset: spr_a1,
        layer: 1,
        x: 100,
        y: 200,
    }));
    assert!(undo_out.cues.contains(&Cue::Show {
        actor: actor_b,
        asset: spr_b1,
        layer: 2,
        x: 300,
        y: 200,
    }));
    assert!(undo_out.cues.contains(&Cue::Audio {
        channel: ch_bgm,
        cue: trk_day,
    }));
    assert!(undo_out.cues.contains(&Cue::Audio {
        channel: ch_amb,
        cue: trk_rain,
    }));

    // Redo back to Night stage -> must emit StopAudio(ch_amb), Background(bg_night), Show(a), Audio(bgm=night).
    let redo_out = eng.step(EngineCommand::Redo).unwrap();
    assert_eq!(eng.stage().background(), Some(bg_night));
    assert!(redo_out.cues.contains(&Cue::HideAll));
    assert!(redo_out.cues.contains(&Cue::Background { asset: bg_night }));
    assert!(redo_out.cues.contains(&Cue::StopAudio { channel: ch_amb }));
    assert!(redo_out.cues.contains(&Cue::Audio {
        channel: ch_bgm,
        cue: trk_night,
    }));

    // Undo twice to initial empty stage -> HideAll + StopAudio(ch_bgm).
    let _ = eng.step(EngineCommand::Undo).unwrap();
    let empty_undo = eng.step(EngineCommand::Undo).unwrap();
    assert!(eng.stage().is_empty());
    assert!(empty_undo.cues.contains(&Cue::HideAll));
    assert!(empty_undo
        .cues
        .contains(&Cue::StopAudio { channel: ch_bgm }));
    assert!(empty_undo
        .cues
        .contains(&Cue::StopAudio { channel: ch_amb }));

    // Load Night stage from slot 1 -> restores StageState and emits bg/actor/audio cues.
    let load_out = eng.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert_eq!(eng.stage().background(), Some(bg_night));
    assert_eq!(eng.stage().actors().len(), 1);
    assert_eq!(eng.stage().audio_cue(ch_bgm), Some(trk_night));
    assert!(load_out.cues.contains(&Cue::Background { asset: bg_night }));
    assert!(load_out.cues.contains(&Cue::Show {
        actor: actor_a,
        asset: spr_a1,
        layer: 1,
        x: 100,
        y: 200,
    }));
    assert!(load_out.cues.contains(&Cue::Audio {
        channel: ch_bgm,
        cue: trk_night,
    }));

    let _ = std::fs::remove_dir_all(&dir);
}

// ===========================================================================
// 4. std.* multi-arg builtins (all 13) + caps + hostile transactional rollback
// ===========================================================================

#[test]
fn phase5_std_multi_arg_builtins_all_13_and_hostile_caps() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.std_builtins");

    // Economy
    let cur_gold = i.intern("cur.gold");
    let v_gold = i.intern("v_gold");
    let item_bean = i.intern("item.bean");
    let v_bean = i.intern("v_bean");
    let item_coffee = i.intern("item.coffee");
    let v_coffee = i.intern("v_coffee");
    let rec_brew = i.intern("rec.brew");

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur_gold,
            name_key: i.intern("name.gold"),
            balance_var: v_gold,
            default_balance: 50,
            max_balance: 100,
        })
        .with_item(ItemDef {
            id: item_bean,
            name_key: i.intern("name.bean"),
            description_key: None,
            icon_asset: None,
            count_var: v_bean,
            default_count: 1,
            max_stack: 5,
            base_price: Some(10),
            sell_permille: 500,
        })
        .with_item(ItemDef {
            id: item_coffee,
            name_key: i.intern("name.coffee"),
            description_key: None,
            icon_asset: None,
            count_var: v_coffee,
            default_count: 0,
            max_stack: 3,
            base_price: Some(25),
            sell_permille: 500,
        })
        .with_recipe(RecipeDef {
            id: rec_brew,
            inputs: vec![RecipeItem {
                item: item_bean,
                qty: 2,
            }],
            currency_costs: vec![],
            outputs: vec![RecipeItem {
                item: item_coffee,
                qty: 1,
            }],
            time_cost: 15,
            condition: None,
        })
        .build()
        .unwrap();

    // Actor
    let hero = i.intern("actor.hero");
    let stat_trust = i.intern("stat.trust");
    let v_trust = i.intern("v_trust");
    let outfit_a = i.intern("outfit.a");
    let outfit_b = i.intern("outfit.b");
    let v_outfit = i.intern("v_outfit");
    let pose_a = i.intern("pose.a");
    let pose_b = i.intern("pose.b");
    let v_pose = i.intern("v_pose");
    let layer_base = i.intern("layer.base");
    let asset_base = i.intern("asset.base");

    let actors = ActorCatalog::builder()
        .with_actor(ActorDef {
            id: hero,
            name_key: i.intern("name.hero"),
            default_outfit: outfit_a,
            default_pose: pose_a,
            default_location: None,
            outfit_var: v_outfit,
            pose_var: v_pose,
            location_var: None,
            outfits: vec![
                OutfitDef {
                    id: outfit_a,
                    layers: vec![LayerDef {
                        slot: layer_base,
                        z: 0,
                        asset: asset_base,
                    }],
                },
                OutfitDef {
                    id: outfit_b,
                    layers: vec![LayerDef {
                        slot: layer_base,
                        z: 0,
                        asset: asset_base,
                    }],
                },
            ],
            poses: vec![
                PoseDef {
                    id: pose_a,
                    asset: asset_base,
                },
                PoseDef {
                    id: pose_b,
                    asset: asset_base,
                },
            ],
            stats: vec![StatDef {
                id: stat_trust,
                var: v_trust,
                default: 10,
                min: 0,
                max: 50,
            }],
        })
        .build()
        .unwrap();

    // World (quest + clue)
    let quest_q1 = i.intern("quest.q1");
    let stage_0 = i.intern("stage.0");
    let stage_1 = i.intern("stage.1");
    let v_q1 = i.intern("v_q1");
    let clue_stub = i.intern("clue.stub");
    let world = WorldCatalog::builder()
        .with_quest(QuestDef {
            id: quest_q1,
            title_key: i.intern("name.q1"),
            stage_var: v_q1,
            entry_stage: stage_0,
            stages: vec![
                QuestStage {
                    id: stage_0,
                    title_key: i.intern("lbl.s0"),
                    objective_key: None,
                    next: vec![stage_1],
                },
                QuestStage {
                    id: stage_1,
                    title_key: i.intern("lbl.s1"),
                    objective_key: None,
                    next: vec![],
                },
            ],
        })
        .with_clue(ClueDef {
            id: clue_stub,
            title_key: i.intern("title.stub"),
            body_key: i.intern("desc.stub"),
            tags: vec![i.intern("tag.mystery")],
        })
        .build()
        .unwrap();

    // Intern arg keys + all 13 std.* effect IDs (testing auto-registration in Engine::new).
    let k_currency = i.intern("currency");
    let k_amount = i.intern("amount");
    let k_item = i.intern("item");
    let k_qty = i.intern("qty");
    let k_recipe = i.intern("recipe");
    let k_actor = i.intern("actor");
    let k_stat = i.intern("stat");
    let k_delta = i.intern("delta");
    let k_value = i.intern("value");
    let k_outfit = i.intern("outfit");
    let k_pose = i.intern("pose");
    let k_quest = i.intern("quest");
    let k_to_stage = i.intern("to_stage");
    let k_clue = i.intern("clue");
    let k_minutes = i.intern("minutes");
    let k_to_minute = i.intern("to_minute");

    let e_add_cur = i.intern(std_builtin::STD_ADD_CURRENCY);
    let e_rem_cur = i.intern(std_builtin::STD_REMOVE_CURRENCY);
    let e_add_item = i.intern(std_builtin::STD_ADD_ITEM);
    let e_rem_item = i.intern(std_builtin::STD_REMOVE_ITEM);
    let e_craft = i.intern(std_builtin::STD_CRAFT);
    let e_add_stat = i.intern(std_builtin::STD_ADD_STAT);
    let e_set_stat = i.intern(std_builtin::STD_SET_STAT);
    let e_set_outfit = i.intern(std_builtin::STD_SET_OUTFIT);
    let e_set_pose = i.intern(std_builtin::STD_SET_POSE);
    let e_adv_quest = i.intern(std_builtin::STD_ADVANCE_QUEST);
    let e_clue = i.intern(std_builtin::STD_DISCOVER_CLUE);
    let e_adv_time = i.intern(std_builtin::STD_ADVANCE_TIME);
    let e_adv_day = i.intern(std_builtin::STD_ADVANCE_DAY);

    let id_expr = |id: Id, i: &mut Interner| Expr::parse(&format!("{}", id.raw()), i).unwrap();
    let int_expr = |n: i64, i: &mut Interner| Expr::parse(&format!("{n}"), i).unwrap();

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n1"),
            Instruction::Host {
                effect: e_add_cur,
                args: BTreeMap::from([
                    (k_currency, id_expr(cur_gold, &mut i)),
                    (k_amount, int_expr(30, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n2"),
            Instruction::Host {
                effect: e_rem_cur,
                args: BTreeMap::from([
                    (k_currency, id_expr(cur_gold, &mut i)),
                    (k_amount, int_expr(10, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n3"),
            Instruction::Host {
                effect: e_add_item,
                args: BTreeMap::from([
                    (k_item, id_expr(item_bean, &mut i)),
                    (k_qty, int_expr(3, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n4"),
            Instruction::Host {
                effect: e_rem_item,
                args: BTreeMap::from([
                    (k_item, id_expr(item_bean, &mut i)),
                    (k_qty, int_expr(1, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n5"),
            Instruction::Host {
                effect: e_craft,
                args: BTreeMap::from([(k_recipe, id_expr(rec_brew, &mut i))]),
            },
        )
        .node(
            i.intern("n6"),
            Instruction::Host {
                effect: e_add_stat,
                args: BTreeMap::from([
                    (k_actor, id_expr(hero, &mut i)),
                    (k_stat, id_expr(stat_trust, &mut i)),
                    (k_delta, int_expr(999, &mut i)), // clamped to 50
                ]),
            },
        )
        .node(
            i.intern("n7"),
            Instruction::Host {
                effect: e_set_stat,
                args: BTreeMap::from([
                    (k_actor, id_expr(hero, &mut i)),
                    (k_stat, id_expr(stat_trust, &mut i)),
                    (k_value, int_expr(25, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n8"),
            Instruction::Host {
                effect: e_set_outfit,
                args: BTreeMap::from([
                    (k_actor, id_expr(hero, &mut i)),
                    (k_outfit, id_expr(outfit_b, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n9"),
            Instruction::Host {
                effect: e_set_pose,
                args: BTreeMap::from([
                    (k_actor, id_expr(hero, &mut i)),
                    (k_pose, id_expr(pose_b, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n10"),
            Instruction::Host {
                effect: e_adv_quest,
                args: BTreeMap::from([
                    (k_quest, id_expr(quest_q1, &mut i)),
                    (k_to_stage, id_expr(stage_1, &mut i)),
                ]),
            },
        )
        .node(
            i.intern("n11"),
            Instruction::Host {
                effect: e_clue,
                args: BTreeMap::from([(k_clue, id_expr(clue_stub, &mut i))]),
            },
        )
        .node(
            i.intern("n12"),
            Instruction::Host {
                effect: e_adv_time,
                args: BTreeMap::from([(k_minutes, int_expr(45, &mut i))]),
            },
        )
        .node(
            i.intern("n13"),
            Instruction::Host {
                effect: e_adv_day,
                args: BTreeMap::from([(k_to_minute, int_expr(480, &mut i))]),
            },
        )
        .node(
            i.intern("n14"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt.after_std"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        // Hostile step: exceeds currency max_balance (70 + 50 > 100) after mutating time -> must roll back ALL!
        .node(
            i.intern("n15"),
            Instruction::Host {
                effect: e_adv_time,
                args: BTreeMap::from([(k_minutes, int_expr(10, &mut i))]),
            },
        )
        .node(
            i.intern("n16"),
            Instruction::Host {
                effect: e_add_cur,
                args: BTreeMap::from([
                    (k_currency, id_expr(cur_gold, &mut i)),
                    (k_amount, int_expr(50, &mut i)),
                ]),
            },
        )
        .node(i.intern("n17"), Instruction::End)
        .build()
        .unwrap();

    // Empty HostRegistry — Engine::new auto-registers interned std.* builtins!
    let bundle = ContentBundle::builder(prog, i)
        .sim(sim)
        .actors(actors)
        .world(world)
        .host_registry(HostRegistry::new())
        .build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 11).unwrap();

    let out = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out.frame.as_ref().unwrap().kind, FrameKind::Say);
    // Gold: 50 + 30 - 10 = 70
    assert_eq!(eng.sim().balance(eng.state(), cur_gold).unwrap(), 70);
    // Beans: 1 + 3 - 1 - 2(craft) = 1; Coffee: 0 + 1(craft) = 1
    assert_eq!(eng.sim().count(eng.state(), item_bean).unwrap(), 1);
    assert_eq!(eng.sim().count(eng.state(), item_coffee).unwrap(), 1);
    // Actor stat (clamped to 50 then set to 25), outfit_b, pose_b
    assert_eq!(
        eng.actors()
            .get_stat(eng.state(), hero, stat_trust)
            .unwrap(),
        25
    );
    assert_eq!(
        eng.actors().get_outfit(eng.state(), hero).unwrap(),
        outfit_b
    );
    assert_eq!(eng.actors().get_pose(eng.state(), hero).unwrap(), pose_b);
    // Quest & clue
    assert_eq!(
        eng.world().quest_stage(eng.state(), quest_q1).unwrap(),
        stage_1
    );
    assert!(eng.state().has_clue(clue_stub));
    // Clock: day 1 @ 08:00 (1440 + 480 = 1920)
    assert_eq!(eng.state().clock().total_minutes(), 1440 + 480);
    assert!(out
        .events
        .iter()
        .any(|e| matches!(e, EngineEvent::CraftCompleted(_))));
    assert!(out.events.iter().any(|e| matches!(
        e,
        EngineEvent::ClueDiscovered {
            clue,
            newly_discovered: true
        } if *clue == clue_stub
    )));

    // Step 2 hits max_balance cap -> must fail with Sim(CurrencyCapExceeded) AND roll back the 10-minute advance!
    let hash_before = eng.state_hash();
    let clock_before = eng.state().clock().total_minutes();
    let backlog_before = eng.backlog_len();
    let err = eng.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::Sim {
            phase: StepPhase::HostDispatch,
            source: vn_sim::SimError::CurrencyCapExceeded { .. },
            ..
        }
    ));
    assert_eq!(eng.state_hash(), hash_before);
    assert_eq!(eng.state().clock().total_minutes(), clock_before);
    assert_eq!(eng.backlog_len(), backlog_before);
}

#[test]
fn phase5_std_hostile_unexpected_and_missing_args_rejected_transactionally() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.std_bad_args");
    let e_adv_time = i.intern(std_builtin::STD_ADVANCE_TIME);
    let k_minutes = i.intern("minutes");
    let k_typo = i.intern("minuts");
    let v_flag = i.intern("v_flag");
    let e_one = Expr::parse("1", &mut i).unwrap();
    let e_ten = Expr::parse("10", &mut i).unwrap();

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n1"),
            Instruction::Set {
                name: v_flag,
                expr: e_one,
            },
        )
        .node(
            i.intern("n2"),
            Instruction::Host {
                effect: e_adv_time,
                args: BTreeMap::from([(k_minutes, e_ten.clone()), (k_typo, e_ten)]),
            },
        )
        .node(i.intern("n3"), Instruction::End)
        .build()
        .unwrap();

    let reg = HostRegistry::with_std_builtins(&mut i).unwrap();
    let bundle = ContentBundle::builder(prog, i).host_registry(reg).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 3).unwrap();
    let hash_before = eng.state_hash();

    let err = eng.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::InvalidArgument {
            phase: StepPhase::HostDispatch,
            ..
        }
    ));
    // Transactional: `v_flag` set before the failing host command is rolled back!
    assert_eq!(eng.state_hash(), hash_before);
    assert!(eng.state().get(v_flag).is_none());
}

// ===========================================================================
// 5. LoadPolicy Strict vs PatchCompatible + ProgramPatched event
// ===========================================================================

#[test]
fn phase5_load_policy_strict_vs_patch_compatible_and_hostile_deleted_node() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.patchable");
    let lbl_sub = i.intern("lbl.sub");
    let n_call = i.intern("n.call");
    let n_after = i.intern("n.after");
    let n_sub_say = i.intern("n.sub_say");
    let n_sub_ret = i.intern("n.sub_ret");
    let n_end = i.intern("n.end");
    let txt_v1 = i.intern("txt.v1");
    let txt_v2 = i.intern("txt.v2");

    let build_v1 = || {
        ProgramBuilder::new(prog_id)
            .label(lbl_sub, n_sub_say)
            .node(
                n_call,
                Instruction::Call {
                    target: lbl_sub,
                    args: vec![],
                    preserve_stage: false,
                },
            )
            .node(
                n_after,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: txt_v1,
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(n_end, Instruction::End)
            .node(
                n_sub_say,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: txt_v1,
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(n_sub_ret, Instruction::Return)
            .build()
            .unwrap()
    };

    // Patched v2: changes text key (different content_hash) while keeping n_sub_say and n_after.
    let build_v2 = || {
        ProgramBuilder::new(prog_id)
            .label(lbl_sub, n_sub_say)
            .node(
                n_call,
                Instruction::Call {
                    target: lbl_sub,
                    args: vec![],
                    preserve_stage: false,
                },
            )
            .node(
                n_after,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: txt_v2,
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(n_end, Instruction::End)
            .node(
                n_sub_say,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: txt_v2,
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(n_sub_ret, Instruction::Return)
            .build()
            .unwrap()
    };

    // Hostile v3: deletes `n_after` (which is on the saved call stack as return_node!).
    let build_v3_deleted_return = || {
        ProgramBuilder::new(prog_id)
            .label(lbl_sub, n_sub_say)
            .node(
                n_call,
                Instruction::Call {
                    target: lbl_sub,
                    args: vec![],
                    preserve_stage: false,
                },
            )
            .node(n_end, Instruction::End)
            .node(
                n_sub_say,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: txt_v2,
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(n_sub_ret, Instruction::Return)
            .build()
            .unwrap()
    };

    let dir = temp_save_dir("patch_load");

    // 1. Run v1 into subroutine (`n_sub_say`, return_node = `n_after`) and save slot 1.
    let v1_prog = build_v1();
    let v1_hash = v1_prog.content_hash();
    {
        let store = SaveStore::open(&dir).unwrap();
        let bundle = ContentBundle::builder(v1_prog, i.clone()).build();
        let mut eng = Engine::with_save_store(bundle, EngineConfig::default(), 5, store).unwrap();
        let out = eng.step(EngineCommand::Continue).unwrap();
        assert_eq!(out.frame.as_ref().unwrap().node, Some(n_sub_say));
        let _ = eng.step(EngineCommand::Save { slot: 1 }).unwrap();
    }

    // 2. Strict policy rejects patched v2 without mutating live engine.
    let v2_prog = build_v2();
    let v2_hash = v2_prog.content_hash();
    assert_ne!(v1_hash, v2_hash);
    {
        let store = SaveStore::open(&dir).unwrap();
        let bundle = ContentBundle::builder(v2_prog.clone(), i.clone()).build();
        let mut eng = Engine::with_save_store(bundle, EngineConfig::default(), 99, store).unwrap();
        let before = eng.state_hash();
        let err = eng.step(EngineCommand::Load { slot: 1 }).unwrap_err();
        assert!(matches!(
            err,
            RuntimeError::Story {
                phase: StepPhase::Load,
                source: vn_story::StoryError::ProgramHashMismatch { .. }
            }
        ));
        assert_eq!(eng.state_hash(), before);
    }

    // 3. PatchCompatible loads v2, emits ProgramPatched, and returns cleanly to `n_after`!
    {
        let store = SaveStore::open(&dir).unwrap();
        let bundle = ContentBundle::builder(v2_prog, i.clone()).build();
        let cfg = EngineConfig {
            load_policy: LoadPolicy::PatchCompatible,
            ..EngineConfig::default()
        };
        let mut eng = Engine::with_save_store(bundle, cfg, 99, store).unwrap();
        let load_out = eng.step(EngineCommand::Load { slot: 1 }).unwrap();
        assert!(load_out
            .events
            .iter()
            .any(|e| matches!(e, EngineEvent::GameLoaded { slot: 1, .. })));
        assert!(load_out.events.iter().any(|e| matches!(
            e,
            EngineEvent::ProgramPatched {
                program,
                saved_hash,
                current_hash
            } if *program == prog_id && *saved_hash == v1_hash && *current_hash == v2_hash
        )));
        assert_eq!(load_out.frame.as_ref().unwrap().text, Some(txt_v2));

        let next = eng.step(EngineCommand::Continue).unwrap();
        assert_eq!(next.frame.as_ref().unwrap().node, Some(n_after));
    }

    // 4. Hostile v3 (deleted call-stack return node) is rejected even under PatchCompatible!
    {
        let store = SaveStore::open(&dir).unwrap();
        let bundle = ContentBundle::builder(build_v3_deleted_return(), i).build();
        let cfg = EngineConfig {
            load_policy: LoadPolicy::PatchCompatible,
            ..EngineConfig::default()
        };
        let mut eng = Engine::with_save_store(bundle, cfg, 99, store).unwrap();
        let before = eng.state_hash();
        let err = eng.step(EngineCommand::Load { slot: 1 }).unwrap_err();
        assert!(matches!(
            err,
            RuntimeError::Story {
                phase: StepPhase::Load,
                source: vn_story::StoryError::UnknownNode { node }
            } if node == n_after
        ));
        assert_eq!(eng.state_hash(), before);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// ===========================================================================
// 6. MinigameRequest mode, Tick dt, and spec max duration abort
// ===========================================================================

struct TimedBrewFactory {
    view: Id,
    score_var: Id,
    target_ms: u64,
    max_duration_ms: u64,
}

struct TimedBrewSession {
    view: Id,
    score_var: Id,
    target_ms: u64,
    accum_ms: u64,
}

impl MinigameSession for TimedBrewSession {
    fn step(&mut self, input: MinigameInput) -> Result<MinigameStep, MinigameError> {
        if let MinigameInput::Tick { elapsed_ms } = input {
            self.accum_ms = self.accum_ms.saturating_add(u64::from(elapsed_ms));
        }
        let status = if self.accum_ms >= self.target_ms {
            let mut values = BTreeMap::new();
            values.insert(self.score_var, Value::Int(self.accum_ms as i64));
            MinigameStatus::Finished(MinigameOutcome {
                values,
                grants: vec![],
                host_commands: vec![],
            })
        } else {
            MinigameStatus::Running
        };
        Ok(MinigameStep {
            frame: MinigameFrame {
                view: self.view,
                values: BTreeMap::new(),
                cues: vec![],
            },
            status,
            work_units: 1,
        })
    }
}

impl MinigameFactory for TimedBrewFactory {
    fn spec(&self) -> MinigameSpec {
        MinigameSpec {
            max_duration_ms: Some(self.max_duration_ms),
            max_work_units_per_step: None,
            max_steps: None,
        }
    }

    fn create(
        &self,
        _params: &BTreeMap<Id, Value>,
        _rng: Rng,
    ) -> Result<Box<dyn MinigameSession>, MinigameError> {
        Ok(Box::new(TimedBrewSession {
            view: self.view,
            score_var: self.score_var,
            target_ms: self.target_ms,
            accum_ms: 0,
        }))
    }
}

#[test]
fn phase5_minigame_request_mode_tick_dt_and_spec_max_duration_abort() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.mg_req");
    let mg_brew = i.intern("mg.brew");
    let view_brew = i.intern("view.brew");
    let v_score = i.intern("v_brew_score");
    let k_diff = i.intern("difficulty");
    let e_two = Expr::parse("2", &mut i).unwrap();

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n.intro"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt.intro"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            i.intern("n.mg"),
            Instruction::StartMinigame {
                minigame: mg_brew,
                params: BTreeMap::from([(k_diff, e_two)]),
            },
        )
        .node(
            i.intern("n.after"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt.done"),
                args: BTreeMap::new(),
                voice: None,
            },
        )
        .node(i.intern("n.end"), Instruction::End)
        .build()
        .unwrap();

    let mut mg_reg = MinigameRegistry::new();
    mg_reg
        .register(
            mg_brew,
            TimedBrewFactory {
                view: view_brew,
                score_var: v_score,
                target_ms: 1000,
                max_duration_ms: 1000,
            },
        )
        .unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .with_external_var(v_score)
        .minigame_registry(mg_reg)
        .build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 77).unwrap();

    // Tick is illegal in Mode::Story.
    let err = eng.step(EngineCommand::Tick { dt_ms: 16 }).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::IllegalInMode {
            command: "Tick",
            mode: Mode::Story
        }
    ));

    // Advance to intro Say frame.
    let _ = eng.step(EngineCommand::Continue).unwrap();
    let pre_mg_hash = eng.state_hash();
    let pre_mg_backlog = eng.backlog_len();
    assert_eq!(pre_mg_backlog, 1);

    // Continue hits StartMinigame -> automatically enters Mode::Minigame(mg_brew)!
    let enter = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(enter.mode, Mode::Minigame(mg_brew));
    assert!(enter
        .events
        .contains(&EngineEvent::MinigameStarted { minigame: mg_brew }));

    // Hostile: exceed spec max_duration_ms (600 + 500 = 1100 > 1000) -> aborts cleanly to pre-entry!
    let _ = eng.step(EngineCommand::Tick { dt_ms: 600 }).unwrap();
    let abort_err = eng.step(EngineCommand::Tick { dt_ms: 500 }).unwrap_err();
    assert!(matches!(
        abort_err,
        RuntimeError::MinigameBudgetExceeded {
            minigame,
            kind: MinigameBudgetKind::MaxDurationMs,
            limit: 1000,
            actual: 1100
        } if minigame == mg_brew
    ));
    assert_eq!(eng.mode(), Mode::Story);
    assert_eq!(eng.state_hash(), pre_mg_hash);
    assert_eq!(eng.backlog_len(), pre_mg_backlog);
    assert!(eng.state().get(v_score).is_none());

    // Re-enter minigame cleanly and finish within spec max_duration_ms (400 + 600 = 1000 <= 1000).
    let enter2 = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(enter2.mode, Mode::Minigame(mg_brew));
    let _ = eng.step(EngineCommand::Tick { dt_ms: 400 }).unwrap();
    let fin = eng.step(EngineCommand::Tick { dt_ms: 600 }).unwrap();
    assert_eq!(fin.mode, Mode::Story);
    assert!(fin.events.iter().any(
        |e| matches!(e, EngineEvent::MinigameFinished { minigame, .. } if *minigame == mg_brew)
    ));
    assert_eq!(eng.state().get_int(v_score), Ok(1000));

    // Continue advances past MinigameRequest to n.after!
    let after = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(after.frame.as_ref().unwrap().kind, FrameKind::Say);
    assert_eq!(eng.backlog_len(), 2);
}

#[test]
fn phase5_minigame_request_unregistered_rolls_back_step_transactionally() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.mg_missing");
    let v_flag = i.intern("v_flag");
    let e_true = Expr::parse("true", &mut i).unwrap();
    let mg_unknown = i.intern("mg.unknown");

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n1"),
            Instruction::Set {
                name: v_flag,
                expr: e_true,
            },
        )
        .node(
            i.intern("n2"),
            Instruction::StartMinigame {
                minigame: mg_unknown,
                params: BTreeMap::new(),
            },
        )
        .node(i.intern("n3"), Instruction::End)
        .build()
        .unwrap();

    let bundle = ContentBundle::builder(prog, i).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 1).unwrap();
    let hash_before = eng.state_hash();

    let err = eng.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(err, RuntimeError::UnknownMinigame { id } if id == mg_unknown));
    assert_eq!(eng.mode(), Mode::Story);
    assert_eq!(eng.state_hash(), hash_before);
    assert!(eng.state().get(v_flag).is_none());
}

// ===========================================================================
// 7. Backlog ring (100-entry default) + rollback + config bounds
// ===========================================================================

#[test]
fn phase5_backlog_ring_100_eviction_and_rollback_sync() {
    assert_eq!(DEFAULT_BACKLOG_CAPACITY, 100);

    let mut i = Interner::new();
    let prog_id = i.intern("prog.backlog");
    let speaker = i.intern("char.narrator");

    let mut builder = ProgramBuilder::new(prog_id);
    let mut node_ids = Vec::with_capacity(105);
    let mut text_ids = Vec::with_capacity(105);
    for idx in 1..=105usize {
        let nid = i.intern(&format!("n.say_{idx}"));
        let tid = i.intern(&format!("txt.line_{idx}"));
        node_ids.push(nid);
        text_ids.push(tid);
        builder = builder.node(
            nid,
            Instruction::Say {
                speaker: Some(speaker),
                face: None,
                text: tid,
                args: BTreeMap::new(),
                voice: None,
            },
        );
    }
    builder = builder.node(i.intern("n.end"), Instruction::End);
    let prog = builder.build().unwrap();

    let bundle = ContentBundle::builder(prog, i).build();
    let cfg = EngineConfig::default();
    let mut eng = Engine::new(bundle, cfg, 123).unwrap();
    assert_eq!(eng.backlog_len(), 0);

    for step_idx in 1..=105usize {
        let _ = eng.step(EngineCommand::Continue).unwrap();
        let expected_len = step_idx.min(100);
        assert_eq!(eng.backlog_len(), expected_len);
    }

    // Ring holds lines 6..=105 (indices 5..105).
    assert_eq!(
        eng.backlog().front(),
        Some(&BacklogEntry {
            node: node_ids[5],
            speaker: Some(speaker),
            face: None,
            text: text_ids[5],
            text_args: BTreeMap::new(),
            voice: None,
        })
    );
    assert_eq!(eng.backlog().back().unwrap().text, text_ids[104]);

    // Undo 5 times -> evicted lines 5, 4, 3, 2, 1 are restored in order!
    for _ in 0..5 {
        let _ = eng.step(EngineCommand::Undo).unwrap();
    }
    assert_eq!(eng.backlog_len(), 100);
    assert_eq!(eng.backlog().front().unwrap().text, text_ids[0]);
    assert_eq!(eng.backlog().back().unwrap().text, text_ids[99]);

    // Redo 5 times -> back to lines 6..=105.
    for _ in 0..5 {
        let _ = eng.step(EngineCommand::Redo).unwrap();
    }
    assert_eq!(eng.backlog_len(), 100);
    assert_eq!(eng.backlog().front().unwrap().text, text_ids[5]);
    assert_eq!(eng.backlog().back().unwrap().text, text_ids[104]);

    // NewGame clears backlog cleanly.
    let _ = eng.step(EngineCommand::NewGame { seed: 999 }).unwrap();
    assert_eq!(eng.backlog_len(), 0);

    // Hostile config bounds for backlog_capacity (0 and > MAX_BACKLOG_CAPACITY).
    let mut i_bad = Interner::new();
    let p_bad = ProgramBuilder::new(i_bad.intern("p.bad"))
        .node(i_bad.intern("n.end"), Instruction::End)
        .build()
        .unwrap();
    let b0 = ContentBundle::builder(p_bad.clone(), i_bad.clone()).build();
    let err0 = Engine::new(
        b0,
        EngineConfig {
            backlog_capacity: 0,
            ..EngineConfig::default()
        },
        1,
    )
    .unwrap_err();
    assert!(matches!(err0, RuntimeError::StartupValidation { .. }));

    let b_hi = ContentBundle::builder(p_bad, i_bad).build();
    let err_hi = Engine::new(
        b_hi,
        EngineConfig {
            backlog_capacity: MAX_BACKLOG_CAPACITY + 1,
            ..EngineConfig::default()
        },
        1,
    )
    .unwrap_err();
    assert!(matches!(err_hi, RuntimeError::StartupValidation { .. }));
}

// ===========================================================================
// 8. Phase 5 fix: frame-local vars (Let targets + LabelDef params) in startup
//    story read-var validation while keeping global known_vars strict
// ===========================================================================

#[test]
fn phase5_fix_hostile_let_program_starts_and_keeps_global_known_strict() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.let_local");
    let lbl_sub = i.intern("lbl.sub");
    let lbl_done = i.intern("lbl.done");
    let v_tmp = i.intern("v_tmp");
    let v_out = i.intern("v_out");
    let n_call = i.intern("n.call");
    let n_end = i.intern("n.end");
    let n_let = i.intern("n.let");
    let n_jmp = i.intern("n.jmp");
    let n_set = i.intern("n.set");
    let n_ret = i.intern("n.ret");

    let expr_42 = Expr::parse("42", &mut i).unwrap();
    let expr_cond = Expr::parse("v_tmp < 0", &mut i).unwrap();
    let expr_read_tmp = Expr::parse("v_tmp", &mut i).unwrap();

    // Story binds `v_tmp` only via `Let` inside a subroutine and reads it in `JumpIf` and `Set`.
    // `v_tmp` is NOT declared in `external_vars` and NOT written by `Set`/`AddVar`.
    let prog = ProgramBuilder::new(prog_id)
        .label(lbl_sub, n_let)
        .label(lbl_done, n_ret)
        .node(
            n_call,
            Instruction::Call {
                target: lbl_sub,
                args: vec![],
                preserve_stage: false,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_let,
            Instruction::Let {
                name: v_tmp,
                expr: expr_42,
            },
        )
        .node(
            n_jmp,
            Instruction::JumpIf {
                condition: expr_cond,
                target: lbl_done,
            },
        )
        .node(
            n_set,
            Instruction::Set {
                name: v_out,
                expr: expr_read_tmp,
            },
        )
        .node(n_ret, Instruction::Return)
        .build()
        .unwrap();

    // 1. Engine starts cleanly and executes the Let subroutine.
    let bundle = ContentBundle::builder(prog.clone(), i.clone()).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 7).unwrap();
    let out = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out.frame.unwrap().kind, FrameKind::End);
    assert_eq!(eng.state().get(v_out), Some(&Value::Int(42)));
    assert_eq!(eng.state().get(v_tmp), None);

    // 2. Hostile: global World condition referencing frame-local `v_tmp` MUST still be rejected.
    let loc_a = i.intern("loc.a");
    let loc_b = i.intern("loc.b");
    let v_loc = i.intern("v_player_loc");
    let world_cond = Expr::parse("v_tmp == 42", &mut i).unwrap();
    let world = WorldCatalog::builder()
        .location_var(v_loc)
        .default_location(loc_a)
        .with_location(LocationDef {
            id: loc_a,
            name_key: i.intern("name.a"),
            background_asset: None,
            exits: vec![vn_world::ExitDef {
                to: loc_b,
                minutes: 5,
                condition: Some(world_cond),
            }],
        })
        .with_location(LocationDef {
            id: loc_b,
            name_key: i.intern("name.b"),
            background_asset: None,
            exits: vec![],
        })
        .build()
        .unwrap();

    let hostile_bundle = ContentBundle::builder(prog, i).world(world).build();
    let err = Engine::new(hostile_bundle, EngineConfig::default(), 7).unwrap_err();
    let RuntimeError::StartupValidation { issues } = err else {
        panic!("expected StartupValidation, got {err:?}");
    };
    assert!(
        issues.iter().any(|iss| matches!(
            iss,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::World
            } if *var == v_tmp
        )),
        "expected World UndeclaredConditionVar for frame-local v_tmp, got {issues:?}"
    );
    assert!(
        !issues.iter().any(|iss| matches!(
            iss,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Story
            } if *var == v_tmp
        )),
        "story read of Let local v_tmp must not be flagged: {issues:?}"
    );
}

#[test]
fn phase5_fix_hostile_parameterized_call_starts_and_keeps_global_known_strict() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.param_call");
    let lbl_add = i.intern("lbl.add");
    let lbl_skip = i.intern("lbl.skip");
    let p_a = i.intern("p_a");
    let p_b = i.intern("p_b");
    let v_sum = i.intern("v_sum");
    let n_call = i.intern("n.call");
    let n_end = i.intern("n.end");
    let n_guard = i.intern("n.guard");
    let n_set = i.intern("n.set");
    let n_ret = i.intern("n.ret");

    let arg_10 = Expr::parse("10", &mut i).unwrap();
    let arg_32 = Expr::parse("32", &mut i).unwrap();
    let cond_skip = Expr::parse("p_a > p_b", &mut i).unwrap();
    let expr_sum = Expr::parse("p_a + p_b", &mut i).unwrap();

    // Subroutine takes formal params `(p_a, p_b)` and reads them without global declaration.
    let prog = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_add, n_guard, vec![p_a, p_b])
        .label(lbl_skip, n_ret)
        .node(
            n_call,
            Instruction::Call {
                target: lbl_add,
                args: vec![arg_10, arg_32],
                preserve_stage: false,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_guard,
            Instruction::JumpIf {
                condition: cond_skip,
                target: lbl_skip,
            },
        )
        .node(
            n_set,
            Instruction::Set {
                name: v_sum,
                expr: expr_sum,
            },
        )
        .node(n_ret, Instruction::Return)
        .build()
        .unwrap();

    // 1. Engine starts cleanly and executes the parameterized call.
    let bundle = ContentBundle::builder(prog.clone(), i.clone()).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 9).unwrap();
    let out = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out.frame.unwrap().kind, FrameKind::End);
    assert_eq!(eng.state().get(v_sum), Some(&Value::Int(42)));
    assert_eq!(eng.state().get(p_a), None);
    assert_eq!(eng.state().get(p_b), None);

    // 2. Hostile: Achievement condition referencing formal param `p_a` MUST still fail.
    let ach_id = i.intern("ach.bad_param");
    let ach_title = i.intern("title.bad_param");
    let ach_cond = Expr::parse("p_a == 10", &mut i).unwrap();
    let hostile_bundle = ContentBundle::builder(prog, i)
        .with_achievement(vn_runtime::AchievementDef {
            id: ach_id,
            title_key: ach_title,
            condition: ach_cond,
            reward: vec![],
        })
        .build();
    let err = Engine::new(hostile_bundle, EngineConfig::default(), 9).unwrap_err();
    let RuntimeError::StartupValidation { issues } = err else {
        panic!("expected StartupValidation, got {err:?}");
    };
    assert!(
        issues.iter().any(|iss| matches!(
            iss,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Achievement(a)
            } if *var == p_a && *a == ach_id
        )),
        "expected Achievement UndeclaredConditionVar for formal param p_a, got {issues:?}"
    );
}

#[test]
fn phase5_fix_hostile_misspelled_global_still_fails_alongside_locals() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.typo_with_locals");
    let lbl_sub = i.intern("lbl.sub");
    let lbl_end = i.intern("lbl.end");
    let p_bonus = i.intern("p_bonus");
    let v_local = i.intern("v_local");
    let v_score = i.intern("v_score");
    let v_scroe_typo = i.intern("v_scroe");
    let n_init = i.intern("n.init");
    let n_call = i.intern("n.call");
    let n_end = i.intern("n.end");
    let n_let = i.intern("n.let");
    let n_typo = i.intern("n.typo");
    let n_ret = i.intern("n.ret");

    let expr_0 = Expr::parse("0", &mut i).unwrap();
    let expr_5 = Expr::parse("5", &mut i).unwrap();
    let expr_local = Expr::parse("p_bonus + v_score", &mut i).unwrap();
    let expr_typo = Expr::parse("v_local + v_scroe > 0", &mut i).unwrap();

    // Legitimately binds `p_bonus` (param), `v_local` (Let), and `v_score` (global Set),
    // but accidentally reads misspelled global `v_scroe`.
    let prog = ProgramBuilder::new(prog_id)
        .label_with_params(lbl_sub, n_let, vec![p_bonus])
        .label(lbl_end, n_end)
        .node(
            n_init,
            Instruction::Set {
                name: v_score,
                expr: expr_0,
            },
        )
        .node(
            n_call,
            Instruction::Call {
                target: lbl_sub,
                args: vec![expr_5],
                preserve_stage: false,
            },
        )
        .node(n_end, Instruction::End)
        .node(
            n_let,
            Instruction::Let {
                name: v_local,
                expr: expr_local,
            },
        )
        .node(
            n_typo,
            Instruction::JumpIf {
                condition: expr_typo,
                target: lbl_end,
            },
        )
        .node(n_ret, Instruction::Return)
        .build()
        .unwrap();

    let bundle = ContentBundle::builder(prog, i).build();
    let err = Engine::new(bundle, EngineConfig::default(), 11).unwrap_err();
    let RuntimeError::StartupValidation { issues } = err else {
        panic!("expected StartupValidation, got {err:?}");
    };
    assert_eq!(
        issues,
        vec![StartupIssue::UndeclaredConditionVar {
            var: v_scroe_typo,
            owner: ConditionOwner::Story,
        }],
        "only misspelled global v_scroe should fail; locals/params must pass"
    );
}
