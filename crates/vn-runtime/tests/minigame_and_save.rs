//! Integration tests for the Layer-2 minigame contract (reference timing minigame)
//! and `SaveStore` coordination (roundtrip, foreign/corrupt rejection, generation
//! monotonicity, backup fallback, and profile persistence).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Expr, Id, Interner, Rng, Value};
use vn_runtime::host::builtin;
use vn_runtime::{
    ContentBundle, Engine, EngineCommand, EngineConfig, EngineEvent, HostRegistry,
    MinigameBudgetKind, MinigameError, MinigameFactory, MinigameFrame, MinigameInput,
    MinigameOutcome, MinigameRegistry, MinigameSession, MinigameStatus, MinigameStep, Mode,
    RuntimeError, StepPhase, AUTOSAVE_SLOT,
};
use vn_save::{LoadSource, SaveStore};
use vn_sim::{CurrencyDef, Grant, ItemDef, SimCatalog};
use vn_story::{FrameKind, HostCommand, Instruction, MenuOption, ProgramBuilder};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("vn_runtime_test_{tag}_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------------------
// Reference Minigame (tests-only): Deterministic Timing Bar Game
// ---------------------------------------------------------------------------

struct TimingConfig {
    view_id: Id,
    key_cursor: Id,
    key_target: Id,
    action_stop: Id,
    score_var: Id,
    reward_currency: Id,
    bonus_effect: Id,
    forbidden_var: Option<Id>,
    over_budget_work: Option<u32>,
}

struct TimingFactory {
    cfg: TimingConfig,
}

struct TimingSession {
    view_id: Id,
    key_cursor: Id,
    key_target: Id,
    action_stop: Id,
    score_var: Id,
    reward_currency: Id,
    bonus_effect: Id,
    forbidden_var: Option<Id>,
    over_budget_work: Option<u32>,
    cursor_ms: i64,
    target_ms: i64,
    tolerance_ms: i64,
}

impl MinigameFactory for TimingFactory {
    fn create(
        &self,
        params: &BTreeMap<Id, Value>,
        mut rng: Rng,
    ) -> Result<Box<dyn MinigameSession>, MinigameError> {
        let tolerance_ms = params.values().next().and_then(Value::as_int).unwrap_or(50);
        if tolerance_ms <= 0 {
            return Err(MinigameError::InvalidParams {
                reason: "tolerance must be > 0".into(),
            });
        }
        // Deterministically pick target in [100, 300] from forked RNG!
        let target_ms =
            rng.next_range_inclusive(100, 300)
                .map_err(|e| MinigameError::Internal {
                    reason: e.to_string(),
                })?;
        Ok(Box::new(TimingSession {
            view_id: self.cfg.view_id,
            key_cursor: self.cfg.key_cursor,
            key_target: self.cfg.key_target,
            action_stop: self.cfg.action_stop,
            score_var: self.cfg.score_var,
            reward_currency: self.cfg.reward_currency,
            bonus_effect: self.cfg.bonus_effect,
            forbidden_var: self.cfg.forbidden_var,
            over_budget_work: self.cfg.over_budget_work,
            cursor_ms: 0,
            target_ms,
            tolerance_ms,
        }))
    }
}

impl MinigameSession for TimingSession {
    fn step(&mut self, input: MinigameInput) -> Result<MinigameStep, MinigameError> {
        if let Some(work) = self.over_budget_work {
            return Ok(MinigameStep {
                frame: self.frame(),
                status: MinigameStatus::Running,
                work_units: work,
            });
        }

        match input {
            MinigameInput::Tick { elapsed_ms } => {
                self.cursor_ms = self.cursor_ms.saturating_add(i64::from(elapsed_ms));
                Ok(MinigameStep {
                    frame: self.frame(),
                    status: MinigameStatus::Running,
                    work_units: 1,
                })
            }
            MinigameInput::Action(act) if act == self.action_stop => {
                let diff = (self.cursor_ms - self.target_ms).abs();
                let hit = diff <= self.tolerance_ms;
                let mut values = BTreeMap::new();
                if let Some(bad) = self.forbidden_var {
                    values.insert(bad, Value::Int(999));
                } else {
                    values.insert(self.score_var, Value::Int(if hit { 100 } else { 10 }));
                }
                let grants = if hit {
                    vec![Grant::Currency {
                        currency: self.reward_currency,
                        amount: 50,
                    }]
                } else {
                    vec![]
                };
                let host_commands = if hit {
                    vec![HostCommand {
                        effect: self.bonus_effect,
                        args: std::collections::BTreeMap::from([(
                            vn_core::Id::from_raw(1).unwrap(),
                            Value::Int(1),
                        )]),
                    }]
                } else {
                    vec![]
                };
                Ok(MinigameStep {
                    frame: self.frame(),
                    status: MinigameStatus::Finished(MinigameOutcome {
                        values,
                        grants,
                        host_commands,
                    }),
                    work_units: 2,
                })
            }
            _ => Err(MinigameError::InvalidInput {
                reason: "unsupported input".into(),
            }),
        }
    }
}

impl TimingSession {
    fn frame(&self) -> MinigameFrame {
        let mut values = BTreeMap::new();
        values.insert(self.key_cursor, Value::Int(self.cursor_ms));
        values.insert(self.key_target, Value::Int(self.target_ms));
        MinigameFrame {
            view: self.view_id,
            values,
            cues: Vec::new(),
        }
    }
}

struct MgFixture {
    mg_timing: Id,
    mg_budget: Id,
    mg_forbid: Id,
    param_tol: Id,
    action_stop: Id,
    key_target: Id,
    score_var: Id,
    gold: Id,
    gem: Id,
}

fn build_minigame_engine(store: Option<SaveStore>, config: EngineConfig) -> (Engine, MgFixture) {
    let mut i = Interner::new();
    let prog = ProgramBuilder::new(i.intern("p.mg"))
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
        .build()
        .unwrap();

    let gold = i.intern("cur.gold");
    let gold_var = i.intern("gold_var");
    let gem = i.intern("item.gem");
    let gem_var = i.intern("gem_var");
    let score_var = i.intern("mg_score");
    let eff_give_gem = i.intern("eff.give_gem");
    let mg_timing = i.intern("mg.timing");
    let mg_budget = i.intern("mg.budget");
    let mg_forbid = i.intern("mg.forbid");
    let view_id = i.intern("view.timing");
    let key_cursor = i.intern("k.cursor");
    let key_target = i.intern("k.target");
    let action_stop = i.intern("act.stop");
    let param_tol = i.intern("param.tolerance");

    let sim = SimCatalog::builder()
        .with_currency(CurrencyDef {
            id: gold,
            name_key: i.intern("ng"),
            balance_var: gold_var,
            default_balance: 10,
            max_balance: 10_000,
        })
        .with_item(ItemDef {
            id: gem,
            name_key: i.intern("ngem"),
            description_key: None,
            icon_asset: None,
            count_var: gem_var,
            default_count: 0,
            max_stack: 10,
            base_price: None,
            sell_permille: 0,
        })
        .build()
        .unwrap();

    let mut host_reg = HostRegistry::new();
    host_reg
        .register(eff_give_gem, builtin::give_item(gem))
        .unwrap();

    let mut mg_reg = MinigameRegistry::new();
    mg_reg
        .register(
            mg_timing,
            TimingFactory {
                cfg: TimingConfig {
                    view_id,
                    key_cursor,
                    key_target,
                    action_stop,
                    score_var,
                    reward_currency: gold,
                    bonus_effect: eff_give_gem,
                    forbidden_var: None,
                    over_budget_work: None,
                },
            },
        )
        .unwrap();
    mg_reg
        .register(
            mg_budget,
            TimingFactory {
                cfg: TimingConfig {
                    view_id,
                    key_cursor,
                    key_target,
                    action_stop,
                    score_var,
                    reward_currency: gold,
                    bonus_effect: eff_give_gem,
                    forbidden_var: None,
                    over_budget_work: Some(5_000),
                },
            },
        )
        .unwrap();
    mg_reg
        .register(
            mg_forbid,
            TimingFactory {
                cfg: TimingConfig {
                    view_id,
                    key_cursor,
                    key_target,
                    action_stop,
                    score_var,
                    reward_currency: gold,
                    bonus_effect: eff_give_gem,
                    forbidden_var: Some(gold_var), // catalog-owned var -> forbidden!
                    over_budget_work: None,
                },
            },
        )
        .unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .sim(sim)
        .with_external_var(score_var)
        .with_required_effect(eff_give_gem)
        .host_registry(host_reg)
        .minigame_registry(mg_reg)
        .build();

    let engine = match store {
        Some(s) => Engine::with_save_store(bundle, config, 777, s).unwrap(),
        None => Engine::new(bundle, config, 777).unwrap(),
    };
    (
        engine,
        MgFixture {
            mg_timing,
            mg_budget,
            mg_forbid,
            param_tol,
            action_stop,
            key_target,
            score_var,
            gold,
            gem,
        },
    )
}

// ---------------------------------------------------------------------------
// Minigame acceptance tests
// ---------------------------------------------------------------------------

#[test]
fn minigame_entry_step_finish_outcome_and_rollback_to_pre_entry() {
    let dir = TempDir::new("mg_lifecycle");
    let store = SaveStore::open(&dir.path).unwrap();
    let (mut engine, fx) = build_minigame_engine(Some(store), EngineConfig::default());

    engine.step(EngineCommand::Continue).unwrap();
    let pre_entry_hash = engine.state_hash();

    let mut params = BTreeMap::new();
    params.insert(fx.param_tol, Value::Int(25));

    // Enter minigame
    let start_out = engine
        .step(EngineCommand::StartMinigame {
            id: fx.mg_timing,
            params,
        })
        .unwrap();
    assert_eq!(start_out.mode, Mode::Minigame(fx.mg_timing));
    assert!(matches!(
        start_out.events.as_slice(),
        [EngineEvent::MinigameStarted { minigame }] if *minigame == fx.mg_timing
    ));

    // Save during minigame MUST be rejected (no silently lossy save)!
    assert!(matches!(
        engine
            .step(EngineCommand::Save {
                slot: AUTOSAVE_SLOT
            })
            .unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "Save",
            mode: Mode::Minigame(_)
        }
    ));

    // Story Continue during minigame is illegal.
    assert!(matches!(
        engine.step(EngineCommand::Continue).unwrap_err(),
        RuntimeError::IllegalInMode {
            command: "Continue",
            mode: Mode::Minigame(_)
        }
    ));

    // Tick 0ms to read the deterministically rolled target_ms
    let tick0 = engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 0,
        }))
        .unwrap();
    let target_ms = tick0
        .minigame_frame
        .as_ref()
        .unwrap()
        .values
        .get(&fx.key_target)
        .and_then(Value::as_int)
        .unwrap();
    assert!((100..=300).contains(&target_ms));

    // Advance cursor right onto target_ms and press Stop!
    engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: u32::try_from(target_ms).unwrap(),
        }))
        .unwrap();
    let fin = engine
        .step(EngineCommand::MinigameInput(MinigameInput::Action(
            fx.action_stop,
        )))
        .unwrap();
    assert_eq!(fin.mode, Mode::Story);
    assert_eq!(engine.state().get(fx.score_var), Some(&Value::Int(100)));
    assert_eq!(engine.sim().balance(engine.state(), fx.gold).unwrap(), 60);
    assert_eq!(engine.sim().count(engine.state(), fx.gem).unwrap(), 1);
    assert!(fin
        .events
        .iter()
        .any(|e| matches!(e, EngineEvent::MinigameFinished { .. })));

    // Undo after minigame finishes rolls back to EXACT pre-entry state (including RNG draw)!
    let undone = engine.step(EngineCommand::Undo).unwrap();
    assert_eq!(undone.state_hash, pre_entry_hash);
    assert_eq!(engine.state().get(fx.score_var), None);
    assert_eq!(engine.sim().balance(engine.state(), fx.gold).unwrap(), 10);
    assert_eq!(engine.sim().count(engine.state(), fx.gem).unwrap(), 0);
}

#[test]
fn minigame_budget_exceeded_and_undo_abort_and_forbidden_var_restore_pre_entry() {
    let (mut engine, fx) = build_minigame_engine(None, EngineConfig::default());
    let pre_hash = engine.state_hash();

    // 1. Work-unit budget exceeded aborts cleanly to pre-entry.
    engine
        .step(EngineCommand::StartMinigame {
            id: fx.mg_budget,
            params: BTreeMap::new(),
        })
        .unwrap();
    let err = engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 16,
        }))
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::MinigameBudgetExceeded {
            kind: MinigameBudgetKind::WorkUnitsPerStep,
            ..
        }
    ));
    assert_eq!(engine.mode(), Mode::Story);
    assert_eq!(engine.state_hash(), pre_hash);

    // 2. Undo during minigame aborts to pre-entry.
    engine
        .step(EngineCommand::StartMinigame {
            id: fx.mg_timing,
            params: BTreeMap::new(),
        })
        .unwrap();
    let abort_out = engine.step(EngineCommand::Undo).unwrap();
    assert_eq!(abort_out.mode, Mode::Story);
    assert_eq!(abort_out.state_hash, pre_hash);
    assert!(matches!(
        abort_out.events.as_slice(),
        [EngineEvent::MinigameAborted { minigame }] if *minigame == fx.mg_timing
    ));

    // 3. Outcome trying to overwrite a catalog-owned var is rejected & aborted to pre-entry.
    engine
        .step(EngineCommand::StartMinigame {
            id: fx.mg_forbid,
            params: BTreeMap::new(),
        })
        .unwrap();
    let err = engine
        .step(EngineCommand::MinigameInput(MinigameInput::Action(
            fx.action_stop,
        )))
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::MinigameOutcomeForbiddenVar { .. }
    ));
    assert_eq!(engine.mode(), Mode::Story);
    assert_eq!(engine.state_hash(), pre_hash);
}

// ---------------------------------------------------------------------------
// Save/load coordination tests
// ---------------------------------------------------------------------------

#[test]
fn save_load_roundtrip_generation_monotonicity_and_backup_fallback() {
    let dir = TempDir::new("save_roundtrip");
    let store = SaveStore::open(&dir.path).unwrap();

    let make_engine = |s: SaveStore| {
        let mut i = Interner::new();
        let prog = ProgramBuilder::new(i.intern("p.save"))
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
                i.intern("n_call"),
                Instruction::Call {
                    target: i.intern("lbl.sub"),
                    args: Vec::new(),
                    preserve_stage: false,
                },
            )
            .node(
                i.intern("n_after"),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("t_after"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(i.intern("n_end"), Instruction::End)
            .label(i.intern("lbl.sub"), i.intern("n_sub"))
            .node(
                i.intern("n_sub"),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("t_sub"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(i.intern("n_ret"), Instruction::Return)
            .build()
            .unwrap();

        let gold = i.intern("cur.gold");
        let sim = SimCatalog::builder()
            .with_currency(CurrencyDef {
                id: gold,
                name_key: i.intern("ng"),
                balance_var: i.intern("gold_v"),
                default_balance: 100,
                max_balance: 10_000,
            })
            .build()
            .unwrap();
        let bundle = ContentBundle::builder(prog, i).sim(sim).build();
        (
            Engine::with_save_store(bundle, EngineConfig::default(), 42, s).unwrap(),
            gold,
        )
    };

    let (mut eng, gold) = make_engine(store);
    eng.step(EngineCommand::Continue).unwrap(); // n1
    eng.step(EngineCommand::Continue).unwrap(); // inside Call -> n_sub!
    eng.step(EngineCommand::Grant {
        grants: vec![Grant::Currency {
            currency: gold,
            amount: 250,
        }],
    })
    .unwrap();

    let saved_hash = eng.state_hash();

    // Save 1 (gen = 1)
    let sv1 = eng.step(EngineCommand::Save { slot: 1 }).unwrap();
    assert!(matches!(
        sv1.events.as_slice(),
        [EngineEvent::GameSaved {
            slot: 1,
            generation: 1,
            profile_generation: 1
        }]
    ));

    // Save 2 (gen = 2, rotates gen 1 to .bak)
    let sv2 = eng.step(EngineCommand::Save { slot: 1 }).unwrap();
    assert!(matches!(
        sv2.events.as_slice(),
        [EngineEvent::GameSaved {
            slot: 1,
            generation: 2,
            profile_generation: 2
        }]
    ));

    // Load into a brand-new Engine instance -> hash equal, call stack preserved!
    let store2 = SaveStore::open(&dir.path).unwrap();
    let (mut eng2, gold2) = make_engine(store2);
    let ld = eng2.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert_eq!(ld.state_hash, saved_hash);
    assert!(matches!(
        ld.events.as_slice(),
        [EngineEvent::GameLoaded {
            slot: 1,
            generation: 2,
            source: LoadSource::Primary,
            fell_back: false
        }]
    ));
    assert_eq!(eng2.sim().balance(eng2.state(), gold2).unwrap(), 350);

    // Continue playing after load -> Return lands on n_after!
    let next = eng2.step(EngineCommand::Continue).unwrap();
    assert_eq!(next.frame.as_ref().unwrap().kind, FrameKind::Say);

    // Load existing profile before saving from fresh engine instance (P0-4 guard).
    eng2.load_profile().unwrap();

    // Next save from eng2 must advance to gen = 3 (strictly monotonic).
    let sv3 = eng2.step(EngineCommand::Save { slot: 1 }).unwrap();
    assert!(matches!(
        sv3.events.as_slice(),
        [EngineEvent::GameSaved {
            slot: 1,
            generation: 3,
            ..
        }]
    ));

    // Corrupt primary slot-1.sav -> Load must fall back to backup (gen 2) and report fell_back=true!
    let store_check = SaveStore::open(&dir.path).unwrap();
    fs::write(store_check.slot_path(1), b"corrupted garbage").unwrap();
    let ld_bak = eng2.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert!(matches!(
        ld_bak.events.as_slice(),
        [EngineEvent::GameLoaded {
            slot: 1,
            generation: 2,
            source: LoadSource::Backup,
            fell_back: true
        }]
    ));
}

#[test]
fn load_foreign_or_corrupt_save_rejected_leaving_running_game_untouched() {
    let dir = TempDir::new("foreign_save");

    // Game A has variable `alien_flag` that Game B does not know.
    let mut ia = Interner::new();
    let alien_flag = ia.intern("alien_flag");
    let expr_one = Expr::parse("1", &mut ia).unwrap();
    let prog_a = ProgramBuilder::new(ia.intern("p.shared"))
        .node(
            ia.intern("n1"),
            Instruction::Set {
                name: alien_flag,
                expr: expr_one,
            },
        )
        .node(
            ia.intern("n2"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: ia.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let bundle_a = ContentBundle::builder(prog_a, ia).build();
    let mut eng_a = Engine::with_save_store(
        bundle_a,
        EngineConfig::default(),
        1,
        SaveStore::open(&dir.path).unwrap(),
    )
    .unwrap();
    eng_a.step(EngineCommand::Continue).unwrap();
    eng_a.step(EngineCommand::Save { slot: 0 }).unwrap();

    // Game B does NOT have `alien_flag` in its Interner.
    let mut ib = Interner::new();
    let prog_b = ProgramBuilder::new(ib.intern("p.shared"))
        .node(
            ib.intern("n2"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: ib.intern("t"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let bundle_b = ContentBundle::builder(prog_b, ib).build();
    let mut eng_b = Engine::with_save_store(
        bundle_b,
        EngineConfig::default(),
        2,
        SaveStore::open(&dir.path).unwrap(),
    )
    .unwrap();
    eng_b.step(EngineCommand::Continue).unwrap();

    let hash_before = eng_b.state_hash();
    let interner_len_before = eng_b.interner().len();

    let err = eng_b.step(EngineCommand::Load { slot: 0 }).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::ForeignSaveVariable { ref name } if name == "alien_flag"
    ));
    // Running game and Interner are completely untouched!
    assert_eq!(eng_b.state_hash(), hash_before);
    assert_eq!(eng_b.interner().len(), interner_len_before);
}

#[test]
fn minigame_total_steps_budget_and_deterministic_replay() {
    let cfg = EngineConfig {
        minigame_max_steps: 2,
        ..EngineConfig::default()
    };
    let (mut engine, fx) = build_minigame_engine(None, cfg);
    let pre_hash = engine.state_hash();
    engine
        .step(EngineCommand::StartMinigame {
            id: fx.mg_timing,
            params: BTreeMap::new(),
        })
        .unwrap();
    engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 10,
        }))
        .unwrap();
    engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 10,
        }))
        .unwrap();
    // 3rd step exceeds minigame_max_steps = 2 -> abort to pre-entry!
    let err = engine
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 10,
        }))
        .unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::MinigameBudgetExceeded {
            kind: MinigameBudgetKind::TotalSessionSteps,
            limit: 2,
            actual: 3,
            ..
        }
    ));
    assert_eq!(engine.mode(), Mode::Story);
    assert_eq!(engine.state_hash(), pre_hash);

    // Deterministic replay across two fresh engines running the same minigame sequence.
    let run_once = || {
        let (mut e, f) = build_minigame_engine(None, EngineConfig::default());
        e.step(EngineCommand::StartMinigame {
            id: f.mg_timing,
            params: BTreeMap::new(),
        })
        .unwrap();
        let t0 = e
            .step(EngineCommand::MinigameInput(MinigameInput::Tick {
                elapsed_ms: 150,
            }))
            .unwrap();
        let fin = e
            .step(EngineCommand::MinigameInput(MinigameInput::Action(
                f.action_stop,
            )))
            .unwrap();
        (t0.minigame_frame, fin.state_hash)
    };
    assert_eq!(run_once(), run_once());
}

#[test]
fn save_profile_roundtrip_and_program_hash_mismatch_rejected() {
    let dir = TempDir::new("prof_and_hash");

    // 1. Standalone save_profile / load_profile roundtrip
    let (mut eng1, _) = build_minigame_engine(
        Some(SaveStore::open(&dir.path).unwrap()),
        EngineConfig::default(),
    );
    eng1.step(EngineCommand::Continue).unwrap(); // marks n1 seen in profile
    assert_eq!(eng1.profile().seen_count(), 1);
    let g1 = eng1.save_profile().unwrap();
    assert_eq!(g1, 1);

    let (mut eng2, _) = build_minigame_engine(
        Some(SaveStore::open(&dir.path).unwrap()),
        EngineConfig::default(),
    );
    assert_eq!(eng2.profile().seen_count(), 0);
    let loaded = eng2.load_profile().unwrap();
    assert_eq!(loaded.generation, 1);
    assert_eq!(eng2.profile().seen_count(), 1);

    // 2. Program content_hash mismatch on Load rejected with running game untouched.
    eng1.step(EngineCommand::Save { slot: 5 }).unwrap();

    let mut i_diff = Interner::new();
    let p_diff = ProgramBuilder::new(i_diff.intern("p.mg"))
        .node(
            i_diff.intern("n1"),
            Instruction::Say {
                speaker: None,
                face: None,
                text: i_diff.intern("t1_changed"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .build()
        .unwrap();
    let mut eng_diff = Engine::with_save_store(
        ContentBundle::builder(p_diff, i_diff).build(),
        EngineConfig::default(),
        1,
        SaveStore::open(&dir.path).unwrap(),
    )
    .unwrap();
    let hash_before = eng_diff.state_hash();
    let err = eng_diff.step(EngineCommand::Load { slot: 5 }).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::ForeignSaveVariable { .. }
            | RuntimeError::Story {
                source: vn_story::StoryError::ProgramHashMismatch { .. },
                ..
            }
    ));
    assert_eq!(eng_diff.state_hash(), hash_before);
}

// ===========================================================================
// P0 regression tests
// ===========================================================================

#[test]
fn p0_2_load_reconstructs_resting_say_menu_and_implicit_end_frames() {
    let dir = TempDir::new("p0_2_resume_frame");

    let make_engine = |store: SaveStore| {
        let mut i = Interner::new();
        let prog_id = i.intern("p.resume");
        let flag = i.intern("flag");
        let n_say = i.intern("n_say");
        let n_menu = i.intern("n_menu");
        let n_after = i.intern("n_after");

        let cond_flag = Expr::parse("flag == 1", &mut i).unwrap();
        let set_flag = Expr::parse("1", &mut i).unwrap();

        let prog = ProgramBuilder::new(prog_id)
            .node(
                i.intern("n_init"),
                Instruction::Set {
                    name: flag,
                    expr: set_flag,
                },
            )
            .node(
                n_say,
                Instruction::Say {
                    speaker: Some(i.intern("spk")),
                    face: None,
                    text: i.intern("txt.say"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(
                n_menu,
                Instruction::Menu {
                    text: Some(i.intern("txt.menu")),
                    options: vec![
                        MenuOption {
                            label: i.intern("opt.a"),
                            condition: Some(cond_flag),
                            effects: Vec::new(),
                            target: None,
                        },
                        MenuOption {
                            label: i.intern("opt.b"),
                            condition: None,
                            effects: Vec::new(),
                            target: None,
                        },
                    ],
                },
            )
            .node(
                n_after,
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("txt.after"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .build()
            .unwrap();

        let bundle = ContentBundle::builder(prog, i).build();
        let eng = Engine::with_save_store(bundle, EngineConfig::default(), 7, store).unwrap();
        (eng, n_say, n_menu, n_after)
    };

    let (mut eng1, n_say, n_menu, n_after) = make_engine(SaveStore::open(&dir.path).unwrap());

    // Advance to Say, capture frame, save slot 1.
    let say_out = eng1.step(EngineCommand::Continue).unwrap();
    let pre_save_say = say_out.frame.clone().unwrap();
    assert_eq!(pre_save_say.kind, FrameKind::Say);
    assert_eq!(pre_save_say.node, Some(n_say));
    eng1.step(EngineCommand::Save { slot: 1 }).unwrap();

    // Load slot 1 into fresh engine -> reconstructed frame equals pre-save Say frame,
    // with zero cues and no seen-marking side effects.
    let (mut eng_say, _, _, _) = make_engine(SaveStore::open(&dir.path).unwrap());
    let ld_say = eng_say.step(EngineCommand::Load { slot: 1 }).unwrap();
    assert_eq!(ld_say.frame.as_ref(), Some(&pre_save_say));
    assert_eq!(eng_say.current_frame(), Some(&pre_save_say));
    assert!(ld_say.cues.is_empty());
    assert!(ld_say.visited.is_empty());
    assert_eq!(eng_say.profile().seen_count(), 0);

    // Advancing once from loaded Say moves exactly one step to Menu (no skipped/repeated line).
    let after_say = eng_say.step(EngineCommand::Continue).unwrap();
    assert_eq!(after_say.frame.as_ref().unwrap().kind, FrameKind::Menu);
    assert_eq!(after_say.frame.as_ref().unwrap().node, Some(n_menu));

    // Advance eng1 to Menu, capture frame, save slot 2.
    let menu_out = eng1.step(EngineCommand::Continue).unwrap();
    let pre_save_menu = menu_out.frame.clone().unwrap();
    assert_eq!(pre_save_menu.kind, FrameKind::Menu);
    assert_eq!(pre_save_menu.options.len(), 2);
    eng1.step(EngineCommand::Save { slot: 2 }).unwrap();

    // Load slot 2 into fresh engine -> reconstructed Menu frame equals pre-save Menu frame.
    let (mut eng_menu, _, _, _) = make_engine(SaveStore::open(&dir.path).unwrap());
    let ld_menu = eng_menu.step(EngineCommand::Load { slot: 2 }).unwrap();
    assert_eq!(ld_menu.frame.as_ref(), Some(&pre_save_menu));
    assert_eq!(eng_menu.current_frame(), Some(&pre_save_menu));

    // Choosing option 0 advances exactly one step to n_after.
    let after_menu = eng_menu.step(EngineCommand::Choose(0)).unwrap();
    assert_eq!(after_menu.frame.as_ref().unwrap().kind, FrameKind::Say);
    assert_eq!(after_menu.frame.as_ref().unwrap().node, Some(n_after));

    // Advance eng1 through n_after -> implicit fall-off End, save slot 3, load into fresh engine.
    eng1.step(EngineCommand::Choose(0)).unwrap();
    let end_out = eng1.step(EngineCommand::Continue).unwrap();
    assert_eq!(end_out.frame.as_ref().unwrap().kind, FrameKind::End);
    assert_eq!(end_out.frame.as_ref().unwrap().node, None);
    eng1.step(EngineCommand::Save { slot: 3 }).unwrap();

    let (mut eng_end, _, _, _) = make_engine(SaveStore::open(&dir.path).unwrap());
    let ld_end = eng_end.step(EngineCommand::Load { slot: 3 }).unwrap();
    assert_eq!(ld_end.frame.as_ref().unwrap().kind, FrameKind::End);
    assert_eq!(ld_end.frame.as_ref().unwrap().node, None);
    assert!(matches!(
        eng_end.step(EngineCommand::Continue).unwrap_err(),
        RuntimeError::Story {
            source: vn_story::StoryError::ProgramEnded { node: None },
            ..
        }
    ));
}

#[test]
fn p0_4_fresh_engine_refuses_profile_overwrite_until_loaded_and_attach_resets_flag() {
    let dir = TempDir::new("p0_4_profile_guard");

    let make_engine = |store: SaveStore| {
        let mut i = Interner::new();
        let prog_id = i.intern("p.prof_guard");
        let flag = i.intern("flag");
        let ach_id = i.intern("ach.first");
        let ach_title = i.intern("ach.first.title");

        let set_flag = Expr::parse("1", &mut i).unwrap();
        let ach_cond = Expr::parse("flag == 1", &mut i).unwrap();

        let prog = ProgramBuilder::new(prog_id)
            .node(
                i.intern("n1"),
                Instruction::Set {
                    name: flag,
                    expr: set_flag,
                },
            )
            .node(
                i.intern("n2"),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: i.intern("t1"),
                    args: std::collections::BTreeMap::new(),
                    voice: None,
                },
            )
            .node(i.intern("n3"), Instruction::End)
            .build()
            .unwrap();

        let bundle = ContentBundle::builder(prog, i)
            .achievements(vec![vn_runtime::AchievementDef {
                id: ach_id,
                title_key: ach_title,
                condition: ach_cond,
                reward: Vec::new(),
            }])
            .build();
        let eng = Engine::with_save_store(bundle, EngineConfig::default(), 5, store).unwrap();
        (eng, ach_id)
    };

    // Engine A unlocks achievement and saves profile + slot 1.
    let (mut eng_a, ach_id) = make_engine(SaveStore::open(&dir.path).unwrap());
    eng_a.step(EngineCommand::Continue).unwrap();
    assert!(eng_a.profile().has_achievement(ach_id));
    eng_a.step(EngineCommand::Save { slot: 1 }).unwrap();

    let store_check = SaveStore::open(&dir.path).unwrap();
    let profile_bytes_before = fs::read(store_check.profile_path()).unwrap();
    assert!(!store_check.slot_path(2).exists());

    // Fresh Engine B on same store tries save_profile and Save { slot: 2 } without load_profile.
    let (mut eng_b, _) = make_engine(SaveStore::open(&dir.path).unwrap());
    assert!(matches!(
        eng_b.save_profile().unwrap_err(),
        RuntimeError::ProfileNotLoaded
    ));
    assert_eq!(
        fs::read(store_check.profile_path()).unwrap(),
        profile_bytes_before
    );

    assert!(matches!(
        eng_b.step(EngineCommand::Save { slot: 2 }).unwrap_err(),
        RuntimeError::ProfileNotLoaded
    ));
    assert_eq!(
        fs::read(store_check.profile_path()).unwrap(),
        profile_bytes_before
    );
    assert!(
        !store_check.slot_path(2).exists(),
        "paired Save must not write run slot when profile guard refuses"
    );

    // Engine B loads profile -> achievement preserved, save succeeds.
    eng_b.load_profile().unwrap();
    assert!(eng_b.profile().has_achievement(ach_id));
    let prof_gen = eng_b.save_profile().unwrap();
    assert_eq!(prof_gen, 2);
    eng_b.step(EngineCommand::Save { slot: 2 }).unwrap();
    assert!(store_check.slot_path(2).exists());

    // attach_save_store resets profile_loaded -> saving again without load_profile refuses.
    eng_b.attach_save_store(SaveStore::open(&dir.path).unwrap());
    assert!(matches!(
        eng_b.save_profile().unwrap_err(),
        RuntimeError::ProfileNotLoaded
    ));
}

struct PanickingFactory;

impl MinigameFactory for PanickingFactory {
    fn create(
        &self,
        _params: &BTreeMap<Id, Value>,
        _rng: Rng,
    ) -> Result<Box<dyn MinigameSession>, MinigameError> {
        panic!("factory boom");
    }
}

struct PanickingStepSession;

impl MinigameSession for PanickingStepSession {
    fn step(&mut self, _input: MinigameInput) -> Result<MinigameStep, MinigameError> {
        panic!("step boom");
    }
}

struct PanickingStepFactory;

impl MinigameFactory for PanickingStepFactory {
    fn create(
        &self,
        _params: &BTreeMap<Id, Value>,
        _rng: Rng,
    ) -> Result<Box<dyn MinigameSession>, MinigameError> {
        Ok(Box::new(PanickingStepSession))
    }
}

#[test]
fn p0_8_panicking_minigame_factory_and_step_restore_mode_and_state() {
    let mut i = Interner::new();
    let prog_id = i.intern("p.mg_panic");
    let mg_factory_panic = i.intern("mg.factory_panic");
    let mg_step_panic = i.intern("mg.step_panic");
    let n1 = i.intern("n1");
    let n2 = i.intern("n2");

    let prog = ProgramBuilder::new(prog_id)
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
            Instruction::Say {
                speaker: None,
                face: None,
                text: i.intern("t2"),
                args: std::collections::BTreeMap::new(),
                voice: None,
            },
        )
        .node(i.intern("n_end"), Instruction::End)
        .build()
        .unwrap();

    let mut mg_reg = MinigameRegistry::new();
    mg_reg.register(mg_factory_panic, PanickingFactory).unwrap();
    mg_reg
        .register(mg_step_panic, PanickingStepFactory)
        .unwrap();

    let bundle = ContentBundle::builder(prog, i)
        .minigame_registry(mg_reg)
        .build();
    let mut eng = Engine::new(bundle, EngineConfig::default(), 99).unwrap();

    let out1 = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out1.frame.as_ref().unwrap().node, Some(n1));
    let pre_hash = eng.state_hash();
    let pre_frame = eng.current_frame().cloned();

    // 1. Panicking factory -> typed error, mode stays Story, state bit-identical.
    let err_fac = eng
        .step(EngineCommand::StartMinigame {
            id: mg_factory_panic,
            params: BTreeMap::new(),
        })
        .unwrap_err();
    assert!(matches!(
        err_fac,
        RuntimeError::MinigamePanicked {
            minigame,
            phase: StepPhase::MinigameStart,
            ref message,
        } if minigame == mg_factory_panic && message.contains("factory boom")
    ));
    assert_eq!(eng.mode(), Mode::Story);
    assert_eq!(eng.state_hash(), pre_hash);
    assert_eq!(eng.current_frame().cloned(), pre_frame);

    // 2. Panicking step -> typed error, mode restored to Story, no stuck session, state bit-identical.
    eng.step(EngineCommand::StartMinigame {
        id: mg_step_panic,
        params: BTreeMap::new(),
    })
    .unwrap();
    assert_eq!(eng.mode(), Mode::Minigame(mg_step_panic));

    let err_step = eng
        .step(EngineCommand::MinigameInput(MinigameInput::Tick {
            elapsed_ms: 16,
        }))
        .unwrap_err();
    assert!(matches!(
        err_step,
        RuntimeError::MinigamePanicked {
            minigame,
            phase: StepPhase::MinigameStep,
            ref message,
        } if minigame == mg_step_panic && message.contains("step boom")
    ));
    assert_eq!(eng.mode(), Mode::Story);
    assert_eq!(eng.state_hash(), pre_hash);
    assert_eq!(eng.current_frame().cloned(), pre_frame);

    // Engine remains completely usable after panic recovery.
    let out2 = eng.step(EngineCommand::Continue).unwrap();
    assert_eq!(out2.frame.as_ref().unwrap().node, Some(n2));
}
