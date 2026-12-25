# Pub signatures — vn-story + vn-save (for roast, no source)

Mechanically extracted from `crates/vn-story/src/*.rs` and
`crates/vn-save/src/*.rs` (tests excluded, comments stripped,
private fields redacted). Counts verified two ways (extractor +
`grep -rhoE '\bpub fn [a-z_]+'`): **vn-story 69 `pub fn`,
13 pub types (12 struct/enum + 1 type alias), 3 `pub const`;
vn-save 28 `pub fn` + 2 trait methods, 4 pub types, 5 `pub const`.**
Trait methods have no `pub` keyword in Rust; they are listed under
the trait definition.

## How story drives state (read this first)

- **Var ownership:** the `Vm` owns the single `Variables` store
  (vn-core name→Value map). Program data is immutable; shells hold
  no state; the game layer reaches vars only via `vars()/vars_mut()`
  or the host handler's `&mut Variables`. Profile/settings/persistent
  live outside the VM (vn-save) and seed/harvest vars at run start/end.
- **Execution:** VM always rests ON a blocking instruction
  (Say/Menu/Screen/End). Construction and each `advance(choice)`
  run non-blocking instructions (Label/Set/Jump/JumpIf/Call/Return/
  Scene/Show/Hide/Audio/Effect) until the next blocking one, capped
  by `DEFAULT_STEP_LIMIT=10_000` steps per advance.
- **Choices:** shell passes `Some(i)` indexing the *visible* options
  in the returned `Frame`. Visibility = each `MenuOption.condition`
  (`Expr`) evaluated against vars; unevaluable condition hides the
  option; if all hide, all show (never strand the player — roast bait).
- **Effects:** on pick, option `effects` run in order, before any jump.
  `Effect::Set{name,expr}` evaluates expr against vars and writes;
  eval failure is logged, not fatal. `Effect::Host(String)` calls the
  registered `HostHandler(&mut Variables,&str)->Result<HostOutcome,String>`;
  outcome message lands in var `__host_message`, action
  (None/Jump/Call/Return/Stay) overrides the option target
  (Call from a menu degrades to Jump). Unknown/no handler = logged no-op.
  Screen widgets run the same effect path, then their `ScreenAction`.
- **Rollback shape (honest):** there is **no rollback ring buffer yet**.
  The unit is `VmSnapshot{pc,call_stack,vars,stage,audio_queue,
  audio_now,ended,history,seen}` via `snapshot()/from_snapshot()`;
  vn-save serializes exactly that. History (250 cap) and seen-set are
  display/skip data, not state rollback. pc/call_stack/seen/history
  are raw instruction indices, not stable label anchors — inserting a
  line shifts saved pcs; `Program.id` only catches wrong-program saves.
  This is the known gap vs the agreed vn-state design.

## Generic scene example (real format, invented neutral content)

Exactly how a scene is written as program data today — dialogue,
a conditional choice, and variable effects:

```rust
let program = Program::new("demo-scene-v1", vec![
    Instruction::label("market"),
    Instruction::scene("bg/market_day.webp"),
    Instruction::set("coins", Expr::int(12)),
    Instruction::say("Nour", "The ferry leaves at dusk. We need a ticket."),
    Instruction::menu("What do we do?", vec![
        MenuOption::new("Buy a ticket (5 coins)")
            .when(Expr::var("coins").ge(Expr::int(5)))
            .effect(Effect::set("coins",
                Expr::var("coins").add(Expr::int(-5))))
            .effect(Effect::set("has_ticket", Expr::bool_(true)))
            .goto("ferry"),
        MenuOption::new("Ask about work instead")
            .goto("work"),
        MenuOption::new("Leave").goto("end"),
    ]),
    Instruction::label("ferry"),
    Instruction::say("Nour", "Ticket in hand. To the dock, then."),
    Instruction::jump("end"),
    Instruction::label("work"),
    Instruction::say("Nour", "Maybe the harbourmaster needs help."),
    Instruction::label("end"),
    Instruction::End,
])?;
let mut vm = Vm::new(program)?;
let frame = vm.advance(None)?;        // past the Say, rests on Menu
let frame = vm.advance(Some(0))?;     // visible option 0: effects run,
                                      // coins 12->7, has_ticket=true,
                                      // jump to "ferry", rests on Say
```

## Synthetic save sample (JSON v1, matching the scene above)

Real `save_to_string()` shape; values invented. Note type-tagged
vars, raw pc indices, and that the on-disk file additionally gets
the `vn-save1 fnv1a64:<hex>\n` envelope from `store::wrap`
(plain JSON without envelope still loads).

```json
{"version":1,"program":"demo-scene-v1","pc":6,"call_stack":[],
 "ended":false,
 "vars":{"coins":{"t":"int","v":7},"has_ticket":{"t":"bool","v":true},
         "player_name":{"t":"str","v":"Sam"}},
 "stage":{"bg":"bg/market_day.webp","sprites":[
   {"id":"nour","image":"nour/neutral.webp","rest":"","layer":1,"x":500,"y":1000}]},
 "history":[{"who":"Nour","text":"The ferry leaves at dusk. We need a ticket.","pc":3}],
 "audio":[],"audio_now":[],"seen":[3]}
```

## vn-story
### lib.rs re-exports

```rust
pub mod program;
pub mod vm;
pub use program::{
    encode_cues, AudioAction, AudioChannel, AudioCue, Effect, Frame, FrameKind, Instruction,
    MenuOption, Program, Sprite, Stage,
};
pub use vn_ui::screen::{Rect, Screen, ScreenAction, ScreenView, Widget, WidgetView};
pub use vm::{
    HistoryEntry, HostAction, HostHandler, HostOutcome, Vm, VmSnapshot, DEFAULT_STEP_LIMIT,
    HISTORY_LIMIT, HOST_UNHANDLED,
};
```
### `program.rs`
```rust
pub struct Sprite {
    pub id: String,
    pub image: String,
    pub rest: String,
    pub layer: i32,
    pub x: i32,
    pub y: i32,
    pub attr_groups: Option<std::rc::Rc<std::collections::BTreeMap<String, String>>>,
}
```
```rust
pub struct Stage {
    pub bg: Option<String>,
    /* private fields */
}
```
```rust
pub struct MenuOption {
    pub label: String,
    pub condition: Option<Expr>,
    pub effects: Vec<Effect>,
    pub target: Option<String>,
}
```
```rust
pub enum Instruction {
    Label(String),
    Say { who: Rc<str>, face: Rc<str>, text: String, attrs: Rc<str> },
    Menu { who: String, text: String, options: Vec<MenuOption> },
    Jump { label: String },
    JumpIf { condition: Expr, label: String },
    Call { label: String },
    Return,
    Set { name: String, expr: Expr },
    Scene { bg: String },
    Background { bg: String },
    Show(Sprite),
    Hide { id: String },
    HideAll,
    Audio(AudioCue),
    Screen(Screen),
    Effect(String),
    End,
}
```
```rust
pub struct Program {
    pub id: String,
    /* private fields */
    /* private fields */
}
```
```rust
pub enum FrameKind {
    Say,
    Choice,
    Screen,
    End,
}
```
```rust
pub struct Frame {
    pub kind: FrameKind,
    pub bg: String,
    pub who: String,
    pub face: String,
    pub text: String,
    pub options: Vec<String>,
    pub sprites: Vec<Sprite>,
    pub audio: Vec<AudioCue>,
    pub screen: Option<ScreenView>,
    pub doll: String,
    pub cg: String,
    pub say_attrs: String,
    pub progress: (usize, usize),
}
```
```rust
// impl Sprite
pub fn new(id: impl Into<String>, image: impl Into<String>) -> Self;
pub fn at(mut self, layer: i32, x: i32, y: i32) -> Self;
// impl Stage
pub fn new() -> Self;
pub fn scene(&mut self, bg: impl Into<String>);
pub fn set_bg(&mut self, bg: impl Into<String>);
pub fn show(&mut self, mut sprite: Sprite);
pub fn hide(&mut self, id: &str) -> bool;
pub fn clear_sprites(&mut self);
pub fn get(&self, id: &str) -> Option<&Sprite>;
pub fn is_shown(&self, id: &str) -> bool;
pub fn sprites_sorted(&self) -> Vec<Sprite>;
pub fn sprites(&self) -> impl Iterator<Item = &Sprite>;
// impl MenuOption
pub fn new(label: impl Into<String>) -> Self;
pub fn when(mut self, condition: Expr) -> Self;
pub fn effect(mut self, effect: Effect) -> Self;
pub fn goto(mut self, target: impl Into<String>) -> Self;
// impl Instruction
pub fn label(name: impl Into<String>) -> Self;
pub fn say(who: impl Into<Rc<str>>, text: impl Into<String>) -> Self;
pub fn say_face( who: impl Into<Rc<str>>, face: impl Into<Rc<str>>, text: impl Into<String>, ) -> Self;
pub fn say_attrs( who: impl Into<Rc<str>>, face: impl Into<Rc<str>>, text: impl Into<String>, attrs: impl Into<Rc<str>>, ) -> Self;
pub fn menu(text: impl Into<String>, options: Vec<MenuOption>) -> Self;
pub fn jump(label: impl Into<String>) -> Self;
pub fn call(label: impl Into<String>) -> Self;
pub fn set(name: impl Into<String>, expr: Expr) -> Self;
pub fn scene(bg: impl Into<String>) -> Self;
pub fn show(id: impl Into<String>, image: impl Into<String>) -> Self;
pub fn hide(id: impl Into<String>) -> Self;
pub fn effect(raw: impl Into<String>) -> Self;
pub fn is_blocking(&self) -> bool;
// impl Program
pub fn new(id: impl Into<String>, instructions: Vec<Instruction>) -> Result<Self>;
pub fn len(&self) -> usize;
pub fn is_empty(&self) -> bool;
pub fn get(&self, pc: usize) -> Option<&Instruction>;
pub fn instructions(&self) -> &[Instruction];
pub fn label_index(&self, label: &str) -> Result<usize>;
// impl FrameKind
pub fn as_str(&self) -> &'static str;
// impl Frame
pub fn encode(&self) -> String;
```
### `vm.rs`
```rust
pub const DEFAULT_STEP_LIMIT: usize = 10_000;
pub const HISTORY_LIMIT: usize = 250;
pub const HOST_UNHANDLED: &str = "__host_unhandled";
```
```rust
pub struct HistoryEntry {
    pub who: String,
    pub text: String,
    pub pc: usize,
}
```
```rust
pub struct Vm {
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
    /* private fields */
}
```
```rust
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
```
```rust
pub enum HostAction {
    #[default]
    None,
    Jump(String),
    Call(String),
    Return,
    Stay,
}
```
```rust
pub struct HostOutcome {
    pub message: String,
    pub action: HostAction,
}
```
```rust
pub type HostHandler =
    fn(&mut Variables, &str) -> std::result::Result<HostOutcome, String>;
```
```rust
// impl HostOutcome
pub fn message(message: impl Into<String>) -> Self;
pub fn jump(label: impl Into<String>) -> Self;
pub fn call(label: impl Into<String>) -> Self;
pub fn stay(message: impl Into<String>) -> Self;
// impl Vm
pub fn new(program: Program) -> Result<Self>;
pub fn new_with_vars(program: Program, vars: Variables) -> Result<Self>;
pub fn set_step_limit(&mut self, limit: usize);
pub fn set_host_handler(&mut self, handler: HostHandler);
pub fn program(&self) -> &Program;
pub fn pc(&self) -> usize;
pub fn call_depth(&self) -> usize;
pub fn is_ended(&self) -> bool;
pub fn vars(&self) -> &Variables;
pub fn vars_mut(&mut self) -> &mut Variables;
pub fn stage(&self) -> &Stage;
pub fn effect_count(&self) -> usize;
pub fn effect_log(&self) -> &[String];
pub fn history(&self) -> &[HistoryEntry];
pub fn vars_history_program( &mut self, ) -> (&mut Variables, &[HistoryEntry], &Program);
pub fn clear_history(&mut self);
pub fn seen(&self) -> &BTreeSet<usize>;
pub fn has_seen(&self, pc: usize) -> bool;
pub fn snapshot(&self) -> VmSnapshot;
pub fn from_snapshot(program: Program, snap: VmSnapshot) -> Self;
pub fn goto_label(&mut self, label: &str) -> Result<Frame>;
pub fn call_label(&mut self, label: &str) -> Result<Frame>;
pub fn return_from_call(&mut self) -> Result<Frame>;
pub fn restart(&mut self) -> Result<Frame>;
pub fn frame(&self) -> Result<Frame>;
pub fn drain_audio(&mut self) -> Vec<AudioCue>;
pub fn audio_now(&self) -> &BTreeMap<AudioChannel, AudioCue>;
pub fn advance(&mut self, choice: Option<usize>) -> Result<Frame>;
```

## vn-save
### lib.rs re-exports

```rust
pub mod profile;
pub mod save;
pub mod settings;
pub mod store;
pub use profile::{Profile, PROFILE_VERSION};
pub use save::{PersistentStore, RunSave, PERSISTENT_VERSION, SAVE_VERSION};
pub use settings::{Settings, SETTINGS_VERSION};
```
### `profile.rs`
```rust
pub const PROFILE_VERSION: i64 = 1;
```
```rust
pub struct Profile {
    pub settings: Settings,
    pub persistent: PersistentStore,
}
```
```rust
// impl Profile
pub fn new() -> Self;
pub fn to_json(&self) -> String;
pub fn from_json(text: &str) -> Result<Profile, String>;
```
### `save.rs`
```rust
pub const SAVE_VERSION: i64 = 1;
pub const PERSISTENT_VERSION: i64 = 1;
```
```rust
pub trait RunSave {
    fn save_to_string(&self) -> String;
    fn load_from_string(program: Program, data: &str) -> Result<Vm>
    where
        Self: Sized;
}
```
```rust
pub struct PersistentStore {
    /* private fields */
    /* private fields */
}
```
```rust
// impl PersistentStore
pub fn new() -> Self;
pub fn is_empty(&self) -> bool;
pub fn unlocked_count(&self) -> usize;
pub fn is_unlocked(&self, id: &str) -> bool;
pub fn unlocked_ids(&self) -> impl Iterator<Item = &str>;
pub fn var(&self, name: &str) -> Option<&Value>;
pub fn unlock(&mut self, id: impl Into<String>);
pub fn clear(&mut self);
pub fn merge_vars(&mut self, vars: &Variables);
pub fn merge_store(&mut self, other: &PersistentStore);
pub fn apply_to_vars(&self, vars: &mut Variables);
pub fn to_json(&self) -> String;
pub fn from_json(text: &str) -> Result<Self>;
```
### `settings.rs`
```rust
pub const SETTINGS_VERSION: i64 = 1;
pub const VAR_PREFIX: &str = "settings.";
```
```rust
pub struct Settings {
    pub language: String,
    pub tutorials: bool,
    pub tooltips: bool,
    pub system_cursor: bool,
    pub autosaves: bool,
    pub updates: bool,
    pub skip_unseen: bool,
    pub skip_after_choices: bool,
    pub text_cps: i64,
    pub afm_time: i64,
    pub fullscreen: bool,
    pub tearing: bool,
    pub framerate: i64,
    pub compact_interface: bool,
    pub parallax: bool,
    pub kinetic_text: bool,
    pub lifelike: bool,
    pub animations: bool,
    pub music_volume: i64,
    pub sound_volume: i64,
    pub weather_volume: i64,
    pub mute_all: bool,
    pub mute_when_minimized: bool,
    pub power_saving: bool,
    pub multithreading: bool,
    pub cache_surfaces: bool,
    pub lower_resolution: bool,
    pub lower_text_resolution: bool,
    pub image_cache_mb: i64,
    pub renderer: String,
    pub font: String,
    pub font_scale_permille: i64,
    pub line_spacing_permille: i64,
    pub text_to_speech: bool,
    pub quickbox_expanded: bool,
    pub interface_alpha_permille: i64,
}
```
```rust
// impl Settings
pub fn with_language(language: &str) -> Self;
pub fn clamped(mut self) -> Self;
pub fn to_json(&self) -> String;
pub fn from_json(text: &str) -> Result<Settings, String>;
pub fn sync_to_vars(&self, vars: &mut Variables);
pub fn sync_from_vars(&mut self, vars: &Variables);
pub fn initial_vars(&self) -> Vec<(String, Value)>;
```
### `store.rs`
```rust
// free functions
pub fn checksum(payload: &str) -> u64;
pub fn wrap(payload: &str) -> String;
pub fn unwrap(text: &str) -> Result<&str, String>;
pub fn write_atomic(path: &Path, payload: &str) -> std::io::Result<()>;
pub fn read_with_backup(path: &Path) -> Result<String, String>;
```
