//! Immutable, validated story [`Program`] content, instructions, cues, and canonical hashing.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{BinOp, BuiltinFn, Expr, Id, NodeId, NodeKind, StateHasher, UnaryOp};

use crate::error::ProgramError;

/// Domain separation tag for [`Program::content_hash`].
const PROGRAM_HASH_DOMAIN: &[u8] = b"vn-story:Program:v2";

/// Authored label definition mapping a label [`Id`] to a target node [`Id`]
/// with optional formal parameter [`Id`]s for parameterized subroutine calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelDef {
    /// Stable label identifier.
    pub label: Id,
    /// Target node identifier where this label points.
    pub target: Id,
    /// Formal parameter variable [`Id`]s bound as frame-scoped locals on `Call`.
    /// Must contain valid, distinct [`Id`]s.
    pub params: Vec<Id>,
}

impl LabelDef {
    /// Creates a parameterless [`LabelDef`] mapping `label -> target`.
    #[must_use]
    pub const fn new(label: Id, target: Id) -> Self {
        Self {
            label,
            target,
            params: Vec::new(),
        }
    }

    /// Creates a parameterized [`LabelDef`] mapping `label -> target` with formal `params`.
    #[must_use]
    pub const fn with_params(label: Id, target: Id, params: Vec<Id>) -> Self {
        Self {
            label,
            target,
            params,
        }
    }
}

/// Presentation-agnostic output cue emitted by a [`Program`].
///
/// Cues are pure data returned in [`crate::StepOutcome::cues`] and mirrored into
/// [`vn_state::GameState::stage_mut`] during execution so rollback and snapshots
/// preserve presentation state deterministically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cue {
    /// Switch the scene background asset (keeping currently shown actors).
    Background {
        /// Interned background asset identifier.
        asset: Id,
    },
    /// Replace the scene background asset and clear all currently shown actors.
    Scene {
        /// Interned background asset identifier.
        asset: Id,
    },
    /// Show or reposition an actor sprite on a logical layer and virtual coordinates.
    Show {
        /// Interned actor identifier.
        actor: Id,
        /// Interned sprite/pose asset identifier.
        asset: Id,
        /// Logical z-ordering layer.
        layer: i32,
        /// Logical horizontal coordinate.
        x: i32,
        /// Logical vertical coordinate.
        y: i32,
    },
    /// Hide a specific actor.
    Hide {
        /// Interned actor identifier.
        actor: Id,
    },
    /// Hide all currently shown actors.
    HideAll,
    /// Play an audio cue on a named channel (e.g. BGM, SFX, voice).
    Audio {
        /// Interned audio channel identifier.
        channel: Id,
        /// Interned audio cue/track identifier.
        cue: Id,
    },
    /// Stop playback on a named audio channel.
    StopAudio {
        /// Interned audio channel identifier.
        channel: Id,
    },
    /// Signal that the current presentation stage was pushed onto a call frame stack.
    PushStage,
    /// Signal that a previously pushed presentation stage was restored on `Return`.
    PopStage,
}

/// Side effect executed in authored order when a [`MenuOption`] is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Evaluate `expr` against the current variable scope and store the result in global `name`.
    Set {
        /// Interned variable identifier to write.
        name: Id,
        /// Expression computing the new value.
        expr: Expr,
    },
    /// Evaluate integer `delta` and add it to global integer variable `name` using checked arithmetic.
    AddVar {
        /// Interned global integer variable identifier.
        name: Id,
        /// Integer delta expression evaluated at execution time.
        delta: Expr,
    },
    /// Evaluate named argument expressions and emit a [`crate::HostCommand`].
    Host {
        /// Interned host effect identifier.
        effect: Id,
        /// Named argument expressions evaluated at execution time in ascending [`Id`] order.
        args: BTreeMap<Id, Expr>,
    },
}

/// An authored choice inside [`Instruction::Menu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuOption {
    /// Interned i18n key for the choice button label.
    pub label: Id,
    /// Optional boolean visibility condition evaluated against the current variable scope.
    pub condition: Option<Expr>,
    /// Ordered effects executed when this option is chosen (before jumping).
    pub effects: Vec<Effect>,
    /// Optional target label [`Id`] to jump to; `None` falls through to the next node.
    pub target: Option<Id>,
}

/// A single match arm inside [`Instruction::Switch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchCase {
    /// Expression evaluated and compared against the switch subject via [`vn_core::Value::expr_eq`].
    pub value: Expr,
    /// Target label [`Id`] to jump to when this arm is the first match.
    pub target: Id,
}

/// Authored instruction payload for a [`Node`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instruction {
    /// Blocking dialogue or narration line.
    Say {
        /// Optional interned speaker identifier (`None` for narration).
        speaker: Option<Id>,
        /// Optional interned portrait/expression identifier.
        face: Option<Id>,
        /// Interned i18n key for the dialogue text (never an inline string).
        text: Id,
        /// Named interpolation arguments evaluated at runtime for i18n formatting.
        args: BTreeMap<Id, Expr>,
        /// Optional interned voice-line asset/cue identifier.
        voice: Option<Id>,
    },
    /// Blocking player choice menu.
    Menu {
        /// Optional interned i18n key for a menu prompt line.
        text: Option<Id>,
        /// Authored menu options (must be non-empty).
        options: Vec<MenuOption>,
    },
    /// Blocking request to present a host-defined screen (no UI types).
    Screen {
        /// Interned screen identifier.
        screen: Id,
    },
    /// Blocking request to launch a host-registered minigame with evaluated parameters.
    StartMinigame {
        /// Interned minigame identifier.
        minigame: Id,
        /// Named parameter expressions evaluated at runtime into plain-data values.
        params: BTreeMap<Id, Expr>,
    },
    /// Blocking terminal instruction ending the program.
    End,
    /// Unconditional jump to an authored label [`Id`].
    Jump {
        /// Target label identifier (resolved to a node at [`Program`] construction).
        target: Id,
    },
    /// Conditional jump to an authored label [`Id`] if `condition` evaluates to `true`.
    JumpIf {
        /// Boolean condition expression.
        condition: Expr,
        /// Target label identifier (resolved to a node at [`Program`] construction).
        target: Id,
    },
    /// First-match multi-way branch comparing `expr` against `cases` via [`vn_core::Value::expr_eq`].
    ///
    /// If no case matches, jumps to `default` when `Some`, or falls through to the next node.
    Switch {
        /// Subject expression evaluated once.
        expr: Expr,
        /// Ordered match arms (must be non-empty); first matching arm wins.
        cases: Vec<SwitchCase>,
        /// Optional fallback label [`Id`] when no case matches.
        default: Option<Id>,
    },
    /// Subroutine call to an authored label [`Id`], pushing a [`crate::CallFrame`] onto the call stack.
    ///
    /// Argument count must match `LabelDef::params.len()` at build time.
    /// If `Call` is the final node in the program with zero arguments and `preserve_stage == false`,
    /// it executes as a tail call without pushing a call frame.
    Call {
        /// Target label identifier (resolved to a node at [`Program`] construction).
        target: Id,
        /// Positional argument expressions bound to the target label's formal parameters.
        args: Vec<Expr>,
        /// When `true`, captures [`vn_state::GameState::stage`] on call (emitting [`Cue::PushStage`])
        /// and restores it on `Return` (emitting [`Cue::PopStage`]).
        preserve_stage: bool,
    },
    /// Return to the node ID popped from the call stack (restoring any saved stage),
    /// or end the program if the stack is empty or the popped frame was a tail call.
    Return,
    /// Evaluate `expr` against the current variable scope and store the result in global variable `name`.
    Set {
        /// Interned global variable identifier.
        name: Id,
        /// Value expression.
        expr: Expr,
    },
    /// Evaluate `expr` against the current variable scope and bind `name` in the active call frame's locals.
    Let {
        /// Interned frame-local variable identifier.
        name: Id,
        /// Value expression.
        expr: Expr,
    },
    /// Evaluate integer `delta` and add it to global integer variable `name` using checked arithmetic.
    AddVar {
        /// Interned global integer variable identifier.
        name: Id,
        /// Integer delta expression.
        delta: Expr,
    },
    /// Emit a presentation-agnostic [`Cue`] and mirror stage changes into [`vn_state::GameState::stage_mut`].
    Cue(Cue),
    /// Emit a [`crate::HostCommand`] with evaluated named arguments.
    Host {
        /// Interned host effect identifier.
        effect: Id,
        /// Named argument expressions evaluated at execution time in ascending [`Id`] order.
        args: BTreeMap<Id, Expr>,
    },
}

/// A single instruction node carrying a stable authoring-time [`Id`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Stable authoring-time node identifier (never shifts when lines are inserted).
    pub id: Id,
    /// Instruction executed at this node.
    pub instruction: Instruction,
}

impl Node {
    /// Creates a new [`Node`] with the given stable `id` and `instruction`.
    #[must_use]
    pub const fn new(id: Id, instruction: Instruction) -> Self {
        Self { id, instruction }
    }
}

/// Static validation warnings for a constructed [`Program`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    /// Stable node [`Id`]s not statically reachable from [`Program::entry`],
    /// listed in authored node order.
    pub unreachable_nodes: Vec<Id>,
}

impl ValidationReport {
    /// Returns `true` if no warnings were found.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.unreachable_nodes.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedTarget {
    pub(crate) node: Id,
    pub(crate) index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledMenuOption {
    pub(crate) label: Id,
    pub(crate) condition: Option<Expr>,
    pub(crate) effects: Vec<Effect>,
    pub(crate) target: Option<ResolvedTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledSwitchCase {
    pub(crate) value: Expr,
    pub(crate) target: ResolvedTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CompiledInstruction {
    Say {
        speaker: Option<Id>,
        face: Option<Id>,
        text: Id,
        args: BTreeMap<Id, Expr>,
        voice: Option<Id>,
    },
    Menu {
        text: Option<Id>,
        options: Vec<CompiledMenuOption>,
    },
    Screen {
        screen: Id,
    },
    StartMinigame {
        minigame: Id,
        params: BTreeMap<Id, Expr>,
    },
    End,
    Jump {
        target: ResolvedTarget,
    },
    JumpIf {
        condition: Expr,
        target: ResolvedTarget,
    },
    Switch {
        expr: Expr,
        cases: Vec<CompiledSwitchCase>,
        default: Option<ResolvedTarget>,
    },
    Call {
        target: ResolvedTarget,
        params: Vec<Id>,
        args: Vec<Expr>,
        preserve_stage: bool,
    },
    Return,
    Set {
        name: Id,
        expr: Expr,
    },
    Let {
        name: Id,
        expr: Expr,
    },
    AddVar {
        name: Id,
        delta: Expr,
    },
    Cue(Cue),
    Host {
        effect: Id,
        args: BTreeMap<Id, Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledNode {
    pub(crate) id: Id,
    pub(crate) instruction: CompiledInstruction,
}

/// Immutable, validated story program compiled from authored [`Node`]s and [`LabelDef`]s.
///
/// All label targets, parameter arities, and [`Id`] invariants are verified at
/// construction time. Internal vector indices are strictly private and never appear
/// in public APIs or snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    id: Id,
    entry: Id,
    entry_index: usize,
    nodes: Vec<CompiledNode>,
    node_index: BTreeMap<Id, usize>,
    labels: BTreeMap<Id, LabelDef>,
    content_hash: u64,
}

impl Program {
    /// Validates and constructs a [`Program`] with parameterless `(label, node)` pairs
    /// whose entry point is the first authored node.
    pub fn new(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<(Id, Id)>,
    ) -> Result<Self, ProgramError> {
        let defs = labels
            .into_iter()
            .map(|(label, target)| LabelDef::new(label, target))
            .collect();
        Self::build_internal(program_id, nodes, defs, None)
    }

    /// Validates and constructs a [`Program`] with parameterless `(label, node)` pairs
    /// starting at an explicit `entry_label`.
    pub fn with_entry(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<(Id, Id)>,
        entry_label: Id,
    ) -> Result<Self, ProgramError> {
        let defs = labels
            .into_iter()
            .map(|(label, target)| LabelDef::new(label, target))
            .collect();
        Self::build_internal(program_id, nodes, defs, Some(entry_label))
    }

    /// Validates and constructs a [`Program`] with full [`LabelDef`] definitions
    /// (including formal parameters) whose entry point is the first authored node.
    pub fn new_with_labels(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<LabelDef>,
    ) -> Result<Self, ProgramError> {
        Self::build_internal(program_id, nodes, labels, None)
    }

    /// Validates and constructs a [`Program`] with full [`LabelDef`] definitions
    /// starting at an explicit `entry_label` (which must have zero formal parameters).
    pub fn with_entry_labels(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<LabelDef>,
        entry_label: Id,
    ) -> Result<Self, ProgramError> {
        Self::build_internal(program_id, nodes, labels, Some(entry_label))
    }

    fn build_internal(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<LabelDef>,
        entry_label: Option<Id>,
    ) -> Result<Self, ProgramError> {
        validate_id(program_id, "program_id", None)?;
        if nodes.is_empty() {
            return Err(ProgramError::EmptyProgram);
        }

        // Pass 1: index all node IDs and reject invalid/duplicate node IDs.
        let mut node_index = BTreeMap::new();
        for (idx, node) in nodes.iter().enumerate() {
            validate_id(node.id, "node.id", None)?;
            if node_index.insert(node.id, idx).is_some() {
                return Err(ProgramError::DuplicateNodeId { node: node.id });
            }
        }

        // Pass 2: validate labels, target nodes, and formal parameter lists.
        let mut label_map: BTreeMap<Id, LabelDef> = BTreeMap::new();
        for def in labels {
            validate_id(def.label, "label", None)?;
            validate_id(def.target, "label_target", None)?;
            if !node_index.contains_key(&def.target) {
                return Err(ProgramError::UnresolvedLabelTarget {
                    label: def.label,
                    node: def.target,
                });
            }
            let mut seen_params = BTreeSet::new();
            for &param in &def.params {
                validate_id(param, "label.param", None)?;
                if !seen_params.insert(param) {
                    return Err(ProgramError::DuplicateParam {
                        label: def.label,
                        param,
                    });
                }
            }
            if label_map.contains_key(&def.label) {
                return Err(ProgramError::DuplicateLabel { label: def.label });
            }
            label_map.insert(def.label, def);
        }

        // Resolve entry point.
        let (entry, entry_index) = match entry_label {
            Some(lbl) => {
                validate_id(lbl, "entry_label", None)?;
                let (target, params) = resolve_label(&label_map, &node_index, lbl, None)?;
                if !params.is_empty() {
                    return Err(ProgramError::ParamMismatch {
                        node: None,
                        label: lbl,
                        expected: params.len(),
                        provided: 0,
                    });
                }
                (target.node, target.index)
            }
            None => (nodes[0].id, 0),
        };

        // Pass 3: validate instructions, argument maps, and label targets + arities.
        let mut compiled = Vec::with_capacity(nodes.len());
        for node in nodes {
            let nid = node.id;
            let instr = match node.instruction {
                Instruction::Say {
                    speaker,
                    face,
                    text,
                    args,
                    voice,
                } => {
                    validate_opt_id(speaker, "say.speaker", Some(nid))?;
                    validate_opt_id(face, "say.face", Some(nid))?;
                    validate_id(text, "say.text", Some(nid))?;
                    validate_opt_id(voice, "say.voice", Some(nid))?;
                    for &arg_id in args.keys() {
                        validate_id(arg_id, "say.arg", Some(nid))?;
                    }
                    CompiledInstruction::Say {
                        speaker,
                        face,
                        text,
                        args,
                        voice,
                    }
                }
                Instruction::Menu { text, options } => {
                    validate_opt_id(text, "menu.text", Some(nid))?;
                    if options.is_empty() {
                        return Err(ProgramError::EmptyMenu { node: nid });
                    }
                    let mut compiled_opts = Vec::with_capacity(options.len());
                    for opt in options {
                        validate_id(opt.label, "menu.option.label", Some(nid))?;
                        for effect in &opt.effects {
                            validate_effect(effect, nid)?;
                        }
                        let target = match opt.target {
                            Some(lbl) => {
                                validate_id(lbl, "menu.option.target", Some(nid))?;
                                Some(resolve_jump_label(&label_map, &node_index, lbl, nid)?)
                            }
                            None => None,
                        };
                        compiled_opts.push(CompiledMenuOption {
                            label: opt.label,
                            condition: opt.condition,
                            effects: opt.effects,
                            target,
                        });
                    }
                    CompiledInstruction::Menu {
                        text,
                        options: compiled_opts,
                    }
                }
                Instruction::Screen { screen } => {
                    validate_id(screen, "screen.screen", Some(nid))?;
                    CompiledInstruction::Screen { screen }
                }
                Instruction::StartMinigame { minigame, params } => {
                    validate_id(minigame, "start_minigame.minigame", Some(nid))?;
                    for &param_id in params.keys() {
                        validate_id(param_id, "start_minigame.param", Some(nid))?;
                    }
                    CompiledInstruction::StartMinigame { minigame, params }
                }
                Instruction::End => CompiledInstruction::End,
                Instruction::Jump { target } => {
                    validate_id(target, "jump.target", Some(nid))?;
                    let resolved = resolve_jump_label(&label_map, &node_index, target, nid)?;
                    CompiledInstruction::Jump { target: resolved }
                }
                Instruction::JumpIf { condition, target } => {
                    validate_id(target, "jump_if.target", Some(nid))?;
                    let resolved = resolve_jump_label(&label_map, &node_index, target, nid)?;
                    CompiledInstruction::JumpIf {
                        condition,
                        target: resolved,
                    }
                }
                Instruction::Switch {
                    expr,
                    cases,
                    default,
                } => {
                    if cases.is_empty() {
                        return Err(ProgramError::EmptySwitch { node: nid });
                    }
                    let mut compiled_cases = Vec::with_capacity(cases.len());
                    for case in cases {
                        validate_id(case.target, "switch.case.target", Some(nid))?;
                        let resolved =
                            resolve_jump_label(&label_map, &node_index, case.target, nid)?;
                        compiled_cases.push(CompiledSwitchCase {
                            value: case.value,
                            target: resolved,
                        });
                    }
                    let compiled_default = match default {
                        Some(lbl) => {
                            validate_id(lbl, "switch.default", Some(nid))?;
                            Some(resolve_jump_label(&label_map, &node_index, lbl, nid)?)
                        }
                        None => None,
                    };
                    CompiledInstruction::Switch {
                        expr,
                        cases: compiled_cases,
                        default: compiled_default,
                    }
                }
                Instruction::Call {
                    target,
                    args,
                    preserve_stage,
                } => {
                    validate_id(target, "call.target", Some(nid))?;
                    let (resolved, params) =
                        resolve_label(&label_map, &node_index, target, Some(nid))?;
                    if args.len() != params.len() {
                        return Err(ProgramError::ParamMismatch {
                            node: Some(nid),
                            label: target,
                            expected: params.len(),
                            provided: args.len(),
                        });
                    }
                    CompiledInstruction::Call {
                        target: resolved,
                        params: params.to_vec(),
                        args,
                        preserve_stage,
                    }
                }
                Instruction::Return => CompiledInstruction::Return,
                Instruction::Set { name, expr } => {
                    validate_id(name, "set.name", Some(nid))?;
                    CompiledInstruction::Set { name, expr }
                }
                Instruction::Let { name, expr } => {
                    validate_id(name, "let.name", Some(nid))?;
                    CompiledInstruction::Let { name, expr }
                }
                Instruction::AddVar { name, delta } => {
                    validate_id(name, "add_var.name", Some(nid))?;
                    CompiledInstruction::AddVar { name, delta }
                }
                Instruction::Cue(cue) => {
                    validate_cue(cue, nid)?;
                    CompiledInstruction::Cue(cue)
                }
                Instruction::Host { effect, args } => {
                    validate_id(effect, "host.effect", Some(nid))?;
                    for &arg_id in args.keys() {
                        validate_id(arg_id, "host.arg", Some(nid))?;
                    }
                    CompiledInstruction::Host { effect, args }
                }
            };
            compiled.push(CompiledNode {
                id: nid,
                instruction: instr,
            });
        }

        let content_hash = compute_content_hash(program_id, entry, &label_map, &compiled);

        Ok(Self {
            id: program_id,
            entry,
            entry_index,
            nodes: compiled,
            node_index,
            labels: label_map,
            content_hash,
        })
    }

    /// Returns this program's stable identifier.
    #[must_use]
    pub const fn id(&self) -> Id {
        self.id
    }

    /// Returns the resolved entry node [`Id`] where execution begins.
    #[must_use]
    pub const fn entry(&self) -> Id {
        self.entry
    }

    /// Returns the total number of instruction nodes in this program.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` if `node` exists in this program.
    #[must_use]
    pub fn contains(&self, node: Id) -> bool {
        self.node_index.contains_key(&node)
    }

    /// Looks up the target node [`Id`] for an authored label [`Id`].
    #[must_use]
    pub fn label_target(&self, label: Id) -> Option<Id> {
        self.labels.get(&label).map(|d| d.target)
    }

    /// Looks up the formal parameter slice for an authored label [`Id`].
    #[must_use]
    pub fn label_params(&self, label: Id) -> Option<&[Id]> {
        self.labels.get(&label).map(|d| d.params.as_slice())
    }

    /// Looks up the full [`LabelDef`] for an authored label [`Id`].
    #[must_use]
    pub fn label_def(&self, label: Id) -> Option<&LabelDef> {
        self.labels.get(&label)
    }

    /// Returns the deterministic 64-bit content hash computed at construction.
    #[must_use]
    pub const fn content_hash(&self) -> u64 {
        self.content_hash
    }

    /// Returns every distinct global variable [`Id`] written by this program
    /// (`Set` and `AddVar` instructions and menu effects), sorted in ascending [`Id`] order.
    ///
    /// Frame-scoped [`Instruction::Let`] bindings are excluded because they never
    /// write to global [`vn_state::GameState`] variables.
    #[must_use]
    pub fn written_vars(&self) -> Vec<Id> {
        let mut vars = BTreeSet::new();
        for node in &self.nodes {
            match &node.instruction {
                CompiledInstruction::Set { name, .. }
                | CompiledInstruction::AddVar { name, .. } => {
                    vars.insert(*name);
                }
                CompiledInstruction::Menu { options, .. } => {
                    for opt in options {
                        for effect in &opt.effects {
                            match effect {
                                Effect::Set { name, .. } | Effect::AddVar { name, .. } => {
                                    vars.insert(*name);
                                }
                                Effect::Host { .. } => {}
                            }
                        }
                    }
                }
                CompiledInstruction::Say { .. }
                | CompiledInstruction::Screen { .. }
                | CompiledInstruction::StartMinigame { .. }
                | CompiledInstruction::End
                | CompiledInstruction::Jump { .. }
                | CompiledInstruction::JumpIf { .. }
                | CompiledInstruction::Switch { .. }
                | CompiledInstruction::Call { .. }
                | CompiledInstruction::Return
                | CompiledInstruction::Let { .. }
                | CompiledInstruction::Cue(_)
                | CompiledInstruction::Host { .. } => {}
            }
        }
        vars.into_iter().collect()
    }

    /// Returns every distinct variable [`Id`] read by expressions or `AddVar`
    /// instructions/effects anywhere in this program, sorted in ascending [`Id`] order.
    #[must_use]
    pub fn read_vars(&self) -> Vec<Id> {
        let mut vars = BTreeSet::new();
        for node in &self.nodes {
            match &node.instruction {
                CompiledInstruction::Say { args, .. } => {
                    for expr in args.values() {
                        vars.extend(expr.referenced_vars());
                    }
                }
                CompiledInstruction::StartMinigame { params, .. } => {
                    for expr in params.values() {
                        vars.extend(expr.referenced_vars());
                    }
                }
                CompiledInstruction::Set { expr, .. } | CompiledInstruction::Let { expr, .. } => {
                    vars.extend(expr.referenced_vars());
                }
                CompiledInstruction::AddVar { name, delta } => {
                    vars.insert(*name);
                    vars.extend(delta.referenced_vars());
                }
                CompiledInstruction::JumpIf { condition, .. } => {
                    vars.extend(condition.referenced_vars());
                }
                CompiledInstruction::Switch { expr, cases, .. } => {
                    vars.extend(expr.referenced_vars());
                    for case in cases {
                        vars.extend(case.value.referenced_vars());
                    }
                }
                CompiledInstruction::Call { args, .. } => {
                    for expr in args {
                        vars.extend(expr.referenced_vars());
                    }
                }
                CompiledInstruction::Host { args, .. } => {
                    for expr in args.values() {
                        vars.extend(expr.referenced_vars());
                    }
                }
                CompiledInstruction::Menu { options, .. } => {
                    for opt in options {
                        if let Some(cond) = &opt.condition {
                            vars.extend(cond.referenced_vars());
                        }
                        for effect in &opt.effects {
                            match effect {
                                Effect::Set { expr, .. } => {
                                    vars.extend(expr.referenced_vars());
                                }
                                Effect::AddVar { name, delta } => {
                                    vars.insert(*name);
                                    vars.extend(delta.referenced_vars());
                                }
                                Effect::Host { args, .. } => {
                                    for expr in args.values() {
                                        vars.extend(expr.referenced_vars());
                                    }
                                }
                            }
                        }
                    }
                }
                CompiledInstruction::Screen { .. }
                | CompiledInstruction::End
                | CompiledInstruction::Jump { .. }
                | CompiledInstruction::Return
                | CompiledInstruction::Cue(_) => {}
            }
        }
        vars.into_iter().collect()
    }

    /// Returns every distinct frame-local variable [`Id`] bound anywhere in this
    /// program ([`Instruction::Let`] targets and [`LabelDef::params`] formal parameters),
    /// sorted in ascending [`Id`] order.
    ///
    /// Frame-local variables are scoped to subroutine call frames and never write to
    /// global [`vn_state::GameState`] variables.
    #[must_use]
    pub fn local_vars(&self) -> Vec<Id> {
        let mut vars = BTreeSet::new();
        for def in self.labels.values() {
            vars.extend(def.params.iter().copied());
        }
        for node in &self.nodes {
            if let CompiledInstruction::Let { name, .. } = &node.instruction {
                vars.insert(*name);
            }
        }
        vars.into_iter().collect()
    }

    /// Returns every distinct variable [`Id`] read or written anywhere in this
    /// program (the sorted union of [`Program::written_vars`] and [`Program::read_vars`]).
    #[must_use]
    pub fn referenced_vars(&self) -> Vec<Id> {
        let mut vars = BTreeSet::new();
        vars.extend(self.written_vars());
        vars.extend(self.read_vars());
        vars.into_iter().collect()
    }

    /// Computes a static reachability [`ValidationReport`] listing nodes not
    /// reachable from [`Program::entry`] (warning list, not a construction error).
    #[must_use]
    pub fn validation_report(&self) -> ValidationReport {
        let len = self.nodes.len();
        let mut visited = vec![false; len];
        let mut stack = vec![self.entry_index];

        while let Some(idx) = stack.pop() {
            if visited[idx] {
                continue;
            }
            visited[idx] = true;

            let next_idx = (idx + 1 < len).then_some(idx + 1);
            match &self.nodes[idx].instruction {
                CompiledInstruction::Say { .. }
                | CompiledInstruction::Screen { .. }
                | CompiledInstruction::StartMinigame { .. }
                | CompiledInstruction::Set { .. }
                | CompiledInstruction::Let { .. }
                | CompiledInstruction::AddVar { .. }
                | CompiledInstruction::Cue(_)
                | CompiledInstruction::Host { .. } => {
                    if let Some(n) = next_idx {
                        stack.push(n);
                    }
                }
                CompiledInstruction::Jump { target } => {
                    stack.push(target.index);
                }
                CompiledInstruction::JumpIf { target, .. }
                | CompiledInstruction::Call { target, .. } => {
                    stack.push(target.index);
                    if let Some(n) = next_idx {
                        stack.push(n);
                    }
                }
                CompiledInstruction::Switch { cases, default, .. } => {
                    for case in cases {
                        stack.push(case.target.index);
                    }
                    match default {
                        Some(t) => stack.push(t.index),
                        None => {
                            if let Some(n) = next_idx {
                                stack.push(n);
                            }
                        }
                    }
                }
                CompiledInstruction::Menu { options, .. } => {
                    for opt in options {
                        match &opt.target {
                            Some(t) => stack.push(t.index),
                            None => {
                                if let Some(n) = next_idx {
                                    stack.push(n);
                                }
                            }
                        }
                    }
                }
                CompiledInstruction::End | CompiledInstruction::Return => {}
            }
        }

        let unreachable_nodes = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (!visited[i]).then_some(n.id))
            .collect();

        ValidationReport { unreachable_nodes }
    }

    pub(crate) const fn entry_index(&self) -> usize {
        self.entry_index
    }

    pub(crate) fn index_of(&self, node: Id) -> Option<usize> {
        self.node_index.get(&node).copied()
    }

    pub(crate) fn node_at(&self, index: usize) -> Option<&CompiledNode> {
        self.nodes.get(index)
    }
}

/// Ergonomic builder for constructing a validated [`Program`].
#[derive(Debug, Clone)]
pub struct ProgramBuilder {
    program_id: Id,
    nodes: Vec<Node>,
    labels: Vec<LabelDef>,
    entry_label: Option<Id>,
}

impl ProgramBuilder {
    /// Starts building a new program with the given `program_id`.
    #[must_use]
    pub fn new(program_id: Id) -> Self {
        Self {
            program_id,
            nodes: Vec::new(),
            labels: Vec::new(),
            entry_label: None,
        }
    }

    /// Sets an explicit entry label instead of defaulting to the first node.
    #[must_use]
    pub fn entry_label(mut self, label: Id) -> Self {
        self.entry_label = Some(label);
        self
    }

    /// Registers a parameterless label mapping `label -> node`.
    #[must_use]
    pub fn label(mut self, label: Id, node: Id) -> Self {
        self.labels.push(LabelDef::new(label, node));
        self
    }

    /// Registers a parameterized label mapping `label -> node` with formal `params`.
    #[must_use]
    pub fn label_with_params(mut self, label: Id, node: Id, params: Vec<Id>) -> Self {
        self.labels.push(LabelDef::with_params(label, node, params));
        self
    }

    /// Registers an authored [`LabelDef`].
    #[must_use]
    pub fn label_def(mut self, def: LabelDef) -> Self {
        self.labels.push(def);
        self
    }

    /// Appends an authored node with stable `id` and `instruction`.
    #[must_use]
    pub fn node(mut self, id: Id, instruction: Instruction) -> Self {
        self.nodes.push(Node::new(id, instruction));
        self
    }

    /// Validates and builds the immutable [`Program`].
    pub fn build(self) -> Result<Program, ProgramError> {
        Program::build_internal(self.program_id, self.nodes, self.labels, self.entry_label)
    }
}

fn validate_id(id: Id, field: &'static str, node: Option<Id>) -> Result<(), ProgramError> {
    if !id.is_valid() {
        return Err(ProgramError::InvalidId { field, node });
    }
    Ok(())
}

fn validate_opt_id(
    id: Option<Id>,
    field: &'static str,
    node: Option<Id>,
) -> Result<(), ProgramError> {
    if let Some(inner) = id {
        validate_id(inner, field, node)?;
    }
    Ok(())
}

fn validate_effect(effect: &Effect, node: Id) -> Result<(), ProgramError> {
    match effect {
        Effect::Set { name, .. } => validate_id(*name, "effect.set.name", Some(node)),
        Effect::AddVar { name, .. } => validate_id(*name, "effect.add_var.name", Some(node)),
        Effect::Host { effect, args } => {
            validate_id(*effect, "effect.host.effect", Some(node))?;
            for &arg_id in args.keys() {
                validate_id(arg_id, "effect.host.arg", Some(node))?;
            }
            Ok(())
        }
    }
}

fn validate_cue(cue: Cue, node: Id) -> Result<(), ProgramError> {
    match cue {
        Cue::Background { asset } => validate_id(asset, "cue.background.asset", Some(node)),
        Cue::Scene { asset } => validate_id(asset, "cue.scene.asset", Some(node)),
        Cue::Show { actor, asset, .. } => {
            validate_id(actor, "cue.show.actor", Some(node))?;
            validate_id(asset, "cue.show.asset", Some(node))
        }
        Cue::Hide { actor } => validate_id(actor, "cue.hide.actor", Some(node)),
        Cue::HideAll | Cue::PushStage | Cue::PopStage => Ok(()),
        Cue::Audio { channel, cue } => {
            validate_id(channel, "cue.audio.channel", Some(node))?;
            validate_id(cue, "cue.audio.cue", Some(node))
        }
        Cue::StopAudio { channel } => validate_id(channel, "cue.stop_audio.channel", Some(node)),
    }
}

fn resolve_label<'a>(
    labels: &'a BTreeMap<Id, LabelDef>,
    node_index: &BTreeMap<Id, usize>,
    label: Id,
    source_node: Option<Id>,
) -> Result<(ResolvedTarget, &'a [Id]), ProgramError> {
    let def = labels.get(&label).ok_or(ProgramError::UnresolvedLabel {
        label,
        node: source_node,
    })?;
    let &index = node_index
        .get(&def.target)
        .ok_or(ProgramError::UnresolvedLabelTarget {
            label,
            node: def.target,
        })?;
    Ok((
        ResolvedTarget {
            node: def.target,
            index,
        },
        def.params.as_slice(),
    ))
}

fn resolve_jump_label(
    labels: &BTreeMap<Id, LabelDef>,
    node_index: &BTreeMap<Id, usize>,
    label: Id,
    source_node: Id,
) -> Result<ResolvedTarget, ProgramError> {
    let (resolved, params) = resolve_label(labels, node_index, label, Some(source_node))?;
    if !params.is_empty() {
        return Err(ProgramError::ParamMismatch {
            node: Some(source_node),
            label,
            expected: params.len(),
            provided: 0,
        });
    }
    Ok(resolved)
}

fn compute_content_hash(
    program_id: Id,
    entry: Id,
    labels: &BTreeMap<Id, LabelDef>,
    nodes: &[CompiledNode],
) -> u64 {
    let mut hasher = StateHasher::new();
    hasher.write_bytes(PROGRAM_HASH_DOMAIN);
    hasher.write_u32(program_id.raw());
    hasher.write_u32(entry.raw());

    // Labels in BTreeMap ascending order.
    hasher.write_u64(labels.len() as u64);
    for (&label_id, def) in labels {
        hasher.write_u32(label_id.raw());
        hasher.write_u32(def.target.raw());
        hasher.write_u64(def.params.len() as u64);
        for &param in &def.params {
            hasher.write_u32(param.raw());
        }
    }

    // Nodes in authored order.
    hasher.write_u64(nodes.len() as u64);
    for node in nodes {
        hasher.write_u32(node.id.raw());
        hash_instruction(&mut hasher, &node.instruction);
    }

    hasher.finish()
}

fn hash_opt_id(hasher: &mut StateHasher, id: Option<Id>) {
    match id {
        Some(v) => {
            hasher.write_u8(1);
            hasher.write_u32(v.raw());
        }
        None => hasher.write_u8(0),
    }
}

fn hash_opt_expr(hasher: &mut StateHasher, expr: Option<&Expr>) {
    match expr {
        Some(e) => {
            hasher.write_u8(1);
            hash_expr(hasher, e);
        }
        None => hasher.write_u8(0),
    }
}

fn hash_expr_map(hasher: &mut StateHasher, map: &BTreeMap<Id, Expr>) {
    hasher.write_u64(map.len() as u64);
    for (&key, expr) in map {
        hasher.write_u32(key.raw());
        hash_expr(hasher, expr);
    }
}

fn hash_i32(hasher: &mut StateHasher, value: i32) {
    hasher.write_bytes(&value.to_le_bytes());
}

fn hash_instruction(hasher: &mut StateHasher, instr: &CompiledInstruction) {
    match instr {
        CompiledInstruction::Say {
            speaker,
            face,
            text,
            args,
            voice,
        } => {
            hasher.write_u8(0);
            hash_opt_id(hasher, *speaker);
            hash_opt_id(hasher, *face);
            hasher.write_u32(text.raw());
            hash_expr_map(hasher, args);
            hash_opt_id(hasher, *voice);
        }
        CompiledInstruction::Menu { text, options } => {
            hasher.write_u8(1);
            hash_opt_id(hasher, *text);
            hasher.write_u64(options.len() as u64);
            for opt in options {
                hasher.write_u32(opt.label.raw());
                hash_opt_expr(hasher, opt.condition.as_ref());
                hasher.write_u64(opt.effects.len() as u64);
                for effect in &opt.effects {
                    hash_effect(hasher, effect);
                }
                hash_opt_id(hasher, opt.target.as_ref().map(|t| t.node));
            }
        }
        CompiledInstruction::Screen { screen } => {
            hasher.write_u8(2);
            hasher.write_u32(screen.raw());
        }
        CompiledInstruction::End => {
            hasher.write_u8(3);
        }
        CompiledInstruction::Jump { target } => {
            hasher.write_u8(4);
            hasher.write_u32(target.node.raw());
        }
        CompiledInstruction::JumpIf { condition, target } => {
            hasher.write_u8(5);
            hash_expr(hasher, condition);
            hasher.write_u32(target.node.raw());
        }
        CompiledInstruction::Call {
            target,
            params,
            args,
            preserve_stage,
        } => {
            hasher.write_u8(6);
            hasher.write_u32(target.node.raw());
            hasher.write_u64(params.len() as u64);
            for &p in params {
                hasher.write_u32(p.raw());
            }
            hasher.write_u64(args.len() as u64);
            for arg in args {
                hash_expr(hasher, arg);
            }
            hasher.write_u8(u8::from(*preserve_stage));
        }
        CompiledInstruction::Return => {
            hasher.write_u8(7);
        }
        CompiledInstruction::Set { name, expr } => {
            hasher.write_u8(8);
            hasher.write_u32(name.raw());
            hash_expr(hasher, expr);
        }
        CompiledInstruction::Cue(cue) => {
            hasher.write_u8(9);
            hash_cue(hasher, *cue);
        }
        CompiledInstruction::Host { effect, args } => {
            hasher.write_u8(10);
            hasher.write_u32(effect.raw());
            hash_expr_map(hasher, args);
        }
        CompiledInstruction::Let { name, expr } => {
            hasher.write_u8(11);
            hasher.write_u32(name.raw());
            hash_expr(hasher, expr);
        }
        CompiledInstruction::AddVar { name, delta } => {
            hasher.write_u8(12);
            hasher.write_u32(name.raw());
            hash_expr(hasher, delta);
        }
        CompiledInstruction::Switch {
            expr,
            cases,
            default,
        } => {
            hasher.write_u8(13);
            hash_expr(hasher, expr);
            hasher.write_u64(cases.len() as u64);
            for case in cases {
                hash_expr(hasher, &case.value);
                hasher.write_u32(case.target.node.raw());
            }
            hash_opt_id(hasher, default.as_ref().map(|t| t.node));
        }
        CompiledInstruction::StartMinigame { minigame, params } => {
            hasher.write_u8(14);
            hasher.write_u32(minigame.raw());
            hash_expr_map(hasher, params);
        }
    }
}

fn hash_effect(hasher: &mut StateHasher, effect: &Effect) {
    match effect {
        Effect::Set { name, expr } => {
            hasher.write_u8(0);
            hasher.write_u32(name.raw());
            hash_expr(hasher, expr);
        }
        Effect::Host { effect, args } => {
            hasher.write_u8(1);
            hasher.write_u32(effect.raw());
            hash_expr_map(hasher, args);
        }
        Effect::AddVar { name, delta } => {
            hasher.write_u8(2);
            hasher.write_u32(name.raw());
            hash_expr(hasher, delta);
        }
    }
}

fn hash_cue(hasher: &mut StateHasher, cue: Cue) {
    match cue {
        Cue::Background { asset } => {
            hasher.write_u8(0);
            hasher.write_u32(asset.raw());
        }
        Cue::Show {
            actor,
            asset,
            layer,
            x,
            y,
        } => {
            hasher.write_u8(1);
            hasher.write_u32(actor.raw());
            hasher.write_u32(asset.raw());
            hash_i32(hasher, layer);
            hash_i32(hasher, x);
            hash_i32(hasher, y);
        }
        Cue::Hide { actor } => {
            hasher.write_u8(2);
            hasher.write_u32(actor.raw());
        }
        Cue::HideAll => {
            hasher.write_u8(3);
        }
        Cue::Audio { channel, cue } => {
            hasher.write_u8(4);
            hasher.write_u32(channel.raw());
            hasher.write_u32(cue.raw());
        }
        Cue::StopAudio { channel } => {
            hasher.write_u8(5);
            hasher.write_u32(channel.raw());
        }
        Cue::Scene { asset } => {
            hasher.write_u8(6);
            hasher.write_u32(asset.raw());
        }
        Cue::PushStage => {
            hasher.write_u8(7);
        }
        Cue::PopStage => {
            hasher.write_u8(8);
        }
    }
}

/// Hashes an [`Expr`] via iterative pre-order AST traversal from [`Expr::root`],
/// ignoring source byte spans so whitespace/formatting changes do not alter the hash.
fn hash_expr(hasher: &mut StateHasher, expr: &Expr) {
    let nodes = expr.nodes();
    let mut stack: Vec<NodeId> = Vec::with_capacity(16);
    stack.push(expr.root());

    while let Some(node_id) = stack.pop() {
        match &nodes[node_id.0].kind {
            NodeKind::Literal(val) => {
                hasher.write_u8(0);
                hasher.write_value(val);
            }
            NodeKind::SymbolLit(id) => {
                hasher.write_u8(5);
                hasher.write_u32(id.raw());
            }
            NodeKind::Var(id) => {
                hasher.write_u8(1);
                hasher.write_u32(id.raw());
            }
            NodeKind::Unary { op, operand } => {
                hasher.write_u8(2);
                hasher.write_u8(match op {
                    UnaryOp::Not => 0,
                    UnaryOp::Neg => 1,
                });
                stack.push(*operand);
            }
            NodeKind::Binary { op, left, right } => {
                hasher.write_u8(3);
                hasher.write_u8(match op {
                    BinOp::Or => 0,
                    BinOp::And => 1,
                    BinOp::Eq => 2,
                    BinOp::Ne => 3,
                    BinOp::Lt => 4,
                    BinOp::Le => 5,
                    BinOp::Gt => 6,
                    BinOp::Ge => 7,
                    BinOp::Add => 8,
                    BinOp::Sub => 9,
                    BinOp::Mul => 10,
                    BinOp::Div => 11,
                    BinOp::Rem => 12,
                });
                // Push right first so left is popped and hashed first (pre-order).
                stack.push(*right);
                stack.push(*left);
            }
            NodeKind::Call { func, args } => {
                hasher.write_u8(4);
                hasher.write_u8(match func {
                    BuiltinFn::Min => 0,
                    BuiltinFn::Max => 1,
                    BuiltinFn::Clamp => 2,
                    BuiltinFn::Abs => 3,
                    BuiltinFn::CountTrue => 4,
                });
                hasher.write_u64(args.len() as u64);
                for &arg in args.iter().rev() {
                    stack.push(arg);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use vn_core::Interner;

    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn content_hash_is_canonical_across_label_order_and_expr_whitespace() {
        let mut interner = Interner::new();
        let e1 = Expr::parse("coins >= 5 && !flag", &mut interner).unwrap();
        let e2 = Expr::parse("  (coins>=5) && (!flag) ", &mut interner).unwrap();

        let p1 = Program::new(
            id(1),
            vec![
                Node::new(
                    id(10),
                    Instruction::JumpIf {
                        condition: e1,
                        target: id(101),
                    },
                ),
                Node::new(id(20), Instruction::End),
            ],
            vec![(id(100), id(10)), (id(101), id(20))],
        )
        .unwrap();

        let p2 = Program::new(
            id(1),
            vec![
                Node::new(
                    id(10),
                    Instruction::JumpIf {
                        condition: e2,
                        target: id(101),
                    },
                ),
                Node::new(id(20), Instruction::End),
            ],
            // Reversed label insertion order must normalize to the same hash.
            vec![(id(101), id(20)), (id(100), id(10))],
        )
        .unwrap();

        assert_eq!(p1.content_hash(), p2.content_hash());
    }

    #[test]
    fn validation_report_identifies_unreachable_nodes_in_authored_order() {
        let prog = ProgramBuilder::new(id(1))
            .node(id(10), Instruction::Jump { target: id(100) })
            .node(id(20), Instruction::End)
            .node(
                id(30),
                Instruction::Say {
                    speaker: None,
                    face: None,
                    text: id(50),
                    args: BTreeMap::new(),
                    voice: None,
                },
            )
            .node(id(40), Instruction::End)
            .label(id(100), id(40))
            .build()
            .unwrap();

        let report = prog.validation_report();
        assert!(!report.is_clean());
        assert_eq!(report.unreachable_nodes, vec![id(20), id(30)]);
    }

    #[test]
    fn rejects_invalid_ids_in_fields() {
        assert_eq!(
            Program::new(
                Id::INVALID,
                vec![Node::new(id(1), Instruction::End)],
                vec![]
            )
            .unwrap_err(),
            ProgramError::InvalidId {
                field: "program_id",
                node: None
            }
        );

        assert_eq!(
            Program::new(
                id(1),
                vec![Node::new(
                    id(10),
                    Instruction::Say {
                        speaker: Some(Id::INVALID),
                        face: None,
                        text: id(20),
                        args: BTreeMap::new(),
                        voice: None,
                    },
                )],
                vec![],
            )
            .unwrap_err(),
            ProgramError::InvalidId {
                field: "say.speaker",
                node: Some(id(10))
            }
        );

        assert_eq!(
            Program::new(
                id(1),
                vec![Node::new(
                    id(10),
                    Instruction::Cue(Cue::StopAudio {
                        channel: Id::INVALID
                    })
                )],
                vec![],
            )
            .unwrap_err(),
            ProgramError::InvalidId {
                field: "cue.stop_audio.channel",
                node: Some(id(10))
            }
        );
    }
}
