//! Pure blocking-instruction [`StoryMachine`] operating over [`vn_state::GameState`]
//! and [`vn_state::PersistentProfile`].

use vn_core::{Id, Value};
use vn_state::{GameState, PersistentProfile};

use crate::error::StoryError;
use crate::program::{CompiledInstruction, CompiledMenuOption, Cue, Effect, Program};
use crate::snapshot::StorySnapshot;

/// Default maximum number of instructions executed in a single [`StoryMachine::advance`] call.
pub const DEFAULT_STEP_LIMIT: usize = 10_000;

/// Default maximum call-stack nesting depth.
pub const DEFAULT_MAX_CALL_DEPTH: usize = 256;

/// Player or runtime input passed to [`StoryMachine::advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    /// Start an unstarted program, or advance past a resting `Say` or `Screen` frame.
    Continue,
    /// Select a visible option by its 0-based visible index at a resting `Menu` frame.
    Choose(usize),
}

impl Input {
    const fn label(self) -> &'static str {
        match self {
            Self::Continue => "Continue",
            Self::Choose(_) => "Choose",
        }
    }
}

/// Kind of blocking [`Frame`] returned by [`StoryMachine::advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameKind {
    /// Dialogue or narration line (`Input::Continue` advances).
    Say,
    /// Player choice menu (`Input::Choose(visible_index)` advances).
    Menu,
    /// Host-defined screen request (`Input::Continue` advances).
    Screen,
    /// Terminal program end (further `advance` returns [`StoryError::ProgramEnded`]).
    End,
}

/// A visible option exposed on a [`FrameKind::Menu`] frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameOption {
    /// 0-based index among currently visible options (passed back in [`Input::Choose`]).
    pub visible_index: usize,
    /// Interned i18n key for the option label.
    pub label: Id,
}

/// Presentation-agnostic, plain-data resting frame produced by [`StoryMachine::advance`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Stable node [`Id`] where the machine is resting (`None` only on implicit
    /// fall-off-the-end termination when a program ends without an `End` or `Return` node).
    pub node: Option<Id>,
    /// Kind of blocking frame.
    pub kind: FrameKind,
    /// Optional speaker [`Id`] (set for `Say` when a speaker is authored).
    pub speaker: Option<Id>,
    /// Optional portrait/face [`Id`] (set for `Say` when authored).
    pub face: Option<Id>,
    /// Optional i18n text key [`Id`] (set for `Say`, and for `Menu` when a prompt is authored).
    pub text: Option<Id>,
    /// Optional screen [`Id`] (set for `Screen`).
    pub screen: Option<Id>,
    /// Visible menu options (non-empty for `Menu`, empty otherwise).
    pub options: Vec<FrameOption>,
}

/// Host command emitted by [`crate::Instruction::Host`] or [`Effect::Host`].
///
/// The optional argument expression is already evaluated into a [`Value`].
/// Host commands are pure output data: they never mutate [`GameState`] or
/// override jump targets inside `vn-story`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCommand {
    /// Interned host effect identifier.
    pub effect: Id,
    /// Evaluated argument value, if an argument expression was authored.
    pub arg: Option<Value>,
}

/// Complete output of a single [`StoryMachine::advance`] step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    /// The blocking frame the machine is now resting on.
    pub frame: Frame,
    /// Presentation-agnostic cues collected in execution order during this step.
    pub cues: Vec<Cue>,
    /// Evaluated host commands collected in execution order during this step.
    pub host_commands: Vec<HostCommand>,
    /// Blocking node [`Id`]s rested on during this step (for history tracking).
    pub visited: Vec<Id>,
}

/// Pure, deterministic blocking-instruction virtual machine over a [`Program`].
///
/// `StoryMachine` owns only the immutable [`Program`], its return-node `call_stack`,
/// and execution limits. Variables, clock, RNG, and current position (`scene`/`anchor`)
/// live in [`GameState`], while monotonic seen-node tracking lives in [`PersistentProfile`].
///
/// # Step Atomicity & Rollback
/// [`StoryMachine::advance`] is transactional: if any evaluation, menu, limit, or
/// state error occurs during a step, [`GameState`], [`PersistentProfile`], the call
/// stack, the ended flag, and the rendered menu snapshot are left bit-identically
/// unchanged. Callers that support player undo/redo should checkpoint [`GameState`]
/// via [`vn_state::Rollback::checkpoint`] **before** calling [`StoryMachine::advance`],
/// pairing it with [`StoryMachine::to_snapshot`] and [`StoryMachine::restore_snapshot`].
#[derive(Debug, Clone)]
pub struct StoryMachine {
    program: Program,
    call_stack: Vec<Id>,
    ended: bool,
    rendered_menu: Option<(Id, Vec<usize>)>,
    step_limit: usize,
    max_call_depth: usize,
}

impl StoryMachine {
    /// Creates a new [`StoryMachine`] with [`DEFAULT_STEP_LIMIT`] (`10_000`) and
    /// [`DEFAULT_MAX_CALL_DEPTH`] (`256`).
    #[must_use]
    pub fn new(program: Program) -> Self {
        Self {
            program,
            call_stack: Vec::new(),
            ended: false,
            rendered_menu: None,
            step_limit: DEFAULT_STEP_LIMIT,
            max_call_depth: DEFAULT_MAX_CALL_DEPTH,
        }
    }

    /// Creates a new [`StoryMachine`] with a custom non-zero `step_limit` and
    /// [`DEFAULT_MAX_CALL_DEPTH`].
    pub fn with_step_limit(program: Program, step_limit: usize) -> Result<Self, StoryError> {
        Self::with_limits(program, step_limit, DEFAULT_MAX_CALL_DEPTH)
    }

    /// Creates a new [`StoryMachine`] with explicit non-zero `step_limit` and
    /// `max_call_depth`.
    pub fn with_limits(
        program: Program,
        step_limit: usize,
        max_call_depth: usize,
    ) -> Result<Self, StoryError> {
        if step_limit == 0 {
            return Err(StoryError::InvalidStepLimit);
        }
        if max_call_depth == 0 {
            return Err(StoryError::InvalidMaxCallDepth);
        }
        Ok(Self {
            program,
            call_stack: Vec::new(),
            ended: false,
            rendered_menu: None,
            step_limit,
            max_call_depth,
        })
    }

    /// Reconstructs a [`StoryMachine`] from a [`Program`] and [`StorySnapshot`]
    /// using default execution limits, validating program ID, content hash,
    /// call-stack depth, and node existence.
    pub fn from_snapshot(program: Program, snapshot: &StorySnapshot) -> Result<Self, StoryError> {
        Self::from_snapshot_with_limits(
            program,
            snapshot,
            DEFAULT_STEP_LIMIT,
            DEFAULT_MAX_CALL_DEPTH,
        )
    }

    /// Reconstructs a [`StoryMachine`] from a [`Program`] and [`StorySnapshot`]
    /// with explicit non-zero execution limits.
    pub fn from_snapshot_with_limits(
        program: Program,
        snapshot: &StorySnapshot,
        step_limit: usize,
        max_call_depth: usize,
    ) -> Result<Self, StoryError> {
        if step_limit == 0 {
            return Err(StoryError::InvalidStepLimit);
        }
        if max_call_depth == 0 {
            return Err(StoryError::InvalidMaxCallDepth);
        }
        let call_stack = snapshot.validate(&program, max_call_depth)?;
        Ok(Self {
            program,
            call_stack,
            ended: snapshot.ended,
            rendered_menu: None,
            step_limit,
            max_call_depth,
        })
    }

    /// Exports the machine's program identity, content hash, and call stack into
    /// a plain-data [`StorySnapshot`].
    #[must_use]
    pub fn to_snapshot(&self) -> StorySnapshot {
        StorySnapshot::from_machine(self)
    }

    /// Validates `snapshot` against the loaded [`Program`] and replaces this
    /// machine's call stack in place.
    ///
    /// On error, the machine is left completely unchanged.
    pub fn restore_snapshot(&mut self, snapshot: &StorySnapshot) -> Result<(), StoryError> {
        let call_stack = snapshot.validate(&self.program, self.max_call_depth)?;
        self.call_stack = call_stack;
        self.ended = snapshot.ended;
        self.rendered_menu = None;
        Ok(())
    }

    /// Returns a shared reference to the loaded [`Program`].
    #[must_use]
    pub const fn program(&self) -> &Program {
        &self.program
    }

    /// Returns the configured per-step instruction limit.
    #[must_use]
    pub const fn step_limit(&self) -> usize {
        self.step_limit
    }

    /// Updates the per-step instruction limit (must be non-zero).
    pub fn set_step_limit(&mut self, step_limit: usize) -> Result<(), StoryError> {
        if step_limit == 0 {
            return Err(StoryError::InvalidStepLimit);
        }
        self.step_limit = step_limit;
        Ok(())
    }

    /// Returns the configured maximum call-stack depth.
    #[must_use]
    pub const fn max_call_depth(&self) -> usize {
        self.max_call_depth
    }

    /// Updates the maximum call-stack depth (must be non-zero).
    pub fn set_max_call_depth(&mut self, max_call_depth: usize) -> Result<(), StoryError> {
        if max_call_depth == 0 {
            return Err(StoryError::InvalidMaxCallDepth);
        }
        self.max_call_depth = max_call_depth;
        Ok(())
    }

    /// Returns the current call-stack nesting depth.
    #[must_use]
    pub fn call_depth(&self) -> usize {
        self.call_stack.len()
    }

    /// Returns the current call stack of return node [`Id`]s (bottom to top).
    #[must_use]
    pub fn call_stack(&self) -> &[Id] {
        &self.call_stack
    }

    /// Returns `true` if the program has terminated (explicitly or via implicit fall-off).
    #[must_use]
    pub const fn is_ended(&self) -> bool {
        self.ended
    }

    /// Returns a clone of the cached rendered-menu visible-option snapshot, if resting on a menu.
    #[must_use]
    pub fn rendered_menu_snapshot(&self) -> Option<(Id, Vec<usize>)> {
        self.rendered_menu.clone()
    }

    /// Restores a previously captured rendered-menu snapshot (used by runtime rollback/error recovery).
    pub fn restore_rendered_menu(&mut self, snapshot: Option<(Id, Vec<usize>)>) {
        self.rendered_menu = snapshot;
    }

    /// Reconstructs the resting blocking [`Frame`] purely from `state` and this machine's
    /// ended state, without executing any instructions, effects, cues, host commands, or
    /// marking any node as seen.
    ///
    /// - Returns `Ok(None)` when the program has not started (`state.anchor().is_none() && !self.ended`).
    /// - Returns `Ok(Some(FrameKind::End))` with `node: None` when the program ended implicitly.
    /// - When resting on a `Menu`, evaluates option conditions against `state` and caches
    ///   the resulting visible-option snapshot so a subsequent [`Input::Choose`] resolves
    ///   against what was rendered.
    pub fn reconstruct_frame(&mut self, state: &GameState) -> Result<Option<Frame>, StoryError> {
        match state.anchor() {
            None => {
                if self.ended {
                    if state.scene() != Some(self.program.id()) {
                        return Err(StoryError::ProgramMismatch {
                            expected: self.program.id(),
                            found: state.scene(),
                        });
                    }
                    self.rendered_menu = None;
                    Ok(Some(Frame {
                        node: None,
                        kind: FrameKind::End,
                        speaker: None,
                        face: None,
                        text: None,
                        screen: None,
                        options: Vec::new(),
                    }))
                } else {
                    self.rendered_menu = None;
                    Ok(None)
                }
            }
            Some(anchor_id) => {
                if state.scene() != Some(self.program.id()) {
                    return Err(StoryError::ProgramMismatch {
                        expected: self.program.id(),
                        found: state.scene(),
                    });
                }
                let anchor_idx = self
                    .program
                    .index_of(anchor_id)
                    .ok_or(StoryError::UnknownNode { node: anchor_id })?;
                let node = self
                    .program
                    .node_at(anchor_idx)
                    .ok_or(StoryError::UnknownNode { node: anchor_id })?;

                match &node.instruction {
                    CompiledInstruction::Say {
                        speaker,
                        face,
                        text,
                    } => {
                        self.rendered_menu = None;
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::Say,
                            speaker: *speaker,
                            face: *face,
                            text: Some(*text),
                            screen: None,
                            options: Vec::new(),
                        }))
                    }
                    CompiledInstruction::Menu { text, options } => {
                        let visible_indices =
                            collect_visible_option_indices(anchor_id, options, state)?;
                        if visible_indices.is_empty() {
                            return Err(StoryError::NoVisibleOptions { node: anchor_id });
                        }
                        let frame_options = visible_indices
                            .iter()
                            .enumerate()
                            .map(|(visible_index, &authored_idx)| FrameOption {
                                visible_index,
                                label: options[authored_idx].label,
                            })
                            .collect();
                        self.rendered_menu = Some((anchor_id, visible_indices));
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::Menu,
                            speaker: None,
                            face: None,
                            text: *text,
                            screen: None,
                            options: frame_options,
                        }))
                    }
                    CompiledInstruction::Screen { screen } => {
                        self.rendered_menu = None;
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::Screen,
                            speaker: None,
                            face: None,
                            text: None,
                            screen: Some(*screen),
                            options: Vec::new(),
                        }))
                    }
                    CompiledInstruction::End | CompiledInstruction::Return => {
                        self.rendered_menu = None;
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::End,
                            speaker: None,
                            face: None,
                            text: None,
                            screen: None,
                            options: Vec::new(),
                        }))
                    }
                    _ => Err(StoryError::InvalidInput {
                        node: Some(anchor_id),
                        expected: "blocking node anchor",
                        received: "reconstruct_frame",
                    }),
                }
            }
        }
    }

    /// Advances the story machine by one blocking step using `input`.
    ///
    /// - If `state.anchor()` is `None`, `Input::Continue` starts execution at
    ///   [`Program::entry`] and sets both `state.scene()` and `state.anchor()`.
    /// - If resting on `Say` or `Screen`, `Input::Continue` advances to the next node.
    /// - If resting on `Menu`, `Input::Choose(visible_index)` applies the chosen
    ///   option's effects in order and jumps to its target (or falls through).
    /// - Non-blocking instructions execute sequentially until resting on `Say`,
    ///   `Menu`, `Screen`, or `End`, or until an error occurs.
    ///
    /// # Seen-Marking Semantics
    /// Resting on a valid `Say` or `Menu` node marks that node ID in `profile`
    /// via [`PersistentProfile::mark_seen`]. Marking happens **only after** all
    /// frame conditions (including menu visibility evaluation and non-empty check)
    /// succeed, so a failing step never marks an invalid node as seen. `Screen`
    /// and `End` nodes are not marked seen.
    pub fn advance(
        &mut self,
        state: &mut GameState,
        profile: &mut PersistentProfile,
        input: Input,
    ) -> Result<StepOutcome, StoryError> {
        let mut trial_state = state.clone();
        let mut trial_profile = profile.clone();
        let mut trial_call_stack = self.call_stack.clone();
        let mut trial_ended = self.ended;
        let mut trial_rendered_menu = self.rendered_menu.clone();

        let outcome = self.advance_inner(
            &mut trial_state,
            &mut trial_profile,
            &mut trial_call_stack,
            &mut trial_ended,
            &mut trial_rendered_menu,
            input,
        )?;

        *state = trial_state;
        *profile = trial_profile;
        self.call_stack = trial_call_stack;
        self.ended = trial_ended;
        self.rendered_menu = trial_rendered_menu;
        Ok(outcome)
    }

    fn advance_inner(
        &self,
        state: &mut GameState,
        profile: &mut PersistentProfile,
        call_stack: &mut Vec<Id>,
        ended: &mut bool,
        rendered_menu: &mut Option<(Id, Vec<usize>)>,
        input: Input,
    ) -> Result<StepOutcome, StoryError> {
        let mut cues = Vec::new();
        let mut host_commands = Vec::new();
        let mut visited = Vec::new();
        let mut steps: usize = 0;

        if *ended {
            return Err(StoryError::ProgramEnded {
                node: state.anchor(),
            });
        }

        // Phase 1: determine the starting node index for this step from current position + input.
        let mut pc: Option<usize> = match state.anchor() {
            None => match input {
                Input::Continue => {
                    call_stack.clear();
                    *rendered_menu = None;
                    Some(self.program.entry_index())
                }
                Input::Choose(_) => {
                    return Err(StoryError::InvalidInput {
                        node: None,
                        expected: "Continue",
                        received: input.label(),
                    });
                }
            },
            Some(anchor_id) => {
                if state.scene() != Some(self.program.id()) {
                    return Err(StoryError::ProgramMismatch {
                        expected: self.program.id(),
                        found: state.scene(),
                    });
                }
                let anchor_idx = self
                    .program
                    .index_of(anchor_id)
                    .ok_or(StoryError::UnknownNode { node: anchor_id })?;
                let resting = self
                    .program
                    .node_at(anchor_idx)
                    .ok_or(StoryError::UnknownNode { node: anchor_id })?;

                match &resting.instruction {
                    CompiledInstruction::Say { .. } | CompiledInstruction::Screen { .. } => {
                        match input {
                            Input::Continue => {
                                *rendered_menu = None;
                                self.next_index(anchor_idx)
                            }
                            Input::Choose(_) => {
                                return Err(StoryError::InvalidInput {
                                    node: Some(anchor_id),
                                    expected: "Continue",
                                    received: input.label(),
                                });
                            }
                        }
                    }
                    CompiledInstruction::Menu { options, .. } => match input {
                        Input::Choose(visible_idx) => {
                            let visible_indices = match rendered_menu {
                                Some((menu_id, indices)) if *menu_id == anchor_id => {
                                    indices.clone()
                                }
                                _ => collect_visible_option_indices(anchor_id, options, state)?,
                            };
                            if visible_indices.is_empty() {
                                return Err(StoryError::NoVisibleOptions { node: anchor_id });
                            }
                            let authored_idx = *visible_indices.get(visible_idx).ok_or(
                                StoryError::ChoiceOutOfRange {
                                    node: anchor_id,
                                    index: visible_idx,
                                    visible_count: visible_indices.len(),
                                },
                            )?;
                            let chosen = &options[authored_idx];

                            for effect in &chosen.effects {
                                if steps >= self.step_limit {
                                    return Err(StoryError::StepLimitExceeded {
                                        limit: self.step_limit,
                                        node: anchor_id,
                                    });
                                }
                                steps += 1;
                                apply_effect(anchor_id, effect, state, &mut host_commands)?;
                            }

                            *rendered_menu = None;
                            match &chosen.target {
                                Some(target) => Some(target.index),
                                None => self.next_index(anchor_idx),
                            }
                        }
                        Input::Continue => {
                            return Err(StoryError::InvalidInput {
                                node: Some(anchor_id),
                                expected: "Choose",
                                received: input.label(),
                            });
                        }
                    },
                    CompiledInstruction::End | CompiledInstruction::Return => {
                        return Err(StoryError::ProgramEnded {
                            node: Some(anchor_id),
                        });
                    }
                    _ => {
                        // A valid machine never rests on a non-blocking instruction unless
                        // external code manually pointed GameState::anchor at one.
                        return Err(StoryError::InvalidInput {
                            node: Some(anchor_id),
                            expected: "blocking node anchor",
                            received: input.label(),
                        });
                    }
                }
            }
        };

        // Phase 2: execute non-blocking instructions until a blocking frame or implicit end.
        while let Some(idx) = pc {
            let node = self
                .program
                .node_at(idx)
                .ok_or(StoryError::StepLimitExceeded {
                    limit: self.step_limit,
                    node: self.program.entry(),
                })?;
            let node_id = node.id;

            if steps >= self.step_limit {
                return Err(StoryError::StepLimitExceeded {
                    limit: self.step_limit,
                    node: node_id,
                });
            }
            steps += 1;

            match &node.instruction {
                CompiledInstruction::Say {
                    speaker,
                    face,
                    text,
                } => {
                    set_position(state, self.program.id(), Some(node_id))?;
                    mark_seen(profile, self.program.id(), node_id)?;
                    visited.push(node_id);
                    *ended = false;
                    *rendered_menu = None;
                    return Ok(StepOutcome {
                        frame: Frame {
                            node: Some(node_id),
                            kind: FrameKind::Say,
                            speaker: *speaker,
                            face: *face,
                            text: Some(*text),
                            screen: None,
                            options: Vec::new(),
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::Menu { text, options } => {
                    let visible_indices = collect_visible_option_indices(node_id, options, state)?;
                    if visible_indices.is_empty() {
                        return Err(StoryError::NoVisibleOptions { node: node_id });
                    }
                    let frame_options = visible_indices
                        .iter()
                        .enumerate()
                        .map(|(visible_index, &authored_idx)| FrameOption {
                            visible_index,
                            label: options[authored_idx].label,
                        })
                        .collect();

                    set_position(state, self.program.id(), Some(node_id))?;
                    mark_seen(profile, self.program.id(), node_id)?;
                    visited.push(node_id);
                    *ended = false;
                    *rendered_menu = Some((node_id, visible_indices));
                    return Ok(StepOutcome {
                        frame: Frame {
                            node: Some(node_id),
                            kind: FrameKind::Menu,
                            speaker: None,
                            face: None,
                            text: *text,
                            screen: None,
                            options: frame_options,
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::Screen { screen } => {
                    set_position(state, self.program.id(), Some(node_id))?;
                    visited.push(node_id);
                    *ended = false;
                    *rendered_menu = None;
                    return Ok(StepOutcome {
                        frame: Frame {
                            node: Some(node_id),
                            kind: FrameKind::Screen,
                            speaker: None,
                            face: None,
                            text: None,
                            screen: Some(*screen),
                            options: Vec::new(),
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::End => {
                    set_position(state, self.program.id(), Some(node_id))?;
                    visited.push(node_id);
                    *ended = true;
                    *rendered_menu = None;
                    return Ok(StepOutcome {
                        frame: Frame {
                            node: Some(node_id),
                            kind: FrameKind::End,
                            speaker: None,
                            face: None,
                            text: None,
                            screen: None,
                            options: Vec::new(),
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::Jump { target } => {
                    pc = Some(target.index);
                }
                CompiledInstruction::JumpIf { condition, target } => {
                    let take = condition
                        .eval_bool(state)
                        .map_err(|source| StoryError::Eval {
                            node: node_id,
                            source,
                        })?;
                    pc = if take {
                        Some(target.index)
                    } else {
                        self.next_index(idx)
                    };
                }
                CompiledInstruction::Call { target } => {
                    if let Some(return_idx) = self.next_index(idx) {
                        if call_stack.len() >= self.max_call_depth {
                            return Err(StoryError::CallStackOverflow {
                                node: Some(node_id),
                                max_depth: self.max_call_depth,
                            });
                        }
                        if let Some(return_node) = self.program.node_at(return_idx) {
                            call_stack.push(return_node.id);
                        }
                    }
                    pc = Some(target.index);
                }
                CompiledInstruction::Return => match call_stack.pop() {
                    Some(return_node_id) => {
                        let return_idx = self.program.index_of(return_node_id).ok_or(
                            StoryError::UnknownNode {
                                node: return_node_id,
                            },
                        )?;
                        pc = Some(return_idx);
                    }
                    None => {
                        set_position(state, self.program.id(), Some(node_id))?;
                        visited.push(node_id);
                        *ended = true;
                        *rendered_menu = None;
                        return Ok(StepOutcome {
                            frame: Frame {
                                node: Some(node_id),
                                kind: FrameKind::End,
                                speaker: None,
                                face: None,
                                text: None,
                                screen: None,
                                options: Vec::new(),
                            },
                            cues,
                            host_commands,
                            visited,
                        });
                    }
                },
                CompiledInstruction::Set { name, expr } => {
                    let value = expr.eval(state).map_err(|source| StoryError::Eval {
                        node: node_id,
                        source,
                    })?;
                    state.set(*name, value).map_err(|source| StoryError::Eval {
                        node: node_id,
                        source,
                    })?;
                    pc = self.next_index(idx);
                }
                CompiledInstruction::Cue(cue) => {
                    cues.push(*cue);
                    pc = self.next_index(idx);
                }
                CompiledInstruction::Host { effect, arg } => {
                    let evaluated = match arg {
                        Some(expr) => {
                            Some(expr.eval(state).map_err(|source| StoryError::Eval {
                                node: node_id,
                                source,
                            })?)
                        }
                        None => None,
                    };
                    host_commands.push(HostCommand {
                        effect: *effect,
                        arg: evaluated,
                    });
                    pc = self.next_index(idx);
                }
            }
        }

        // Fell off the end of the node list: implicit end.
        set_position(state, self.program.id(), None)?;
        *ended = true;
        *rendered_menu = None;
        Ok(StepOutcome {
            frame: Frame {
                node: None,
                kind: FrameKind::End,
                speaker: None,
                face: None,
                text: None,
                screen: None,
                options: Vec::new(),
            },
            cues,
            host_commands,
            visited,
        })
    }

    fn next_index(&self, current: usize) -> Option<usize> {
        let next = current + 1;
        (next < self.program.node_count()).then_some(next)
    }
}

fn collect_visible_option_indices(
    node_id: Id,
    options: &[CompiledMenuOption],
    state: &GameState,
) -> Result<Vec<usize>, StoryError> {
    let mut visible = Vec::with_capacity(options.len());
    for (idx, opt) in options.iter().enumerate() {
        let is_visible = match &opt.condition {
            Some(cond) => cond.eval_bool(state).map_err(|source| StoryError::Eval {
                node: node_id,
                source,
            })?,
            None => true,
        };
        if is_visible {
            visible.push(idx);
        }
    }
    Ok(visible)
}

fn apply_effect(
    node_id: Id,
    effect: &Effect,
    state: &mut GameState,
    host_commands: &mut Vec<HostCommand>,
) -> Result<(), StoryError> {
    match effect {
        Effect::Set { name, expr } => {
            let value = expr.eval(state).map_err(|source| StoryError::Eval {
                node: node_id,
                source,
            })?;
            state.set(*name, value).map_err(|source| StoryError::Eval {
                node: node_id,
                source,
            })?;
        }
        Effect::Host { effect, arg } => {
            let evaluated = match arg {
                Some(expr) => Some(expr.eval(state).map_err(|source| StoryError::Eval {
                    node: node_id,
                    source,
                })?),
                None => None,
            };
            host_commands.push(HostCommand {
                effect: *effect,
                arg: evaluated,
            });
        }
    }
    Ok(())
}

fn set_position(state: &mut GameState, scene: Id, anchor: Option<Id>) -> Result<(), StoryError> {
    state
        .set_position(Some(scene), anchor)
        .map_err(|source| StoryError::State {
            node: anchor,
            source,
        })
}

fn mark_seen(profile: &mut PersistentProfile, program: Id, node: Id) -> Result<(), StoryError> {
    profile
        .mark_seen(program, node)
        .map(|_| ())
        .map_err(|source| StoryError::State {
            node: Some(node),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{Instruction, ProgramBuilder};

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn zero_limits_are_rejected() {
        let prog = ProgramBuilder::new(id(1))
            .node(id(10), Instruction::End)
            .build()
            .unwrap();

        assert_eq!(
            StoryMachine::with_step_limit(prog.clone(), 0).unwrap_err(),
            StoryError::InvalidStepLimit
        );
        assert_eq!(
            StoryMachine::with_limits(prog.clone(), 10, 0).unwrap_err(),
            StoryError::InvalidMaxCallDepth
        );

        let mut vm = StoryMachine::new(prog);
        assert_eq!(vm.set_step_limit(0), Err(StoryError::InvalidStepLimit));
        assert_eq!(
            vm.set_max_call_depth(0),
            Err(StoryError::InvalidMaxCallDepth)
        );
    }

    #[test]
    fn screen_frame_carries_screen_id_and_does_not_mark_seen() {
        let prog = ProgramBuilder::new(id(1))
            .node(id(10), Instruction::Screen { screen: id(77) })
            .node(id(20), Instruction::End)
            .build()
            .unwrap();

        let mut vm = StoryMachine::new(prog);
        let mut state = GameState::new(1);
        let mut profile = PersistentProfile::new();

        let out = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(out.frame.kind, FrameKind::Screen);
        assert_eq!(out.frame.node, Some(id(10)));
        assert_eq!(out.frame.screen, Some(id(77)));
        assert_eq!(out.visited, vec![id(10)]);
        assert!(!profile.has_seen(id(1), id(10)));

        let out2 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(out2.frame.kind, FrameKind::End);
        assert_eq!(out2.frame.node, Some(id(20)));
        assert!(!profile.has_seen(id(1), id(20)));
        assert_eq!(
            vm.advance(&mut state, &mut profile, Input::Continue)
                .unwrap_err(),
            StoryError::ProgramEnded { node: Some(id(20)) }
        );
    }

    #[test]
    fn implicit_falloff_end_clears_anchor_and_returns_none_node() {
        let prog = ProgramBuilder::new(id(1))
            .node(
                id(10),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(50),
                },
            )
            .build()
            .unwrap();

        let mut vm = StoryMachine::new(prog);
        let mut state = GameState::new(1);
        let mut profile = PersistentProfile::new();

        let out1 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(out1.frame.kind, FrameKind::Say);
        assert_eq!(state.anchor(), Some(id(10)));

        let out2 = vm
            .advance(&mut state, &mut profile, Input::Continue)
            .unwrap();
        assert_eq!(out2.frame.kind, FrameKind::End);
        assert_eq!(out2.frame.node, None);
        assert!(out2.visited.is_empty());
        assert_eq!(state.scene(), Some(id(1)));
        assert_eq!(state.anchor(), None);
    }
}
