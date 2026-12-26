//! Acceptance, determinism, hostile-input, and rollback integration tests for `vn-world`.

use std::error::Error as StdError;

use vn_core::{Clock, Error as CoreError, Expr, Id, Interner, Value, MINUTES_PER_DAY};
use vn_state::{GameState, Rollback};
use vn_world::{
    advance_day, advance_to_time, day_index, minute_of_day, weekday, CatalogError, ChangeOutcome,
    ClueDef, DayMask, EvaluatedExit, ExitDef, FiredTrigger, LocationDef, QuestDef, QuestStage,
    ScheduleEntry, TravelOutcome, TriggerDef, VarOwner, WorldCatalog, WorldError, WorldField,
    WorldLimitKind, MAX_CLUES, MAX_EXITS_PER_LOCATION, MAX_LOCATIONS, MAX_QUESTS,
    MAX_SCHEDULE_ENTRIES, MAX_STAGES_PER_QUEST, MAX_TAGS_PER_CLUE, MAX_TRIGGERS,
};

fn id(raw: u32) -> Id {
    Id::from_raw(raw).unwrap()
}

fn parse_expr(src: &str, interner: &mut Interner) -> Expr {
    Expr::parse(src, interner).unwrap()
}

fn loc(loc_id: u32, exits: Vec<ExitDef>) -> LocationDef {
    LocationDef {
        id: id(loc_id),
        name_key: id(10_000 + loc_id),
        background_asset: Some(id(20_000 + loc_id)),
        exits,
    }
}

fn stage(stage_id: u32, next: &[u32]) -> QuestStage {
    QuestStage {
        id: id(stage_id),
        title_key: id(30_000 + stage_id),
        objective_key: Some(id(40_000 + stage_id)),
        next: next.iter().map(|&n| id(n)).collect(),
    }
}

/// Builds a rich, valid world fixture with locations, exits, schedules, a branching quest,
/// and once/cooldown/repeatable triggers.
fn sample_world(interner: &mut Interner) -> (WorldCatalog, Id, Id, Id, Id, Id, Id) {
    let has_key = interner.intern("has_key");
    let flag_ready = interner.intern("flag_ready");
    let loc_var = interner.intern("world.location");
    let quest_var = interner.intern("quest.main.stage");
    let once_var = interner.intern("trig.once.fired");
    let cd_var = interner.intern("trig.cd.last_fired");

    let key_cond = parse_expr("has_key == true", interner);
    let ready_cond = parse_expr("flag_ready == true", interner);

    let catalog = WorldCatalog::builder()
        .location_var(loc_var)
        .default_location(id(1))
        .with_location(loc(
            1,
            vec![
                ExitDef {
                    to: id(2),
                    minutes: 15,
                    condition: None,
                },
                ExitDef {
                    to: id(3),
                    minutes: 30,
                    condition: Some(key_cond),
                },
            ],
        ))
        .with_location(loc(
            2,
            vec![ExitDef {
                to: id(1),
                minutes: 15,
                condition: None,
            }],
        ))
        .with_location(loc(
            3,
            vec![ExitDef {
                to: id(1),
                minutes: 25,
                condition: None,
            }],
        ))
        .with_schedule(ScheduleEntry {
            actor: id(100),
            location: id(2),
            start_minute: 540, // 09:00
            end_minute: 1020,  // 17:00
            days: DayMask::DAY_0 | DayMask::DAY_1,
        })
        .with_schedule(ScheduleEntry {
            actor: id(101),
            location: id(3),
            start_minute: 1320, // 22:00
            end_minute: 120,    // 02:00 next day
            days: DayMask::DAY_4,
        })
        .with_quest(QuestDef {
            id: id(50),
            title_key: id(50_000),
            stage_var: quest_var,
            entry_stage: id(1),
            stages: vec![
                stage(1, &[2, 3]),
                stage(2, &[4]),
                stage(3, &[1, 5]), // cycle back to 1 or fail ending 5
                stage(4, &[]),     // terminal good ending
                stage(5, &[]),     // terminal fail ending
            ],
        })
        .with_trigger(TriggerDef {
            id: id(10),
            condition: ready_cond.clone(),
            once: true,
            fired_var: Some(once_var),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(9001),
        })
        .with_trigger(TriggerDef {
            id: id(20),
            condition: ready_cond,
            once: false,
            fired_var: None,
            cooldown_minutes: 60,
            last_fired_var: Some(cd_var),
            command: id(9002),
        })
        .build()
        .unwrap();

    (
        catalog, has_key, flag_ready, loc_var, quest_var, once_var, cd_var,
    )
}

// ---------------------------------------------------------------------------
// 1. Catalog Validation Battery
// ---------------------------------------------------------------------------

#[test]
fn empty_catalog_is_valid_degenerate() {
    let empty_a = WorldCatalog::empty();
    let empty_b = WorldCatalog::builder().build().unwrap();
    assert_eq!(empty_a, empty_b);
    assert_eq!(empty_a.content_hash(), empty_b.content_hash());
    assert_eq!(empty_a.location_count(), 0);
    assert_eq!(empty_a.quest_count(), 0);
    assert_eq!(empty_a.trigger_count(), 0);
    assert!(empty_a.owned_vars().is_empty());
    assert!(empty_a.referenced_vars().is_empty());

    let mut state = GameState::new(1);
    let init = empty_a.initialize(&mut state).unwrap();
    assert_eq!(init.variables_written, 0);
    assert!(empty_a.validate_state(&state).is_valid());
    assert_eq!(
        empty_a.current_location(&state),
        Err(WorldError::LocationsNotConfigured)
    );
    assert_eq!(
        empty_a.set_location(&mut state, id(1)),
        Err(WorldError::LocationsNotConfigured)
    );
    assert_eq!(
        empty_a.travel(&mut state, id(1)),
        Err(WorldError::LocationsNotConfigured)
    );
    assert_eq!(empty_a.evaluate_triggers(&mut state).unwrap(), vec![]);
}

#[test]
fn catalog_rejects_location_var_and_default_location_mismatches() {
    assert_eq!(
        WorldCatalog::builder()
            .with_location(loc(1, vec![]))
            .build(),
        Err(CatalogError::MissingLocationVar)
    );
    assert_eq!(
        WorldCatalog::builder().location_var(id(10)).build(),
        Err(CatalogError::MissingDefaultLocation)
    );
    assert_eq!(
        WorldCatalog::builder().default_location(id(1)).build(),
        Err(CatalogError::DefaultLocationWithoutVar {
            default_location: id(1)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(99))
            .with_location(loc(1, vec![]))
            .build(),
        Err(CatalogError::UnknownDefaultLocation {
            default_location: id(99)
        })
    );
}

#[test]
fn catalog_rejects_invalid_ids_and_duplicates_and_dangling_refs() {
    let mut interner = Interner::new();
    let cond = parse_expr("true", &mut interner);

    // Invalid IDs
    assert!(matches!(
        WorldCatalog::builder()
            .location_var(Id::INVALID)
            .default_location(id(1))
            .build(),
        Err(CatalogError::InvalidId {
            field: "world.location_var",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(Id::INVALID)
            .build(),
        Err(CatalogError::InvalidId {
            field: "world.default_location",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(LocationDef {
                id: Id::INVALID,
                name_key: id(2),
                background_asset: None,
                exits: vec![],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "location.id",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(LocationDef {
                id: id(1),
                name_key: id(2),
                background_asset: Some(Id::INVALID),
                exits: vec![],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "location.background_asset",
            ..
        })
    ));

    // Duplicate location, self-exit, duplicate exit, dangling exit
    assert_eq!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(loc(1, vec![]))
            .with_location(loc(1, vec![]))
            .build(),
        Err(CatalogError::DuplicateLocationId { location: id(1) })
    );
    assert_eq!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(loc(
                1,
                vec![ExitDef {
                    to: id(1),
                    minutes: 5,
                    condition: None,
                }]
            ))
            .build(),
        Err(CatalogError::SelfExit { location: id(1) })
    );
    assert_eq!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(loc(
                1,
                vec![
                    ExitDef {
                        to: id(2),
                        minutes: 5,
                        condition: None,
                    },
                    ExitDef {
                        to: id(2),
                        minutes: 10,
                        condition: None,
                    },
                ]
            ))
            .with_location(loc(2, vec![]))
            .build(),
        Err(CatalogError::DuplicateExit {
            from: id(1),
            to: id(2)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(loc(
                1,
                vec![ExitDef {
                    to: id(99),
                    minutes: 5,
                    condition: None,
                }]
            ))
            .build(),
        Err(CatalogError::UnknownExitTarget {
            from: id(1),
            to: id(99)
        })
    );

    // Quest errors: duplicate quest, duplicate stage, missing entry, self-edge, duplicate edge, dangling successor
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(1),
                stages: vec![stage(1, &[])],
            })
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(3),
                stage_var: id(11),
                entry_stage: id(1),
                stages: vec![stage(1, &[])],
            })
            .build(),
        Err(CatalogError::DuplicateQuestId { quest: id(1) })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(1),
                stages: vec![stage(1, &[]), stage(1, &[])],
            })
            .build(),
        Err(CatalogError::DuplicateQuestStageId {
            quest: id(1),
            stage: id(1)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(9),
                stages: vec![stage(1, &[])],
            })
            .build(),
        Err(CatalogError::UnknownQuestEntryStage {
            quest: id(1),
            entry_stage: id(9)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(1),
                stages: vec![stage(1, &[1])],
            })
            .build(),
        Err(CatalogError::QuestSelfTransition {
            quest: id(1),
            stage: id(1)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(1),
                stages: vec![stage(1, &[2, 2]), stage(2, &[])],
            })
            .build(),
        Err(CatalogError::DuplicateQuestEdge {
            quest: id(1),
            from_stage: id(1),
            to_stage: id(2)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(1),
                title_key: id(2),
                stage_var: id(10),
                entry_stage: id(1),
                stages: vec![stage(1, &[99])],
            })
            .build(),
        Err(CatalogError::UnknownQuestSuccessor {
            quest: id(1),
            from_stage: id(1),
            to_stage: id(99)
        })
    );

    // Trigger errors
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond.clone(),
                once: true,
                fired_var: None,
                cooldown_minutes: 0,
                last_fired_var: None,
                command: id(5),
            })
            .build(),
        Err(CatalogError::OnceTriggerMissingFiredVar { trigger: id(1) })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond.clone(),
                once: false,
                fired_var: Some(id(99)),
                cooldown_minutes: 0,
                last_fired_var: None,
                command: id(5),
            })
            .build(),
        Err(CatalogError::NonOnceTriggerWithFiredVar {
            trigger: id(1),
            fired_var: id(99)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond.clone(),
                once: false,
                fired_var: None,
                cooldown_minutes: 30,
                last_fired_var: None,
                command: id(5),
            })
            .build(),
        Err(CatalogError::CooldownTriggerMissingLastFiredVar {
            trigger: id(1),
            cooldown_minutes: 30
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond.clone(),
                once: false,
                fired_var: None,
                cooldown_minutes: 0,
                last_fired_var: Some(id(88)),
                command: id(5),
            })
            .build(),
        Err(CatalogError::ZeroCooldownTriggerWithLastFiredVar {
            trigger: id(1),
            last_fired_var: id(88)
        })
    );
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond,
                once: true,
                fired_var: Some(id(87)),
                cooldown_minutes: 10,
                last_fired_var: Some(id(88)),
                command: id(5),
            })
            .build(),
        Err(CatalogError::ConflictingTriggerMode {
            trigger: id(1),
            cooldown_minutes: 10
        })
    );
}

#[test]
fn catalog_rejects_variable_id_collisions_but_allows_expr_reads_of_owned_vars() {
    let mut interner = Interner::new();
    let shared_var = interner.intern("shared");
    let cond_reads_owned = parse_expr("shared == 1", &mut interner);

    // Collision: location_var == quest.stage_var
    assert_eq!(
        WorldCatalog::builder()
            .location_var(shared_var)
            .default_location(id(1))
            .with_location(loc(1, vec![]))
            .with_quest(QuestDef {
                id: id(5),
                title_key: id(50),
                stage_var: shared_var,
                entry_stage: id(1),
                stages: vec![stage(1, &[])],
            })
            .build(),
        Err(CatalogError::DuplicateVariableId {
            var: shared_var,
            first_owner: VarOwner::PlayerLocation,
            second_owner: VarOwner::QuestStage { quest: id(5) },
        })
    );

    // Collision: trigger.fired_var == trigger.last_fired_var across two triggers
    assert_eq!(
        WorldCatalog::builder()
            .with_trigger(TriggerDef {
                id: id(1),
                condition: cond_reads_owned.clone(),
                once: true,
                fired_var: Some(shared_var),
                cooldown_minutes: 0,
                last_fired_var: None,
                command: id(90),
            })
            .with_trigger(TriggerDef {
                id: id(2),
                condition: cond_reads_owned.clone(),
                once: false,
                fired_var: None,
                cooldown_minutes: 10,
                last_fired_var: Some(shared_var),
                command: id(91),
            })
            .build(),
        Err(CatalogError::DuplicateVariableId {
            var: shared_var,
            first_owner: VarOwner::TriggerFired { trigger: id(1) },
            second_owner: VarOwner::TriggerLastFired { trigger: id(2) },
        })
    );

    // Allowed: trigger condition reads world's location_var
    let cat = WorldCatalog::builder()
        .location_var(shared_var)
        .default_location(id(1))
        .with_location(loc(1, vec![]))
        .with_trigger(TriggerDef {
            id: id(1),
            condition: cond_reads_owned,
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(90),
        })
        .build()
        .unwrap();
    assert_eq!(cat.owned_vars(), &[shared_var]);
    assert_eq!(cat.condition_vars(), &[shared_var]);
    assert_eq!(cat.referenced_vars(), &[shared_var]);
}

#[test]
fn catalog_rejects_schedule_bounds_empty_days_unknown_loc_and_overlaps() {
    let base = || {
        WorldCatalog::builder()
            .location_var(id(10))
            .default_location(id(1))
            .with_location(loc(1, vec![]))
            .with_location(loc(2, vec![]))
    };

    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(99),
                start_minute: 0,
                end_minute: 60,
                days: DayMask::DAY_0,
            })
            .build(),
        Err(CatalogError::UnknownScheduleLocation {
            actor: id(100),
            location: id(99)
        })
    );

    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(1),
                start_minute: 1440,
                end_minute: 60,
                days: DayMask::DAY_0,
            })
            .build(),
        Err(CatalogError::InvalidScheduleMinute {
            actor: id(100),
            field: "start_minute",
            minute: 1440
        })
    );

    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(1),
                start_minute: 0,
                end_minute: 1440,
                days: DayMask::DAY_0,
            })
            .build(),
        Err(CatalogError::InvalidScheduleMinute {
            actor: id(100),
            field: "end_minute",
            minute: 1440
        })
    );

    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(1),
                start_minute: 0,
                end_minute: 60,
                days: DayMask::EMPTY,
            })
            .build(),
        Err(CatalogError::EmptyScheduleDays { actor: id(100) })
    );

    // Same-day overlap
    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(1),
                start_minute: 540,
                end_minute: 720,
                days: DayMask::DAY_0,
            })
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(2),
                start_minute: 719,
                end_minute: 900,
                days: DayMask::DAY_0,
            })
            .build(),
        Err(CatalogError::ScheduleOverlap {
            actor: id(100),
            weekday: 0,
            minute: 719
        })
    );

    // Midnight-wrap tail colliding with next day's morning entry
    assert_eq!(
        base()
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(1),
                start_minute: 1320, // 22:00 day 4
                end_minute: 120,    // 02:00 day 5
                days: DayMask::DAY_4,
            })
            .with_schedule(ScheduleEntry {
                actor: id(100),
                location: id(2),
                start_minute: 60, // 01:00 day 5
                end_minute: 300,
                days: DayMask::DAY_5,
            })
            .build(),
        Err(CatalogError::ScheduleOverlap {
            actor: id(100),
            weekday: 5,
            minute: 60
        })
    );

    // Adjacent windows (including after midnight wrap) are ALLOWED
    let ok = base()
        .with_schedule(ScheduleEntry {
            actor: id(100),
            location: id(1),
            start_minute: 1320, // 22:00 day 4 -> 02:00 day 5
            end_minute: 120,
            days: DayMask::DAY_4,
        })
        .with_schedule(ScheduleEntry {
            actor: id(100),
            location: id(2),
            start_minute: 120, // 02:00 day 5 -> 08:00 day 5
            end_minute: 480,
            days: DayMask::DAY_5,
        })
        .build();
    assert!(ok.is_ok());
}

#[test]
fn catalog_enforces_all_capacity_caps() {
    let mut interner = Interner::new();
    let cond = parse_expr("true", &mut interner);

    // MAX_LOCATIONS + 1
    let mut b = WorldCatalog::builder()
        .location_var(id(1))
        .default_location(id(1));
    for i in 1..=(MAX_LOCATIONS as u32 + 1) {
        b = b.with_location(loc(i, vec![]));
    }
    assert_eq!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::Locations,
            owner: None,
            limit: MAX_LOCATIONS,
            actual: MAX_LOCATIONS + 1,
        })
    );

    // MAX_EXITS_PER_LOCATION + 1
    let exits: Vec<ExitDef> = (2..=(MAX_EXITS_PER_LOCATION as u32 + 2))
        .map(|to| ExitDef {
            to: id(to),
            minutes: 1,
            condition: None,
        })
        .collect();
    let mut b = WorldCatalog::builder()
        .location_var(id(1))
        .default_location(id(1))
        .with_location(loc(1, exits));
    for to in 2..=(MAX_EXITS_PER_LOCATION as u32 + 2) {
        b = b.with_location(loc(to, vec![]));
    }
    assert_eq!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::ExitsPerLocation,
            owner: Some(id(1)),
            limit: MAX_EXITS_PER_LOCATION,
            actual: MAX_EXITS_PER_LOCATION + 1,
        })
    );

    // MAX_SCHEDULE_ENTRIES + 1
    let mut b = WorldCatalog::builder()
        .location_var(id(1))
        .default_location(id(1))
        .with_location(loc(1, vec![]));
    for i in 1..=(MAX_SCHEDULE_ENTRIES as u32 + 1) {
        b = b.with_schedule(ScheduleEntry {
            actor: id(i),
            location: id(1),
            start_minute: 0,
            end_minute: 60,
            days: DayMask::DAY_0,
        });
    }
    assert_eq!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::ScheduleEntries,
            owner: None,
            limit: MAX_SCHEDULE_ENTRIES,
            actual: MAX_SCHEDULE_ENTRIES + 1,
        })
    );

    // MAX_QUESTS + 1
    let mut b = WorldCatalog::builder();
    for i in 1..=(MAX_QUESTS as u32 + 1) {
        b = b.with_quest(QuestDef {
            id: id(i),
            title_key: id(i),
            stage_var: id(10_000 + i),
            entry_stage: id(1),
            stages: vec![stage(1, &[])],
        });
    }
    assert_eq!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::Quests,
            owner: None,
            limit: MAX_QUESTS,
            actual: MAX_QUESTS + 1,
        })
    );

    // MAX_STAGES_PER_QUEST + 1
    let stages: Vec<QuestStage> = (1..=(MAX_STAGES_PER_QUEST as u32 + 1))
        .map(|s| stage(s, &[]))
        .collect();
    assert_eq!(
        WorldCatalog::builder()
            .with_quest(QuestDef {
                id: id(7),
                title_key: id(1),
                stage_var: id(100),
                entry_stage: id(1),
                stages,
            })
            .build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::StagesPerQuest,
            owner: Some(id(7)),
            limit: MAX_STAGES_PER_QUEST,
            actual: MAX_STAGES_PER_QUEST + 1,
        })
    );

    // MAX_TRIGGERS + 1
    let mut b = WorldCatalog::builder();
    for i in 1..=(MAX_TRIGGERS as u32 + 1) {
        b = b.with_trigger(TriggerDef {
            id: id(i),
            condition: cond.clone(),
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(i),
        });
    }
    assert_eq!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::Triggers,
            owner: None,
            limit: MAX_TRIGGERS,
            actual: MAX_TRIGGERS + 1,
        })
    );
}

#[test]
fn unreachable_quest_stages_allowed_at_build_and_reported_deterministically() {
    let cat = WorldCatalog::builder()
        .with_quest(QuestDef {
            id: id(1),
            title_key: id(10),
            stage_var: id(100),
            entry_stage: id(1),
            stages: vec![
                stage(1, &[2]),
                stage(2, &[]),
                stage(9, &[]), // reserve/debug stage
                stage(5, &[9]),
            ],
        })
        .build()
        .unwrap();
    assert_eq!(
        cat.unreachable_quest_stages(),
        vec![(id(1), id(5)), (id(1), id(9))]
    );
}

// ---------------------------------------------------------------------------
// 2. Initialize Idempotence, Non-Overwrite, and Atomicity
// ---------------------------------------------------------------------------

#[test]
fn initialize_is_idempotent_non_overwriting_and_atomic() {
    let mut interner = Interner::new();
    let (world, _, _, loc_var, quest_var, once_var, cd_var) = sample_world(&mut interner);
    let mut state = GameState::new(42);

    // Fresh init writes 4 vars (location, quest stage, once fired_var, cd last_fired_var).
    let first = world.initialize(&mut state).unwrap();
    assert_eq!(first.variables_written, 4);
    assert_eq!(world.current_location(&state).unwrap(), id(1));
    assert_eq!(world.quest_stage(&state, id(50)).unwrap(), id(1));
    assert!(!state.get_bool(once_var).unwrap());
    assert_eq!(state.get(cd_var), Some(&Value::Null));
    assert!(world.validate_state(&state).is_valid());

    // Idempotent second call writes 0 and preserves state hash.
    let hash_before = state.state_hash();
    let second = world.initialize(&mut state).unwrap();
    assert_eq!(second.variables_written, 0);
    assert_eq!(state.state_hash(), hash_before);

    // Non-overwrite: pre-populate location=2 and quest=2, leave trigger vars missing.
    let mut partial = GameState::new(7);
    partial.set(loc_var, Value::Id(id(2))).unwrap();
    partial.set(quest_var, Value::Id(id(2))).unwrap();
    let filled = world.initialize(&mut partial).unwrap();
    assert_eq!(filled.variables_written, 2);
    assert_eq!(world.current_location(&partial).unwrap(), id(2));
    assert_eq!(world.quest_stage(&partial, id(50)).unwrap(), id(2));

    // Atomicity: corrupt trigger var prevents writing missing location/quest vars.
    let mut corrupt = GameState::new(9);
    corrupt.set(once_var, Value::Str("bad".into())).unwrap();
    let hash_corrupt = corrupt.state_hash();
    let err = world.initialize(&mut corrupt).unwrap_err();
    assert!(matches!(
        err,
        WorldError::StateError {
            field: WorldField::TriggerFired(t),
            ..
        } if t == id(10)
    ));
    assert_eq!(corrupt.state_hash(), hash_corrupt);
    assert!(!corrupt.contains(loc_var));
    assert!(!corrupt.contains(quest_var));
}

// ---------------------------------------------------------------------------
// 3. Travel, Exits, and Teleport
// ---------------------------------------------------------------------------

#[test]
fn travel_exits_and_teleport_with_atomicity_on_all_failures() {
    let mut interner = Interner::new();
    let (world, has_key, _, _, _, _, _) = sample_world(&mut interner);
    let mut state = GameState::new(1);
    world.initialize(&mut state).unwrap();

    // Missing `has_key` causes ExitConditionError in exits_from and travel (never silently locked!).
    let err = world.exits_from(&state, id(1)).unwrap_err();
    assert!(matches!(
        err,
        WorldError::ExitConditionError {
            from,
            to,
            source: CoreError::UnknownVariable { .. }
        } if from == id(1) && to == id(3)
    ));
    assert!(err.source().is_some());

    let hash_before = state.state_hash();
    assert!(matches!(
        world.travel(&mut state, id(3)),
        Err(WorldError::ExitConditionError { .. })
    ));
    assert_eq!(state.state_hash(), hash_before);

    // Set has_key = false -> exit 3 is locked, exit 2 is unlocked.
    state.set(has_key, Value::Bool(false)).unwrap();
    assert_eq!(
        world.exits_from(&state, id(1)).unwrap(),
        vec![
            EvaluatedExit {
                to: id(2),
                minutes: 15,
                unlocked: true
            },
            EvaluatedExit {
                to: id(3),
                minutes: 30,
                unlocked: false
            },
        ]
    );

    let hash_locked = state.state_hash();
    assert_eq!(
        world.travel(&mut state, id(3)),
        Err(WorldError::ExitLocked {
            from: id(1),
            to: id(3)
        })
    );
    assert_eq!(state.state_hash(), hash_locked);

    // Travel to unlocked location 2 succeeds and advances clock by 15m.
    let outcome = world.travel(&mut state, id(2)).unwrap();
    assert_eq!(
        outcome,
        TravelOutcome {
            from: id(1),
            to: id(2),
            minutes_spent: 15,
            arrived_at_minute: 15,
        }
    );
    assert_eq!(world.current_location(&state).unwrap(), id(2));
    assert_eq!(state.clock().total_minutes(), 15);

    // Missing direct exit 2 -> 3 leaves state unchanged.
    let hash_at_2 = state.state_hash();
    assert_eq!(
        world.travel(&mut state, id(3)),
        Err(WorldError::NoExit {
            from: id(2),
            to: id(3)
        })
    );
    assert_eq!(state.state_hash(), hash_at_2);

    // Teleport back to 1 does not advance clock.
    let tp = world.set_location(&mut state, id(1)).unwrap();
    assert_eq!(
        tp,
        ChangeOutcome {
            previous: id(2),
            current: id(1)
        }
    );
    assert_eq!(state.clock().total_minutes(), 15);

    // Clock overflow during travel leaves both clock and location unchanged.
    *state.clock_mut() = Clock::from_total_minutes(u64::MAX - 5);
    let hash_overflow = state.state_hash();
    assert_eq!(
        world.travel(&mut state, id(2)),
        Err(WorldError::ClockOverflow {
            current_minute: u64::MAX - 5,
            add_minutes: 15
        })
    );
    assert_eq!(state.state_hash(), hash_overflow);
    assert_eq!(world.current_location(&state).unwrap(), id(1));
}

// ---------------------------------------------------------------------------
// 4. Schedules: Wrap-Midnight, Full-Day, Boundaries, Actors-At-Location
// ---------------------------------------------------------------------------

#[test]
fn schedules_wrap_midnight_full_day_boundaries_and_determinism() {
    let world = WorldCatalog::builder()
        .location_var(id(10))
        .default_location(id(1))
        .with_location(loc(1, vec![]))
        .with_location(loc(2, vec![]))
        // Insert actors out of ID order (actor 30 before actor 10 and actor 20).
        .with_schedule(ScheduleEntry {
            actor: id(30),
            location: id(2),
            start_minute: 0,
            end_minute: 0, // full 24h day on weekday 0
            days: DayMask::DAY_0,
        })
        .with_schedule(ScheduleEntry {
            actor: id(10),
            location: id(2),
            start_minute: 540, // 09:00..17:00 on weekday 0
            end_minute: 1020,
            days: DayMask::DAY_0,
        })
        .with_schedule(ScheduleEntry {
            actor: id(20),
            location: id(2),
            start_minute: 1320, // 22:00 weekday 6 -> 02:00 weekday 0
            end_minute: 120,
            days: DayMask::DAY_6,
        })
        .with_schedule(ScheduleEntry {
            actor: id(40),
            location: id(1),
            start_minute: 360, // 24h shift 06:00 weekday 1 -> 06:00 weekday 2
            end_minute: 360,
            days: DayMask::DAY_1,
        })
        .build()
        .unwrap();

    // Day 0 00:30 (weekday 0, minute 30): actor 20 (wrapped from weekday 6) and actor 30 (full day 0).
    let c_d0_0030 = Clock::from_total_minutes(30);
    assert_eq!(day_index(&c_d0_0030), 0);
    assert_eq!(weekday(&c_d0_0030), 0);
    assert_eq!(minute_of_day(&c_d0_0030), 30);
    assert_eq!(world.scheduled_location(id(20), &c_d0_0030), Some(id(2)));
    assert_eq!(world.scheduled_location(id(30), &c_d0_0030), Some(id(2)));
    assert_eq!(world.scheduled_location(id(10), &c_d0_0030), None);
    assert_eq!(
        world.actors_scheduled_at(id(2), &c_d0_0030),
        vec![id(20), id(30)]
    );

    // Day 0 02:00 (minute 120): end_minute is exclusive -> actor 20 leaves.
    let c_d0_0200 = Clock::from_total_minutes(120);
    assert_eq!(world.scheduled_location(id(20), &c_d0_0200), None);
    assert_eq!(world.actors_scheduled_at(id(2), &c_d0_0200), vec![id(30)]);

    // Day 0 09:00 (minute 540): start_minute is inclusive -> actor 10 arrives.
    let c_d0_0900 = Clock::from_total_minutes(540);
    assert_eq!(
        world.actors_scheduled_at(id(2), &c_d0_0900),
        vec![id(10), id(30)]
    );

    // Day 0 17:00 (minute 1020): end_minute is exclusive -> actor 10 leaves.
    let c_d0_1700 = Clock::from_total_minutes(1020);
    assert_eq!(world.scheduled_location(id(10), &c_d0_1700), None);

    // Day 0 23:59 (minute 1439): full-day actor 30 still present; Day 1 00:00 -> gone.
    assert_eq!(
        world.scheduled_location(id(30), &Clock::from_total_minutes(1439)),
        Some(id(2))
    );
    assert_eq!(
        world.scheduled_location(id(30), &Clock::from_total_minutes(1440)),
        None
    );

    // Actor 40: 24h shifted window 06:00 day 1 -> 06:00 day 2.
    assert_eq!(
        world.scheduled_location(id(40), &Clock::from_total_minutes(MINUTES_PER_DAY + 359)),
        None
    );
    assert_eq!(
        world.scheduled_location(id(40), &Clock::from_total_minutes(MINUTES_PER_DAY + 360)),
        Some(id(1))
    );
    assert_eq!(
        world.scheduled_location(
            id(40),
            &Clock::from_total_minutes(2 * MINUTES_PER_DAY + 359)
        ),
        Some(id(1))
    );
    assert_eq!(
        world.scheduled_location(
            id(40),
            &Clock::from_total_minutes(2 * MINUTES_PER_DAY + 360)
        ),
        None
    );

    // Unscheduled / invalid IDs
    assert_eq!(world.scheduled_location(Id::INVALID, &c_d0_0900), None);
    assert!(world
        .actors_scheduled_at(Id::INVALID, &c_d0_0900)
        .is_empty());
    assert!(world.schedule_for(id(999)).is_empty());
}

// ---------------------------------------------------------------------------
// 5. Quest Graph Advancement, Branching, Cycles, Terminal & Illegal Jumps
// ---------------------------------------------------------------------------

#[test]
fn quest_branching_cycles_terminal_and_illegal_jump_rejection() {
    let mut interner = Interner::new();
    let (world, _, _, _, _, _, _) = sample_world(&mut interner);
    let mut state = GameState::new(1);
    world.initialize(&mut state).unwrap();

    assert_eq!(world.quest_stage(&state, id(50)).unwrap(), id(1));
    assert!(!world.quest_is_terminal(&state, id(50)).unwrap());
    assert_eq!(
        world
            .quest_stage_info(&state, id(50))
            .unwrap()
            .objective_key,
        Some(id(40_001))
    );

    // Illegal jump 1 -> 4 rejected, state unchanged.
    let h = state.state_hash();
    assert_eq!(
        world.advance_quest(&mut state, id(50), id(4)),
        Err(WorldError::IllegalQuestTransition {
            quest: id(50),
            current_stage: id(1),
            target_stage: id(4),
        })
    );
    assert_eq!(state.state_hash(), h);

    // Take branch 1 -> 3, cycle 3 -> 1, then branch 1 -> 2 -> 4 (terminal).
    assert_eq!(
        world.advance_quest(&mut state, id(50), id(3)).unwrap(),
        ChangeOutcome {
            previous: id(1),
            current: id(3)
        }
    );
    assert_eq!(
        world.advance_quest(&mut state, id(50), id(1)).unwrap(),
        ChangeOutcome {
            previous: id(3),
            current: id(1)
        }
    );
    world.advance_quest(&mut state, id(50), id(2)).unwrap();
    world.advance_quest(&mut state, id(50), id(4)).unwrap();
    assert!(world.quest_is_terminal(&state, id(50)).unwrap());

    // Advancing from terminal stage rejected.
    let h_term = state.state_hash();
    assert_eq!(
        world.advance_quest(&mut state, id(50), id(1)),
        Err(WorldError::IllegalQuestTransition {
            quest: id(50),
            current_stage: id(4),
            target_stage: id(1),
        })
    );
    assert_eq!(state.state_hash(), h_term);
}

// ---------------------------------------------------------------------------
// 6. Triggers: Once, Cooldown, Order, No-Cascade, Atomic Condition Error
// ---------------------------------------------------------------------------

#[test]
fn triggers_once_cooldown_order_no_cascade_and_atomic_error() {
    let mut interner = Interner::new();
    let flag = interner.intern("flag");
    let once_var = interner.intern("once_v");
    let cd_var = interner.intern("cd_v");
    let missing_var = interner.intern("missing_var");

    let cond_flag = parse_expr("flag == true", &mut interner);
    // Trigger 30 reads `once_v == true` (tests no intra-pass cascade!).
    let cond_after_once = parse_expr("once_v == true", &mut interner);
    let cond_bad = parse_expr("missing_var == 1", &mut interner);

    // Insert triggers out of ID order (30, 10, 20).
    let world = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: id(30),
            condition: cond_after_once,
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(300),
        })
        .with_trigger(TriggerDef {
            id: id(10),
            condition: cond_flag.clone(),
            once: true,
            fired_var: Some(once_var),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(100),
        })
        .with_trigger(TriggerDef {
            id: id(20),
            condition: cond_flag,
            once: false,
            fired_var: None,
            cooldown_minutes: 30,
            last_fired_var: Some(cd_var),
            command: id(200),
        })
        .build()
        .unwrap();

    let mut state = GameState::new(1);
    world.initialize(&mut state).unwrap();
    state.set(flag, Value::Bool(true)).unwrap();

    // Pass 1 at minute 0: triggers 10 and 20 fire in ascending order; trigger 30 does NOT cascade!
    let fired1 = world.evaluate_triggers(&mut state).unwrap();
    assert_eq!(
        fired1,
        vec![
            FiredTrigger {
                trigger: id(10),
                command: id(100)
            },
            FiredTrigger {
                trigger: id(20),
                command: id(200)
            },
        ]
    );
    assert!(state.get_bool(once_var).unwrap());
    assert_eq!(state.get_int(cd_var).unwrap(), 0);

    // Pass 2 at minute 29 (1m before cooldown expires): 10 spent, 20 on cooldown, 30 now fires!
    state.clock_mut().advance(29).unwrap();
    let fired2 = world.evaluate_triggers(&mut state).unwrap();
    assert_eq!(
        fired2,
        vec![FiredTrigger {
            trigger: id(30),
            command: id(300)
        }]
    );

    // Pass 3 at minute 30 (exact cooldown boundary): 20 fires again, plus repeatable 30.
    state.clock_mut().advance(1).unwrap();
    let fired3 = world.evaluate_triggers(&mut state).unwrap();
    assert_eq!(
        fired3,
        vec![
            FiredTrigger {
                trigger: id(20),
                command: id(200)
            },
            FiredTrigger {
                trigger: id(30),
                command: id(300)
            },
        ]
    );
    assert_eq!(state.get_int(cd_var).unwrap(), 30);

    // Atomic error test: trigger 10 succeeds, trigger 20 errors -> zero bookkeeping written!
    let err_world = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: id(10),
            condition: parse_expr("flag == true", &mut interner),
            once: true,
            fired_var: Some(once_var),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(100),
        })
        .with_trigger(TriggerDef {
            id: id(20),
            condition: cond_bad,
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(200),
        })
        .build()
        .unwrap();

    let mut err_state = GameState::new(1);
    err_world.initialize(&mut err_state).unwrap();
    err_state.set(flag, Value::Bool(true)).unwrap();
    let hash_before = err_state.state_hash();

    let err = err_world.evaluate_triggers(&mut err_state).unwrap_err();
    assert!(matches!(
        err,
        WorldError::TriggerConditionError {
            trigger,
            source: CoreError::UnknownVariable { id: v }
        } if trigger == id(20) && v == missing_var
    ));
    // Trigger 10's `fired_var` MUST remain `false`!
    assert!(!err_state.get_bool(once_var).unwrap());
    assert_eq!(err_state.state_hash(), hash_before);
}

// ---------------------------------------------------------------------------
// 7. Content-Hash Stability & Insertion-Order / Span Independence
// ---------------------------------------------------------------------------

#[test]
fn content_hash_is_order_and_span_independent_and_pinned() {
    // Pinned golden hash for empty catalog.
    assert_eq!(WorldCatalog::empty().content_hash(), 0x99be_73a3_0c3b_80ff);

    let mut interner = Interner::new();
    let flag = interner.intern("flag");

    let c_compact = parse_expr("flag==true", &mut interner);
    let c_spaced = parse_expr("   flag   ==   true   ", &mut interner);

    let cat_a = WorldCatalog::builder()
        .location_var(id(100))
        .default_location(id(1))
        .with_location(loc(
            1,
            vec![
                ExitDef {
                    to: id(2),
                    minutes: 10,
                    condition: Some(c_compact.clone()),
                },
                ExitDef {
                    to: id(3),
                    minutes: 20,
                    condition: None,
                },
            ],
        ))
        .with_location(loc(2, vec![]))
        .with_location(loc(3, vec![]))
        .with_schedule(ScheduleEntry {
            actor: id(10),
            location: id(1),
            start_minute: 60,
            end_minute: 120,
            days: DayMask::DAY_0,
        })
        .with_schedule(ScheduleEntry {
            actor: id(20),
            location: id(2),
            start_minute: 120,
            end_minute: 180,
            days: DayMask::DAY_1,
        })
        .with_quest(QuestDef {
            id: id(5),
            title_key: id(50),
            stage_var: id(101),
            entry_stage: id(1),
            stages: vec![stage(1, &[2, 3]), stage(2, &[]), stage(3, &[])],
        })
        .with_trigger(TriggerDef {
            id: id(1),
            condition: c_compact,
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(77),
        })
        .build()
        .unwrap();

    // Reverse every insertion order + use spaced expression with different spans.
    let cat_b = WorldCatalog::builder()
        .location_var(id(100))
        .default_location(id(1))
        .with_location(loc(3, vec![]))
        .with_location(loc(2, vec![]))
        .with_location(loc(
            1,
            vec![
                ExitDef {
                    to: id(3),
                    minutes: 20,
                    condition: None,
                },
                ExitDef {
                    to: id(2),
                    minutes: 10,
                    condition: Some(c_spaced.clone()),
                },
            ],
        ))
        .with_schedule(ScheduleEntry {
            actor: id(20),
            location: id(2),
            start_minute: 120,
            end_minute: 180,
            days: DayMask::DAY_1,
        })
        .with_schedule(ScheduleEntry {
            actor: id(10),
            location: id(1),
            start_minute: 60,
            end_minute: 120,
            days: DayMask::DAY_0,
        })
        .with_quest(QuestDef {
            id: id(5),
            title_key: id(50),
            stage_var: id(101),
            entry_stage: id(1),
            stages: vec![stage(3, &[]), stage(2, &[]), stage(1, &[3, 2])],
        })
        .with_trigger(TriggerDef {
            id: id(1),
            condition: c_spaced,
            once: false,
            fired_var: None,
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(77),
        })
        .build()
        .unwrap();

    assert_eq!(cat_a.content_hash(), cat_b.content_hash());
    assert_eq!(cat_a.condition_vars(), &[flag]);

    // Semantic change (minutes 10 -> 11) MUST alter hash.
    let cat_changed = WorldCatalog::builder()
        .location_var(id(100))
        .default_location(id(1))
        .with_location(loc(
            1,
            vec![
                ExitDef {
                    to: id(2),
                    minutes: 11,
                    condition: Some(parse_expr("flag == true", &mut interner)),
                },
                ExitDef {
                    to: id(3),
                    minutes: 20,
                    condition: None,
                },
            ],
        ))
        .with_location(loc(2, vec![]))
        .with_location(loc(3, vec![]))
        .build()
        .unwrap();
    assert_ne!(cat_a.content_hash(), cat_changed.content_hash());
}

// ---------------------------------------------------------------------------
// 8. Hostile State Battery & Collect-All Validation
// ---------------------------------------------------------------------------

#[test]
fn hostile_state_returns_typed_errors_without_panics() {
    let mut interner = Interner::new();
    let (world, _, _, loc_var, quest_var, once_var, cd_var) = sample_world(&mut interner);

    // Completely uninitialized state: getters return NotInitialized, validate_state is clean.
    let empty_state = GameState::new(1);
    assert!(world.validate_state(&empty_state).is_valid());
    assert_eq!(
        world.current_location(&empty_state),
        Err(WorldError::NotInitialized {
            field: WorldField::PlayerLocation,
            var: loc_var
        })
    );
    assert_eq!(
        world.quest_stage(&empty_state, id(50)),
        Err(WorldError::NotInitialized {
            field: WorldField::QuestStage(id(50)),
            var: quest_var
        })
    );

    // Value::Null in player location_var is CORRUPTION (TypeMismatch), never "nowhere".
    let mut s = GameState::new(1);
    world.initialize(&mut s).unwrap();
    s.set(loc_var, Value::Null).unwrap();
    assert!(matches!(
        world.current_location(&s),
        Err(WorldError::StateError {
            field: WorldField::PlayerLocation,
            source: CoreError::TypeMismatch { .. },
            ..
        })
    ));

    // Any Value::Int (including valid numeric IDs) is rejected as TypeMismatch in location_var and quest_var.
    for raw in [0i64, -1, 1, 2, i64::MIN, i64::from(u32::MAX) + 1, i64::MAX] {
        s.set(loc_var, Value::Int(raw)).unwrap();
        assert!(matches!(
            world.current_location(&s),
            Err(WorldError::StateError {
                field: WorldField::PlayerLocation,
                var,
                source: CoreError::TypeMismatch {
                    expected: "Id",
                    found: "Int",
                    ..
                },
            }) if var == loc_var
        ));
    }

    // Unknown valid ID in location_var and quest_var.
    s.set(loc_var, Value::Id(id(999))).unwrap();
    assert_eq!(
        world.current_location(&s),
        Err(WorldError::UnknownStoredLocation {
            var: loc_var,
            location: id(999)
        })
    );
    s.set(quest_var, Value::Id(id(888))).unwrap();
    assert_eq!(
        world.quest_stage(&s, id(50)),
        Err(WorldError::UnknownStoredQuestStage {
            quest: id(50),
            var: quest_var,
            stage: id(888)
        })
    );

    // Wrong type in fired_var and negative/future timestamps in last_fired_var.
    s.set(once_var, Value::Int(1)).unwrap();
    s.set(cd_var, Value::Int(-5)).unwrap();

    // Collect-all validate_state catches ALL 4 corrupt fields in deterministic order.
    let report = world.validate_state(&s);
    assert!(!report.is_valid());
    assert_eq!(report.len(), 4);
    assert!(matches!(
        report.issues()[0],
        WorldError::UnknownStoredLocation { .. }
    ));
    assert!(matches!(
        report.issues()[1],
        WorldError::UnknownStoredQuestStage { .. }
    ));
    assert!(matches!(
        report.issues()[2],
        WorldError::StateError {
            field: WorldField::TriggerFired(_),
            ..
        }
    ));
    assert!(matches!(
        report.issues()[3],
        WorldError::InvalidLastFiredTimestamp {
            stored_value: -5,
            ..
        }
    ));

    // Future timestamp (last_fired > clock) is also rejected.
    s.set(cd_var, Value::Int(500)).unwrap();
    assert!(matches!(
        world.validate_state(&s).issues()[3],
        WorldError::InvalidLastFiredTimestamp {
            stored_value: 500,
            current_minute: 0,
            ..
        }
    ));

    // Partial initialization does NOT mask corrupt present variables.
    let mut partial = GameState::new(1);
    partial.set(loc_var, Value::Str("corrupt".into())).unwrap();
    let partial_report = world.validate_state(&partial);
    assert_eq!(partial_report.len(), 2);
    assert!(matches!(
        partial_report.issues()[0],
        WorldError::PartiallyInitialized {
            present_count: 1,
            expected_count: 4,
            ..
        }
    ));
    assert!(matches!(
        partial_report.issues()[1],
        WorldError::StateError {
            field: WorldField::PlayerLocation,
            ..
        }
    ));
}

// ---------------------------------------------------------------------------
// 9. Save Snapshot & Rollback Proof
// ---------------------------------------------------------------------------

#[test]
fn travel_quest_and_triggers_are_visible_in_state_hash_and_reverted_by_rollback() {
    let mut interner = Interner::new();
    let (world, has_key, flag_ready, _, _, once_var, cd_var) = sample_world(&mut interner);

    let mut state = GameState::new(12345);
    world.initialize(&mut state).unwrap();
    state.set(has_key, Value::Bool(true)).unwrap();
    state.set(flag_ready, Value::Bool(true)).unwrap();

    let baseline_hash = state.state_hash();
    let mut rollback = Rollback::new();
    rollback.checkpoint(&state);

    // Mutate world: travel 1 -> 3 (30m), advance quest 1 -> 2, fire triggers.
    let tr = world.travel(&mut state, id(3)).unwrap();
    assert_eq!(tr.arrived_at_minute, 30);
    let h_after_travel = state.state_hash();
    assert_ne!(h_after_travel, baseline_hash);

    world.advance_quest(&mut state, id(50), id(2)).unwrap();
    let h_after_quest = state.state_hash();
    assert_ne!(h_after_quest, h_after_travel);

    let fired = world.evaluate_triggers(&mut state).unwrap();
    assert_eq!(fired.len(), 2);
    let h_after_triggers = state.state_hash();
    assert_ne!(h_after_triggers, h_after_quest);

    // Snapshot round-trip preserves exact hash and world state.
    let snap = state.to_snapshot();
    let restored = GameState::from_snapshot(&snap).unwrap();
    assert_eq!(restored.state_hash(), h_after_triggers);
    assert_eq!(world.current_location(&restored).unwrap(), id(3));
    assert_eq!(world.quest_stage(&restored, id(50)).unwrap(), id(2));
    assert!(restored.get_bool(once_var).unwrap());
    assert_eq!(restored.get_int(cd_var).unwrap(), 30);

    // Rollback atomically reverts location, clock, quest stage, and trigger bookkeeping.
    assert!(rollback.undo(&mut state));
    assert_eq!(state.state_hash(), baseline_hash);
    assert_eq!(world.current_location(&state).unwrap(), id(1));
    assert_eq!(state.clock().total_minutes(), 0);
    assert_eq!(world.quest_stage(&state, id(50)).unwrap(), id(1));
    assert!(!state.get_bool(once_var).unwrap());
    assert_eq!(state.get(cd_var), Some(&Value::Null));

    // After rollback, triggers can fire cleanly again at minute 0.
    let refired = world.evaluate_triggers(&mut state).unwrap();
    assert_eq!(refired.len(), 2);
}

#[test]
fn trigger_clock_timestamp_overflow_and_once_short_circuit() {
    let mut interner = Interner::new();
    let flag = interner.intern("flag");
    let once_var = interner.intern("once_v");
    let cd_var = interner.intern("cd_v");

    let world = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: id(1),
            condition: parse_expr("flag == true", &mut interner),
            once: true,
            fired_var: Some(once_var),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(10),
        })
        .with_trigger(TriggerDef {
            id: id(2),
            condition: parse_expr("flag == true", &mut interner),
            once: false,
            fired_var: None,
            cooldown_minutes: 10,
            last_fired_var: Some(cd_var),
            command: id(20),
        })
        .build()
        .unwrap();

    // Clock > i64::MAX fails atomically with ClockTimestampOutOfRange before writing trigger 1.
    let mut state = GameState::new(1);
    world.initialize(&mut state).unwrap();
    state.set(flag, Value::Bool(true)).unwrap();
    *state.clock_mut() = Clock::from_total_minutes((i64::MAX as u64) + 1);
    let h = state.state_hash();
    assert_eq!(
        world.evaluate_triggers(&mut state),
        Err(WorldError::ClockTimestampOutOfRange {
            trigger: id(2),
            current_minute: (i64::MAX as u64) + 1,
        })
    );
    assert_eq!(state.state_hash(), h);
    assert!(!state.get_bool(once_var).unwrap());

    // Once-trigger short-circuit: after firing, removing `flag` does NOT error on trigger 1.
    let once_only = WorldCatalog::builder()
        .with_trigger(TriggerDef {
            id: id(1),
            condition: parse_expr("flag == true", &mut interner),
            once: true,
            fired_var: Some(once_var),
            cooldown_minutes: 0,
            last_fired_var: None,
            command: id(10),
        })
        .build()
        .unwrap();
    let mut s2 = GameState::new(2);
    once_only.initialize(&mut s2).unwrap();
    s2.set(flag, Value::Bool(true)).unwrap();
    assert_eq!(once_only.evaluate_triggers(&mut s2).unwrap().len(), 1);
    s2.remove(flag);
    assert_eq!(once_only.evaluate_triggers(&mut s2).unwrap().len(), 0);
}

// ---------------------------------------------------------------------------
// 10. Phase 2: Value::Id storage, ClueDef catalog + ops, pure time helpers
// ---------------------------------------------------------------------------

#[test]
fn hostile_value_int_rejected_for_location_and_quest_stage() {
    let loc_var = id(300);
    let quest_var = id(301);
    let world = WorldCatalog::builder()
        .location_var(loc_var)
        .default_location(id(1))
        .with_location(loc(
            1,
            vec![ExitDef {
                to: id(2),
                minutes: 10,
                condition: None,
            }],
        ))
        .with_location(loc(2, vec![]))
        .with_quest(QuestDef {
            id: id(50),
            title_key: id(500),
            stage_var: quest_var,
            entry_stage: id(10),
            stages: vec![stage(10, &[20]), stage(20, &[])],
        })
        .build()
        .unwrap();

    let mut state = GameState::new(1);
    world.initialize(&mut state).unwrap();
    assert_eq!(state.get(loc_var), Some(&Value::Id(id(1))));
    assert_eq!(state.get(quest_var), Some(&Value::Id(id(10))));

    world.travel(&mut state, id(2)).unwrap();
    world.advance_quest(&mut state, id(50), id(20)).unwrap();
    assert_eq!(state.get(loc_var), Some(&Value::Id(id(2))));
    assert_eq!(state.get(quest_var), Some(&Value::Id(id(20))));
    assert!(world.validate_state(&state).is_valid());

    // Overwrite location_var with Value::Int(2) -> rejected by current_location, travel, validate_state.
    let mut bad_loc = state.clone();
    bad_loc.set(loc_var, Value::Int(2)).unwrap();
    let report = world.validate_state(&bad_loc);
    assert_eq!(report.len(), 1);
    assert!(matches!(
        &report.issues()[0],
        WorldError::StateError {
            field: WorldField::PlayerLocation,
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            },
            ..
        }
    ));

    // Overwrite quest stage_var with Value::Int(20) -> rejected by quest_stage, advance_quest, validate_state.
    let mut bad_quest = state.clone();
    bad_quest.set(quest_var, Value::Int(20)).unwrap();
    assert!(matches!(
        world.quest_stage(&bad_quest, id(50)),
        Err(WorldError::StateError {
            field: WorldField::QuestStage(q),
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            },
            ..
        }) if q == id(50)
    ));
    let q_report = world.validate_state(&bad_quest);
    assert_eq!(q_report.len(), 1);
    assert!(matches!(
        &q_report.issues()[0],
        WorldError::StateError {
            field: WorldField::QuestStage(_),
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            },
            ..
        }
    ));
}

#[test]
fn clue_catalog_hash_insertion_invariant_and_validation() {
    let clue_a = ClueDef {
        id: id(10),
        title_key: id(100),
        body_key: id(101),
        tags: vec![id(3), id(1), id(2)],
    };
    let clue_b = ClueDef {
        id: id(20),
        title_key: id(200),
        body_key: id(201),
        tags: vec![id(2)],
    };

    let cat_ab = WorldCatalog::builder()
        .with_clue(clue_a.clone())
        .with_clue(clue_b.clone())
        .build()
        .unwrap();

    let clue_a_reordered = ClueDef {
        id: id(10),
        title_key: id(100),
        body_key: id(101),
        tags: vec![id(2), id(3), id(1)],
    };
    let cat_ba = WorldCatalog::builder()
        .with_clue(clue_b.clone())
        .with_clue(clue_a_reordered)
        .build()
        .unwrap();

    assert_eq!(cat_ab.content_hash(), cat_ba.content_hash());
    assert_eq!(cat_ab.clue_count(), 2);
    assert_eq!(cat_ab.clue(id(10)).unwrap().tags, vec![id(1), id(2), id(3)]);

    // Different clue body_key changes content_hash.
    let mut clue_b_mod = clue_b.clone();
    clue_b_mod.body_key = id(299);
    let cat_mod = WorldCatalog::builder()
        .with_clue(clue_a.clone())
        .with_clue(clue_b_mod)
        .build()
        .unwrap();
    assert_ne!(cat_ab.content_hash(), cat_mod.content_hash());

    // Hostile: duplicate clue ID rejected.
    assert_eq!(
        WorldCatalog::builder()
            .with_clue(clue_a.clone())
            .with_clue(clue_a.clone())
            .build()
            .unwrap_err(),
        CatalogError::DuplicateClueId { clue: id(10) }
    );

    // Hostile: duplicate tag within clue rejected.
    assert_eq!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: id(30),
                title_key: id(300),
                body_key: id(301),
                tags: vec![id(5), id(5)],
            })
            .build()
            .unwrap_err(),
        CatalogError::DuplicateClueTag {
            clue: id(30),
            tag: id(5),
        }
    );

    // Hostile: Id::INVALID rejected in id, title_key, body_key, tags.
    assert!(matches!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: Id::INVALID,
                title_key: id(1),
                body_key: id(2),
                tags: vec![],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "clue.id",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: id(1),
                title_key: Id::INVALID,
                body_key: id(2),
                tags: vec![],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "clue.title_key",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: id(1),
                title_key: id(2),
                body_key: Id::INVALID,
                tags: vec![],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "clue.body_key",
            ..
        })
    ));
    assert!(matches!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: id(1),
                title_key: id(2),
                body_key: id(3),
                tags: vec![Id::INVALID],
            })
            .build(),
        Err(CatalogError::InvalidId {
            field: "clue.tags",
            ..
        })
    ));

    // Hostile: MAX_TAGS_PER_CLUE and MAX_CLUES caps enforced.
    let too_many_tags: Vec<Id> = (1..=(MAX_TAGS_PER_CLUE as u32 + 1)).map(id).collect();
    assert!(matches!(
        WorldCatalog::builder()
            .with_clue(ClueDef {
                id: id(1),
                title_key: id(2),
                body_key: id(3),
                tags: too_many_tags,
            })
            .build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::TagsPerClue,
            ..
        })
    ));

    let mut b = WorldCatalog::builder();
    for i in 1..=(MAX_CLUES as u32 + 1) {
        b.push_clue(ClueDef {
            id: id(i),
            title_key: id(1000 + i),
            body_key: id(2000 + i),
            tags: vec![],
        });
    }
    assert!(matches!(
        b.build(),
        Err(CatalogError::LimitExceeded {
            kind: WorldLimitKind::Clues,
            ..
        })
    ));
}

#[test]
fn clue_ops_idempotent_tag_counting_and_hostile_unknowns() {
    let tag_cafe = id(100);
    let tag_night = id(101);
    let tag_unused = id(102);

    let world = WorldCatalog::builder()
        .with_clue(ClueDef {
            id: id(1),
            title_key: id(10),
            body_key: id(11),
            tags: vec![tag_cafe, tag_night],
        })
        .with_clue(ClueDef {
            id: id(2),
            title_key: id(20),
            body_key: id(21),
            tags: vec![tag_cafe],
        })
        .with_clue(ClueDef {
            id: id(3),
            title_key: id(30),
            body_key: id(31),
            tags: vec![tag_night],
        })
        .build()
        .unwrap();

    let mut state = GameState::new(42);
    assert_eq!(world.has_clue(&state, id(1)), Ok(false));
    assert_eq!(world.clue_count_by_tag(&state, tag_cafe), Ok(0));

    // First discovery returns true and changes state_hash.
    let hash_0 = state.state_hash();
    assert_eq!(world.discover_clue(&mut state, id(1)), Ok(true));
    let hash_1 = state.state_hash();
    assert_ne!(hash_0, hash_1);
    assert_eq!(world.has_clue(&state, id(1)), Ok(true));

    // Rediscovering same clue is idempotent: returns false and leaves state_hash identical.
    assert_eq!(world.discover_clue(&mut state, id(1)), Ok(false));
    assert_eq!(state.state_hash(), hash_1);

    // Discover clue 2 and verify tag counts.
    assert_eq!(world.discover_clue(&mut state, id(2)), Ok(true));
    assert_eq!(world.clue_count_by_tag(&state, tag_cafe), Ok(2));
    assert_eq!(world.clue_count_by_tag(&state, tag_night), Ok(1));
    assert_eq!(world.clue_count_by_tag(&state, tag_unused), Ok(0));

    // Hostile: unknown clue and Id::INVALID rejected without mutating state.
    let hash_before = state.state_hash();
    assert_eq!(
        world.discover_clue(&mut state, id(999)),
        Err(WorldError::UnknownClue { clue: id(999) })
    );
    assert_eq!(
        world.discover_clue(&mut state, Id::INVALID),
        Err(WorldError::InvalidId { field: "clue" })
    );
    assert_eq!(
        world.has_clue(&state, id(999)),
        Err(WorldError::UnknownClue { clue: id(999) })
    );
    assert_eq!(
        world.has_clue(&state, Id::INVALID),
        Err(WorldError::InvalidId { field: "clue" })
    );
    assert_eq!(
        world.clue_count_by_tag(&state, Id::INVALID),
        Err(WorldError::InvalidId { field: "tag" })
    );
    assert_eq!(state.state_hash(), hash_before);

    // Hostile: unknown stored clue in GameState flagged by clue_count_by_tag and validate_state.
    state.add_clue(id(777)).unwrap();
    assert_eq!(
        world.clue_count_by_tag(&state, tag_cafe),
        Err(WorldError::UnknownStoredClue { clue: id(777) })
    );
    let report = world.validate_state(&state);
    assert_eq!(report.len(), 1);
    assert_eq!(
        report.issues()[0],
        WorldError::UnknownStoredClue { clue: id(777) }
    );
}

#[test]
fn pure_time_helpers_advance_to_time_and_advance_day() {
    let c = Clock::from_day_time(2, 14, 30).unwrap();
    // Forward same day
    let c2 = advance_to_time(&c, 22 * 60).unwrap();
    assert_eq!(c2.day(), 2);
    assert_eq!(c2.hour(), 22);
    assert_eq!(c2.minute(), 0);
    // Original clock untouched (pure helper)
    assert_eq!(c.hour(), 14);

    // Wrap to next day
    let c3 = advance_to_time(&c2, 6 * 60 + 15).unwrap();
    assert_eq!(c3.day(), 3);
    assert_eq!(c3.hour(), 6);
    assert_eq!(c3.minute(), 15);

    // Idempotent when already at target
    assert_eq!(advance_to_time(&c3, 6 * 60 + 15), Ok(c3));

    // advance_day always goes to next day
    let c4 = advance_day(&c3, 6 * 60 + 15).unwrap();
    assert_eq!(c4.day(), 4);
    assert_eq!(c4.hour(), 6);
    assert_eq!(c4.minute(), 15);

    // Invalid target >= 1440 and u64::MAX overflow rejected
    assert!(matches!(
        advance_to_time(&c, 1440),
        Err(CoreError::InvalidArgument { .. })
    ));
    assert!(matches!(
        advance_day(&c, 1500),
        Err(CoreError::InvalidArgument { .. })
    ));
    let max_clock = Clock::from_total_minutes(u64::MAX);
    assert_eq!(
        advance_to_time(&max_clock, 0),
        Err(CoreError::IntegerOverflow)
    );
    assert_eq!(advance_day(&max_clock, 0), Err(CoreError::IntegerOverflow));
}
