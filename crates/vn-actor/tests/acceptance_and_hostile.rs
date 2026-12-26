//! Comprehensive acceptance and hostile-input integration tests for `vn-actor`.

use std::error::Error as StdError;

use vn_actor::{
    ActorCatalog, ActorDef, ActorError, ActorField, CatalogError, CatalogLimitKind, ChangeOutcome,
    InitOutcome, LayerDef, OutfitDef, PoseDef, ResolvedLayer, StatChange, StatDef, VarOwner,
    MAX_ACTORS, MAX_LAYERS_PER_OUTFIT, MAX_OUTFITS_PER_ACTOR, MAX_POSES_PER_ACTOR,
    MAX_STATS_PER_ACTOR,
};
use vn_core::{Error as CoreError, Expr, Id, Interner, Value};
use vn_state::{GameState, Rollback};

fn id(raw: u32) -> Id {
    Id::from_raw(raw).expect("non-zero test id")
}

/// Builds a valid multi-outfit, multi-pose, multi-stat actor with deterministic IDs
/// offset by `base` so multiple non-colliding actors can be constructed easily.
fn make_actor(base: u32) -> ActorDef {
    ActorDef {
        id: id(base + 1),
        name_key: id(base + 2),
        outfit_var: id(base + 10),
        pose_var: id(base + 11),
        location_var: Some(id(base + 12)),
        default_outfit: id(base + 20),
        default_pose: id(base + 30),
        default_location: Some(id(base + 40)),
        outfits: vec![
            OutfitDef {
                id: id(base + 20),
                layers: vec![
                    LayerDef {
                        slot: id(base + 52),
                        asset: id(base + 62),
                        z: 20,
                    },
                    LayerDef {
                        slot: id(base + 50),
                        asset: id(base + 60),
                        z: -5,
                    },
                    LayerDef {
                        slot: id(base + 51),
                        asset: id(base + 61),
                        z: 0,
                    },
                ],
            },
            OutfitDef {
                id: id(base + 21),
                layers: vec![], // Base-pose-only outfit (0 layers is valid)
            },
        ],
        poses: vec![
            PoseDef {
                id: id(base + 30),
                asset: id(base + 70),
            },
            PoseDef {
                id: id(base + 31),
                asset: id(base + 71),
            },
        ],
        stats: vec![
            StatDef {
                id: id(base + 80),
                var: id(base + 13),
                min: 0,
                max: 100,
                default: 50,
            },
            StatDef {
                id: id(base + 81),
                var: id(base + 14),
                min: -100,
                max: 100,
                default: 0,
            },
        ],
    }
}

#[test]
fn empty_catalog_is_valid_and_deterministic() {
    let empty_a = ActorCatalog::empty();
    let empty_b = ActorCatalog::new(Vec::<ActorDef>::new()).unwrap();
    let empty_c = ActorCatalog::builder().build().unwrap();

    assert!(empty_a.is_empty());
    assert_eq!(empty_a.len(), 0);
    assert!(empty_a.referenced_vars().is_empty());
    assert_eq!(empty_a.content_hash(), empty_b.content_hash());
    assert_eq!(empty_a.content_hash(), empty_c.content_hash());

    let mut state = GameState::new(1);
    assert_eq!(
        empty_a.initialize_all(&mut state),
        Ok(InitOutcome {
            variables_written: 0
        })
    );
    assert!(empty_a.validate_state(&state).is_valid());
}

#[test]
fn catalog_rejects_invalid_ids_in_every_field() {
    let mut a = make_actor(100);
    a.id = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.id",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.name_key = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.name_key",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.outfit_var = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.outfit_var",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.pose_var = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.pose_var",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.location_var = Some(Id::INVALID);
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.location_var",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.default_outfit = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.default_outfit",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.default_pose = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.default_pose",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.default_location = Some(Id::INVALID);
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "actor.default_location",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.outfits[0].id = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "outfit.id",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.outfits[0].layers[0].slot = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "layer.slot",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.outfits[0].layers[0].asset = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "layer.asset",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.poses[0].id = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "pose.id",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.poses[0].asset = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "pose.asset",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.stats[0].id = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "stat.id",
            ..
        })
    ));

    let mut a = make_actor(100);
    a.stats[0].var = Id::INVALID;
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidId {
            field: "stat.var",
            ..
        })
    ));
}

#[test]
fn catalog_rejects_duplicates_and_shared_variables() {
    // Duplicate actor ID.
    let a1 = make_actor(100);
    let mut a2 = make_actor(200);
    a2.id = a1.id;
    assert_eq!(
        ActorCatalog::new([a1, a2]),
        Err(CatalogError::DuplicateActorId { actor: id(101) })
    );

    // Duplicate outfit ID within an actor.
    let mut a = make_actor(100);
    let dup_outfit = a.outfits[0].clone();
    a.outfits.push(dup_outfit);
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicateOutfitId {
            actor: id(101),
            outfit: id(120),
        })
    );

    // Duplicate pose ID within an actor.
    let mut a = make_actor(100);
    let dup_pose = a.poses[0];
    a.poses.push(dup_pose);
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicatePoseId {
            actor: id(101),
            pose: id(130),
        })
    );

    // Duplicate stat ID within an actor.
    let mut a = make_actor(100);
    let mut dup_stat = a.stats[0];
    dup_stat.var = id(999);
    a.stats.push(dup_stat);
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicateStatId {
            actor: id(101),
            stat: id(180),
        })
    );

    // Duplicate layer slot within an outfit.
    let mut a = make_actor(100);
    a.outfits[0].layers.push(LayerDef {
        slot: id(150),
        asset: id(999),
        z: 99,
    });
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicateLayerSlot {
            actor: id(101),
            outfit: id(120),
            slot: id(150),
        })
    );

    // Duplicate layer z within an outfit.
    let mut a = make_actor(100);
    a.outfits[0].layers.push(LayerDef {
        slot: id(159),
        asset: id(999),
        z: 20,
    });
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicateLayerZ {
            actor: id(101),
            outfit: id(120),
            z: 20,
            first_slot: id(152),
            second_slot: id(159),
        })
    );

    // Shared variable within same actor (pose_var == outfit_var).
    let mut a = make_actor(100);
    a.pose_var = a.outfit_var;
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DuplicateVariableId {
            var: id(110),
            first_owner: VarOwner::Outfit { actor: id(101) },
            second_owner: VarOwner::Pose { actor: id(101) },
        })
    );

    // Shared variable across two different actors (actor 2 stat var == actor 1 outfit var).
    let a1 = make_actor(100);
    let mut a2 = make_actor(200);
    a2.stats[0].var = a1.outfit_var;
    assert_eq!(
        ActorCatalog::new([a1, a2]),
        Err(CatalogError::DuplicateVariableId {
            var: id(110),
            first_owner: VarOwner::Outfit { actor: id(101) },
            second_owner: VarOwner::Stat {
                actor: id(201),
                stat: id(280),
            },
        })
    );
}

#[test]
fn catalog_rejects_bad_defaults_and_stat_ranges() {
    // Unknown default outfit.
    let mut a = make_actor(100);
    a.default_outfit = id(999);
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::UnknownDefaultOutfit {
            actor: id(101),
            default_outfit: id(999),
        })
    );

    // Unknown default pose.
    let mut a = make_actor(100);
    a.default_pose = id(999);
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::UnknownDefaultPose {
            actor: id(101),
            default_pose: id(999),
        })
    );

    // default_location present without location_var.
    let mut a = make_actor(100);
    a.location_var = None;
    a.default_location = Some(id(140));
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DefaultLocationWithoutVar {
            actor: id(101),
            default_location: id(140),
        })
    );

    // Stat min > max.
    let mut a = make_actor(100);
    a.stats[0].min = 50;
    a.stats[0].max = 10;
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::InvalidStatRange {
            actor: id(101),
            stat: id(180),
            min: 50,
            max: 10,
        })
    );

    // Stat default < min.
    let mut a = make_actor(100);
    a.stats[0].default = -1;
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DefaultStatOutOfRange {
            actor: id(101),
            stat: id(180),
            default: -1,
            min: 0,
            max: 100,
        })
    );

    // Stat default > max.
    let mut a = make_actor(100);
    a.stats[0].default = 101;
    assert_eq!(
        ActorCatalog::new([a]),
        Err(CatalogError::DefaultStatOutOfRange {
            actor: id(101),
            stat: id(180),
            default: 101,
            min: 0,
            max: 100,
        })
    );

    // Full i64::MIN..=i64::MAX stat range is valid (no artificial i64 width cap).
    let mut a = make_actor(100);
    a.stats[0].min = i64::MIN;
    a.stats[0].max = i64::MAX;
    a.stats[0].default = 0;
    let catalog = ActorCatalog::new([a]).unwrap();
    assert_eq!(catalog.actor(id(101)).unwrap().stats[0].span(), u64::MAX);
}

#[test]
fn catalog_enforces_all_size_caps() {
    // MAX_ACTORS + 1 rejected.
    let too_many_actors: Vec<ActorDef> = (0..=MAX_ACTORS)
        .map(|i| make_actor((i as u32 + 1) * 1000))
        .collect();
    assert!(matches!(
        ActorCatalog::new(too_many_actors),
        Err(CatalogError::LimitExceeded {
            kind: CatalogLimitKind::Actors,
            limit: MAX_ACTORS,
            ..
        })
    ));

    // MAX_OUTFITS_PER_ACTOR + 1 rejected.
    let mut a = make_actor(100);
    a.outfits = (0..=MAX_OUTFITS_PER_ACTOR)
        .map(|i| OutfitDef {
            id: id(1000 + i as u32),
            layers: vec![],
        })
        .collect();
    a.default_outfit = id(1000);
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::LimitExceeded {
            kind: CatalogLimitKind::OutfitsPerActor,
            limit: MAX_OUTFITS_PER_ACTOR,
            ..
        })
    ));

    // MAX_LAYERS_PER_OUTFIT exact boundary passes; +1 rejected.
    let mut a = make_actor(100);
    a.outfits[0].layers = (0..MAX_LAYERS_PER_OUTFIT)
        .map(|i| LayerDef {
            slot: id(2000 + i as u32),
            asset: id(3000 + i as u32),
            z: i as i32,
        })
        .collect();
    assert!(ActorCatalog::new([a.clone()]).is_ok());
    a.outfits[0].layers.push(LayerDef {
        slot: id(2999),
        asset: id(3999),
        z: 999,
    });
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::LimitExceeded {
            kind: CatalogLimitKind::LayersPerOutfit,
            limit: MAX_LAYERS_PER_OUTFIT,
            ..
        })
    ));

    // MAX_POSES_PER_ACTOR + 1 rejected.
    let mut a = make_actor(100);
    a.poses = (0..=MAX_POSES_PER_ACTOR)
        .map(|i| PoseDef {
            id: id(4000 + i as u32),
            asset: id(5000 + i as u32),
        })
        .collect();
    a.default_pose = id(4000);
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::LimitExceeded {
            kind: CatalogLimitKind::PosesPerActor,
            limit: MAX_POSES_PER_ACTOR,
            ..
        })
    ));

    // MAX_STATS_PER_ACTOR + 1 rejected.
    let mut a = make_actor(100);
    a.stats = (0..=MAX_STATS_PER_ACTOR)
        .map(|i| StatDef {
            id: id(6000 + i as u32),
            var: id(7000 + i as u32),
            min: 0,
            max: 10,
            default: 5,
        })
        .collect();
    assert!(matches!(
        ActorCatalog::new([a]),
        Err(CatalogError::LimitExceeded {
            kind: CatalogLimitKind::StatsPerActor,
            limit: MAX_STATS_PER_ACTOR,
            ..
        })
    ));
}

#[test]
fn content_hash_is_invariant_to_insertion_order_and_sensitive_to_changes() {
    let a1 = make_actor(100);
    let a2 = make_actor(200);

    let mut a1_reordered = a1.clone();
    a1_reordered.outfits.reverse();
    a1_reordered.outfits[1].layers.reverse();
    a1_reordered.poses.reverse();
    a1_reordered.stats.reverse();

    let mut a2_reordered = a2.clone();
    a2_reordered.outfits.reverse();
    a2_reordered.poses.reverse();
    a2_reordered.stats.reverse();

    let cat_a = ActorCatalog::new([a1.clone(), a2.clone()]).unwrap();
    let cat_b = ActorCatalog::builder()
        .with_actor(a2_reordered)
        .with_actor(a1_reordered)
        .build()
        .unwrap();

    assert_eq!(cat_a.content_hash(), cat_b.content_hash());
    assert_eq!(cat_a.referenced_vars(), cat_b.referenced_vars());
    assert_eq!(
        cat_a.referenced_vars(),
        &[
            id(110),
            id(111),
            id(112),
            id(113),
            id(114),
            id(210),
            id(211),
            id(212),
            id(213),
            id(214),
        ]
    );

    // Mutating any single field changes the content hash.
    let mut a1_changed = a1;
    a1_changed.name_key = id(9999);
    let cat_changed = ActorCatalog::new([a1_changed, a2]).unwrap();
    assert_ne!(cat_a.content_hash(), cat_changed.content_hash());
}

#[test]
fn initialize_idempotence_non_overwrite_and_atomicity() {
    let a1 = make_actor(100);
    let a2 = make_actor(200);
    let catalog = ActorCatalog::new([a1, a2]).unwrap();
    let mut state = GameState::new(42);

    // Initialize actor 1: writes 5 vars (outfit, pose, location, 2 stats).
    assert_eq!(
        catalog.initialize_actor(&mut state, id(101)),
        Ok(InitOutcome {
            variables_written: 5
        })
    );
    // Idempotent on second call.
    assert_eq!(
        catalog.initialize_actor(&mut state, id(101)),
        Ok(InitOutcome {
            variables_written: 0
        })
    );

    // Modify actor 1's outfit and stat, then call initialize_all.
    // Existing valid values must NOT be overwritten; only actor 2's 5 missing vars are written.
    catalog.set_outfit(&mut state, id(101), id(121)).unwrap();
    catalog.set_stat(&mut state, id(101), id(180), 88).unwrap();
    assert_eq!(
        catalog.initialize_all(&mut state),
        Ok(InitOutcome {
            variables_written: 5
        })
    );
    assert_eq!(catalog.get_outfit(&state, id(101)), Ok(id(121)));
    assert_eq!(catalog.get_stat(&state, id(101), id(180)), Ok(88));
    assert_eq!(catalog.get_outfit(&state, id(201)), Ok(id(220)));

    // Atomicity: corrupt one variable on actor 2 while actor 1 is uninitialized.
    let mut hostile = GameState::new(99);
    hostile.set(id(213), Value::Int(999)).unwrap(); // out of range [0, 100]
    let hash_before = hostile.state_hash();

    let err = catalog.initialize_all(&mut hostile).unwrap_err();
    assert!(matches!(
        err,
        ActorError::StatOutOfRange {
            actor,
            stat,
            value: 999,
            ..
        } if actor == id(201) && stat == id(280)
    ));
    // Zero partial writes occurred: actor 1 was NOT initialized.
    assert_eq!(hostile.state_hash(), hash_before);
    assert!(!hostile.contains(id(110)));
}

#[test]
fn set_get_roundtrips_locations_and_unknown_errors_leave_state_unchanged() {
    let mut non_spatial = make_actor(200);
    non_spatial.location_var = None;
    non_spatial.default_location = None;

    let mut nowhere_start = make_actor(300);
    nowhere_start.default_location = None; // location_var is Some, starts as Value::Null

    let catalog = ActorCatalog::new([make_actor(100), non_spatial, nowhere_start]).unwrap();
    let mut state = GameState::new(7);
    catalog.initialize_all(&mut state).unwrap();

    // Outfit roundtrip.
    assert_eq!(
        catalog.set_outfit(&mut state, id(101), id(121)),
        Ok(ChangeOutcome {
            previous: id(120),
            current: id(121),
        })
    );
    assert_eq!(catalog.get_outfit(&state, id(101)), Ok(id(121)));

    // Pose roundtrip.
    assert_eq!(
        catalog.set_pose(&mut state, id(101), id(131)),
        Ok(ChangeOutcome {
            previous: id(130),
            current: id(131),
        })
    );
    assert_eq!(catalog.get_pose(&state, id(101)), Ok(id(131)));

    // Location roundtrip including Some -> None ("nowhere" / Value::Null) -> Some.
    assert_eq!(catalog.get_location(&state, id(101)), Ok(Some(id(140))));
    assert_eq!(
        catalog.set_location(&mut state, id(101), None),
        Ok(ChangeOutcome {
            previous: Some(id(140)),
            current: None,
        })
    );
    assert_eq!(state.get(id(112)), Some(&Value::Null));
    assert_eq!(catalog.get_location(&state, id(101)), Ok(None));

    // Actor initialized with default_location = None starts at None (Value::Null).
    assert_eq!(catalog.get_location(&state, id(301)), Ok(None));
    assert_eq!(
        catalog.set_location(&mut state, id(301), Some(id(9001))),
        Ok(ChangeOutcome {
            previous: None,
            current: Some(id(9001)),
        })
    );
    assert_eq!(catalog.get_location(&state, id(301)), Ok(Some(id(9001))));

    // Non-spatial actor rejects location operations.
    assert_eq!(
        catalog.get_location(&state, id(201)),
        Err(ActorError::LocationNotTracked { actor: id(201) })
    );
    assert_eq!(
        catalog.set_location(&mut state, id(201), Some(id(5))),
        Err(ActorError::LocationNotTracked { actor: id(201) })
    );

    // Unknown actor/outfit/pose/stat and InvalidId leave state unchanged.
    let hash_before = state.state_hash();
    assert_eq!(
        catalog.set_outfit(&mut state, id(999), id(120)),
        Err(ActorError::UnknownActor { actor: id(999) })
    );
    assert_eq!(
        catalog.set_outfit(&mut state, id(101), id(999)),
        Err(ActorError::UnknownOutfit {
            actor: id(101),
            outfit: id(999),
        })
    );
    assert_eq!(
        catalog.set_pose(&mut state, id(101), id(999)),
        Err(ActorError::UnknownPose {
            actor: id(101),
            pose: id(999),
        })
    );
    assert_eq!(
        catalog.set_stat(&mut state, id(101), id(999), 10),
        Err(ActorError::UnknownStat {
            actor: id(101),
            stat: id(999),
        })
    );
    assert_eq!(
        catalog.set_location(&mut state, id(101), Some(Id::INVALID)),
        Err(ActorError::InvalidId { field: "location" })
    );
    assert_eq!(state.state_hash(), hash_before);
}

#[test]
fn stat_clamping_at_both_bounds_and_i64_extremes() {
    let mut actor = make_actor(100);
    actor.stats.push(StatDef {
        id: id(182),
        var: id(115),
        min: i64::MIN,
        max: i64::MAX,
        default: 0,
    });
    let catalog = ActorCatalog::new([actor]).unwrap();
    let mut state = GameState::new(3);
    catalog.initialize_all(&mut state).unwrap();

    // In-bounds set_stat.
    assert_eq!(
        catalog.set_stat(&mut state, id(101), id(180), 75),
        Ok(StatChange {
            before: 50,
            after: 75,
            clamped: false,
        })
    );
    // Above max clamp.
    assert_eq!(
        catalog.set_stat(&mut state, id(101), id(180), 250),
        Ok(StatChange {
            before: 75,
            after: 100,
            clamped: true,
        })
    );
    // Below min clamp.
    assert_eq!(
        catalog.set_stat(&mut state, id(101), id(180), -42),
        Ok(StatChange {
            before: 100,
            after: 0,
            clamped: true,
        })
    );

    // add_stat with extreme i64::MAX / i64::MIN deltas on [0, 100].
    assert_eq!(
        catalog.add_stat(&mut state, id(101), id(180), i64::MAX),
        Ok(StatChange {
            before: 0,
            after: 100,
            clamped: true,
        })
    );
    assert_eq!(
        catalog.add_stat(&mut state, id(101), id(180), i64::MIN),
        Ok(StatChange {
            before: 100,
            after: 0,
            clamped: true,
        })
    );

    // Full-range i64::MIN..=i64::MAX stat overflowing both ends without panic.
    catalog
        .set_stat(&mut state, id(101), id(182), i64::MAX)
        .unwrap();
    assert_eq!(
        catalog.add_stat(&mut state, id(101), id(182), 1),
        Ok(StatChange {
            before: i64::MAX,
            after: i64::MAX,
            clamped: true,
        })
    );
    assert_eq!(
        catalog.add_stat(&mut state, id(101), id(182), 0),
        Ok(StatChange {
            before: i64::MAX,
            after: i64::MAX,
            clamped: false,
        })
    );
    catalog
        .set_stat(&mut state, id(101), id(182), i64::MIN)
        .unwrap();
    assert_eq!(
        catalog.add_stat(&mut state, id(101), id(182), -1),
        Ok(StatChange {
            before: i64::MIN,
            after: i64::MIN,
            clamped: true,
        })
    );
}

#[test]
fn appearance_layer_ordering_is_deterministic_and_tracks_live_changes() {
    let catalog = ActorCatalog::new([make_actor(100)]).unwrap();
    let mut state = GameState::new(11);
    catalog.initialize_all(&mut state).unwrap();

    let app = catalog.resolve_appearance(&state, id(101)).unwrap();
    assert_eq!(app.actor, id(101));
    assert_eq!(app.outfit, id(120));
    assert_eq!(app.pose, id(130));
    assert_eq!(app.pose_asset, id(170));
    // Layers must be sorted strictly ascending by z: -5, 0, 20.
    assert_eq!(
        app.layers,
        vec![
            ResolvedLayer {
                slot: id(150),
                asset: id(160),
                z: -5,
            },
            ResolvedLayer {
                slot: id(151),
                asset: id(161),
                z: 0,
            },
            ResolvedLayer {
                slot: id(152),
                asset: id(162),
                z: 20,
            },
        ]
    );

    // Switch to 0-layer outfit and alternate pose.
    catalog.set_outfit(&mut state, id(101), id(121)).unwrap();
    catalog.set_pose(&mut state, id(101), id(131)).unwrap();
    let app2 = catalog.resolve_appearance(&state, id(101)).unwrap();
    assert_eq!(app2.outfit, id(121));
    assert_eq!(app2.pose, id(131));
    assert_eq!(app2.pose_asset, id(171));
    assert!(app2.layers.is_empty());
}

#[test]
fn hostile_state_battery_returns_typed_errors_without_panicking() {
    let catalog = ActorCatalog::new([make_actor(100), make_actor(200)]).unwrap();
    let mut state = GameState::new(5);

    // Uninitialized reads fail with NotInitialized (never auto-initialize).
    assert_eq!(
        catalog.get_outfit(&state, id(101)),
        Err(ActorError::NotInitialized {
            actor: id(101),
            field: ActorField::Outfit,
            var: id(110),
        })
    );
    assert_eq!(
        catalog.get_location(&state, id(101)),
        Err(ActorError::NotInitialized {
            actor: id(101),
            field: ActorField::Location,
            var: id(112),
        })
    );
    assert_eq!(
        catalog.get_stat(&state, id(101), id(180)),
        Err(ActorError::NotInitialized {
            actor: id(101),
            field: ActorField::Stat(id(180)),
            var: id(113),
        })
    );
    assert!(state.is_empty());
    // Cleanly uninitialized state passes validate_state.
    assert!(catalog.validate_state(&state).is_valid());

    // Inject hostile values across actor 1 (and leave actor 1 stat 181 missing -> partially initialized).
    state
        .set(id(110), Value::Str("not_an_id".to_string()))
        .unwrap(); // outfit wrong type
    state.set(id(111), Value::Id(id(9999))).unwrap(); // unknown stored pose
    state.set(id(112), Value::Bool(true)).unwrap(); // location wrong type
    state.set(id(113), Value::Int(500)).unwrap(); // stat out of range [0, 100]

    // Inject raw Value::Int into actor 2's ID-typed fields (must be rejected as TypeMismatch).
    state.set(id(210), Value::Int(220)).unwrap(); // raw Int in outfit_var
    state.set(id(211), Value::Int(230)).unwrap(); // raw Int in pose_var
    state.set(id(212), Value::Int(240)).unwrap(); // raw Int in location_var
    state.set(id(213), Value::Int(50)).unwrap();
    state.set(id(214), Value::Int(0)).unwrap();

    // Verify individual getters return exact typed errors and preserve Error::source().
    let outfit_err = catalog.get_outfit(&state, id(101)).unwrap_err();
    assert!(matches!(
        outfit_err,
        ActorError::StateError {
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Str",
                ..
            },
            ..
        }
    ));
    assert!(outfit_err.source().is_some());
    assert!(!outfit_err.to_string().is_empty());

    assert_eq!(
        catalog.get_pose(&state, id(101)),
        Err(ActorError::UnknownStoredPose {
            actor: id(101),
            var: id(111),
            pose: id(9999),
        })
    );

    let loc_err = catalog.get_location(&state, id(101)).unwrap_err();
    assert!(matches!(
        loc_err,
        ActorError::StateError {
            source: CoreError::TypeMismatch {
                expected: "Id or Null",
                found: "Bool",
                ..
            },
            ..
        }
    ));

    // Out-of-range stat is reported as corruption, NOT clamped on read.
    let hash_before = state.state_hash();
    assert_eq!(
        catalog.get_stat(&state, id(101), id(180)),
        Err(ActorError::StatOutOfRange {
            actor: id(101),
            stat: id(180),
            var: id(113),
            value: 500,
            min: 0,
            max: 100,
        })
    );
    assert_eq!(state.state_hash(), hash_before);

    // Raw Value::Int rejected on actor 2's outfit, pose, and location.
    assert!(matches!(
        catalog.get_outfit(&state, id(201)),
        Err(ActorError::StateError {
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            },
            ..
        })
    ));
    assert!(matches!(
        catalog.get_pose(&state, id(201)),
        Err(ActorError::StateError {
            source: CoreError::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            },
            ..
        })
    ));
    assert!(matches!(
        catalog.get_location(&state, id(201)),
        Err(ActorError::StateError {
            source: CoreError::TypeMismatch {
                expected: "Id or Null",
                found: "Int",
                ..
            },
            ..
        })
    ));

    // Collect-all validate_state captures partial init + all corrupt fields across both actors.
    let report = catalog.validate_state(&state);
    assert!(!report.is_valid());
    // Actor 1: PartiallyInitialized + outfit TypeMismatch + pose UnknownStoredPose + location TypeMismatch + stat StatOutOfRange = 5
    // Actor 2: outfit TypeMismatch(Int) + pose TypeMismatch(Int) + location TypeMismatch(Int) = 3
    assert_eq!(report.len(), 8);
    assert!(matches!(
        report.issues()[0],
        ActorError::PartiallyInitialized {
            actor,
            present_count: 4,
            expected_count: 5,
            ..
        } if actor == id(101)
    ));
    assert!(report.into_result().is_err());
}

#[test]
fn save_rollback_and_expr_integration_proof() {
    // Intern readable names so we can also evaluate a vn_core::Expr directly over GameState.
    let mut interner = Interner::new();
    let actor_id = interner.intern("sara");
    let name_key = interner.intern("actor.sara.name");
    let outfit_var = interner.intern("sara_outfit");
    let pose_var = interner.intern("sara_pose");
    let location_var = interner.intern("sara_location");
    let affection_var = interner.intern("sara_affection");
    let casual = interner.intern("outfit_casual");
    let formal = interner.intern("outfit_formal");
    let neutral = interner.intern("pose_neutral");
    let happy = interner.intern("pose_happy");
    let cafe = interner.intern("loc_cafe");
    let stat_affection = interner.intern("stat_affection");
    let slot_body = interner.intern("slot_body");
    let asset_body = interner.intern("asset_sara_body");
    let asset_pose_n = interner.intern("asset_pose_neutral");
    let asset_pose_h = interner.intern("asset_pose_happy");

    let catalog = ActorCatalog::new([ActorDef {
        id: actor_id,
        name_key,
        outfit_var,
        pose_var,
        location_var: Some(location_var),
        default_outfit: casual,
        default_pose: neutral,
        default_location: Some(cafe),
        outfits: vec![
            OutfitDef {
                id: casual,
                layers: vec![LayerDef {
                    slot: slot_body,
                    asset: asset_body,
                    z: 0,
                }],
            },
            OutfitDef {
                id: formal,
                layers: vec![],
            },
        ],
        poses: vec![
            PoseDef {
                id: neutral,
                asset: asset_pose_n,
            },
            PoseDef {
                id: happy,
                asset: asset_pose_h,
            },
        ],
        stats: vec![StatDef {
            id: stat_affection,
            var: affection_var,
            min: 0,
            max: 100,
            default: 20,
        }],
    }])
    .unwrap();

    let mut state = GameState::new(12345);
    let mut rollback = Rollback::new();

    let hash_empty = state.state_hash();
    catalog.initialize_all(&mut state).unwrap();
    let hash_init = state.state_hash();
    assert_ne!(hash_empty, hash_init);
    assert!(catalog.validate_state(&state).is_valid());

    // Checkpoint before mutating actor state.
    rollback.checkpoint(&state);
    let app_before = catalog.resolve_appearance(&state, actor_id).unwrap();

    catalog.set_outfit(&mut state, actor_id, formal).unwrap();
    catalog.set_pose(&mut state, actor_id, happy).unwrap();
    catalog.set_location(&mut state, actor_id, None).unwrap();
    catalog
        .add_stat(&mut state, actor_id, stat_affection, 35)
        .unwrap();

    let hash_after = state.state_hash();
    assert_ne!(hash_init, hash_after);

    // Evaluate a story Expr directly against GameState with zero adapter (using @symbol).
    let expr = Expr::parse(
        "sara_affection >= 50 && sara_outfit == @outfit_formal && sara_location == null",
        &mut interner,
    )
    .unwrap();
    assert_eq!(expr.eval(&state), Ok(Value::Bool(true)));

    // Snapshot export -> import preserves actor state identically.
    let snap = state.to_snapshot();
    let restored = GameState::from_snapshot(&snap).unwrap();
    assert_eq!(restored.state_hash(), hash_after);
    assert!(catalog.validate_state(&restored).is_valid());
    assert_eq!(
        catalog.get_stat(&restored, actor_id, stat_affection),
        Ok(55)
    );
    assert_eq!(catalog.get_location(&restored, actor_id), Ok(None));

    // Rollback undo reverts all actor changes and restores exact state_hash & Appearance.
    assert!(rollback.undo(&mut state));
    assert_eq!(state.state_hash(), hash_init);
    assert_eq!(catalog.resolve_appearance(&state, actor_id), Ok(app_before));
    assert_eq!(catalog.get_location(&state, actor_id), Ok(Some(cafe)));
    assert_eq!(catalog.get_stat(&state, actor_id, stat_affection), Ok(20));
    assert_eq!(expr.eval(&state), Ok(Value::Bool(false)));

    // Rollback redo reapplies all actor changes.
    assert!(rollback.redo(&mut state));
    assert_eq!(state.state_hash(), hash_after);
    assert_eq!(catalog.get_stat(&state, actor_id, stat_affection), Ok(55));
    assert_eq!(expr.eval(&state), Ok(Value::Bool(true)));
}

#[test]
fn hostile_value_int_rejected_for_outfit_pose_and_location() {
    let catalog = ActorCatalog::new([make_actor(100)]).unwrap();
    let mut state = GameState::new(77);
    catalog.initialize_all(&mut state).unwrap();

    // Confirm Value::Id storage after initialize and after mutations.
    assert_eq!(state.get(id(110)), Some(&Value::Id(id(120))));
    assert_eq!(state.get(id(111)), Some(&Value::Id(id(130))));
    assert_eq!(state.get(id(112)), Some(&Value::Id(id(140))));

    catalog.set_outfit(&mut state, id(101), id(121)).unwrap();
    catalog.set_pose(&mut state, id(101), id(131)).unwrap();
    catalog
        .set_location(&mut state, id(101), Some(id(141)))
        .unwrap();
    assert_eq!(state.get(id(110)), Some(&Value::Id(id(121))));
    assert_eq!(state.get(id(111)), Some(&Value::Id(id(131))));
    assert_eq!(state.get(id(112)), Some(&Value::Id(id(141))));
    assert!(catalog.validate_state(&state).is_valid());

    // Overwrite each ID variable with a raw Value::Int carrying the exact numeric ID.
    for (var, raw_int, field) in [
        (id(110), 121_i64, ActorField::Outfit),
        (id(111), 131_i64, ActorField::Pose),
        (id(112), 141_i64, ActorField::Location),
    ] {
        let mut bad = state.clone();
        bad.set(var, Value::Int(raw_int)).unwrap();
        let hash_before = bad.state_hash();

        let report = catalog.validate_state(&bad);
        assert_eq!(report.len(), 1);
        assert!(matches!(
            &report.issues()[0],
            ActorError::StateError {
                field: f,
                source: CoreError::TypeMismatch { found: "Int", .. },
                ..
            } if *f == field
        ));
        assert!(catalog.initialize_actor(&mut bad, id(101)).is_err());
        assert_eq!(bad.state_hash(), hash_before);
    }
}
