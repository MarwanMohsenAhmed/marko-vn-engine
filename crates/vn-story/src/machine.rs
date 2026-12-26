//! Pure blocking-instruction [`StoryMachine`] operating over [`vn_state::GameState`]
//! and [`vn_state::PersistentProfile`].

use std::collections::BTreeMap;

use vn_core::{Error as CoreError, Expr, Id, Value, VarLookup};
use vn_state::{GameState, PersistentProfile, StageActor};

use crate::error::StoryError;
use crate::program::{CompiledInstruction, CompiledMenuOption, Cue, Effect, Program};
use crate::snapshot::{ActiveCallFrame, CallFrame, StorySnapshot};

/// Default maximum number of instructions executed in a single [`StoryMachine::advance`] call.
pub const DEFAULT_STEP_LIMIT: usize = 10_000;

/// Default maximum call-stack nesting depth.
pub const DEFAULT_MAX_CALL_DEPTH: usize = 256;

/// Player or runtime input passed to [`StoryMachine::advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    /// Start an unstarted program, or advance past a resting `Say`, `Screen`, or `MinigameRequest` frame.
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
    /// Host-registered minigame launch request (`Input::Continue` advances).
    MinigameRequest,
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
    /// Evaluated named interpolation arguments for `Say` (empty otherwise).
    pub text_args: BTreeMap<Id, Value>,
    /// Optional voice-line asset/cue [`Id`] (set for `Say` when authored).
    pub voice: Option<Id>,
    /// Optional screen [`Id`] (set for `Screen`).
    pub screen: Option<Id>,
    /// Optional minigame [`Id`] (set for `MinigameRequest`).
    pub minigame: Option<Id>,
    /// Evaluated entry parameters for `MinigameRequest` (empty otherwise).
    pub minigame_params: BTreeMap<Id, Value>,
    /// Visible menu options (non-empty for `Menu`, empty otherwise).
    pub options: Vec<FrameOption>,
}

/// Host command emitted by [`crate::Instruction::Host`] or [`Effect::Host`].
///
/// Argument expressions are already evaluated into [`Value`]s in deterministic
/// ascending [`Id`] order. Host commands are pure output data: they never mutate
/// [`GameState`] or override jump targets inside `vn-story`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCommand {
    /// Interned host effect identifier.
    pub effect: Id,
    /// Evaluated named arguments in deterministic ascending [`Id`] order.
    pub args: BTreeMap<Id, Value>,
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

/// Variable lookup view that resolves the active call frame's scoped locals first,
/// falling back to global [`GameState`] variables.
struct ScopedVars<'a> {
    locals: Option<&'a BTreeMap<Id, Value>>,
    state: &'a GameState,
}

impl VarLookup for ScopedVars<'_> {
    fn get(&self, id: Id) -> Option<&Value> {
        if let Some(locals) = self.locals {
            if let Some(val) = locals.get(&id) {
                return Some(val);
            }
        }
        self.state.get(id)
    }
}

/// Pure, deterministic blocking-instruction virtual machine over a [`Program`].
///
/// `StoryMachine` owns the immutable [`Program`], its subroutine `call_stack`
/// (return node, frame-scoped locals, and optional preserved stage), and execution
/// limits. Global variables, stage, clues, clock, RNG, and current position
/// (`scene`/`anchor`) live in [`GameState`], while monotonic seen-node tracking
/// lives in [`PersistentProfile`].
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
    call_stack: Vec<ActiveCallFrame>,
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
    /// using strict validation (including exact [`Program::content_hash`] match)
    /// and default execution limits.
    pub fn from_snapshot(program: Program, snapshot: &StorySnapshot) -> Result<Self, StoryError> {
        Self::from_snapshot_with_limits(
            program,
            snapshot,
            DEFAULT_STEP_LIMIT,
            DEFAULT_MAX_CALL_DEPTH,
        )
    }

    /// Reconstructs a [`StoryMachine`] from a [`Program`] and [`StorySnapshot`]
    /// using strict validation and explicit non-zero execution limits.
    pub fn from_snapshot_with_limits(
        program: Program,
        snapshot: &StorySnapshot,
        step_limit: usize,
        max_call_depth: usize,
    ) -> Result<Self, StoryError> {
        Self::from_snapshot_internal(program, snapshot, step_limit, max_call_depth, true)
    }

    /// Reconstructs a [`StoryMachine`] from a patched [`Program`] and [`StorySnapshot`]
    /// using patch-tolerant validation ([`StorySnapshot::validate_compatible`])
    /// and default execution limits.
    pub fn from_snapshot_compatible(
        program: Program,
        snapshot: &StorySnapshot,
    ) -> Result<Self, StoryError> {
        Self::from_snapshot_compatible_with_limits(
            program,
            snapshot,
            DEFAULT_STEP_LIMIT,
            DEFAULT_MAX_CALL_DEPTH,
        )
    }

    /// Reconstructs a [`StoryMachine`] from a patched [`Program`] and [`StorySnapshot`]
    /// using patch-tolerant validation and explicit non-zero execution limits.
    pub fn from_snapshot_compatible_with_limits(
        program: Program,
        snapshot: &StorySnapshot,
        step_limit: usize,
        max_call_depth: usize,
    ) -> Result<Self, StoryError> {
        Self::from_snapshot_internal(program, snapshot, step_limit, max_call_depth, false)
    }

    fn from_snapshot_internal(
        program: Program,
        snapshot: &StorySnapshot,
        step_limit: usize,
        max_call_depth: usize,
        require_hash_match: bool,
    ) -> Result<Self, StoryError> {
        if step_limit == 0 {
            return Err(StoryError::InvalidStepLimit);
        }
        if max_call_depth == 0 {
            return Err(StoryError::InvalidMaxCallDepth);
        }
        let call_stack =
            snapshot.validate_internal(&program, max_call_depth, require_hash_match)?;
        Ok(Self {
            program,
            call_stack,
            ended: snapshot.ended,
            rendered_menu: None,
            step_limit,
            max_call_depth,
        })
    }

    /// Exports the machine's program identity, content hash, call stack (including
    /// frame-scoped locals and saved stages), and ended flag into a [`StorySnapshot`].
    #[must_use]
    pub fn to_snapshot(&self) -> StorySnapshot {
        StorySnapshot::from_machine(self)
    }

    /// Strictly validates `snapshot` against the loaded [`Program`] and replaces this
    /// machine's call stack and ended flag in place.
    ///
    /// On error, the machine is left completely unchanged.
    pub fn restore_snapshot(&mut self, snapshot: &StorySnapshot) -> Result<(), StoryError> {
        let call_stack = snapshot.validate_internal(&self.program, self.max_call_depth, true)?;
        self.call_stack = call_stack;
        self.ended = snapshot.ended;
        self.rendered_menu = None;
        Ok(())
    }

    /// Patch-tolerantly validates `snapshot` against the loaded [`Program`] and
    /// replaces this machine's call stack and ended flag in place.
    ///
    /// On error, the machine is left completely unchanged.
    pub fn restore_snapshot_compatible(
        &mut self,
        snapshot: &StorySnapshot,
    ) -> Result<(), StoryError> {
        let call_stack = snapshot.validate_internal(&self.program, self.max_call_depth, false)?;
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

    /// Returns the current call stack as plain-data [`CallFrame`] DTOs (bottom to top).
    #[must_use]
    pub fn call_stack(&self) -> Vec<CallFrame> {
        self.call_stack
            .iter()
            .map(ActiveCallFrame::to_dto)
            .collect()
    }

    /// Returns the active (top) call frame's local variable map, or `None` at top-level.
    #[must_use]
    pub fn current_locals(&self) -> Option<&BTreeMap<Id, Value>> {
        self.call_stack.last().map(|f| &f.locals)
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
    /// active call frame and ended state, without executing any instructions, effects,
    /// cues, host commands, or marking any node as seen.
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
                    Ok(Some(empty_frame(None, FrameKind::End)))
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
                let scope = ScopedVars {
                    locals: self.call_stack.last().map(|f| &f.locals),
                    state,
                };

                match &node.instruction {
                    CompiledInstruction::Say {
                        speaker,
                        face,
                        text,
                        args,
                        voice,
                    } => {
                        let text_args = eval_expr_map(anchor_id, args, &scope)?;
                        self.rendered_menu = None;
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::Say,
                            speaker: *speaker,
                            face: *face,
                            text: Some(*text),
                            text_args,
                            voice: *voice,
                            screen: None,
                            minigame: None,
                            minigame_params: BTreeMap::new(),
                            options: Vec::new(),
                        }))
                    }
                    CompiledInstruction::Menu { text, options } => {
                        let visible_indices =
                            collect_visible_option_indices(anchor_id, options, &scope)?;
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
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: None,
                            minigame: None,
                            minigame_params: BTreeMap::new(),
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
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: Some(*screen),
                            minigame: None,
                            minigame_params: BTreeMap::new(),
                            options: Vec::new(),
                        }))
                    }
                    CompiledInstruction::StartMinigame { minigame, params } => {
                        let minigame_params = eval_expr_map(anchor_id, params, &scope)?;
                        self.rendered_menu = None;
                        Ok(Some(Frame {
                            node: Some(anchor_id),
                            kind: FrameKind::MinigameRequest,
                            speaker: None,
                            face: None,
                            text: None,
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: None,
                            minigame: Some(*minigame),
                            minigame_params,
                            options: Vec::new(),
                        }))
                    }
                    CompiledInstruction::End | CompiledInstruction::Return => {
                        self.rendered_menu = None;
                        Ok(Some(empty_frame(Some(anchor_id), FrameKind::End)))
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
        call_stack: &mut Vec<ActiveCallFrame>,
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
                    CompiledInstruction::Say { .. }
                    | CompiledInstruction::Screen { .. }
                    | CompiledInstruction::StartMinigame { .. } => match input {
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
                    },
                    CompiledInstruction::Menu { options, .. } => match input {
                        Input::Choose(visible_idx) => {
                            let visible_indices = match rendered_menu {
                                Some((menu_id, indices)) if *menu_id == anchor_id => {
                                    indices.clone()
                                }
                                _ => {
                                    let scope = ScopedVars {
                                        locals: call_stack.last().map(|f| &f.locals),
                                        state,
                                    };
                                    collect_visible_option_indices(anchor_id, options, &scope)?
                                }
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
                                apply_effect(
                                    anchor_id,
                                    effect,
                                    call_stack.last().map(|f| &f.locals),
                                    state,
                                    &mut host_commands,
                                )?;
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
                    args,
                    voice,
                } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let text_args = eval_expr_map(node_id, args, &scope)?;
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
                            text_args,
                            voice: *voice,
                            screen: None,
                            minigame: None,
                            minigame_params: BTreeMap::new(),
                            options: Vec::new(),
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::Menu { text, options } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let visible_indices = collect_visible_option_indices(node_id, options, &scope)?;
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
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: None,
                            minigame: None,
                            minigame_params: BTreeMap::new(),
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
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: Some(*screen),
                            minigame: None,
                            minigame_params: BTreeMap::new(),
                            options: Vec::new(),
                        },
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::StartMinigame { minigame, params } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let minigame_params = eval_expr_map(node_id, params, &scope)?;
                    set_position(state, self.program.id(), Some(node_id))?;
                    visited.push(node_id);
                    *ended = false;
                    *rendered_menu = None;
                    return Ok(StepOutcome {
                        frame: Frame {
                            node: Some(node_id),
                            kind: FrameKind::MinigameRequest,
                            speaker: None,
                            face: None,
                            text: None,
                            text_args: BTreeMap::new(),
                            voice: None,
                            screen: None,
                            minigame: Some(*minigame),
                            minigame_params,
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
                        frame: empty_frame(Some(node_id), FrameKind::End),
                        cues,
                        host_commands,
                        visited,
                    });
                }
                CompiledInstruction::Jump { target } => {
                    pc = Some(target.index);
                }
                CompiledInstruction::JumpIf { condition, target } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let take = condition
                        .eval_bool(&scope)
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
                CompiledInstruction::Switch {
                    expr,
                    cases,
                    default,
                } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let subject = expr.eval(&scope).map_err(|source| StoryError::Eval {
                        node: node_id,
                        source,
                    })?;
                    let mut matched_target = None;
                    for case in cases {
                        let candidate =
                            case.value.eval(&scope).map_err(|source| StoryError::Eval {
                                node: node_id,
                                source,
                            })?;
                        let is_match =
                            subject
                                .expr_eq(&candidate)
                                .map_err(|source| StoryError::Eval {
                                    node: node_id,
                                    source,
                                })?;
                        if is_match {
                            matched_target = Some(case.target.index);
                            break;
                        }
                    }
                    pc = match matched_target {
                        Some(target_idx) => Some(target_idx),
                        None => match default {
                            Some(def_target) => Some(def_target.index),
                            None => self.next_index(idx),
                        },
                    };
                }
                CompiledInstruction::Call {
                    target,
                    params,
                    args,
                    preserve_stage,
                } => {
                    // Evaluate arguments in the caller's scope before pushing the new frame.
                    let mut locals = BTreeMap::new();
                    {
                        let scope = ScopedVars {
                            locals: call_stack.last().map(|f| &f.locals),
                            state,
                        };
                        for (&param_id, arg_expr) in params.iter().zip(args.iter()) {
                            let val = arg_expr.eval(&scope).map_err(|source| StoryError::Eval {
                                node: node_id,
                                source,
                            })?;
                            locals.insert(param_id, val);
                        }
                    }

                    let return_node = self
                        .next_index(idx)
                        .and_then(|r| self.program.node_at(r).map(|n| n.id));

                    // Pure tail-call optimization only when no return node, no locals, and no stage preservation.
                    let needs_frame =
                        return_node.is_some() || !locals.is_empty() || *preserve_stage;
                    if needs_frame {
                        if call_stack.len() >= self.max_call_depth {
                            return Err(StoryError::CallStackOverflow {
                                node: Some(node_id),
                                max_depth: self.max_call_depth,
                            });
                        }
                        let saved_stage = if *preserve_stage {
                            cues.push(Cue::PushStage);
                            Some(state.stage().clone())
                        } else {
                            None
                        };
                        call_stack.push(ActiveCallFrame {
                            return_node,
                            locals,
                            saved_stage,
                        });
                    }
                    pc = Some(target.index);
                }
                CompiledInstruction::Return => match call_stack.pop() {
                    Some(frame) => {
                        if let Some(saved_stage) = frame.saved_stage {
                            *state.stage_mut() = saved_stage;
                            cues.push(Cue::PopStage);
                        }
                        match frame.return_node {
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
                                    frame: empty_frame(Some(node_id), FrameKind::End),
                                    cues,
                                    host_commands,
                                    visited,
                                });
                            }
                        }
                    }
                    None => {
                        set_position(state, self.program.id(), Some(node_id))?;
                        visited.push(node_id);
                        *ended = true;
                        *rendered_menu = None;
                        return Ok(StepOutcome {
                            frame: empty_frame(Some(node_id), FrameKind::End),
                            cues,
                            host_commands,
                            visited,
                        });
                    }
                },
                CompiledInstruction::Set { name, expr } => {
                    let value = {
                        let scope = ScopedVars {
                            locals: call_stack.last().map(|f| &f.locals),
                            state,
                        };
                        expr.eval(&scope).map_err(|source| StoryError::Eval {
                            node: node_id,
                            source,
                        })?
                    };
                    state.set(*name, value).map_err(|source| StoryError::Eval {
                        node: node_id,
                        source,
                    })?;
                    pc = self.next_index(idx);
                }
                CompiledInstruction::Let { name, expr } => {
                    let value = {
                        let scope = ScopedVars {
                            locals: call_stack.last().map(|f| &f.locals),
                            state,
                        };
                        expr.eval(&scope).map_err(|source| StoryError::Eval {
                            node: node_id,
                            source,
                        })?
                    };
                    if matches!(value, Value::Id(id) if !id.is_valid()) {
                        return Err(StoryError::Eval {
                            node: node_id,
                            source: CoreError::InvalidArgument {
                                message: "local variable value cannot be Id::INVALID (0)"
                                    .to_string(),
                            },
                        });
                    }
                    let frame = call_stack
                        .last_mut()
                        .ok_or(StoryError::NoActiveCallFrame { node: node_id })?;
                    frame.locals.insert(*name, value);
                    pc = self.next_index(idx);
                }
                CompiledInstruction::AddVar { name, delta } => {
                    apply_add_var(
                        node_id,
                        *name,
                        delta,
                        call_stack.last().map(|f| &f.locals),
                        state,
                    )?;
                    pc = self.next_index(idx);
                }
                CompiledInstruction::Cue(cue) => {
                    apply_cue_to_stage(node_id, *cue, state)?;
                    cues.push(*cue);
                    pc = self.next_index(idx);
                }
                CompiledInstruction::Host { effect, args } => {
                    let scope = ScopedVars {
                        locals: call_stack.last().map(|f| &f.locals),
                        state,
                    };
                    let evaluated = eval_expr_map(node_id, args, &scope)?;
                    host_commands.push(HostCommand {
                        effect: *effect,
                        args: evaluated,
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
            frame: empty_frame(None, FrameKind::End),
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

fn empty_frame(node: Option<Id>, kind: FrameKind) -> Frame {
    Frame {
        node,
        kind,
        speaker: None,
        face: None,
        text: None,
        text_args: BTreeMap::new(),
        voice: None,
        screen: None,
        minigame: None,
        minigame_params: BTreeMap::new(),
        options: Vec::new(),
    }
}

fn eval_expr_map(
    node_id: Id,
    exprs: &BTreeMap<Id, Expr>,
    scope: &ScopedVars<'_>,
) -> Result<BTreeMap<Id, Value>, StoryError> {
    let mut out = BTreeMap::new();
    for (&key, expr) in exprs {
        let val = expr.eval(scope).map_err(|source| StoryError::Eval {
            node: node_id,
            source,
        })?;
        out.insert(key, val);
    }
    Ok(out)
}

fn collect_visible_option_indices(
    node_id: Id,
    options: &[CompiledMenuOption],
    scope: &ScopedVars<'_>,
) -> Result<Vec<usize>, StoryError> {
    let mut visible = Vec::with_capacity(options.len());
    for (idx, opt) in options.iter().enumerate() {
        let is_visible = match &opt.condition {
            Some(cond) => cond.eval_bool(scope).map_err(|source| StoryError::Eval {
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

fn apply_add_var(
    node_id: Id,
    name: Id,
    delta_expr: &Expr,
    locals: Option<&BTreeMap<Id, Value>>,
    state: &mut GameState,
) -> Result<(), StoryError> {
    let delta_val = {
        let scope = ScopedVars { locals, state };
        delta_expr.eval(&scope).map_err(|source| StoryError::Eval {
            node: node_id,
            source,
        })?
    };
    let delta = delta_val.as_int().ok_or_else(|| StoryError::Eval {
        node: node_id,
        source: CoreError::TypeMismatch {
            expected: "Int",
            found: delta_val.type_name(),
            context: "AddVar delta",
        },
    })?;
    state
        .add_int(name, delta)
        .map_err(|source| StoryError::Eval {
            node: node_id,
            source,
        })?;
    Ok(())
}

fn apply_effect(
    node_id: Id,
    effect: &Effect,
    locals: Option<&BTreeMap<Id, Value>>,
    state: &mut GameState,
    host_commands: &mut Vec<HostCommand>,
) -> Result<(), StoryError> {
    match effect {
        Effect::Set { name, expr } => {
            let value = {
                let scope = ScopedVars { locals, state };
                expr.eval(&scope).map_err(|source| StoryError::Eval {
                    node: node_id,
                    source,
                })?
            };
            state.set(*name, value).map_err(|source| StoryError::Eval {
                node: node_id,
                source,
            })?;
        }
        Effect::AddVar { name, delta } => {
            apply_add_var(node_id, *name, delta, locals, state)?;
        }
        Effect::Host { effect, args } => {
            let scope = ScopedVars { locals, state };
            let evaluated = eval_expr_map(node_id, args, &scope)?;
            host_commands.push(HostCommand {
                effect: *effect,
                args: evaluated,
            });
        }
    }
    Ok(())
}

fn apply_cue_to_stage(node_id: Id, cue: Cue, state: &mut GameState) -> Result<(), StoryError> {
    let stage = state.stage_mut();
    match cue {
        Cue::Background { asset } => {
            stage
                .set_background(Some(asset))
                .map_err(|source| StoryError::State {
                    node: Some(node_id),
                    source,
                })?
        }
        Cue::Scene { asset } => {
            stage.hide_all_actors();
            stage
                .set_background(Some(asset))
                .map_err(|source| StoryError::State {
                    node: Some(node_id),
                    source,
                })?;
        }
        Cue::Show {
            actor,
            asset,
            layer,
            x,
            y,
        } => {
            stage
                .show_actor(actor, StageActor { asset, layer, x, y })
                .map_err(|source| StoryError::State {
                    node: Some(node_id),
                    source,
                })?;
        }
        Cue::Hide { actor } => {
            let _ = stage.hide_actor(actor);
        }
        Cue::HideAll => {
            stage.hide_all_actors();
        }
        Cue::Audio { channel, cue } => {
            stage
                .set_audio(channel, cue)
                .map_err(|source| StoryError::State {
                    node: Some(node_id),
                    source,
                })?;
        }
        Cue::StopAudio { channel } => {
            let _ = stage.stop_audio(channel);
        }
        Cue::PushStage | Cue::PopStage => {}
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
                    args: BTreeMap::new(),
                    voice: None,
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
