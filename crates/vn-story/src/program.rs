//! Immutable, validated story [`Program`] content, instructions, cues, and canonical hashing.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{BinOp, BuiltinFn, Expr, Id, NodeId, NodeKind, StateHasher, UnaryOp};

use crate::error::ProgramError;

/// Domain separation tag for [`Program::content_hash`].
const PROGRAM_HASH_DOMAIN: &[u8] = b"vn-story:Program:v1";

/// Presentation-agnostic output cue emitted by a [`Program`].
///
/// Cues are pure data returned in [`crate::StepOutcome::cues`]; `vn-story` never
/// executes stage, sprite, or audio side effects itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cue {
    /// Switch the scene background asset.
    Background {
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
}

/// Side effect executed in authored order when a [`MenuOption`] is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Evaluate `expr` against [`vn_state::GameState`] and store the result in `name`.
    Set {
        /// Interned variable identifier to write.
        name: Id,
        /// Expression computing the new value.
        expr: Expr,
    },
    /// Evaluate optional `arg` against [`vn_state::GameState`] and emit a [`crate::HostCommand`].
    Host {
        /// Interned host effect identifier.
        effect: Id,
        /// Optional argument expression evaluated at execution time.
        arg: Option<Expr>,
    },
}

/// An authored choice inside [`Instruction::Menu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuOption {
    /// Interned i18n key for the choice button label.
    pub label: Id,
    /// Optional boolean visibility condition evaluated against [`vn_state::GameState`].
    pub condition: Option<Expr>,
    /// Ordered effects executed when this option is chosen (before jumping).
    pub effects: Vec<Effect>,
    /// Optional target label [`Id`] to jump to; `None` falls through to the next node.
    pub target: Option<Id>,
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
    /// Subroutine call to an authored label [`Id`], pushing the next node ID onto the call stack.
    ///
    /// If `Call` is the final node in the program, it executes as a tail call without
    /// pushing a return address.
    Call {
        /// Target label identifier (resolved to a node at [`Program`] construction).
        target: Id,
    },
    /// Return to the node ID popped from the call stack, or end the program if the stack is empty.
    Return,
    /// Evaluate `expr` against [`vn_state::GameState`] and store the result in variable `name`.
    Set {
        /// Interned variable identifier.
        name: Id,
        /// Value expression.
        expr: Expr,
    },
    /// Emit a presentation-agnostic [`Cue`].
    Cue(Cue),
    /// Emit a [`crate::HostCommand`] with an optionally evaluated argument.
    Host {
        /// Interned host effect identifier.
        effect: Id,
        /// Optional argument expression.
        arg: Option<Expr>,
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
pub(crate) enum CompiledInstruction {
    Say {
        speaker: Option<Id>,
        face: Option<Id>,
        text: Id,
    },
    Menu {
        text: Option<Id>,
        options: Vec<CompiledMenuOption>,
    },
    Screen {
        screen: Id,
    },
    End,
    Jump {
        target: ResolvedTarget,
    },
    JumpIf {
        condition: Expr,
        target: ResolvedTarget,
    },
    Call {
        target: ResolvedTarget,
    },
    Return,
    Set {
        name: Id,
        expr: Expr,
    },
    Cue(Cue),
    Host {
        effect: Id,
        arg: Option<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledNode {
    pub(crate) id: Id,
    pub(crate) instruction: CompiledInstruction,
}

/// Immutable, validated story program compiled from authored [`Node`]s and labels.
///
/// All label targets and [`Id`] invariants are verified at construction time.
/// Internal vector indices are strictly private and never appear in public APIs
/// or snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    id: Id,
    entry: Id,
    entry_index: usize,
    nodes: Vec<CompiledNode>,
    node_index: BTreeMap<Id, usize>,
    labels: BTreeMap<Id, Id>,
    content_hash: u64,
}

impl Program {
    /// Validates and constructs a [`Program`] whose entry point is the first authored node.
    ///
    /// # Errors
    /// Returns [`ProgramError`] if:
    /// - `program_id`, any node/label/target/variable/cue/text/screen/speaker/face ID is [`Id::INVALID`],
    /// - `nodes` is empty,
    /// - any two nodes share the same [`Id`],
    /// - any two labels share the same [`Id`],
    /// - any label maps to a node [`Id`] absent from `nodes`,
    /// - any `Jump`, `JumpIf`, `Call`, or `MenuOption` references an undefined label, or
    /// - any `Menu` has zero options.
    pub fn new(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<(Id, Id)>,
    ) -> Result<Self, ProgramError> {
        Self::build_internal(program_id, nodes, labels, None)
    }

    /// Validates and constructs a [`Program`] starting at an explicit `entry_label`.
    ///
    /// # Errors
    /// Returns all errors of [`Program::new`], plus [`ProgramError::InvalidId`] if
    /// `entry_label` is [`Id::INVALID`] or [`ProgramError::UnresolvedLabel`] if
    /// `entry_label` is not present in `labels`.
    pub fn with_entry(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<(Id, Id)>,
        entry_label: Id,
    ) -> Result<Self, ProgramError> {
        Self::build_internal(program_id, nodes, labels, Some(entry_label))
    }

    fn build_internal(
        program_id: Id,
        nodes: Vec<Node>,
        labels: Vec<(Id, Id)>,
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

        // Pass 2: validate labels and verify every label targets an existing node.
        let mut label_map = BTreeMap::new();
        for (label_id, target_node_id) in labels {
            validate_id(label_id, "label", None)?;
            validate_id(target_node_id, "label_target", None)?;
            if !node_index.contains_key(&target_node_id) {
                return Err(ProgramError::UnresolvedLabelTarget {
                    label: label_id,
                    node: target_node_id,
                });
            }
            if label_map.insert(label_id, target_node_id).is_some() {
                return Err(ProgramError::DuplicateLabel { label: label_id });
            }
        }

        // Resolve entry point.
        let (entry, entry_index) = match entry_label {
            Some(lbl) => {
                validate_id(lbl, "entry_label", None)?;
                let target = resolve_label(&label_map, &node_index, lbl, None)?;
                (target.node, target.index)
            }
            None => (nodes[0].id, 0),
        };

        // Pass 3: validate instructions and resolve all label targets to node IDs + indices.
        let mut compiled = Vec::with_capacity(nodes.len());
        for node in nodes {
            let nid = node.id;
            let instr = match node.instruction {
                Instruction::Say {
                    speaker,
                    face,
                    text,
                } => {
                    validate_opt_id(speaker, "say.speaker", Some(nid))?;
                    validate_opt_id(face, "say.face", Some(nid))?;
                    validate_id(text, "say.text", Some(nid))?;
                    CompiledInstruction::Say {
                        speaker,
                        face,
                        text,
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
                                Some(resolve_label(&label_map, &node_index, lbl, Some(nid))?)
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
                Instruction::End => CompiledInstruction::End,
                Instruction::Jump { target } => {
                    validate_id(target, "jump.target", Some(nid))?;
                    let resolved = resolve_label(&label_map, &node_index, target, Some(nid))?;
                    CompiledInstruction::Jump { target: resolved }
                }
                Instruction::JumpIf { condition, target } => {
                    validate_id(target, "jump_if.target", Some(nid))?;
                    let resolved = resolve_label(&label_map, &node_index, target, Some(nid))?;
                    CompiledInstruction::JumpIf {
                        condition,
                        target: resolved,
                    }
                }
                Instruction::Call { target } => {
                    validate_id(target, "call.target", Some(nid))?;
                    let resolved = resolve_label(&label_map, &node_index, target, Some(nid))?;
                    CompiledInstruction::Call { target: resolved }
                }
                Instruction::Return => CompiledInstruction::Return,
                Instruction::Set { name, expr } => {
                    validate_id(name, "set.name", Some(nid))?;
                    CompiledInstruction::Set { name, expr }
                }
                Instruction::Cue(cue) => {
                    validate_cue(cue, nid)?;
                    CompiledInstruction::Cue(cue)
                }
                Instruction::Host { effect, arg } => {
                    validate_id(effect, "host.effect", Some(nid))?;
                    CompiledInstruction::Host { effect, arg }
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
        self.labels.get(&label).copied()
    }

    /// Returns the deterministic 64-bit content hash computed at construction.
    ///
    /// Computed via [`vn_core::StateHasher`] over:
    /// 1. Domain tag `b"vn-story:Program:v1"`
    /// 2. `program_id` (`u32` LE) and `entry` node ID (`u32` LE)
    /// 3. `labels` count (`u64` LE) and `(label_id, target_node_id)` pairs in
    ///    ascending `BTreeMap` label-ID order
    /// 4. `nodes` count (`u64` LE) and each node in authored order (`node.id`,
    ///    instruction discriminant tag, and fields; expressions via canonical
    ///    span-independent pre-order AST traversal)
    #[must_use]
    pub const fn content_hash(&self) -> u64 {
        self.content_hash
    }

    /// Returns every distinct variable [`Id`] read or written anywhere in this
    /// program (conditions, `Set` targets and expressions, `Host` argument
    /// expressions, and `MenuOption` conditions/effects), sorted in ascending
    /// [`Id`] order.
    #[must_use]
    pub fn referenced_vars(&self) -> Vec<Id> {
        let mut vars = BTreeSet::new();
        for node in &self.nodes {
            match &node.instruction {
                CompiledInstruction::Set { name, expr } => {
                    vars.insert(*name);
                    vars.extend(expr.referenced_vars());
                }
                CompiledInstruction::JumpIf { condition, .. } => {
                    vars.extend(condition.referenced_vars());
                }
                CompiledInstruction::Host {
                    arg: Some(expr), ..
                } => {
                    vars.extend(expr.referenced_vars());
                }
                CompiledInstruction::Menu { options, .. } => {
                    for opt in options {
                        if let Some(cond) = &opt.condition {
                            vars.extend(cond.referenced_vars());
                        }
                        for effect in &opt.effects {
                            match effect {
                                Effect::Set { name, expr } => {
                                    vars.insert(*name);
                                    vars.extend(expr.referenced_vars());
                                }
                                Effect::Host {
                                    arg: Some(expr), ..
                                } => {
                                    vars.extend(expr.referenced_vars());
                                }
                                Effect::Host { arg: None, .. } => {}
                            }
                        }
                    }
                }
                CompiledInstruction::Say { .. }
                | CompiledInstruction::Screen { .. }
                | CompiledInstruction::End
                | CompiledInstruction::Jump { .. }
                | CompiledInstruction::Call { .. }
                | CompiledInstruction::Return
                | CompiledInstruction::Cue(_)
                | CompiledInstruction::Host { arg: None, .. } => {}
            }
        }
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
                | CompiledInstruction::Set { .. }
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
                | CompiledInstruction::Call { target } => {
                    stack.push(target.index);
                    if let Some(n) = next_idx {
                        stack.push(n);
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
    labels: Vec<(Id, Id)>,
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

    /// Registers a label mapping `label -> node`.
    #[must_use]
    pub fn label(mut self, label: Id, node: Id) -> Self {
        self.labels.push((label, node));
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
        Effect::Host { effect, .. } => validate_id(*effect, "effect.host.effect", Some(node)),
    }
}

fn validate_cue(cue: Cue, node: Id) -> Result<(), ProgramError> {
    match cue {
        Cue::Background { asset } => validate_id(asset, "cue.background.asset", Some(node)),
        Cue::Show { actor, asset, .. } => {
            validate_id(actor, "cue.show.actor", Some(node))?;
            validate_id(asset, "cue.show.asset", Some(node))
        }
        Cue::Hide { actor } => validate_id(actor, "cue.hide.actor", Some(node)),
        Cue::HideAll => Ok(()),
        Cue::Audio { channel, cue } => {
            validate_id(channel, "cue.audio.channel", Some(node))?;
            validate_id(cue, "cue.audio.cue", Some(node))
        }
        Cue::StopAudio { channel } => validate_id(channel, "cue.stop_audio.channel", Some(node)),
    }
}

fn resolve_label(
    labels: &BTreeMap<Id, Id>,
    node_index: &BTreeMap<Id, usize>,
    label: Id,
    source_node: Option<Id>,
) -> Result<ResolvedTarget, ProgramError> {
    let &target_node = labels.get(&label).ok_or(ProgramError::UnresolvedLabel {
        label,
        node: source_node,
    })?;
    let &index = node_index
        .get(&target_node)
        .ok_or(ProgramError::UnresolvedLabelTarget {
            label,
            node: target_node,
        })?;
    Ok(ResolvedTarget {
        node: target_node,
        index,
    })
}

fn compute_content_hash(
    program_id: Id,
    entry: Id,
    labels: &BTreeMap<Id, Id>,
    nodes: &[CompiledNode],
) -> u64 {
    let mut hasher = StateHasher::new();
    hasher.write_bytes(PROGRAM_HASH_DOMAIN);
    hasher.write_u32(program_id.raw());
    hasher.write_u32(entry.raw());

    // Labels in BTreeMap ascending order.
    hasher.write_u64(labels.len() as u64);
    for (&label_id, &target_node_id) in labels {
        hasher.write_u32(label_id.raw());
        hasher.write_u32(target_node_id.raw());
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

fn hash_i32(hasher: &mut StateHasher, value: i32) {
    hasher.write_bytes(&value.to_le_bytes());
}

fn hash_instruction(hasher: &mut StateHasher, instr: &CompiledInstruction) {
    match instr {
        CompiledInstruction::Say {
            speaker,
            face,
            text,
        } => {
            hasher.write_u8(0);
            hash_opt_id(hasher, *speaker);
            hash_opt_id(hasher, *face);
            hasher.write_u32(text.raw());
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
        CompiledInstruction::Call { target } => {
            hasher.write_u8(6);
            hasher.write_u32(target.node.raw());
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
        CompiledInstruction::Host { effect, arg } => {
            hasher.write_u8(10);
            hasher.write_u32(effect.raw());
            hash_opt_expr(hasher, arg.as_ref());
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
        Effect::Host { effect, arg } => {
            hasher.write_u8(1);
            hasher.write_u32(effect.raw());
            hash_opt_expr(hasher, arg.as_ref());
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
