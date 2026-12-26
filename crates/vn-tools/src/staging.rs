//! Control-flow graph (CFG) staging scanner for visual novel stories.
//!
//! Performs a bounded, deterministic forward dataflow analysis over the story
//! CFG starting at `entry_label` to catch presentation staging defects:
//! - [`code::STAGE_NO_BACKGROUND`]: `Say` or `Show` reachable when no `Background`/`Scene` has been set.
//! - [`code::STAGE_HIDE_NOT_SHOWN`]: `Cue::Hide` targeting an actor definitely absent from the stage.
//! - [`code::STAGE_STOP_AUDIO_NOT_PLAYING`]: `Cue::StopAudio` targeting an audio channel not playing.
//! - [`code::STAGE_BRANCH_MISMATCH`]: CFG merge point where incoming branches disagree on
//!   background presence or an actor's presence on stage.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::diagnostic::{code, Diagnostic, Diagnostics};
use crate::schema::{RawCue, RawInstruction, RawStory};

/// Three-valued presence lattice for stage elements (`Absent`/`Present` -> `Mixed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presence {
    Absent,
    Present,
    Mixed,
}

impl Presence {
    fn join(self, other: Self) -> Self {
        if self == other {
            self
        } else {
            Self::Mixed
        }
    }
}

/// Abstract presentation state at a story CFG node.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AbstractStage {
    background: Presence,
    actors: BTreeMap<String, Presence>,
    audio: BTreeMap<String, Presence>,
}

impl AbstractStage {
    fn initial() -> Self {
        Self {
            background: Presence::Absent,
            actors: BTreeMap::new(),
            audio: BTreeMap::new(),
        }
    }

    fn actor_state(&self, actor: &str) -> Presence {
        self.actors.get(actor).copied().unwrap_or(Presence::Absent)
    }

    fn audio_state(&self, channel: &str) -> Presence {
        self.audio.get(channel).copied().unwrap_or(Presence::Absent)
    }

    /// Joins `incoming` into `self`, returning `true` if `self` changed.
    fn join_from(&mut self, incoming: &Self) -> bool {
        let mut changed = false;

        let new_bg = self.background.join(incoming.background);
        if new_bg != self.background {
            self.background = new_bg;
            changed = true;
        }

        let mut all_actors: BTreeSet<String> = BTreeSet::new();
        for k in self.actors.keys() {
            all_actors.insert(k.clone());
        }
        for k in incoming.actors.keys() {
            all_actors.insert(k.clone());
        }
        for actor in all_actors {
            let a = self.actor_state(&actor);
            let b = incoming.actor_state(&actor);
            let j = a.join(b);
            if j != a {
                self.actors.insert(actor, j);
                changed = true;
            }
        }

        let mut all_audio: BTreeSet<String> = BTreeSet::new();
        for k in self.audio.keys() {
            all_audio.insert(k.clone());
        }
        for k in incoming.audio.keys() {
            all_audio.insert(k.clone());
        }
        for chan in all_audio {
            let a = self.audio_state(&chan);
            let b = incoming.audio_state(&chan);
            let j = a.join(b);
            if j != a {
                self.audio.insert(chan, j);
                changed = true;
            }
        }

        changed
    }

    fn apply_cue(&mut self, cue: &RawCue) {
        match cue {
            RawCue::Background { .. } => {
                self.background = Presence::Present;
            }
            RawCue::Scene { .. } => {
                self.background = Presence::Present;
                self.actors.clear();
            }
            RawCue::Show { actor, .. } => {
                self.actors.insert(actor.clone(), Presence::Present);
            }
            RawCue::Hide { actor } => {
                self.actors.insert(actor.clone(), Presence::Absent);
            }
            RawCue::HideAll => {
                self.actors.clear();
            }
            RawCue::Audio { channel, .. } => {
                self.audio.insert(channel.clone(), Presence::Present);
            }
            RawCue::StopAudio { channel } => {
                self.audio.insert(channel.clone(), Presence::Absent);
            }
        }
    }
}

/// Runs deterministic CFG staging analysis over `story` starting at `entry_label`.
pub(crate) fn scan_story_staging(story: &RawStory, entry_label: &str, diags: &mut Diagnostics) {
    if story.nodes.is_empty() {
        return;
    }

    let mut node_index: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, n) in story.nodes.iter().enumerate() {
        node_index.entry(n.id.as_str()).or_insert(i);
    }

    let mut label_target: BTreeMap<&str, usize> = BTreeMap::new();
    for lbl in &story.labels {
        if let Some(&idx) = node_index.get(lbl.target.as_str()) {
            label_target.entry(lbl.name.as_str()).or_insert(idx);
        }
    }

    let Some(&entry_idx) = label_target.get(entry_label) else {
        return;
    };

    // Collect non-preserve_stage call return targets so Return can propagate back.
    let mut non_preserving_return_targets: Vec<usize> = Vec::new();
    for (i, node) in story.nodes.iter().enumerate() {
        if let RawInstruction::Call {
            preserve_stage: false,
            ..
        } = &node.instruction
        {
            if i + 1 < story.nodes.len() {
                non_preserving_return_targets.push(i + 1);
            }
        }
    }

    let n = story.nodes.len();
    let mut entry_states: Vec<Option<AbstractStage>> = vec![None; n];
    let mut preds_seen: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut queue: VecDeque<usize> = VecDeque::new();

    entry_states[entry_idx] = Some(AbstractStage::initial());
    queue.push_back(entry_idx);

    // Bounded worklist fixpoint (lattice height is 2, so convergence is guaranteed).
    let max_iterations = n.saturating_mul(16).max(64);
    let mut iterations = 0usize;

    while let Some(idx) = queue.pop_front() {
        iterations += 1;
        if iterations > max_iterations {
            break;
        }
        let Some(in_state) = entry_states[idx].clone() else {
            continue;
        };

        let mut out_state = in_state.clone();
        if let RawInstruction::Cue(ref cue) = story.nodes[idx].instruction {
            out_state.apply_cue(cue);
        }

        let mut propagate = |target: usize, state: &AbstractStage, q: &mut VecDeque<usize>| {
            preds_seen[target].insert(idx);
            match &mut entry_states[target] {
                None => {
                    entry_states[target] = Some(state.clone());
                    q.push_back(target);
                }
                Some(existing) => {
                    if existing.join_from(state) {
                        q.push_back(target);
                    }
                }
            }
        };

        let fallthrough = if idx + 1 < n { Some(idx + 1) } else { None };

        match &story.nodes[idx].instruction {
            RawInstruction::End => {}
            RawInstruction::Jump { target, .. } => {
                if let Some(&t) = label_target.get(target.as_str()) {
                    propagate(t, &out_state, &mut queue);
                }
            }
            RawInstruction::JumpIf { target, .. } => {
                if let Some(&t) = label_target.get(target.as_str()) {
                    propagate(t, &out_state, &mut queue);
                }
                if let Some(ft) = fallthrough {
                    propagate(ft, &out_state, &mut queue);
                }
            }
            RawInstruction::Switch { cases, default, .. } => {
                for c in cases {
                    if let Some(&t) = label_target.get(c.target.as_str()) {
                        propagate(t, &out_state, &mut queue);
                    }
                }
                if let Some((def_lbl, _)) = default {
                    if let Some(&t) = label_target.get(def_lbl.as_str()) {
                        propagate(t, &out_state, &mut queue);
                    }
                } else if let Some(ft) = fallthrough {
                    propagate(ft, &out_state, &mut queue);
                }
            }
            RawInstruction::Menu { options, .. } => {
                for opt in options {
                    if let Some((tgt, _)) = &opt.target {
                        if let Some(&t) = label_target.get(tgt.as_str()) {
                            propagate(t, &out_state, &mut queue);
                        }
                    } else if let Some(ft) = fallthrough {
                        propagate(ft, &out_state, &mut queue);
                    }
                }
            }
            RawInstruction::Call {
                target,
                preserve_stage,
                ..
            } => {
                if let Some(&t) = label_target.get(target.as_str()) {
                    propagate(t, &out_state, &mut queue);
                }
                if *preserve_stage {
                    if let Some(ft) = fallthrough {
                        // Caller's stage is restored on Return.
                        propagate(ft, &in_state, &mut queue);
                    }
                }
            }
            RawInstruction::Return => {
                for &ret_target in &non_preserving_return_targets {
                    propagate(ret_target, &out_state, &mut queue);
                }
            }
            _ => {
                if let Some(ft) = fallthrough {
                    propagate(ft, &out_state, &mut queue);
                }
            }
        }
    }

    // Emit deterministic diagnostics from the converged fixpoint.
    for (idx, node) in story.nodes.iter().enumerate() {
        let Some(ref state) = entry_states[idx] else {
            continue;
        };

        // 1. Branch-merge consistency check.
        if preds_seen[idx].len() >= 2 {
            if state.background == Presence::Mixed {
                diags.push(Diagnostic::warning(
                    code::STAGE_BRANCH_MISMATCH,
                    &node.loc.file,
                    node.loc.pos.line,
                    node.loc.pos.column,
                    &node.loc.path,
                    format!(
                        "node `{}` merges branches with inconsistent background state (set on one path, unset on another)",
                        node.id
                    ),
                ));
            }
            for (actor, &presence) in &state.actors {
                if presence == Presence::Mixed {
                    diags.push(Diagnostic::warning(
                        code::STAGE_BRANCH_MISMATCH,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "node `{}` merges branches with inconsistent stage presence for actor `{actor}`",
                            node.id
                        ),
                    ));
                }
            }
        }

        // 2. Per-node staging checks.
        match &node.instruction {
            RawInstruction::Say { .. } => {
                if state.background == Presence::Absent {
                    diags.push(Diagnostic::warning(
                        code::STAGE_NO_BACKGROUND,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "dialogue node `{}` is reachable with no background or scene set",
                            node.id
                        ),
                    ));
                }
            }
            RawInstruction::Cue(RawCue::Show { actor, .. }) => {
                if state.background == Presence::Absent {
                    diags.push(Diagnostic::warning(
                        code::STAGE_NO_BACKGROUND,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "show cue for actor `{actor}` at node `{}` is reachable with no background or scene set",
                            node.id
                        ),
                    ));
                }
            }
            RawInstruction::Cue(RawCue::Hide { actor }) => {
                if state.actor_state(actor) == Presence::Absent {
                    diags.push(Diagnostic::warning(
                        code::STAGE_HIDE_NOT_SHOWN,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "hide cue for actor `{actor}` at node `{}` hides an actor not currently on stage",
                            node.id
                        ),
                    ));
                }
            }
            RawInstruction::Cue(RawCue::StopAudio { channel })
                if state.audio_state(channel) == Presence::Absent =>
            {
                diags.push(Diagnostic::warning(
                    code::STAGE_STOP_AUDIO_NOT_PLAYING,
                    &node.loc.file,
                    node.loc.pos.line,
                    node.loc.pos.column,
                    &node.loc.path,
                    format!(
                        "stop_audio cue for channel `{channel}` at node `{}` stops a channel that is not playing",
                        node.id
                    ),
                ));
            }
            _ => {}
        }
    }
}
