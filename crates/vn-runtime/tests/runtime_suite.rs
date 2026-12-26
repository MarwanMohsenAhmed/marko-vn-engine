//! Integration acceptance suite for `vn-runtime`:
//! startup validation, end-to-end scripted session, step atomicity, paired undo/redo,
//! presence precedence, achievements, mode legality, command caps, hostile inputs,
//! error source chaining, Send checks, and deterministic replay.

use std::collections::BTreeMap;
use std::error::Error as StdError;

use vn_actor::{ActorCatalog, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef};
use vn_core::{Expr, Id, Interner, Value};
use vn_runtime::host::builtin;
use vn_runtime::{
    AchievementDef, AchievementRewardPolicy, ArgKind, CheckpointPolicy, ConditionOwner,
    ContentBundle, DeferredRewardReason, Engine, EngineCommand, EngineConfig, EngineEvent,
    HostContext, HostHandler, HostRegistry, MinigameFrame, MinigameInput, MinigameOutcome,
    MinigameRegistry, Mode, PresencePolicy, RegistryError, RuntimeError, StartupIssue, StepPhase,
};
use vn_sim::{
    CurrencyDef, Grant, ItemDef, LootEntry, LootReward, LootTableDef, ShopDef, ShopEntry,
    SimCatalog, Stock, TradeKind, TradeLine,
};
use vn_story::{Cue, Effect, FrameKind, Instruction, MenuOption, ProgramBuilder};
use vn_world::{
    DayMask, ExitDef, LocationDef, QuestDef, QuestStage, ScheduleEntry, TriggerDef, WorldCatalog,
};

// ---------------------------------------------------------------------------
// Compile-time Send assertions (bridge contract)
// ---------------------------------------------------------------------------

fn assert_send<T: Send>() {}

#[test]
fn bridge_types_and_engine_are_send() {
    assert_send::<Engine>();
    assert_send::<EngineCommand>();
    assert_send::<vn_runtime::EngineOutput>();
    assert_send::<EngineEvent>();
    assert_send::<RuntimeError>();
    assert_send::<vn_runtime::ActorPresence>();
    assert_send::<vn_runtime::Mode>();
    assert_send::<MinigameInput>();
    assert_send::<MinigameFrame>();
    assert_send::<MinigameOutcome>();
}

// ---------------------------------------------------------------------------
// Shared fixture builder for a rich VN + management world
// ---------------------------------------------------------------------------

struct WorldIds {
    // Program / story
    prog: Id,
    n_start: Id,
    n_menu: Id,
    n_branch_a: Id,
    n_give: Id,
    n_call: Id,
    n_after_call: Id,
    n_sub: Id,
    n_sub_ret: Id,
    n_end: Id,
    lbl_branch_a: Id,
    lbl_sub: Id,
    // Actor
    hero: Id,
    npc: Id,
    outfit_casual: Id,
    outfit_formal: Id,
    pose_idle: Id,
    pose_happy: Id,
    stat_trust: Id,
    // Locations
    loc_plaza: Id,
    loc_market: Id,
    loc_cafe: Id,
    // Economy
    cur_gold: Id,
    item_potion: Id,
    item_relic: Id,
    item_badge: Id,
    shop_main: Id,
    loot_chest: Id,
    // Quest
    quest_main: Id,
    stage_0: Id,
    stage_1: Id,
    stage_2: Id,
    // Triggers & effects
    trig_got_potion: Id,
    eff_give_potion: Id,
    eff_advance_quest_1: Id,
    eff_advance_clock: Id,
    // Achievements
    ach_rich_buyer: Id,
    ach_title: Id,
    // Variables
    var_gold: Id,
    var_potion: Id,
    var_relic: Id,
    var_badge: Id,
    var_shop_potion_stock: Id,
    var_player_loc: Id,
    var_quest_stage: Id,
    var_trig_fired: Id,
    var_npc_loc: Id,
    var_story_flag: Id,
    // Screen
    screen_shop: Id,
}

fn build_rich_fixture() -> (ContentBundle, WorldIds) {
    let mut i = Interner::new();
    let ids = WorldIds {
        prog: i.intern("prog.main"),
        n_start: i.intern("n.start"),
        n_menu: i.intern("n.menu"),
        n_branch_a: i.intern("n.branch_a"),
        n_give: i.intern("n.give"),
        n_call: i.intern("n.call"),
        n_after_call: i.intern("n.after_call"),
        n_sub: i.intern("n.sub"),
        n_sub_ret: i.intern("n.sub_ret"),
        n_end: i.intern("n.end"),
        lbl_branch_a: i.intern("lbl.branch_a"),
        lbl_sub: i.intern("lbl.sub"),
        hero: i.intern("actor.hero"),
        npc: i.intern("actor.npc"),
        outfit_casual: i.intern("outfit.casual"),
        outfit_formal: i.intern("outfit.formal"),
        pose_idle: i.intern("pose.idle"),
        pose_happy: i.intern("pose.happy"),
        stat_trust: i.intern("stat.trust"),
        loc_plaza: i.intern("loc.plaza"),
        loc_market: i.intern("loc.market"),
        loc_cafe: i.intern("loc.cafe"),
        cur_gold: i.intern("cur.gold"),
        item_potion: i.intern("item.potion"),
        item_relic: i.intern("item.relic"),
        item_badge: i.intern("item.badge"),
        shop_main: i.intern("shop.main"),
        loot_chest: i.intern("loot.chest"),
        quest_main: i.intern("quest.main"),
        stage_0: i.intern("stage.0"),
        stage_1: i.intern("stage.1"),
        stage_2: i.intern("stage.2"),
        trig_got_potion: i.intern("trig.got_potion"),
        eff_give_potion: i.intern("eff.give_potion"),
        eff_advance_quest_1: i.intern("eff.advance_quest_1"),
        eff_advance_clock: i.intern("eff.advance_clock"),
        ach_rich_buyer: i.intern("ach.rich_buyer"),
        ach_title: i.intern("ach.rich_buyer.title"),
        var_gold: i.intern("gold"),
        var_potion: i.intern("potion_qty"),
        var_relic: i.intern("relic_qty"),
        var_badge: i.intern("badge_qty"),
        var_shop_potion_stock: i.intern("shop_potion_stock"),
        var_player_loc: i.intern("player_loc"),
        var_quest_stage: i.intern("quest_stage"),
        var_trig_fired: i.intern("trig_got_potion_fired"),
        var_npc_loc: i.intern("npc_loc"),
        var_story_flag: i.intern("story_flag"),
        screen_shop: i.intern("screen.shop"),
    };

    let bg_plaza = i.intern("bg.plaza");
    let txt_intro = i.intern("txt.intro");
    let txt_choice_prompt = i.intern("txt.choice_prompt");
    let txt_opt_accept = i.intern("txt.opt_accept");
    let txt_after_give = i.intern("txt.after_give");
    let txt_sub_line = i.intern("txt.sub_line");
    let txt_after_call = i.intern("txt.after_call");
    let hero_outfit_var = i.intern("hero_outfit");
    let hero_pose_var = i.intern("hero_pose");
    let hero_trust_var = i.intern("hero_trust");
    let npc_outfit_var = i.intern("npc_outfit");
    let npc_pose_var = i.intern("npc_pose");
    let slot_body = i.intern("slot.body");
    let asset_body = i.intern("asset.body");
    let asset_pose = i.intern("asset.pose");
    let name_hero = i.intern("name.hero");
    let name_npc = i.intern("name.npc");
    let name_plaza = i.intern("name.plaza");
    let name_market = i.intern("name.market");
    let name_cafe = i.intern("name.cafe");
    let name_gold = i.intern("name.gold");
    let name_potion = i.intern("name.potion");
    let name_relic = i.intern("name.relic");
    let name_badge = i.intern("name.badge");
    let name_shop = i.intern("name.shop");
    let name_quest = i.intern("name.quest");
    let name_stage = i.intern("name.stage");

    let expr_true = Expr::parse("true", &mut i).unwrap();
    let expr_one = Expr::parse("1", &mut i).unwrap();
    let expr_got_potion = Expr::parse("potion_qty >= 1", &mut i).unwrap();
    let expr_ach_cond = Expr::parse("relic_qty >= 1", &mut i).unwrap();

    let program = ProgramBuilder::new(ids.prog)
        .node(
            ids.n_start,
            Instruction::Cue(Cue::Background { asset: bg_plaza }),
        )
        .node(
            i.intern("n.say_intro"),
            Instruction::Say {
                speaker: Some(ids.npc),
                face: Some(ids.pose_idle),
                text: txt_intro,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            ids.n_menu,
            Instruction::Menu {
                text: Some(txt_choice_prompt),
                options: vec![MenuOption {
                    label: txt_opt_accept,
                    condition: None,
                    effects: vec![Effect::Set {
                        name: ids.var_story_flag,
                        expr: expr_true,
                    }],
                    target: Some(ids.lbl_branch_a),
                }],
            },
        )
        .label(ids.lbl_branch_a, ids.n_branch_a)
        .node(
            ids.n_branch_a,
            Instruction::Host {
                effect: ids.eff_give_potion,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    expr_one,
                )]),
            },
        )
        .node(
            ids.n_give,
            Instruction::Say {
                speaker: Some(ids.npc),
                face: Some(ids.pose_happy),
                text: txt_after_give,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            ids.n_call,
            Instruction::Call {
                target: ids.lbl_sub,
                args: Vec::new(),
                preserve_stage: false,
            },
        )
        .node(
            ids.n_after_call,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt_after_call,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(ids.n_end, Instruction::End)
        .label(ids.lbl_sub, ids.n_sub)
        .node(
            ids.n_sub,
            Instruction::Say {
                speaker: Some(ids.hero),
                face: Some(ids.pose_idle),
                text: txt_sub_line,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(ids.n_sub_ret, Instruction::Return)
        .build()
        .unwrap();

    let actors = ActorCatalog::builder()
        .with_actor(ActorDef {
            id: ids.hero,
            name_key: name_hero,
            outfit_var: hero_outfit_var,
            pose_var: hero_pose_var,
            location_var: None,
            default_outfit: ids.outfit_casual,
            default_pose: ids.pose_idle,
            default_location: None,
            outfits: vec![
                OutfitDef {
                    id: ids.outfit_casual,
                    layers: vec![LayerDef {
                        slot: slot_body,
                        asset: asset_body,
                        z: 0,
                    }],
                },
                OutfitDef {
                    id: ids.outfit_formal,
                    layers: vec![LayerDef {
                        slot: slot_body,
                        asset: asset_body,
                        z: 0,
                    }],
                },
            ],
            poses: vec![
                PoseDef {
                    id: ids.pose_idle,
                    asset: asset_pose,
                },
                PoseDef {
                    id: ids.pose_happy,
                    asset: asset_pose,
                },
            ],
            stats: vec![StatDef {
                id: ids.stat_trust,
                var: hero_trust_var,
                min: 0,
                max: 100,
                default: 10,
            }],
        })
        .with_actor(ActorDef {
            id: ids.npc,
            name_key: name_npc,
            outfit_var: npc_outfit_var,
            pose_var: npc_pose_var,
            location_var: Some(ids.var_npc_loc),
            default_outfit: ids.outfit_casual,
            default_pose: ids.pose_idle,
            default_location: None, // Unpinned by default -> follows schedule
            outfits: vec![OutfitDef {
                id: ids.outfit_casual,
                layers: vec![],
            }],
            poses: vec![
                PoseDef {
                    id: ids.pose_idle,
                    asset: asset_pose,
                },
                PoseDef {
                    id: ids.pose_happy,
                    asset: asset_pose,
                },
            ],
            stats: vec![],
        })
        .build()
        .unwrap();

    let world = WorldCatalog::builder()
        .location_var(ids.var_player_loc)
        .default_location(ids.loc_plaza)
        .with_location(LocationDef {
            id: ids.loc_plaza,
            name_key: name_plaza,
            background_asset: Some(bg_plaza),
            exits: vec![ExitDef {
                to: ids.loc_market,
                minutes: 60, // 00:00 -> 01:00 shifts NPC schedule!
                condition: None,
            }],
        })
        .with_location(LocationDef {
            id: ids.loc_market,
            name_key: name_market,
            background_asset: None,
            exits: vec![
                ExitDef {
                    to: ids.loc_plaza,
                    minutes: 15,
                    condition: None,
                },
                ExitDef {
                    to: ids.loc_cafe,
                    minutes: 30,
                    condition: None,
                },
            ],
        })
        .with_location(LocationDef {
            id: ids.loc_cafe,
            name_key: name_cafe,
            background_asset: None,
            exits: vec![ExitDef {
                to: ids.loc_market,
                minutes: 30,
                condition: None,
            }],
        })
        // NPC is at plaza 00:00..01:00, then market 01:00..06:00.
        .with_schedule(ScheduleEntry {
            actor: ids.npc,
            location: ids.loc_plaza,
            start_minute: 0,
            end_minute: 60,
            days: DayMask::ALL,
        })
        .with_schedule(ScheduleEntry {
            actor: ids.npc,
            location: ids.loc_market,
            start_minute: 60,
            end_minute: 360,
            days: DayMask::ALL,
        })
        .with_quest(QuestDef {
            id: ids.quest_main,
            title_key: name_quest,
            stage_var: ids.var_quest_stage,
            entry_stage: ids.stage_0,
            stages: vec![
                QuestStage {
                    id: ids.stage_0,
                    title_key: name_stage,
                    objective_key: None,
                    next: vec![ids.stage_1],
                },
                QuestStage {
                    id: ids.stage_1,
                    title_key: name_stage,
                    objective_key: None,
                    next: vec![ids.stage_2],
                },
                QuestStage {
                    id: ids.stage_2,
                    title_key: name_stage,
                    objective_key: None,
                    next: vec![],
                },
            ],
        })
        .with_trigger(TriggerDef {
            id: ids.trig_got_potion,
            condition: expr_got_potion,
            once: true,
            fired_var: Some(ids.var_trig_fired),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: ids.eff_advance_quest_1,
        })
        .build()
        .unwrap();

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: ids.cur_gold,
            name_key: name_gold,
            balance_var: ids.var_gold,
            default_balance: 50,
            max_balance: 10_000,
        })
        .with_item(ItemDef {
            id: ids.item_potion,
            name_key: name_potion,
            description_key: None,
            icon_asset: None,
            count_var: ids.var_potion,
            default_count: 0,
            max_stack: 5,
            base_price: Some(40),
            sell_permille: 500, // sells for 20
        })
        .with_item(ItemDef {
            id: ids.item_relic,
            name_key: name_relic,
            description_key: None,
            icon_asset: None,
            count_var: ids.var_relic,
            default_count: 0,
            max_stack: 2,
            base_price: Some(70),
            sell_permille: 500,
        })
        .with_item(ItemDef {
            id: ids.item_badge,
            name_key: name_badge,
            description_key: None,
            icon_asset: None,
            count_var: ids.var_badge,
            default_count: 0,
            max_stack: 1,
            base_price: None,
            sell_permille: 0,
        })
        .with_shop(ShopDef {
            id: ids.shop_main,
            name_key: name_shop,
            currency: ids.cur_gold,
            entries: vec![
                ShopEntry {
                    item: ids.item_potion,
                    price_override: None,
                    stock: Stock::Limited {
                        stock_var: ids.var_shop_potion_stock,
                        default_stock: 3,
                        max_stock: 5,
                    },
                    condition: None,
                },
                ShopEntry {
                    item: ids.item_relic,
                    price_override: None,
                    stock: Stock::Unlimited,
                    condition: None,
                },
            ],
        })
        .with_loot_table(LootTableDef {
            id: ids.loot_chest,
            entries: vec![
                LootEntry {
                    reward: LootReward::Currency {
                        currency: ids.cur_gold,
                        min_qty: 10,
                        max_qty: 25,
                    },
                    weight: 10,
                },
                LootEntry {
                    reward: LootReward::Item {
                        item: ids.item_potion,
                        min_qty: 1,
                        max_qty: 1,
                    },
                    weight: 5,
                },
            ],
        })
        .build()
        .unwrap();

    let mut host_registry = HostRegistry::new();
    host_registry
        .register(ids.eff_give_potion, builtin::give_item(ids.item_potion))
        .unwrap();
    host_registry
        .register(
            ids.eff_advance_quest_1,
            builtin::advance_quest_to(ids.quest_main, ids.stage_1),
        )
        .unwrap();
    host_registry
        .register(ids.eff_advance_clock, builtin::advance_clock())
        .unwrap();

    let bundle = ContentBundle::builder(program, i)
        .actors(actors)
        .world(world)
        .sim(sim)
        .with_achievement(AchievementDef {
            id: ids.ach_rich_buyer,
            title_key: ids.ach_title,
            condition: expr_ach_cond,
            reward: vec![
                Grant::Currency {
                    currency: ids.cur_gold,
                    amount: 25,
                },
                Grant::Item {
                    item: ids.item_badge,
                    qty: 1,
                },
            ],
        })
        .with_required_effect(ids.eff_give_potion)
        .with_required_effect(ids.eff_advance_clock)
        .host_registry(host_registry)
        .build();

    (bundle, ids)
}

// ---------------------------------------------------------------------------
// 1. Startup validation battery
// ---------------------------------------------------------------------------

#[test]
fn startup_validation_collects_all_cross_catalog_defects() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog");
    let n1 = i.intern("n1");
    let txt = i.intern("txt");
    let shared_var = i.intern("shared_var");
    let undeclared_var = i.intern("typo_var");
    let missing_eff = i.intern("eff.missing");
    let dangling_actor = i.intern("actor.ghost");
    let missing_trig_cmd = i.intern("eff.missing_trig");
    let arg_trig_cmd = i.intern("eff.needs_int");
    let loc_a = i.intern("loc.a");
    let loc_ghost = i.intern("loc.ghost");
    let ach_id = i.intern("ach.dup");
    let ach_title = i.intern("ach.title");
    let actor_a = i.intern("actor.a");
    let outfit = i.intern("outfit.a");
    let pose = i.intern("pose.a");
    let cur = i.intern("cur.a");
    let trig1 = i.intern("trig.1");
    let trig2 = i.intern("trig.2");
    let fv1 = i.intern("fv1");
    let fv2 = i.intern("fv2");

    let program = ProgramBuilder::new(prog_id)
        .node(
            n1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: txt,
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    // Actor owns `shared_var` as outfit_var and has unknown default_location `loc_ghost`.
    let actors = ActorCatalog::builder()
        .with_actor(ActorDef {
            id: actor_a,
            name_key: i.intern("name.a"),
            outfit_var: shared_var,
            pose_var: i.intern("pose_var"),
            location_var: Some(i.intern("actor_loc_var")),
            default_outfit: outfit,
            default_pose: pose,
            default_location: Some(loc_ghost),
            outfits: vec![OutfitDef {
                id: outfit,
                layers: vec![],
            }],
            poses: vec![PoseDef {
                id: pose,
                asset: i.intern("asset.p"),
            }],
            stats: vec![],
        })
        .build()
        .unwrap();

    let cond_undeclared = Expr::parse("typo_var == 1", &mut i).unwrap();
    let cond_true = Expr::parse("true", &mut i).unwrap();

    // World collides on `shared_var` as player location_var, schedules `dangling_actor`,
    // has trigger with missing command and trigger with arg-requiring command.
    let world = WorldCatalog::builder()
        .location_var(shared_var)
        .default_location(loc_a)
        .with_location(LocationDef {
            id: loc_a,
            name_key: i.intern("name.loc_a"),
            background_asset: None,
            exits: vec![],
        })
        .with_schedule(ScheduleEntry {
            actor: dangling_actor,
            location: loc_a,
            start_minute: 0,
            end_minute: 60,
            days: DayMask::ALL,
        })
        .with_trigger(TriggerDef {
            id: trig1,
            condition: cond_undeclared.clone(),
            once: true,
            fired_var: Some(fv1),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: missing_trig_cmd,
        })
        .with_trigger(TriggerDef {
            id: trig2,
            condition: cond_true.clone(),
            once: true,
            fired_var: Some(fv2),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: arg_trig_cmd,
        })
        .build()
        .unwrap();

    // Sim also collides on `shared_var`.
    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur,
            name_key: i.intern("name.cur"),
            balance_var: shared_var,
            default_balance: 0,
            max_balance: 100,
        })
        .build()
        .unwrap();

    let mut host_registry = HostRegistry::new();
    host_registry
        .register_fn(arg_trig_cmd, ArgKind::Int, |_ctx, _eff, _arg| Ok(vec![]))
        .unwrap();

    // Duplicate achievements + invalid reward.
    let achs = vec![
        AchievementDef {
            id: ach_id,
            title_key: ach_title,
            condition: cond_undeclared,
            reward: vec![Grant::Item {
                item: i.intern("item.ghost"),
                qty: 1,
            }],
        },
        AchievementDef {
            id: ach_id,
            title_key: ach_title,
            condition: cond_true,
            reward: vec![],
        },
    ];

    let bundle = ContentBundle::builder(program, i)
        .actors(actors)
        .world(world)
        .sim(sim)
        .achievements(achs)
        .with_required_effect(missing_eff)
        .host_registry(host_registry)
        .build();

    let err = Engine::new(bundle, EngineConfig::default(), 42).unwrap_err();
    let RuntimeError::StartupValidation { issues } = err else {
        panic!("expected StartupValidation, got {err:?}");
    };

    assert!(
        issues.iter().any(
            |x| matches!(x, StartupIssue::OwnedVarCollision { var, .. } if *var == shared_var)
        ),
        "expected OwnedVarCollision in {issues:?}"
    );
    assert!(
        issues.iter().any(|x| matches!(
            x,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::World
            } if *var == undeclared_var
        )),
        "expected World UndeclaredConditionVar in {issues:?}"
    );
    assert!(
        issues.iter().any(|x| matches!(
            x,
            StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Achievement(a)
            } if *var == undeclared_var && *a == ach_id
        )),
        "expected Achievement UndeclaredConditionVar in {issues:?}"
    );
    assert!(issues.iter().any(
        |x| matches!(x, StartupIssue::MissingRequiredEffect { effect } if *effect == missing_eff)
    ));
    assert!(issues.iter().any(
        |x| matches!(x, StartupIssue::UnknownScheduleActor { actor } if *actor == dangling_actor)
    ));
    assert!(issues.iter().any(|x| matches!(
        x,
        StartupIssue::UnknownTriggerCommand { trigger, command }
        if *trigger == trig1 && *command == missing_trig_cmd
    )));
    assert!(issues.iter().any(|x| matches!(
        x,
        StartupIssue::TriggerCommandRequiresArg { trigger, command, expected: ArgKind::Int }
        if *trigger == trig2 && *command == arg_trig_cmd
    )));
    assert!(issues.iter().any(|x| matches!(
        x,
        StartupIssue::UnknownActorDefaultLocation { actor, location }
        if *actor == actor_a && *location == loc_ghost
    )));
    assert!(issues
        .iter()
        .any(|x| matches!(x, StartupIssue::DuplicateAchievementId { achievement } if *achievement == ach_id)));
    assert!(issues
        .iter()
        .any(|x| matches!(x, StartupIssue::InvalidAchievementReward { achievement, .. } if *achievement == ach_id)));
}

#[test]
fn registry_rejects_duplicates_and_invalid_ids() {
    let mut i = Interner::new();
    let eff = i.intern("eff.dup");
    let mut reg = HostRegistry::new();
    assert_eq!(
        reg.register_fn(Id::INVALID, ArgKind::None, |_, _, _| Ok(vec![]))
            .unwrap_err(),
        RegistryError::InvalidId { field: "effect" }
    );
    reg.register_fn(eff, ArgKind::None, |_, _, _| Ok(vec![]))
        .unwrap();
    assert_eq!(
        reg.register_fn(eff, ArgKind::None, |_, _, _| Ok(vec![]))
            .unwrap_err(),
        RegistryError::DuplicateEffect { effect: eff }
    );

    let mg = i.intern("mg.dup");
    struct DummyFactory;
    impl vn_runtime::MinigameFactory for DummyFactory {
        fn create(
            &self,
            _params: &BTreeMap<Id, Value>,
            _rng: vn_core::Rng,
        ) -> Result<Box<dyn vn_runtime::MinigameSession>, vn_runtime::MinigameError> {
            Err(vn_runtime::MinigameError::Internal {
                reason: "dummy".into(),
            })
        }
    }
    let mut mreg = MinigameRegistry::new();
    assert_eq!(
        mreg.register(Id::INVALID, DummyFactory).unwrap_err(),
        RegistryError::InvalidId { field: "minigame" }
    );
    mreg.register(mg, DummyFactory).unwrap();
    assert_eq!(
        mreg.register(mg, DummyFactory).unwrap_err(),
        RegistryError::DuplicateMinigame { id: mg }
    );
}

// ---------------------------------------------------------------------------
// 2. End-to-end scripted session & deterministic replay
// ---------------------------------------------------------------------------

fn run_scripted_session(seed: u64) -> Vec<u64> {
    let (bundle, ids) = build_rich_fixture();
    let mut engine = Engine::new(bundle, EngineConfig::default(), seed).unwrap();
    let mut hashes = vec![engine.state_hash()];

    // Step 1: Continue -> Cue::Background + Say intro
    let out1 = engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(out1.frame.as_ref().unwrap().kind, FrameKind::Say);
    assert_eq!(out1.cues.len(), 1);
    hashes.push(out1.state_hash);

    // Step 2: Continue -> Menu
    let out2 = engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(out2.frame.as_ref().unwrap().kind, FrameKind::Menu);
    hashes.push(out2.state_hash);

    // Step 3: Choose(0) -> sets story_flag, emits Host give_potion(1) ->
    // trigger `trig_got_potion` fires -> advances quest_main to stage_1!
    let out3 = engine.step(EngineCommand::Choose(0)).unwrap();
    assert_eq!(out3.frame.as_ref().unwrap().kind, FrameKind::Say);
    assert_eq!(
        engine.sim().count(engine.state(), ids.item_potion).unwrap(),
        1
    );
    assert_eq!(
        engine
            .world()
            .quest_stage(engine.state(), ids.quest_main)
            .unwrap(),
        ids.stage_1
    );
    // Verify exact event ordering: HostCommandExecuted -> ItemCountChanged -> TriggerFired -> HostCommandExecuted -> QuestAdvanced
    assert!(matches!(
        out3.events.as_slice(),
        [
            EngineEvent::HostCommandExecuted { effect: e1 },
            EngineEvent::ItemCountChanged(_),
            EngineEvent::TriggerFired { trigger: t, command: c },
            EngineEvent::HostCommandExecuted { effect: e2 },
            EngineEvent::QuestAdvanced { quest: q, previous: p, current: cur },
        ] if *e1 == ids.eff_give_potion
            && *t == ids.trig_got_potion
            && *c == ids.eff_advance_quest_1
            && *e2 == ids.eff_advance_quest_1
            && *q == ids.quest_main
            && *p == ids.stage_0
            && *cur == ids.stage_1
    ));
    hashes.push(out3.state_hash);

    // Step 4: Trade-in Transact: sell 1 potion (+20g) + buy 1 relic (-70g) with 50g starting balance -> 0g!
    // Buying relic satisfies `ach_rich_buyer` (`relic_qty >= 1`) -> grants +25g & 1 badge!
    let out4 = engine
        .step(EngineCommand::Transact {
            shop: ids.shop_main,
            lines: vec![
                TradeLine {
                    kind: TradeKind::Sell,
                    item: ids.item_potion,
                    qty: 1,
                },
                TradeLine {
                    kind: TradeKind::Buy,
                    item: ids.item_relic,
                    qty: 1,
                },
            ],
        })
        .unwrap();
    assert_eq!(
        engine.sim().balance(engine.state(), ids.cur_gold).unwrap(),
        25
    );
    assert_eq!(
        engine.sim().count(engine.state(), ids.item_relic).unwrap(),
        1
    );
    assert_eq!(
        engine.sim().count(engine.state(), ids.item_badge).unwrap(),
        1
    );
    assert!(engine.profile().has_achievement(ids.ach_rich_buyer));
    assert!(matches!(
        out4.events.as_slice(),
        [
            EngineEvent::TransactionCompleted(_),
            EngineEvent::AchievementUnlocked { achievement, reward: Some(_), .. }
        ] if *achievement == ids.ach_rich_buyer
    ));
    hashes.push(out4.state_hash);

    // Before travel (clock = 00:00), NPC is scheduled at plaza.
    let plaza_before = engine.actors_present(ids.loc_plaza).unwrap();
    assert_eq!(plaza_before.len(), 1);
    assert_eq!(plaza_before[0].actor, ids.npc);
    assert_eq!(plaza_before[0].effective, Some(ids.loc_plaza));

    // Step 5: Travel plaza -> market (60 mins -> 01:00). NPC schedule shifts to market!
    let out5 = engine
        .step(EngineCommand::Travel { to: ids.loc_market })
        .unwrap();
    assert!(matches!(
        out5.events.as_slice(),
        [EngineEvent::TravelArrived(t)] if t.from == ids.loc_plaza && t.to == ids.loc_market && t.minutes_spent == 60
    ));
    let market_after = engine.actors_present(ids.loc_market).unwrap();
    assert_eq!(market_after.len(), 1);
    assert_eq!(market_after[0].actor, ids.npc);
    assert_eq!(market_after[0].scheduled, Some(ids.loc_market));
    assert_eq!(market_after[0].placed, None);
    assert_eq!(market_after[0].effective, Some(ids.loc_market));
    // Verify time advance did NOT write NPC's location variable!
    assert_eq!(
        engine
            .actors()
            .get_location(engine.state(), ids.npc)
            .unwrap(),
        None
    );
    hashes.push(out5.state_hash);

    // Step 6: Roll deterministic loot table
    let out6 = engine
        .step(EngineCommand::RollLoot {
            table: ids.loot_chest,
        })
        .unwrap();
    assert!(matches!(
        out6.events.as_slice(),
        [EngineEvent::LootRolled(_)]
    ));
    hashes.push(out6.state_hash);

    hashes
}

#[test]
fn end_to_end_session_and_deterministic_replay() {
    let run_a = run_scripted_session(0xDEAD_BEEF_CAFE_BABE);
    let run_b = run_scripted_session(0xDEAD_BEEF_CAFE_BABE);
    assert_eq!(
        run_a, run_b,
        "identical seed + script must produce identical hash sequence"
    );
    assert_eq!(run_a.len(), 7);
    // Different seed produces different final state after loot roll.
    let run_c = run_scripted_session(12345);
    assert_ne!(run_a.last(), run_c.last());
}

// ---------------------------------------------------------------------------
// 3. Step atomicity (host error, trigger error, mid-cart failure)
// ---------------------------------------------------------------------------

#[test]
fn step_atomicity_restores_state_story_profile_and_rollback_on_failure() {
    // 3a. Host handler error mid-story-step rolls back state, story, seen_anchors, and redo stack.
    let mut i = Interner::new();
    let prog_id = i.intern("prog.atom");
    let n1 = i.intern("n1");
    let n2 = i.intern("n2");
    let n3 = i.intern("n3");
    let eff_boom = i.intern("eff.boom");
    let flag = i.intern("flag");
    let expr_true = Expr::parse("true", &mut i).unwrap();

    let program = ProgramBuilder::new(prog_id)
        .node(
            n1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t1"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            n2,
            Instruction::Set {
                name: flag,
                expr: expr_true,
            },
        )
        .node(
            i.intern("n_host"),
            Instruction::Host {
                effect: eff_boom,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            n3,
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t3"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let mut reg = HostRegistry::new();
    reg.register_fn(eff_boom, ArgKind::None, |_, eff, _| {
        Err(RuntimeError::InvalidArgument {
            phase: StepPhase::HostDispatch,
            effect: Some(eff),
            reason: "boom".into(),
        })
    })
    .unwrap();

    let bundle = ContentBundle::builder(program, i)
        .with_required_effect(eff_boom)
        .host_registry(reg)
        .build();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 1).unwrap();
    engine.step(EngineCommand::Continue).unwrap(); // rests on n1

    let hash_before = engine.state_hash();
    let seen_before = engine.profile().seen_count();
    let undo_before = engine.undo_len();

    let err = engine.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::InvalidArgument {
            phase: StepPhase::HostDispatch,
            ..
        }
    ));
    assert_eq!(engine.state_hash(), hash_before);
    assert_eq!(engine.state().get(flag), None);
    assert_eq!(engine.profile().seen_count(), seen_before);
    assert!(!engine.profile().has_seen(prog_id, n3));
    assert_eq!(engine.undo_len(), undo_before);

    // 3b. Insufficient funds mid-cart leaves state bit-identical.
    let (bundle2, ids) = build_rich_fixture();
    let mut eng2 = Engine::new(bundle2, EngineConfig::default(), 7).unwrap();
    let before = eng2.state_hash();
    let err = eng2
        .step(EngineCommand::Transact {
            shop: ids.shop_main,
            lines: vec![
                TradeLine {
                    kind: TradeKind::Buy,
                    item: ids.item_potion,
                    qty: 1,
                },
                TradeLine {
                    kind: TradeKind::Buy,
                    item: ids.item_relic,
                    qty: 1,
                },
            ],
        })
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::Sim {
            source: vn_sim::SimError::InsufficientFunds { .. },
            ..
        }
    ));
    assert_eq!(eng2.state_hash(), before);
    assert_eq!(eng2.undo_len(), 0);
}

#[test]
fn trigger_condition_error_rolls_back_step_atomically() {
    let mut i = Interner::new();
    let prog_id = i.intern("prog.trigerr");
    let n1 = i.intern("n1");
    let bad_var = i.intern("bad_var");
    let eff_noop = i.intern("eff.noop");
    let trig_id = i.intern("trig.bad");
    let fired = i.intern("trig_bad_fired");

    // `bad_var` is declared in external_vars, but never initialized in GameState,
    // so evaluating `bad_var > 0` fails with UnknownVariable!
    let cond = Expr::parse("bad_var > 0", &mut i).unwrap();
    let program = ProgramBuilder::new(prog_id)
        .node(
            n1,
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t1"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let world = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: trig_id,
            condition: cond,
            once: true,
            fired_var: Some(fired),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: eff_noop,
        })
        .build()
        .unwrap();

    let mut reg = HostRegistry::new();
    reg.register_fn(eff_noop, ArgKind::None, |_, _, _| Ok(vec![]))
        .unwrap();

    let bundle = ContentBundle::builder(program, i)
        .world(world)
        .with_external_var(bad_var)
        .host_registry(reg)
        .build();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 99).unwrap();
    let before = engine.state_hash();

    let err = engine.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::World {
            phase: StepPhase::TriggerEval,
            source: vn_world::WorldError::TriggerConditionError { .. },
            ..
        }
    ));
    assert_eq!(engine.state_hash(), before);
    assert_eq!(engine.state().anchor(), None);
}

// ---------------------------------------------------------------------------
// 4. Undo/Redo across Call/Return, management actions, redo clear, StoryOnly
// ---------------------------------------------------------------------------

#[test]
fn paired_undo_redo_across_call_return_and_management() {
    let (bundle, ids) = build_rich_fixture();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 10).unwrap();

    // Advance to Menu -> Choose(0) -> rests on n_give
    engine.step(EngineCommand::Continue).unwrap();
    engine.step(EngineCommand::Continue).unwrap();
    engine.step(EngineCommand::Choose(0)).unwrap();

    // Continue -> enters Call(lbl_sub), rests on n_sub (call_stack non-empty!)
    let at_sub = engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(at_sub.frame.as_ref().unwrap().node, Some(ids.n_sub));

    // Continue -> executes Return, rests on n_after_call (call_stack empty)
    let after_ret = engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(
        after_ret.frame.as_ref().unwrap().node,
        Some(ids.n_after_call)
    );

    // Undo across Return -> back inside subroutine with call_stack restored!
    let undone = engine.step(EngineCommand::Undo).unwrap();
    assert_eq!(undone.frame.as_ref().unwrap().node, Some(ids.n_sub));
    assert_eq!(undone.state_hash, at_sub.state_hash);
    assert!(engine.can_redo());

    // Continue again from inside subroutine must return to n_after_call (proving call stack was restored!)
    // First test Redo -> back to n_after_call
    let redone = engine.step(EngineCommand::Redo).unwrap();
    assert_eq!(redone.frame.as_ref().unwrap().node, Some(ids.n_after_call));
    assert_eq!(redone.state_hash, after_ret.state_hash);

    // Undo back into subroutine, then take a management step -> redo stack must be cleared!
    engine.step(EngineCommand::Undo).unwrap();
    assert!(engine.can_redo());
    let before_outfit = engine.state_hash();
    engine
        .step(EngineCommand::SetOutfit {
            actor: ids.hero,
            outfit: ids.outfit_formal,
        })
        .unwrap();
    assert!(!engine.can_redo(), "new step must clear redo stack");
    assert_eq!(
        engine
            .actors()
            .get_outfit(engine.state(), ids.hero)
            .unwrap(),
        ids.outfit_formal
    );

    // Undo management action -> outfit reverts!
    engine.step(EngineCommand::Undo).unwrap();
    assert_eq!(engine.state_hash(), before_outfit);
    assert_eq!(
        engine
            .actors()
            .get_outfit(engine.state(), ids.hero)
            .unwrap(),
        ids.outfit_casual
    );

    // Continue from subroutine -> Return still lands on n_after_call!
    let ret_again = engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(
        ret_again.frame.as_ref().unwrap().node,
        Some(ids.n_after_call)
    );
}

#[test]
fn checkpoint_policy_story_only_skips_management_checkpoints() {
    let (bundle, ids) = build_rich_fixture();
    let cfg = EngineConfig {
        checkpoint_policy: CheckpointPolicy::StoryOnly,
        ..EngineConfig::default()
    };
    let mut engine = Engine::new(bundle, cfg, 1).unwrap();
    engine
        .step(EngineCommand::SetOutfit {
            actor: ids.hero,
            outfit: ids.outfit_formal,
        })
        .unwrap();
    assert_eq!(engine.undo_len(), 0);
    assert!(matches!(
        engine.step(EngineCommand::Undo).unwrap_err(),
        RuntimeError::NothingToUndo
    ));

    // Story step still checkpoints.
    engine.step(EngineCommand::Continue).unwrap();
    assert_eq!(engine.undo_len(), 1);
}

// ---------------------------------------------------------------------------
// 5. Presence precedence policies
// ---------------------------------------------------------------------------

#[test]
fn presence_policies_handle_null_placement_and_overrides() {
    // At clock = 00:00, NPC is scheduled at loc_plaza, default placement = None (Null).
    for (policy, pin_loc, expected) in [
        // PlacementWinsWhenSet: Null falls through to schedule; pinned overrides schedule.
        (PresencePolicy::PlacementWinsWhenSet, None, Some("plaza")),
        (
            PresencePolicy::PlacementWinsWhenSet,
            Some("cafe"),
            Some("cafe"),
        ),
        // PlacementWins: Null hides actor (None); pinned overrides schedule.
        (PresencePolicy::PlacementWins, None, None),
        (PresencePolicy::PlacementWins, Some("cafe"), Some("cafe")),
        // ScheduleWins: schedule overrides pinned placement.
        (PresencePolicy::ScheduleWins, Some("cafe"), Some("plaza")),
    ] {
        let (mut bundle, ids) = build_rich_fixture();
        let eff_pin = bundle.interner.intern("eff.pin_npc");
        bundle
            .host_registry
            .register(
                eff_pin,
                builtin::set_actor_location_fixed(ids.npc, pin_loc.map(|_| ids.loc_cafe)),
            )
            .unwrap();
        let cfg = EngineConfig {
            presence_policy: policy,
            ..EngineConfig::default()
        };
        let engine = Engine::new(bundle, cfg, 1).unwrap();

        if pin_loc.is_some() {
            // Pin NPC to cafe via a custom world? Let's test via Travel/set_location using a story or direct fixture.
            // Even cleaner: test via a tiny story program that invokes eff_pin!
            let mut i = Interner::new();
            let p_id = i.intern("p");
            let npc = i.intern("npc");
            let loc_plaza = i.intern("plaza");
            let loc_cafe = i.intern("cafe");
            let eff_pin2 = i.intern("eff.pin");
            let prog = ProgramBuilder::new(p_id)
                .node(
                    i.intern("n1"),
                    Instruction::Host {
                        effect: eff_pin2,
                        args: std::collections::BTreeMap::new(),
                    },
                )
                .node(
                    i.intern("n2"),
                    Instruction::Say {
                        speaker: None,
                        face: None,
                        text: i.intern("t"),
                        args: std::collections::BTreeMap::new(),
                        voice: None,
                    },
                )
                .build()
                .unwrap();
            let actors = ActorCatalog::builder()
                .with_actor(ActorDef {
                    id: npc,
                    name_key: i.intern("n"),
                    outfit_var: i.intern("ov"),
                    pose_var: i.intern("pv"),
                    location_var: Some(i.intern("lv")),
                    default_outfit: i.intern("o"),
                    default_pose: i.intern("ps"),
                    default_location: None,
                    outfits: vec![OutfitDef {
                        id: i.intern("o"),
                        layers: vec![],
                    }],
                    poses: vec![PoseDef {
                        id: i.intern("ps"),
                        asset: i.intern("a"),
                    }],
                    stats: vec![],
                })
                .build()
                .unwrap();
            let world = WorldCatalog::builder()
                .location_var(i.intern("ploc"))
                .default_location(loc_plaza)
                .with_location(LocationDef {
                    id: loc_plaza,
                    name_key: i.intern("np"),
                    background_asset: None,
                    exits: vec![],
                })
                .with_location(LocationDef {
                    id: loc_cafe,
                    name_key: i.intern("nc"),
                    background_asset: None,
                    exits: vec![],
                })
                .with_schedule(ScheduleEntry {
                    actor: npc,
                    location: loc_plaza,
                    start_minute: 0,
                    end_minute: 60,
                    days: DayMask::ALL,
                })
                .build()
                .unwrap();
            let mut hr = HostRegistry::new();
            hr.register(
                eff_pin2,
                builtin::set_actor_location_fixed(npc, Some(loc_cafe)),
            )
            .unwrap();
            let b = ContentBundle::builder(prog, i)
                .actors(actors)
                .world(world)
                .host_registry(hr)
                .build();
            let mut eng = Engine::new(
                b,
                EngineConfig {
                    presence_policy: policy,
                    ..EngineConfig::default()
                },
                1,
            )
            .unwrap();
            eng.step(EngineCommand::Continue).unwrap();
            let pres = eng.effective_location(npc).unwrap();
            assert_eq!(pres.scheduled, Some(loc_plaza));
            assert_eq!(pres.placed, Some(loc_cafe));
            let want = match expected {
                Some("plaza") => Some(loc_plaza),
                Some("cafe") => Some(loc_cafe),
                _ => None,
            };
            assert_eq!(pres.effective, want, "policy={policy:?}");
        } else {
            let pres = engine.effective_location(ids.npc).unwrap();
            assert_eq!(pres.scheduled, Some(ids.loc_plaza));
            assert_eq!(pres.placed, None);
            let want = expected.map(|_| ids.loc_plaza);
            assert_eq!(pres.effective, want, "policy={policy:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Achievements: defer/retry, fail-step policy, no double unlock, NewGame persistence
// ---------------------------------------------------------------------------

#[test]
fn achievement_defer_retry_and_no_double_unlock_and_new_game_preservation() {
    let (bundle, ids) = build_rich_fixture();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 5).unwrap();

    // Fill badge inventory (max_stack = 1) BEFORE earning ach_rich_buyer!
    engine
        .step(EngineCommand::Grant {
            grants: vec![
                Grant::Item {
                    item: ids.item_badge,
                    qty: 1,
                },
                Grant::Currency {
                    currency: ids.cur_gold,
                    amount: 100,
                },
            ],
        })
        .unwrap();

    // Buy relic -> achievement condition met, but badge stack is full -> DEFERRED!
    let out1 = engine
        .step(EngineCommand::Buy {
            shop: ids.shop_main,
            item: ids.item_relic,
            qty: 1,
        })
        .unwrap();
    assert!(!engine.profile().has_achievement(ids.ach_rich_buyer));
    assert!(out1.events.iter().any(|e| matches!(
        e,
        EngineEvent::AchievementRewardDeferred {
            achievement,
            reason: DeferredRewardReason::InventoryFull { item }
        } if *achievement == ids.ach_rich_buyer && *item == ids.item_badge
    )));

    // Now test FailStepOnRewardFailure on a separate engine.
    let (bundle_fail, ids_f) = build_rich_fixture();
    let cfg_fail = EngineConfig {
        achievement_reward_policy: AchievementRewardPolicy::FailStepOnRewardFailure,
        ..EngineConfig::default()
    };
    let mut eng_fail = Engine::new(bundle_fail, cfg_fail, 5).unwrap();
    eng_fail
        .step(EngineCommand::Grant {
            grants: vec![
                Grant::Item {
                    item: ids_f.item_badge,
                    qty: 1,
                },
                Grant::Currency {
                    currency: ids_f.cur_gold,
                    amount: 100,
                },
            ],
        })
        .unwrap();
    let hash_before = eng_fail.state_hash();
    let err = eng_fail
        .step(EngineCommand::Buy {
            shop: ids_f.shop_main,
            item: ids_f.item_relic,
            qty: 1,
        })
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::Sim {
            phase: StepPhase::AchievementEval,
            achievement: Some(a),
            source: vn_sim::SimError::InventoryFull { .. },
            ..
        } if a == ids_f.ach_rich_buyer
    ));
    assert_eq!(eng_fail.state_hash(), hash_before);

    // Retry test with a deferring achievement whose reward item is sellable (potion).
    let mut i = Interner::new();
    let prog = ProgramBuilder::new(i.intern("p"))
        .node(
            i.intern("n1"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let cur = i.intern("gold");
    let item = i.intern("pot");
    let shop = i.intern("shop");
    let ach = i.intern("ach.pot");
    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur,
            name_key: i.intern("ng"),
            balance_var: i.intern("gold_v"),
            default_balance: 100,
            max_balance: 1000,
        })
        .with_item(ItemDef {
            id: item,
            name_key: i.intern("np"),
            description_key: None,
            icon_asset: None,
            count_var: i.intern("pot_v"),
            default_count: 1,
            max_stack: 1,
            base_price: Some(10),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: shop,
            name_key: i.intern("ns"),
            currency: cur,
            entries: vec![ShopEntry {
                item,
                price_override: None,
                stock: Stock::Unlimited,
                condition: None,
            }],
        })
        .build()
        .unwrap();
    let cond = Expr::parse("gold_v >= 100", &mut i).unwrap();
    let ach_title = i.intern("at");
    let b = ContentBundle::builder(prog, i)
        .sim(sim)
        .with_achievement(AchievementDef {
            id: ach,
            title_key: ach_title,
            condition: cond,
            reward: vec![Grant::Item { item, qty: 1 }],
        })
        .build();
    let mut e = Engine::new(b, EngineConfig::default(), 1).unwrap();
    // Step 1: pot_v is 1/1 -> deferred!
    let o1 = e.step(EngineCommand::Continue).unwrap();
    assert!(!e.profile().has_achievement(ach));
    assert!(o1
        .events
        .iter()
        .any(|ev| matches!(ev, EngineEvent::AchievementRewardDeferred { .. })));

    // Step 2: sell 1 pot -> pot_v becomes 0 -> retry succeeds -> unlocks & grants +1 pot!
    let o2 = e.step(EngineCommand::Sell { shop, item, qty: 1 }).unwrap();
    assert!(e.profile().has_achievement(ach));
    assert_eq!(e.sim().count(e.state(), item).unwrap(), 1);
    assert!(o2
        .events
        .iter()
        .any(|ev| matches!(ev, EngineEvent::AchievementUnlocked { achievement, .. } if *achievement == ach)));

    // Step 3: sell again -> must NOT unlock or reward a second time!
    let o3 = e.step(EngineCommand::Sell { shop, item, qty: 1 }).unwrap();
    assert_eq!(e.sim().count(e.state(), item).unwrap(), 0);
    assert!(!o3
        .events
        .iter()
        .any(|ev| matches!(ev, EngineEvent::AchievementUnlocked { .. })));

    // Step 4: NewGame preserves unlocked achievement in PersistentProfile!
    e.step(EngineCommand::NewGame { seed: 999 }).unwrap();
    assert!(e.profile().has_achievement(ach));
    assert_eq!(e.undo_len(), 0);
}

// ---------------------------------------------------------------------------
// 7. Mode legality matrix & command cap & no trigger cascade
// ---------------------------------------------------------------------------

#[test]
fn mode_legality_matrix_story_and_screen() {
    let (bundle, ids) = build_rich_fixture();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 1).unwrap();

    // Story mode rejects CloseScreen and MinigameInput.
    let h = engine.state_hash();
    assert!(matches!(
        engine.step(EngineCommand::CloseScreen).unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "CloseScreen",
            mode: vn_runtime::Mode::Story
        }
    ));
    assert!(matches!(
        engine
            .step(EngineCommand::MinigameInput(MinigameInput::Tick {
                elapsed_ms: 16
            }))
            .unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "MinigameInput",
            mode: vn_runtime::Mode::Story
        }
    ));
    assert_eq!(engine.state_hash(), h);

    // OpenScreen -> Screen mode rejects Continue, Choose, MinigameInput, allows management & CloseScreen.
    engine
        .step(EngineCommand::OpenScreen {
            screen: ids.screen_shop,
        })
        .unwrap();
    assert_eq!(engine.mode(), vn_runtime::Mode::Screen(ids.screen_shop));
    assert!(matches!(
        engine.step(EngineCommand::Continue).unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "Continue",
            ..
        }
    ));
    assert!(matches!(
        engine.step(EngineCommand::Choose(0)).unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "Choose",
            ..
        }
    ));
    assert!(matches!(
        engine
            .step(EngineCommand::MinigameInput(MinigameInput::Tick {
                elapsed_ms: 16
            }))
            .unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "MinigameInput",
            ..
        }
    ));
    // Management command is legal in Screen mode.
    engine
        .step(EngineCommand::SetOutfit {
            actor: ids.hero,
            outfit: ids.outfit_formal,
        })
        .unwrap();
    // CloseScreen returns to Story mode.
    engine.step(EngineCommand::CloseScreen).unwrap();
    assert_eq!(engine.mode(), vn_runtime::Mode::Story);
}

#[test]
fn command_cap_and_no_trigger_cascade() {
    let mut i = Interner::new();
    let prog_id = i.intern("p.cap");
    let eff = i.intern("eff.inc");
    let flag = i.intern("flag");
    let t1 = i.intern("t1");
    let t2 = i.intern("t2");
    let fv1 = i.intern("fv1");
    let fv2 = i.intern("fv2");

    // 3 host commands in one step with max_commands_per_step = 2 -> CommandCapExceeded!
    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("h1"),
            Instruction::Host {
                effect: eff,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            i.intern("h2"),
            Instruction::Host {
                effect: eff,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            i.intern("h3"),
            Instruction::Host {
                effect: eff,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            i.intern("s1"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let mut reg = HostRegistry::new();
    reg.register_fn(eff, ArgKind::None, move |ctx, _, _| {
        let cur = ctx.state().get(flag).and_then(Value::as_int).unwrap_or(0);
        let _ = ctx.state_mut().set(flag, Value::Int(cur + 1));
        Ok(vec![])
    })
    .unwrap();

    let bundle = ContentBundle::builder(prog, i.clone())
        .with_external_var(flag)
        .with_required_effect(eff)
        .host_registry(reg)
        .build();
    let cfg = EngineConfig {
        max_commands_per_step: 2,
        ..EngineConfig::default()
    };
    let mut eng = Engine::new(bundle, cfg, 1).unwrap();
    let before = eng.state_hash();
    let err = eng.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::CommandCapExceeded {
            limit: 2,
            attempted: 3,
            ..
        }
    ));
    assert_eq!(eng.state_hash(), before);

    // No trigger cascade: t1 fires and sets flag=1; t2 checks flag==1, must NOT fire in the same step!
    let expr_zero = Expr::parse("0", &mut i).unwrap();
    let c1 = Expr::parse("true", &mut i).unwrap();
    let c2 = Expr::parse("flag == 1", &mut i).unwrap();
    let prog2 = ProgramBuilder::new(i.intern("p.nocasc"))
        .node(
            i.intern("a0"),
            Instruction::Set {
                name: flag,
                expr: expr_zero,
            },
        )
        .node(
            i.intern("a1"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(
            i.intern("a2"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let world = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: t1,
            condition: c1,
            once: true,
            fired_var: Some(fv1),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: eff,
        })
        .with_trigger(TriggerDef {
            id: t2,
            condition: c2,
            once: true,
            fired_var: Some(fv2),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: eff,
        })
        .build()
        .unwrap();
    let mut reg2 = HostRegistry::new();
    reg2.register_fn(eff, ArgKind::None, move |ctx, _, _| {
        let cur = ctx.state().get(flag).and_then(Value::as_int).unwrap_or(0);
        let _ = ctx.state_mut().set(flag, Value::Int(cur + 1));
        Ok(vec![])
    })
    .unwrap();
    let b2 = ContentBundle::builder(prog2, i)
        .world(world)
        .with_external_var(flag)
        .host_registry(reg2)
        .build();
    let mut eng2 = Engine::new(b2, EngineConfig::default(), 1).unwrap();
    // Step 1: flag is set to 0, t1 fires and increments flag to 1; t2 must NOT cascade in step 1!
    let s1 = eng2.step(EngineCommand::Continue).unwrap();
    assert_eq!(eng2.state().get(flag), Some(&Value::Int(1)));
    assert_eq!(
        s1.events
            .iter()
            .filter(|e| matches!(e, EngineEvent::TriggerFired { .. }))
            .count(),
        1
    );
    // Step 2: now t2 fires in the next step and increments flag to 2!
    let s2 = eng2.step(EngineCommand::Continue).unwrap();
    assert_eq!(eng2.state().get(flag), Some(&Value::Int(2)));
    assert!(s2
        .events
        .iter()
        .any(|e| matches!(e, EngineEvent::TriggerFired { trigger, .. } if *trigger == t2)));
}

// ---------------------------------------------------------------------------
// 8. Hostile commands & error source() chaining battery (no panics)
// ---------------------------------------------------------------------------

#[test]
fn hostile_commands_never_panic_and_errors_chain_source() {
    let (bundle, ids) = build_rich_fixture();
    let mut engine = Engine::new(bundle, EngineConfig::default(), 1).unwrap();

    // Invalid IDs across commands and queries
    let e_travel = engine
        .step(EngineCommand::Travel { to: Id::INVALID })
        .unwrap_err();
    assert!(e_travel.source().is_some());

    let e_buy = engine
        .step(EngineCommand::Buy {
            shop: Id::INVALID,
            item: ids.item_potion,
            qty: 0,
        })
        .unwrap_err();
    assert!(e_buy.source().is_some());

    let e_outfit = engine
        .step(EngineCommand::SetOutfit {
            actor: Id::INVALID,
            outfit: ids.outfit_casual,
        })
        .unwrap_err();
    assert!(e_outfit.source().is_some());

    let e_choose = engine.step(EngineCommand::Choose(999)).unwrap_err();
    assert!(e_choose.source().is_some());

    assert!(engine
        .step(EngineCommand::OpenScreen {
            screen: Id::INVALID
        })
        .is_err());
    assert!(engine
        .step(EngineCommand::StartMinigame {
            id: Id::INVALID,
            params: BTreeMap::new()
        })
        .is_err());
    assert!(engine.step(EngineCommand::Save { slot: 0 }).is_err());
    assert!(engine.step(EngineCommand::Load { slot: 0 }).is_err());
    assert!(engine.step(EngineCommand::Undo).is_err());
    assert!(engine.step(EngineCommand::Redo).is_err());
    assert!(engine.effective_location(Id::INVALID).is_err());
    assert!(engine.actors_present(Id::INVALID).is_err());

    // Verify no panic on unknown host effect when content lied about required_effects.
    let mut i = Interner::new();
    let lied_eff = i.intern("eff.unregistered");
    let prog = ProgramBuilder::new(i.intern("p.lie"))
        .node(
            i.intern("n1"),
            Instruction::Host {
                effect: lied_eff,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            i.intern("n2"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let b = ContentBundle::builder(prog, i).build();
    let mut eng = Engine::new(b, EngineConfig::default(), 1).unwrap();
    let h = eng.state_hash();
    let err = eng.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::UnknownHostEffect {
            phase: StepPhase::HostDispatch,
            effect
        } if effect == lied_eff
    ));
    assert_eq!(eng.state_hash(), h);
}

// ---------------------------------------------------------------------------
// 9. Built-in host handlers & argument schema enforcement
// ---------------------------------------------------------------------------

#[test]
fn builtin_host_handlers_and_arg_schema_mismatch() {
    let mut i = Interner::new();
    let prog_id = i.intern("p.builtins");
    let hero = i.intern("actor.hero");
    let outfit_a = i.intern("outfit.a");
    let outfit_b = i.intern("outfit.b");
    let pose_a = i.intern("pose.a");
    let pose_b = i.intern("pose.b");
    let stat_hp = i.intern("stat.hp");
    let loc_a = i.intern("loc.a");
    let loc_b = i.intern("loc.b");
    let cur_g = i.intern("cur.g");
    let item_x = i.intern("item.x");
    let shop_s = i.intern("shop.s");
    let loot_t = i.intern("loot.t");
    let quest_q = i.intern("quest.q");
    let st0 = i.intern("st.0");
    let st1 = i.intern("st.1");

    let e_add_cur = i.intern("e.add_cur");
    let e_rem_cur = i.intern("e.rem_cur");
    let e_give_it = i.intern("e.give_it");
    let e_rem_it = i.intern("e.rem_it");
    let e_set_stat = i.intern("e.set_stat");
    let e_add_stat = i.intern("e.add_stat");
    let e_outfit = i.intern("e.outfit");
    let e_pose = i.intern("e.pose");
    let e_actor_loc = i.intern("e.actor_loc");
    let e_quest = i.intern("e.quest");
    let e_travel = i.intern("e.travel");
    let e_restock = i.intern("e.restock");
    let e_loot = i.intern("e.loot");
    let e_grant = i.intern("e.grant");
    let e_clock = i.intern("e.clock");

    let ex_50 = Expr::parse("50", &mut i).unwrap();
    let ex_10 = Expr::parse("10", &mut i).unwrap();
    let ex_2 = Expr::parse("2", &mut i).unwrap();
    let ex_1 = Expr::parse("1", &mut i).unwrap();
    let ex_80 = Expr::parse("80", &mut i).unwrap();
    let ex_outfit_b = Expr::parse(&outfit_b.raw().to_string(), &mut i).unwrap();
    let ex_pose_b = Expr::parse(&pose_b.raw().to_string(), &mut i).unwrap();
    let ex_loc_b = Expr::parse(&loc_b.raw().to_string(), &mut i).unwrap();
    let ex_st1 = Expr::parse(&st1.raw().to_string(), &mut i).unwrap();
    let ex_shop = Expr::parse(&shop_s.raw().to_string(), &mut i).unwrap();
    let ex_loot = Expr::parse(&loot_t.raw().to_string(), &mut i).unwrap();

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n1"),
            Instruction::Host {
                effect: e_add_cur,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_50,
                )]),
            },
        )
        .node(
            i.intern("n2"),
            Instruction::Host {
                effect: e_rem_cur,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_10.clone(),
                )]),
            },
        )
        .node(
            i.intern("n3"),
            Instruction::Host {
                effect: e_give_it,
                args: std::collections::BTreeMap::from([(vn_core::Id::from_raw(1).unwrap(), ex_2)]),
            },
        )
        .node(
            i.intern("n4"),
            Instruction::Host {
                effect: e_rem_it,
                args: std::collections::BTreeMap::from([(vn_core::Id::from_raw(1).unwrap(), ex_1)]),
            },
        )
        .node(
            i.intern("n5"),
            Instruction::Host {
                effect: e_set_stat,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_80,
                )]),
            },
        )
        .node(
            i.intern("n6"),
            Instruction::Host {
                effect: e_add_stat,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_10.clone(),
                )]),
            },
        )
        .node(
            i.intern("n7"),
            Instruction::Host {
                effect: e_outfit,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_outfit_b,
                )]),
            },
        )
        .node(
            i.intern("n8"),
            Instruction::Host {
                effect: e_pose,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_pose_b,
                )]),
            },
        )
        .node(
            i.intern("n9"),
            Instruction::Host {
                effect: e_actor_loc,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_loc_b.clone(),
                )]),
            },
        )
        .node(
            i.intern("n10"),
            Instruction::Host {
                effect: e_quest,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_st1,
                )]),
            },
        )
        .node(
            i.intern("n11"),
            Instruction::Host {
                effect: e_travel,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_loc_b,
                )]),
            },
        )
        .node(
            i.intern("n12"),
            Instruction::Host {
                effect: e_restock,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_shop,
                )]),
            },
        )
        .node(
            i.intern("n13"),
            Instruction::Host {
                effect: e_loot,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_loot,
                )]),
            },
        )
        .node(
            i.intern("n14"),
            Instruction::Host {
                effect: e_grant,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            i.intern("n15"),
            Instruction::Host {
                effect: e_clock,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_10,
                )]),
            },
        )
        .node(
            i.intern("n_end_say"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt.done"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();

    let actors = ActorCatalog::builder()
        .with_actor(ActorDef {
            id: hero,
            name_key: i.intern("nh"),
            outfit_var: i.intern("h_out"),
            pose_var: i.intern("h_pos"),
            location_var: Some(i.intern("h_loc")),
            default_outfit: outfit_a,
            default_pose: pose_a,
            default_location: None,
            outfits: vec![
                OutfitDef {
                    id: outfit_a,
                    layers: vec![],
                },
                OutfitDef {
                    id: outfit_b,
                    layers: vec![],
                },
            ],
            poses: vec![
                PoseDef {
                    id: pose_a,
                    asset: i.intern("pa"),
                },
                PoseDef {
                    id: pose_b,
                    asset: i.intern("pb"),
                },
            ],
            stats: vec![StatDef {
                id: stat_hp,
                var: i.intern("h_hp"),
                min: 0,
                max: 100,
                default: 50,
            }],
        })
        .build()
        .unwrap();

    let world = WorldCatalog::builder()
        .location_var(i.intern("p_loc"))
        .default_location(loc_a)
        .with_location(LocationDef {
            id: loc_a,
            name_key: i.intern("nla"),
            background_asset: None,
            exits: vec![ExitDef {
                to: loc_b,
                minutes: 15,
                condition: None,
            }],
        })
        .with_location(LocationDef {
            id: loc_b,
            name_key: i.intern("nlb"),
            background_asset: None,
            exits: vec![],
        })
        .with_quest(QuestDef {
            id: quest_q,
            title_key: i.intern("nq"),
            stage_var: i.intern("q_st"),
            entry_stage: st0,
            stages: vec![
                QuestStage {
                    id: st0,
                    title_key: i.intern("ns0"),
                    objective_key: None,
                    next: vec![st1],
                },
                QuestStage {
                    id: st1,
                    title_key: i.intern("ns1"),
                    objective_key: None,
                    next: vec![],
                },
            ],
        })
        .build()
        .unwrap();

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur_g,
            name_key: i.intern("ng"),
            balance_var: i.intern("g_v"),
            default_balance: 0,
            max_balance: 10_000,
        })
        .with_item(ItemDef {
            id: item_x,
            name_key: i.intern("nx"),
            description_key: None,
            icon_asset: None,
            count_var: i.intern("x_v"),
            default_count: 0,
            max_stack: 10,
            base_price: Some(5),
            sell_permille: 500,
        })
        .with_shop(ShopDef {
            id: shop_s,
            name_key: i.intern("ns"),
            currency: cur_g,
            entries: vec![ShopEntry {
                item: item_x,
                price_override: None,
                stock: Stock::Limited {
                    stock_var: i.intern("s_x"),
                    default_stock: 3,
                    max_stock: 5,
                },
                condition: None,
            }],
        })
        .with_loot_table(LootTableDef {
            id: loot_t,
            entries: vec![LootEntry {
                reward: LootReward::Currency {
                    currency: cur_g,
                    min_qty: 5,
                    max_qty: 5,
                },
                weight: 1,
            }],
        })
        .build()
        .unwrap();

    let mut hr = HostRegistry::new();
    hr.register(e_add_cur, builtin::add_currency(cur_g))
        .unwrap();
    hr.register(e_rem_cur, builtin::remove_currency(cur_g))
        .unwrap();
    hr.register(e_give_it, builtin::give_item(item_x)).unwrap();
    hr.register(e_rem_it, builtin::remove_item(item_x)).unwrap();
    hr.register(e_set_stat, builtin::set_actor_stat(hero, stat_hp))
        .unwrap();
    hr.register(e_add_stat, builtin::add_actor_stat(hero, stat_hp))
        .unwrap();
    hr.register(e_outfit, builtin::set_outfit(hero)).unwrap();
    hr.register(e_pose, builtin::set_pose(hero)).unwrap();
    hr.register(e_actor_loc, builtin::set_actor_location(hero))
        .unwrap();
    hr.register(e_quest, builtin::advance_quest(quest_q))
        .unwrap();
    hr.register(e_travel, builtin::travel()).unwrap();
    hr.register(e_restock, builtin::restock_shop()).unwrap();
    hr.register(e_loot, builtin::roll_loot()).unwrap();
    hr.register(
        e_grant,
        builtin::grant_bundle(vec![Grant::Currency {
            currency: cur_g,
            amount: 7,
        }]),
    )
    .unwrap();
    hr.register(e_clock, builtin::advance_clock()).unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .actors(actors)
        .world(world)
        .sim(sim)
        .host_registry(hr)
        .build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 42).unwrap();
    let out = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out.frame.as_ref().unwrap().kind, FrameKind::Say);

    // 0 + 50 - 10 + 5 (loot) + 7 (grant) = 52
    assert_eq!(eng.sim().balance(eng.state(), cur_g).unwrap(), 52);
    // 0 + 2 - 1 = 1
    assert_eq!(eng.sim().count(eng.state(), item_x).unwrap(), 1);
    // 80 + 10 = 90
    assert_eq!(
        eng.actors().get_stat(eng.state(), hero, stat_hp).unwrap(),
        90
    );
    assert_eq!(
        eng.actors().get_outfit(eng.state(), hero).unwrap(),
        outfit_b
    );
    assert_eq!(eng.actors().get_pose(eng.state(), hero).unwrap(), pose_b);
    assert_eq!(
        eng.actors().get_location(eng.state(), hero).unwrap(),
        Some(loc_b)
    );
    assert_eq!(eng.world().quest_stage(eng.state(), quest_q).unwrap(), st1);
    assert_eq!(eng.world().current_location(eng.state()).unwrap(), loc_b);
    // 15 (travel) + 10 (advance_clock) = 25 minutes
    assert_eq!(eng.state().clock().total_minutes(), 25);

    // Verify ArgKind mismatch returns HostArgTypeMismatch and rolls back atomically.
    let mut i2 = Interner::new();
    let eff_int = i2.intern("eff.int");
    let ex_bool = Expr::parse("true", &mut i2).unwrap();
    let p2 = ProgramBuilder::new(i2.intern("p2"))
        .node(
            i2.intern("n1"),
            Instruction::Host {
                effect: eff_int,
                args: std::collections::BTreeMap::from([(
                    vn_core::Id::from_raw(1).unwrap(),
                    ex_bool,
                )]),
            },
        )
        .node(
            i2.intern("n2"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i2.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let mut hr2 = HostRegistry::new();
    hr2.register_fn(eff_int, ArgKind::Int, |_, _, _| Ok(vec![]))
        .unwrap();
    let mut eng2 = Engine::new(
        ContentBundle::builder(p2, i2).host_registry(hr2).build(),
        EngineConfig::default(),
        1,
    )
    .unwrap();
    let h = eng2.state_hash();
    let err = eng2.step(EngineCommand::Continue).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::HostArgTypeMismatch {
            expected: ArgKind::Int,
            found: Some("Bool"),
            ..
        }
    ));
    assert_eq!(eng2.state_hash(), h);
}

// ===========================================================================
// P0 regression tests
// ===========================================================================

#[test]
fn p0_3_runtime_menu_choice_honors_rendered_snapshot_after_management_command() {
    let mut i = Interner::new();
    let prog_id = i.intern("p.menu_snap");
    let cur_gold = i.intern("cur.gold");
    let v_gold = i.intern("v_gold");
    let item_tea = i.intern("item.tea");
    let v_tea = i.intern("v.tea");
    let shop_cafe = i.intern("shop.cafe");
    let picked = i.intern("picked");

    let name_gold = i.intern("name.gold");
    let name_tea = i.intern("name.tea");
    let name_shop = i.intern("name.shop");
    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: cur_gold,
            name_key: name_gold,
            balance_var: v_gold,
            default_balance: 100,
            max_balance: 1000,
        })
        .with_item(ItemDef {
            id: item_tea,
            name_key: name_tea,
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
            name_key: name_shop,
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

    let cond_rich = Expr::parse("v_gold >= 100", &mut i).unwrap();
    let set_one = Expr::parse("1", &mut i).unwrap();
    let set_two = Expr::parse("2", &mut i).unwrap();

    let prog = ProgramBuilder::new(prog_id)
        .node(
            i.intern("n_menu"),
            Instruction::Menu {
                text: Some(i.intern("txt.menu")),
                options: vec![
                    MenuOption {
                        label: i.intern("opt.vip"),
                        condition: Some(cond_rich),
                        effects: vec![Effect::Set {
                            name: picked,
                            expr: set_one,
                        }],
                        target: None,
                    },
                    MenuOption {
                        label: i.intern("opt.regular"),
                        condition: None,
                        effects: vec![Effect::Set {
                            name: picked,
                            expr: set_two,
                        }],
                        target: None,
                    },
                ],
            },
        )
        .node(i.intern("n_end"), Instruction::End)
        .build()
        .unwrap();

    let bundle = ContentBundle::builder(prog, i).sim(sim).build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 1).unwrap();

    // Render menu while v.gold == 100 -> both options visible ([0: opt.vip, 1: opt.regular]).
    let menu = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(menu.frame.as_ref().unwrap().options.len(), 2);

    // Spend 60 gold via management command -> v.gold is now 40 (< 100).
    // Phase 5 refreshes stale resting menus after management steps so opt.vip is no longer offered.
    let after_buy = eng
        .step(EngineCommand::Buy {
            shop: shop_cafe,
            item: item_tea,
            qty: 1,
        })
        .unwrap();
    assert_eq!(eng.sim().balance(eng.state(), cur_gold).unwrap(), 40);
    assert_eq!(after_buy.frame.as_ref().unwrap().options.len(), 1);

    // Choose refreshed index 0 -> executes opt.regular (picked = 2).
    let out = eng.step(EngineCommand::Choose(0)).unwrap();
    assert_eq!(out.frame.as_ref().unwrap().kind, FrameKind::End);
    assert_eq!(eng.state().get_int(picked), Ok(2));
}

#[test]
fn p0_6_story_only_management_step_after_undo_clears_redo_and_preserves_change() {
    let make_engine = |policy: CheckpointPolicy| {
        let mut i = Interner::new();
        let prog_id = i.intern("p.story_only_redo");
        let cur_gold = i.intern("cur.gold");
        let v_gold = i.intern("v_gold");

        let name_gold = i.intern("name.gold");
        let sim = SimCatalog::builder()
            .with_currency(CurrencyDef {
                id: cur_gold,
                name_key: name_gold,
                balance_var: v_gold,
                default_balance: 100,
                max_balance: 1000,
            })
            .build()
            .unwrap();

        let prog = ProgramBuilder::new(prog_id)
            .node(
                i.intern("n1"),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("t1"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(
                i.intern("n2"),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("t2"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(i.intern("n3"), Instruction::End)
            .build()
            .unwrap();

        let cfg = EngineConfig {
            checkpoint_policy: policy,
            ..EngineConfig::default()
        };
        let bundle = ContentBundle::builder(prog, i).sim(sim).build();
        let eng = Engine::new(bundle, cfg, 7).unwrap();
        (eng, cur_gold)
    };

    // StoryOnly: story step -> Undo -> management command -> redo cleared, management change preserved.
    let (mut eng, cur_gold) = make_engine(CheckpointPolicy::StoryOnly);
    eng.step(EngineCommand::Continue).unwrap();
    eng.step(EngineCommand::Continue).unwrap();
    eng.step(EngineCommand::Undo).unwrap();
    assert!(eng.can_redo());

    eng.step(EngineCommand::Grant {
        grants: vec![Grant::Currency {
            currency: cur_gold,
            amount: 50,
        }],
    })
    .unwrap();
    assert_eq!(eng.sim().balance(eng.state(), cur_gold).unwrap(), 150);
    assert!(!eng.can_redo());
    assert!(matches!(
        eng.step(EngineCommand::Redo).unwrap_err(),
        RuntimeError::NothingToRedo
    ));
    assert_eq!(eng.sim().balance(eng.state(), cur_gold).unwrap(), 150);

    // AllMutatingSteps behavior unchanged: management step records checkpoint and Undo/Redo work.
    let (mut eng_all, cur_gold_all) = make_engine(CheckpointPolicy::AllMutatingSteps);
    eng_all.step(EngineCommand::Continue).unwrap();
    eng_all
        .step(EngineCommand::Grant {
            grants: vec![Grant::Currency {
                currency: cur_gold_all,
                amount: 25,
            }],
        })
        .unwrap();
    assert_eq!(
        eng_all
            .sim()
            .balance(eng_all.state(), cur_gold_all)
            .unwrap(),
        125
    );
    eng_all.step(EngineCommand::Undo).unwrap();
    assert_eq!(
        eng_all
            .sim()
            .balance(eng_all.state(), cur_gold_all)
            .unwrap(),
        100
    );
    assert!(eng_all.can_redo());
    eng_all.step(EngineCommand::Redo).unwrap();
    assert_eq!(
        eng_all
            .sim()
            .balance(eng_all.state(), cur_gold_all)
            .unwrap(),
        125
    );
}

struct PanickingHostHandler {
    var_to_dirty: Id,
}

impl HostHandler for PanickingHostHandler {
    fn arg_kind(&self) -> ArgKind {
        ArgKind::None
    }

    fn execute(
        &self,
        ctx: &mut HostContext<'_>,
        _effect: Id,
        _arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        let _ = ctx.state_mut().set(self.var_to_dirty, Value::Int(999));
        panic!("host handler boom");
    }
}

#[test]
fn p0_8_panicking_host_handler_returns_typed_error_and_restores_state() {
    let mut i = Interner::new();
    let prog_id = i.intern("p.host_panic");
    let eff_boom = i.intern("eff.boom");
    let dirty_var = i.intern("dirty");
    let lbl_safe = i.intern("lbl.safe");
    let n_menu = i.intern("n_menu");
    let n_boom = i.intern("n_boom");
    let n_safe = i.intern("n_safe");

    let prog = ProgramBuilder::new(prog_id)
        .label(lbl_safe, n_safe)
        .node(
            n_menu,
            Instruction::Menu {
                text: Some(i.intern("txt.menu")),
                options: vec![
                    MenuOption {
                        label: i.intern("opt.boom"),
                        condition: None,
                        effects: Vec::new(),
                        target: None,
                    },
                    MenuOption {
                        label: i.intern("opt.safe"),
                        condition: None,
                        effects: Vec::new(),
                        target: Some(lbl_safe),
                    },
                ],
            },
        )
        .node(
            n_boom,
            Instruction::Host {
                effect: eff_boom,
                args: std::collections::BTreeMap::new(),
            },
        )
        .node(
            n_safe,
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("txt.safe"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(i.intern("n_end"), Instruction::End)
        .build()
        .unwrap();

    let mut host = HostRegistry::new();
    host.register(
        eff_boom,
        PanickingHostHandler {
            var_to_dirty: dirty_var,
        },
    )
    .unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .host_registry(host)
        .external_vars(vec![dirty_var])
        .build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 42).unwrap();

    let menu = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(menu.frame.as_ref().unwrap().node, Some(n_menu));
    let pre_hash = eng.state_hash();
    let pre_frame = eng.current_frame().cloned();
    let pre_undo_len = eng.undo_len();

    // Choosing option 0 triggers the panicking host handler.
    let err = eng.step(EngineCommand::Choose(0)).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::HostHandlerPanicked {
            phase: StepPhase::HostDispatch,
            effect,
            ref message,
        } if effect == eff_boom && message.contains("host handler boom")
    ));

    // State, frame, mode, and rollback are bit-identical to before the panicking step.
    assert_eq!(eng.state_hash(), pre_hash);
    assert_eq!(eng.state().get(dirty_var), None);
    assert_eq!(eng.current_frame().cloned(), pre_frame);
    assert_eq!(eng.mode(), Mode::Story);
    assert_eq!(eng.undo_len(), pre_undo_len);

    // Next normal step succeeds cleanly.
    let safe_out = eng.step(EngineCommand::Choose(1)).unwrap();
    assert_eq!(safe_out.frame.as_ref().unwrap().node, Some(n_safe));
}
