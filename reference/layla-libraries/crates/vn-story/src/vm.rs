//! The script VM: program counter, call stack, variables, stage and
//! the pending audio-event queue.
//!
//! Execution model: the VM always rests *on* a blocking instruction
//! (`Say`, `Menu` or `End`) or past the last instruction. Creating
//! the VM and every [`Vm::advance`] run non-blocking instructions
//! (labels, sets, jumps, calls, scene/show/hide, audio cues) until
//! the next blocking one, so a shell only ever renders a [`Frame`]
//! and forwards taps/choices.

use vn_core::error::{Error, Result};
use crate::program::{
    AudioAction, AudioChannel, AudioCue, Effect, Frame, FrameKind, Instruction, Program, Stage,
};
use vn_ui::screen::{Screen, ScreenAction, ScreenView, WidgetView};
use std::collections::{BTreeMap, BTreeSet};
use vn_core::value::Variables;

/// Default cap on non-blocking instructions per advance. A script
/// that loops forever without dialogue hits this instead of hanging
/// the shell.
pub const DEFAULT_STEP_LIMIT: usize = 10_000;

/// Dialogue history cap (`config.history_length = 250` in the
/// source game). Oldest entries drop off.
pub const HISTORY_LIMIT: usize = 250;

/// One shown dialogue line, for the history screen. `pc` is the
/// language-independent instruction index: after a language switch
/// the game layer re-renders who/text from the program at `pc`, so
/// history follows the current language (design §3.2: ids, not
/// rendered text). `who`/`text` are the fallback for entries whose
/// pc no longer points at a say (hand-edited saves).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub who: String,
    pub text: String,
    pub pc: usize,
}

#[derive(Debug)]
pub struct Vm {
    pub(crate) program: Program,
    pub(crate) pc: usize,
    pub(crate) call_stack: Vec<usize>,
    pub(crate) vars: Variables,
    pub(crate) stage: Stage,
    pub(crate) audio_queue: Vec<AudioCue>,
    /// Looping cues currently sounding, by channel. Tracked so a
    /// save can restart music/ambience on load; one-shots are not
    /// recorded (replaying a door slam after load would be wrong).
    pub(crate) audio_now: BTreeMap<AudioChannel, AudioCue>,
    pub(crate) ended: bool,
    pub(crate) step_limit: usize,
    /// Unknown effects / tolerated errors, oldest first, capped.
    pub(crate) effect_log: Vec<String>,
    pub(crate) effect_count: usize,
    /// Game-layer handler for `Effect::Host` strings (shops…).
    /// A plain fn pointer: no allocation, survives save/load by
    /// re-registration in the game layer, never serialised.
    pub(crate) host_handler: Option<HostHandler>,
    /// Shown dialogue lines, oldest first, capped at
    /// [`HISTORY_LIMIT`]. Persisted in saves (milestone 7d).
    pub(crate) history: Vec<HistoryEntry>,
    /// Pc of the say currently resting, already recorded. Guards
    /// against duplicates when a GUI screen is opened over a line
    /// and closed back onto it, or a save/language reload rests on
    /// the same line again. Cleared when the player advances past
    /// the line, so a script loop back to it records it again.
    pub(crate) history_at_pc: Option<usize>,
    /// Instruction indices of say lines already shown (skip-unseen
    /// groundwork, architecture v2 stage 2). Unlike `history` this
    /// is uncapped and survives history clearing; persisted in
    /// saves as an optional `seen` array (old saves derive it from
    /// history pcs).
    pub(crate) seen: BTreeSet<usize>,
}

/// Serializable VM state, the boundary between vn-story and
/// vn-save: vn-save turns this into versioned JSON (and back)
/// without touching VM internals. Host handler, step limit and
/// effect log are runtime concerns and are not snapshotted.
#[derive(Clone, Debug, Default)]
pub struct VmSnapshot {
    pub pc: usize,
    pub call_stack: Vec<usize>,
    pub vars: Variables,
    pub stage: Stage,
    pub audio_queue: Vec<AudioCue>,
    pub audio_now: BTreeMap<AudioChannel, AudioCue>,
    pub ended: bool,
    pub history: Vec<HistoryEntry>,
    pub seen: BTreeSet<usize>,
}

/// What a host system asks the VM to do after an effect
/// (milestone 5a: event-queue starts jump to the event label,
/// letter opens call the letter label, the letter chain returns).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum HostAction {
    #[default]
    None,
    Jump(String),
    /// Push the next instruction as return address, then jump.
    /// Only meaningful from `Instruction::Effect` / screen widgets,
    /// where the next instruction is the fallthrough.
    Call(String),
    Return,
    /// Stay on the current blocking instruction and re-render it
    /// (milestone 6d minigame turns): the widget/menu action is
    /// not taken, so a playable loop can live inside the script's
    /// own `call screen` without losing its continuation. From a
    /// raw `Instruction::Effect` it is a no-op fallthrough.
    Stay,
}

/// Host-system effect outcome: a player-facing message (shown via
/// the `__host_message` variable) plus an optional control action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostOutcome {
    pub message: String,
    pub action: HostAction,
}

impl HostOutcome {
    pub fn message(message: impl Into<String>) -> Self {
        HostOutcome { message: message.into(), action: HostAction::None }
    }
    pub fn jump(label: impl Into<String>) -> Self {
        HostOutcome { message: String::new(), action: HostAction::Jump(label.into()) }
    }
    pub fn call(label: impl Into<String>) -> Self {
        HostOutcome { message: String::new(), action: HostAction::Call(label.into()) }
    }
    pub fn stay(message: impl Into<String>) -> Self {
        HostOutcome { message: message.into(), action: HostAction::Stay }
    }
}

impl From<String> for HostOutcome {
    fn from(message: String) -> Self {
        HostOutcome::message(message)
    }
}
impl From<&str> for HostOutcome {
    fn from(message: &str) -> Self {
        HostOutcome::message(message)
    }
}

/// Error string a host handler returns for an effect string it does
/// not model: the VM logs it as an unknown stub effect (the
/// pre-5a behaviour) instead of showing it to the player.
pub const HOST_UNHANDLED: &str = "__host_unhandled";

/// Host-system effect handler: mutate variables, return a
/// [`HostOutcome`]. It receives `Effect::Host` strings from
/// menus/screens, raw script `Instruction::Effect` lines (so game
/// systems can model `$ queue.start()`-style Python calls), and
/// `__label <name>` on entering a non-synthetic label (Ren'Py
/// `config.label_callbacks`; the outcome action is ignored there).
pub type HostHandler =
    fn(&mut Variables, &str) -> std::result::Result<HostOutcome, String>;

impl Vm {
    /// Create a VM and run to the first blocking instruction.
    pub fn new(program: Program) -> Result<Self> {
        Self::new_with_vars(program, Variables::new())
    }

    /// Like [`Vm::new`], with initial variables (game defaults:
    /// flags, difficulty, …). Expressions read unset variables as an
    /// error, so scripts/games initialise what conditions reference.
    pub fn new_with_vars(program: Program, vars: Variables) -> Result<Self> {
        let mut vm = Vm {
            program,
            pc: 0,
            call_stack: Vec::new(),
            vars,
            stage: Stage::new(),
            audio_queue: Vec::new(),
            audio_now: BTreeMap::new(),
            ended: false,
            step_limit: DEFAULT_STEP_LIMIT,
            effect_log: Vec::new(),
            effect_count: 0,
            host_handler: None,
            history: Vec::new(),
            history_at_pc: None,
            seen: BTreeSet::new(),
        };
        vm.run_until_blocking()?;
        Ok(vm)
    }

    pub fn set_step_limit(&mut self, limit: usize) { self.step_limit = limit; }
    /// Register the game layer's `Effect::Host` handler. Call again
    /// after loading a save (handlers are not saved).
    pub fn set_host_handler(&mut self, handler: HostHandler) {
        self.host_handler = Some(handler);
    }
    pub fn program(&self) -> &Program { &self.program }
    pub fn pc(&self) -> usize { self.pc }
    pub fn call_depth(&self) -> usize { self.call_stack.len() }
    pub fn is_ended(&self) -> bool { self.ended }
    pub fn vars(&self) -> &Variables { &self.vars }
    pub fn vars_mut(&mut self) -> &mut Variables { &mut self.vars }
    pub fn stage(&self) -> &Stage { &self.stage }
    /// Total unknown effects / tolerated errors seen so far.
    pub fn effect_count(&self) -> usize { self.effect_count }
    /// The most recent logged effects (capped at 64 entries).
    pub fn effect_log(&self) -> &[String] { &self.effect_log }
    /// Shown dialogue lines, oldest first (history screen data).
    pub fn history(&self) -> &[HistoryEntry] { &self.history }
    /// Disjoint field access for game-layer mirrors that write
    /// vars while reading history/program (history screen sync).
    pub fn vars_history_program(
        &mut self,
    ) -> (&mut Variables, &[HistoryEntry], &Program) {
        (&mut self.vars, &self.history, &self.program)
    }
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.history_at_pc = None;
    }
    /// Say-line pcs already shown (skip-unseen groundwork).
    pub fn seen(&self) -> &BTreeSet<usize> { &self.seen }
    pub fn has_seen(&self, pc: usize) -> bool { self.seen.contains(&pc) }
    /// Capture the serializable state (vn-save boundary).
    pub fn snapshot(&self) -> VmSnapshot {
        VmSnapshot {
            pc: self.pc,
            call_stack: self.call_stack.clone(),
            vars: self.vars.clone(),
            stage: self.stage.clone(),
            audio_queue: self.audio_queue.clone(),
            audio_now: self.audio_now.clone(),
            ended: self.ended,
            history: self.history.clone(),
            seen: self.seen.clone(),
        }
    }
    /// Rebuild a VM from a snapshot. Caller (vn-save) bounds-checks
    /// pc/call-stack/history/seen against the program first.
    pub fn from_snapshot(program: Program, snap: VmSnapshot) -> Self {
        let history_at_pc = match snap.history.last() {
            Some(last) if last.pc == snap.pc => Some(snap.pc),
            _ => None,
        };
        Vm {
            program,
            pc: snap.pc,
            call_stack: snap.call_stack,
            vars: snap.vars,
            stage: snap.stage,
            audio_queue: snap.audio_queue,
            audio_now: snap.audio_now,
            ended: snap.ended,
            step_limit: DEFAULT_STEP_LIMIT,
            effect_log: Vec::new(),
            effect_count: 0,
            host_handler: None,
            history: snap.history,
            history_at_pc,
            seen: snap.seen,
        }
    }

    /// Record the say the VM is resting on, once per showing.
    fn record_history(&mut self) {
        if self.history_at_pc == Some(self.pc) {
            return;
        }
        if let Some(Instruction::Say { who, text, .. }) = self.program.get(self.pc) {
            if text.trim().is_empty() {
                return; // face-change / empty says are not dialogue
            }
            self.seen.insert(self.pc);
            self.history.push(HistoryEntry {
                who: who.to_string(),
                text: text.clone(),
                pc: self.pc,
            });
            if self.history.len() > HISTORY_LIMIT {
                self.history.remove(0);
            }
            self.history_at_pc = Some(self.pc);
        }
    }

    pub(crate) fn log_effect(&mut self, what: String) {
        self.effect_count += 1;
        if self.effect_log.len() >= 64 { self.effect_log.remove(0); }
        self.effect_log.push(what);
    }

    /// Jump to a label, clearing the call stack (error recovery /
    /// shell-driven navigation such as "back to the room hub").
    pub fn goto_label(&mut self, label: &str) -> Result<Frame> {
        self.pc = self.program.label_index(label)?;
        self.history_at_pc = None;
        self.call_stack.clear();
        self.ended = false;
        self.run_until_blocking()?;
        self.frame()
    }

    /// Call a label as a subroutine over the current blocking
    /// instruction (pause-menu / GUI screens): the current pc is
    /// pushed, so `Return` in the called label rests back on the
    /// same line/menu/screen. History does not duplicate the line.
    pub fn call_label(&mut self, label: &str) -> Result<Frame> {
        let target = self.program.label_index(label)?;
        self.call_stack.push(self.pc);
        self.pc = target;
        self.ended = false;
        self.run_until_blocking()?;
        self.frame()
    }

    /// Pop one call frame and run to the next blocking
    /// instruction (shell Back button closing a pause-menu/GUI
    /// call). Errors, leaving the VM untouched, when the call
    /// stack is empty.
    pub fn return_from_call(&mut self) -> Result<Frame> {
        let Some(addr) = self.call_stack.pop() else {
            return Err(Error::UnexpectedInput("return with empty call stack"));
        };
        self.pc = addr;
        self.ended = false;
        self.run_until_blocking()?;
        self.frame()
    }

    /// Reset to the start with fresh variables/stage (audio queue
    /// cleared) and run to the first blocking instruction.
    pub fn restart(&mut self) -> Result<Frame> {
        self.pc = 0;
        self.call_stack.clear();
        self.vars.clear();
        self.stage = Stage::new();
        self.audio_queue.clear();
        self.audio_now.clear();
        self.ended = false;
        self.effect_log.clear();
        self.effect_count = 0;
        self.history.clear();
        self.history_at_pc = None;
        self.run_until_blocking()?;
        self.frame()
    }

    /// The frame a shell should render now. Pure: calling it twice
    /// returns the same frame (audio stays queued until drained).
    pub fn frame(&self) -> Result<Frame> {
        let total = self.program.len();
        let progress = (usize::min(self.pc + 1, total.max(1)), total);
        let base = Frame {
            kind: FrameKind::End,
            bg: self.stage.bg.clone().unwrap_or_default(),
            who: String::new(),
            face: String::new(),
            text: String::new(),
            options: Vec::new(),
            sprites: self.stage.sprites_sorted(),
            audio: self.audio_queue.clone(),
            screen: None,
            doll: String::new(),
            cg: String::new(),
            say_attrs: String::new(),
            progress,
        };
        if self.ended {
            return Ok(base);
        }
        match self.program.get(self.pc) {
            Some(Instruction::Say { who, face, text, attrs }) => Ok(Frame {
                kind: FrameKind::Say,
                who: who.to_string(),
                face: face.to_string(),
                text: text.clone(),
                say_attrs: attrs.to_string(),
                ..base
            }),
            Some(Instruction::Menu { who, text, options }) => {
                let visible = self.visible_options(options)?;
                if visible.is_empty() {
                    return Err(Error::NoVisibleOptions);
                }
                Ok(Frame {
                    kind: FrameKind::Choice,
                    who: who.clone(),
                    text: text.clone(),
                    options: visible.iter().map(|&i| options[i].label.clone()).collect(),
                    ..base
                })
            }
            Some(Instruction::Screen(screen)) => {
                let view = self.screen_view(screen);
                Ok(Frame {
                    kind: FrameKind::Screen,
                    bg: screen.bg.clone().unwrap_or(base.bg),
                    text: screen.title.clone(),
                    options: view.widgets.iter().map(|w| w.label.clone()).collect(),
                    screen: Some(view),
                    ..base
                })
            }
            // End instruction, or pc ran off the end of the program.
            _ => Ok(base),
        }
    }

    /// Take the pending audio events. Shells call this after
    /// rendering a frame and play/stop accordingly; until drained,
    /// events also appear in [`Frame::audio`]/[`Frame::encode`].
    pub fn drain_audio(&mut self) -> Vec<AudioCue> { std::mem::take(&mut self.audio_queue) }

    /// Looping cues currently sounding, by channel (save/restore
    /// and shell diagnostics). One-shots are never listed here.
    pub fn audio_now(&self) -> &BTreeMap<AudioChannel, AudioCue> { &self.audio_now }

    /// Player input: `None` for a tap on dialogue, `Some(i)` for a
    /// menu choice (`i` indexes the *visible* options in the frame).
    /// Runs to the next blocking instruction and returns its frame.
    pub fn advance(&mut self, choice: Option<usize>) -> Result<Frame> {
        if self.ended {
            return Err(Error::Ended);
        }
        match self.program.get(self.pc).cloned() {
            Some(Instruction::Say { .. }) => {
                if choice.is_some() {
                    return Err(Error::UnexpectedInput("choice during dialogue"));
                }
                self.history_at_pc = None;
                self.pc += 1;
            }
            Some(Instruction::Menu { options, .. }) => {
                let picked = choice.ok_or(Error::UnexpectedInput("tap at a menu"))?;
                let visible = self.visible_options(&options)?;
                let &opt_idx = visible.get(picked).ok_or(Error::InvalidChoice(picked))?;
                let option = &options[opt_idx];
                let mut action = HostAction::None;
                for effect in &option.effects {
                    let a = self.apply_effect(effect)?;
                    if a != HostAction::None {
                        action = a;
                    }
                }
                // A host action (event start…) overrides the
                // option's own target; Call from a menu has no
                // meaningful fallthrough, so it jumps.
                match action {
                    HostAction::Stay => return self.frame(),
                    HostAction::Jump(label) | HostAction::Call(label) => {
                        self.pc = self.program.label_index(&label)?
                    }
                    HostAction::Return => match self.call_stack.pop() {
                        Some(addr) => self.pc = addr,
                        None => {
                            self.ended = true;
                            return self.frame();
                        }
                    },
                    HostAction::None => match &option.target {
                        Some(target) => self.pc = self.program.label_index(target)?,
                        None => self.pc += 1,
                    },
                }
            }
            Some(Instruction::Screen(screen)) => {
                // A tap off the hotspots (or on a disabled one) is
                // not an error: the screen simply stays up.
                let Some(picked) = choice else {
                    return self.frame();
                };
                let visible = self.visible_widgets(&screen);
                let &widget_idx =
                    visible.get(picked).ok_or(Error::InvalidChoice(picked))?;
                let widget = screen.widgets[widget_idx].clone();
                if !self.widget_enabled(&widget) {
                    return self.frame();
                }
                let mut host_action = HostAction::None;
                for effect in &widget.effects {
                    let a = self.apply_effect(effect)?;
                    if a != HostAction::None {
                        host_action = a;
                    }
                }
                if let Some(bg) = &widget.bg {
                    self.stage.set_bg(bg.clone());
                }
                match host_action {
                    HostAction::Stay => return self.frame(),
                    HostAction::Jump(label) => {
                        self.pc = self.program.label_index(&label)?;
                        self.run_until_blocking()?;
                        return self.frame();
                    }
                    HostAction::Call(label) => {
                        self.call_stack.push(self.pc + 1);
                        self.pc = self.program.label_index(&label)?;
                        self.run_until_blocking()?;
                        return self.frame();
                    }
                    HostAction::Return => match self.call_stack.pop() {
                        Some(addr) => {
                            self.pc = addr;
                            self.run_until_blocking()?;
                            return self.frame();
                        }
                        None => {
                            self.ended = true;
                            return self.frame();
                        }
                    },
                    HostAction::None => {}
                }
                match &widget.action {
                    ScreenAction::Jump(label) => {
                        self.pc = self.program.label_index(label)?
                    }
                    ScreenAction::Call(label) => {
                        self.call_stack.push(self.pc + 1);
                        self.pc = self.program.label_index(label)?;
                    }
                    ScreenAction::Close => self.pc += 1,
                    ScreenAction::Return => match self.call_stack.pop() {
                        Some(addr) => self.pc = addr,
                        None => {
                            self.ended = true;
                            return self.frame();
                        }
                    },
                }
            }
            Some(Instruction::End) | None => {
                self.ended = true;
                return self.frame();
            }
            // run_until_blocking guarantees we rest on a blocking
            // instruction; anything else means state was hand-edited.
            Some(_) => return Err(Error::UnexpectedInput("vm not at a blocking instruction")),
        }
        self.run_until_blocking()?;
        self.frame()
    }

    fn visible_options(&self, options: &[crate::program::MenuOption]) -> Result<Vec<usize>> {
        let mut visible = Vec::new();
        for (i, opt) in options.iter().enumerate() {
            // A condition that cannot be evaluated (unset/ mistyped
            // variable from a transpiled script) hides the option
            // instead of crashing the shell.
            let show = match &opt.condition {
                None => true,
                Some(cond) => cond.eval_bool(&self.vars).unwrap_or(false),
            };
            if show {
                visible.push(i);
            }
        }
        // Never strand the player on an empty menu: if every
        // condition failed, show everything.
        if visible.is_empty() && !options.is_empty() {
            visible = (0..options.len()).collect();
        }
        Ok(visible)
    }

    /// Indices of the widgets whose `visible_if` passes (missing or
    /// unevaluable condition: visible / hidden respectively — an
    /// unknown lock flag must not leak a locked destination).
    fn visible_widgets(&self, screen: &Screen) -> Vec<usize> {
        screen
            .widgets
            .iter()
            .enumerate()
            .filter(|(_, w)| match &w.visible_if {
                None => true,
                Some(cond) => cond.eval_bool(&self.vars).unwrap_or(false),
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn widget_enabled(&self, widget: &vn_ui::screen::Widget) -> bool {
        match &widget.enabled_if {
            None => true,
            Some(cond) => cond.eval_bool(&self.vars).unwrap_or(false),
        }
    }

    fn screen_view(&self, screen: &Screen) -> ScreenView {
        ScreenView {
            id: screen.id.clone(),
            title: screen.title.clone(),
            widgets: self
                .visible_widgets(screen)
                .into_iter()
                .map(|i| {
                    let w = &screen.widgets[i];
                    WidgetView {
                        id: w.id.clone(),
                        label: w.label.clone(),
                        tooltip: w.tooltip.clone(),
                        rect: w.rect,
                        enabled: self.widget_enabled(w),
                        highlight: w
                            .highlight_if
                            .as_ref()
                            .map(|c| c.eval_bool(&self.vars).unwrap_or(false))
                            .unwrap_or(false),
                        image: w.image.clone().unwrap_or_default(),
                    }
                })
                .collect(),
        }
    }

    fn apply_effect(&mut self, effect: &Effect) -> Result<HostAction> {
        match effect {
            Effect::Set { name, expr } => match expr.eval(&self.vars) {
                Ok(value) => { self.vars.set(name.clone(), value); Ok(HostAction::None) }
                Err(e) => {
                    self.log_effect(format!("set {name}: {e}"));
                    Ok(HostAction::None)
                }
            },
            Effect::Host(raw) => Ok(self.host_effect(raw, true)),
        }
    }

    /// Run one host-system effect string. Host failures (not
    /// enough gold…) are gameplay, not VM errors: message to the
    /// player, screen stays. [`HOST_UNHANDLED`] (or no handler)
    /// keeps the logged-stub behaviour.
    fn host_effect(&mut self, raw: &str, clear_message: bool) -> HostAction {
        match self.host_handler {
            Some(handler) => match handler(&mut self.vars, raw) {
                Ok(outcome) => {
                    if clear_message || !outcome.message.is_empty() {
                        self.vars.set("__host_message", outcome.message);
                    }
                    outcome.action
                }
                Err(m) if m == HOST_UNHANDLED => {
                    self.log_effect(raw.to_string());
                    HostAction::None
                }
                Err(m) => {
                    self.vars.set("__host_message", m);
                    HostAction::None
                }
            },
            None => {
                self.log_effect(raw.to_string());
                HostAction::None
            }
        }
    }

    fn run_until_blocking(&mut self) -> Result<()> {
        let mut steps = 0usize;
        loop {
            let ins = match self.program.get(self.pc) {
                None => {
                    self.ended = true;
                    return Ok(());
                }
                Some(ins) => ins.clone(),
            };
            if ins.is_blocking() {
                if matches!(ins, Instruction::End) {
                    self.ended = true;
                }
                self.record_history();
                return Ok(());
            }
            steps += 1;
            if steps > self.step_limit {
                return Err(Error::StepLimitExceeded(self.step_limit));
            }
            match ins {
                Instruction::Label(name) => {
                    // Ren'Py label_callbacks: game systems track
                    // event completion on label entry. Synthetic
                    // loader labels (`__then_…`) are not script
                    // labels and never fire it.
                    if !name.starts_with("__") && self.host_handler.is_some() {
                        self.host_effect(&format!("__label {name}"), false);
                    }
                    self.pc += 1;
                }
                Instruction::Set { name, expr } => {
                    match expr.eval(&self.vars) {
                        Ok(value) => self.vars.set(name, value),
                        Err(e) => self.log_effect(format!("set {name}: {e}")),
                    }
                    self.pc += 1;
                }
                Instruction::Effect(raw) => {
                    // Raw script Python (`$ queue.start()`…): the
                    // game layer models the calls it knows and
                    // returns HOST_UNHANDLED for the rest, which
                    // stay logged no-op stubs.
                    match self.host_effect(&raw, false) {
                        HostAction::Jump(label) => {
                            self.pc = self.program.label_index(&label)?
                        }
                        HostAction::Call(label) => {
                            self.call_stack.push(self.pc + 1);
                            self.pc = self.program.label_index(&label)?;
                        }
                        HostAction::Return => match self.call_stack.pop() {
                            Some(addr) => self.pc = addr,
                            None => {
                                self.ended = true;
                                return Ok(());
                            }
                        },
                        HostAction::None | HostAction::Stay => self.pc += 1,
                    }
                }
                Instruction::Jump { label } => self.pc = self.program.label_index(&label)?,
                Instruction::JumpIf { condition, label } => {
                    // Unevaluable condition = false (logged), so a
                    // transpiled script with unimplemented systems
                    // keeps playing instead of dying.
                    let take = match condition.eval_bool(&self.vars) {
                        Ok(v) => v,
                        Err(e) => { self.log_effect(format!("cond: {e}")); false }
                    };
                    if take {
                        self.pc = self.program.label_index(&label)?;
                    } else {
                        self.pc += 1;
                    }
                }
                Instruction::Call { label } => {
                    self.call_stack.push(self.pc + 1);
                    self.pc = self.program.label_index(&label)?;
                }
                Instruction::Return => match self.call_stack.pop() {
                    Some(addr) => self.pc = addr,
                    None => {
                        // Returning from the entry point ends the program.
                        self.ended = true;
                        return Ok(());
                    }
                },
                Instruction::Scene { bg } => {
                    self.stage.scene(bg);
                    self.pc += 1;
                }
                Instruction::Background { bg } => {
                    self.stage.set_bg(bg);
                    self.pc += 1;
                }
                Instruction::Show(sprite) => {
                    self.stage.show(sprite);
                    self.pc += 1;
                }
                Instruction::Hide { id } => {
                    self.stage.hide(&id);
                    self.pc += 1;
                }
                Instruction::HideAll => {
                    self.stage.clear_sprites();
                    self.pc += 1;
                }
                Instruction::Audio(cue) => {
                    // Ren'Py if_changed: same track already sounding
                    // on the channel -> no restart cue at all.
                    if cue.if_changed
                        && self.audio_now.get(&cue.channel)
                            .map(|c| c.asset.as_deref()) == Some(cue.asset.as_deref())
                        && cue.asset.is_some()
                    {
                        self.pc += 1;
                        continue;
                    }
                    match cue.action {
                        AudioAction::Play if cue.looping => {
                            self.audio_now.insert(cue.channel, cue.clone());
                        }
                        // A non-looping play replaces whatever looped
                        // on that channel; stop clears it. Queue
                        // leaves the sounding cue untouched.
                        AudioAction::Play | AudioAction::Stop => {
                            self.audio_now.remove(&cue.channel);
                        }
                        AudioAction::Queue => {}
                    }
                    self.audio_queue.push(cue);
                    self.pc += 1;
                }
                Instruction::Say { .. }
                | Instruction::Menu { .. }
                | Instruction::Screen(_)
                | Instruction::End => {
                    unreachable!("blocking instructions returned above")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{AudioChannel, MenuOption};
    use vn_core::expr::Expr;
    use vn_core::value::Value;

    fn demo_program() -> Program {
        Program::new(
            "demo",
            vec![
                Instruction::scene("room.webp"),
                Instruction::Audio(AudioCue::music("theme.ogg")),
                Instruction::set("gold", Expr::int(10)),
                Instruction::label("start"),
                Instruction::say("Ada", "Hello."),
                Instruction::menu(
                    "What now?",
                    vec![
                        MenuOption::new("Buy a key (5 gold)")
                            .when(Expr::var("gold").ge(Expr::int(5)))
                            .effect(Effect::set(
                                "gold",
                                Expr::var("gold").sub(Expr::int(5)),
                            ))
                            .effect(Effect::set("has_key", Expr::bool_(true))),
                        MenuOption::new("Open the vault")
                            .when(Expr::var("has_key").eq(Expr::bool_(true)))
                            .goto("vault"),
                        MenuOption::new("Leave").goto("end"),
                    ],
                ),
                Instruction::jump("start"),
                Instruction::label("vault"),
                Instruction::call("fanfare"),
                Instruction::say("Ada", "It opened!"),
                Instruction::label("end"),
                Instruction::End,
                // Subroutine after End: only reachable via call.
                Instruction::label("fanfare"),
                Instruction::Audio(AudioCue::sound("fanfare.ogg")),
                Instruction::show("ada", "ada_happy.webp"),
                Instruction::Return,
            ],
        )
        .unwrap()
    }

    #[test]
    fn menu_conditions_effects_and_loop() {
        let mut vm = Vm::new(demo_program()).unwrap();
        let f = vm.frame().unwrap();
        assert_eq!(f.kind, FrameKind::Say);
        assert_eq!(f.bg, "room.webp");
        assert_eq!(f.audio.len(), 1);
        assert_eq!(f.audio[0].channel, AudioChannel::Music);
        assert_eq!(vm.drain_audio().len(), 1);
        assert!(vm.drain_audio().is_empty());

        // has_key is unset, so "Open the vault" is hidden. Wait —
        // its condition reads an unset variable, which is an error
        // by design; scripts initialise flags. Set it as a script
        // would, then check visibility.
        vm.vars_mut().set("has_key", false);
        let f = vm.advance(None).unwrap();
        assert_eq!(f.kind, FrameKind::Choice);
        assert_eq!(f.options, vec!["Buy a key (5 gold)", "Leave"]);

        // Buy the key: falls through to `jump start`, gold drops.
        let f = vm.advance(Some(0)).unwrap();
        assert_eq!(f.text, "Hello.");
        assert_eq!(vm.vars().get_int("gold").unwrap(), 5);
        assert!(vm.vars().get_bool("has_key").unwrap());

        // Now the vault option is visible (index 1).
        let f = vm.advance(None).unwrap();
        assert_eq!(f.options.len(), 3);
        let f = vm.advance(Some(1)).unwrap();
        // Call ran the subroutine (audio + show) and returned.
        assert_eq!(f.text, "It opened!");
        assert_eq!(f.audio.len(), 1);
        assert_eq!(f.sprites.len(), 1);
        assert_eq!(f.sprites[0].image, "ada_happy.webp");
        assert_eq!(vm.call_depth(), 0);

        let f = vm.advance(None).unwrap();
        assert_eq!(f.kind, FrameKind::End);
        assert!(vm.is_ended());
        assert_eq!(vm.advance(None).unwrap_err(), Error::Ended);
    }

    #[test]
    fn nested_calls_and_return_to_entry() {
        let program = Program::new(
            "calls",
            vec![
                Instruction::call("outer"),
                Instruction::say("", "back"),
                Instruction::Return, // empty stack: ends
                Instruction::label("outer"),
                Instruction::call("inner"),
                Instruction::set("x", Expr::var("x").add(Expr::int(1))),
                Instruction::Return,
                Instruction::label("inner"),
                Instruction::set("x", Expr::int(41)),
                Instruction::Return,
            ],
        )
        .unwrap();
        let mut vm = Vm::new(program).unwrap();
        assert_eq!(vm.frame().unwrap().text, "back");
        assert_eq!(vm.vars().get("x"), Some(&Value::Int(42)));
        let f = vm.advance(None).unwrap();
        assert_eq!(f.kind, FrameKind::End);
    }

    #[test]
    fn input_mismatch_and_bad_choice() {
        let mut vm = Vm::new(demo_program()).unwrap();
        vm.vars_mut().set("has_key", false);
        assert!(matches!(
            vm.advance(Some(0)),
            Err(Error::UnexpectedInput(_))
        ));
        vm.advance(None).unwrap(); // at menu
        assert!(matches!(vm.advance(None), Err(Error::UnexpectedInput(_))));
        assert_eq!(vm.advance(Some(99)).unwrap_err(), Error::InvalidChoice(99));
    }

    #[test]
    fn infinite_loop_hits_step_limit() {
        let program = Program::new(
            "loop",
            vec![Instruction::label("a"), Instruction::jump("a")],
        )
        .unwrap();
        assert!(matches!(
            Vm::new(program),
            Err(Error::StepLimitExceeded(DEFAULT_STEP_LIMIT))
        ));
    }

    #[test]
    fn scene_show_hide_through_vm() {
        let program = Program::new(
            "stage",
            vec![
                Instruction::scene("a.webp"),
                Instruction::show("ada", "ada.webp"),
                Instruction::say("", "one"),
                Instruction::hide("ada"),
                Instruction::say("", "two"),
                Instruction::show("bob", "bob.webp"),
                Instruction::scene("b.webp"), // clears bob
                Instruction::say("", "three"),
                Instruction::End,
            ],
        )
        .unwrap();
        let mut vm = Vm::new(program).unwrap();
        assert_eq!(vm.frame().unwrap().sprites.len(), 1);
        assert!(vm.advance(None).unwrap().sprites.is_empty());
        let f = vm.advance(None).unwrap();
        assert_eq!(f.bg, "b.webp");
        assert!(f.sprites.is_empty());
    }

    #[test]
    fn screen_widgets_gating_effects_and_travel() {
        use vn_ui::screen::{Rect, Screen, ScreenAction, Widget};
        let map = Screen::new(
            "map",
            "Map",
            vec![
                Widget::new("office", "Office", Rect::new(100, 100, 150, 100),
                            ScreenAction::jump("office"))
                    .effect(Effect::set("room", Expr::str_("office")))
                    .bg("office.webp")
                    .highlight_if(Expr::var("visited").not()),
                Widget::new("tower", "Tower", Rect::new(400, 100, 150, 100),
                            ScreenAction::jump("office"))
                    .visible_if(Expr::var("tower_unlocked")),
                Widget::new("busy", "Busy", Rect::new(700, 100, 150, 100),
                            ScreenAction::jump("office"))
                    .enabled_if(Expr::var("busy").not()),
                Widget::new("close", "Close", Rect::new(400, 850, 200, 100),
                            ScreenAction::Close),
            ],
        )
        .with_bg("castle.webp");
        let program = Program::new(
            "screens",
            vec![
                Instruction::scene("room.webp"),
                Instruction::Screen(map),
                Instruction::say("", "closed"),
                Instruction::jump("end"),
                Instruction::label("office"),
                Instruction::say("", "in the office"),
                Instruction::label("end"),
                Instruction::End,
            ],
        )
        .unwrap();
        let mut vars = Variables::new();
        vars.set("visited", false);
        vars.set("tower_unlocked", false);
        vars.set("busy", true);
        let mut vm = Vm::new_with_vars(program, vars).unwrap();
        let f = vm.frame().unwrap();
        assert_eq!(f.kind, FrameKind::Screen);
        assert_eq!(f.bg, "castle.webp"); // screen bg over stage bg
        let view = f.screen.as_ref().unwrap();
        // Locked tower hidden, busy shown disabled, office glowing.
        let ids: Vec<&str> = view.widgets.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, vec!["office", "busy", "close"]);
        assert!(view.widgets[0].highlight);
        assert!(!view.widgets[1].enabled);
        assert_eq!(f.options, vec!["Office", "Busy", "Close"]);
        // Tap off-hotspot and on the disabled widget: screen stays.
        assert_eq!(vm.advance(None).unwrap().kind, FrameKind::Screen);
        assert_eq!(vm.advance(Some(1)).unwrap().kind, FrameKind::Screen);
        assert_eq!(vm.advance(Some(99)).unwrap_err(), Error::InvalidChoice(99));
        // Pick office: effect + bg swap run before the jump.
        let f = vm.advance(Some(0)).unwrap();
        assert_eq!(f.text, "in the office");
        assert_eq!(f.bg, "office.webp");
        assert_eq!(vm.vars().get_str("room").unwrap(), "office");
        // Save/resting on a screen round-trips through pc alone.
        let mut vm2 = Vm::new_with_vars(
            vm.program().clone(),
            {
                let mut v = Variables::new();
                v.set("visited", true);
                v.set("tower_unlocked", true);
                v.set("busy", false);
                v
            },
        )
        .unwrap();
        // Snapshot/restore (JSON form lives in vn-save).
        let loaded = Vm::from_snapshot(vm2.program().clone(), vm2.snapshot());
        let view = loaded.frame().unwrap().screen.unwrap();
        assert_eq!(view.widgets.len(), 4); // tower now visible
        assert!(!view.widgets[0].highlight); // visited: no glow
        // Close falls through to the next instruction.
        let close = view.widgets.iter().position(|w| w.id == "close").unwrap();
        assert_eq!(vm2.advance(Some(close)).unwrap().text, "closed");
    }

    #[test]
    fn history_records_once_per_showing_and_caps() {
        // Loop program: say -> menu -> back to say. Each showing
        // records once; resting/frame() never duplicates.
        let mut ins = vec![Instruction::label("top")];
        for i in 0..(HISTORY_LIMIT + 5) {
            ins.push(Instruction::say("Ada", &format!("line {i}")));
        }
        ins.push(Instruction::End);
        let mut vm = Vm::new(Program::new("hist", ins).unwrap()).unwrap();
        assert_eq!(vm.history().len(), 1);
        let _ = vm.frame().unwrap();
        assert_eq!(vm.history().len(), 1);
        for _ in 0..(HISTORY_LIMIT + 4) {
            vm.advance(None).unwrap();
        }
        assert_eq!(vm.history().len(), HISTORY_LIMIT);
        assert_eq!(vm.history().last().unwrap().text,
                   format!("line {}", HISTORY_LIMIT + 4));
        assert_eq!(vm.history().first().unwrap().text, "line 5");
        // Empty says are not dialogue.
        let mut vm = Vm::new(Program::new("empty", vec![
            Instruction::say("Ada", ""),
            Instruction::say("Ada", "real"),
            Instruction::End,
        ]).unwrap()).unwrap();
        assert!(vm.history().is_empty());
        vm.advance(None).unwrap();
        assert_eq!(vm.history().len(), 1);
        assert_eq!(vm.history()[0].who, "Ada");
    }

    #[test]
    fn frame_encode_keeps_shell_format() {
        let mut vm = Vm::new(demo_program()).unwrap();
        vm.vars_mut().set("has_key", false);
        let encoded = vm.frame().unwrap().encode();
        let fields: Vec<&str> = encoded.split('\x1f').collect();
        assert_eq!(fields[0], "say");
        assert_eq!(fields[1], "room.webp");
        assert_eq!(fields[2], "Ada");
        assert_eq!(fields[4], "Hello.");
        assert_eq!(fields.len(), 12); // 7 legacy + sprites + audio + screen + doll + cg
        assert!(fields[8].starts_with("music:play:theme.ogg"));
    }
}
