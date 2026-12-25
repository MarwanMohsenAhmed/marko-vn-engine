# vn-story — API guide (for roast, no code)

Scene program data + script VM. 1,728 lines, 12 tests. Depends on vn-core, vn-ui (screen data), vn-media (audio cue data). No filesystem, no rendering/audio hardware: shells render a `Frame`, drain audio cues; vn-save serializes `VmSnapshot`.

## Program data (`program`)
- `Instruction`: Label(String), Say{who,face,text,attrs} (who/face/attrs interned `Rc<str>`), Menu{who,text,options}, Jump{label}, JumpIf{condition,label}, Call{label}, Return, Set{name,expr}, Scene{bg}, Background{bg}, Show(Sprite), Hide{id}, HideAll, Audio(AudioCue), Screen(Screen), Effect(String), End.
- Blocking: Say, Menu, Screen, End. Everything else executes immediately.
- Constructors: `label/say/say_face/say_attrs/menu/jump/call/set/scene/show/hide/effect`, `is_blocking()`.
- `MenuOption{label, condition:Option<Expr>, effects:Vec<Effect>, target:Option<String>}` + builders `new/when/effect/goto`. Effects apply before jump; no target = fall through.
- `Sprite{id,image,rest,layer,x,y}` + `new/at(layer,x,y)`. `Stage{bg,sprites}`: `scene` (bg+clear), `set_bg`, `show` (replace by id), `hide->bool`, `clear_sprites`, `get/is_shown`, `sprites_sorted` (layer order for shells).
- `Program{id, instructions, label index}`: `new(id, instructions)->Result` validates duplicate labels (`Error::DuplicateLabel`); `len/is_empty/get/instructions/label_index(label)->Result<usize>`. `id` binds saves to a script build; empty skips the check.
- `Frame` + `FrameKind`: descriptive render output (kind, bg, sprites, who/text, choices/widgets, draw list). `encode()->String` is the shell wire format. Shells rasterise verbatim, zero game logic.

## VM (`vm`)
- Execution model: VM always rests ON a blocking instruction (or past end). Construction and every `advance` run non-blocking instructions until the next blocking one. Shell forwards taps/choices only.
- `Vm::new(program)->Result`, `new_with_vars(program, vars)`, `set_step_limit` (default `DEFAULT_STEP_LIMIT=10_000` non-blocking steps/advance; infinite loop = `StepLimitExceeded`, not a hang), `set_host_handler`.
- Accessors: `program/pc/call_depth/is_ended/vars/vars_mut/stage/effect_count/effect_log/history/seen/has_seen(pc)`.
- Flow: `advance(choice:Option<usize>)->Result<Frame>` (None=tap, Some(i)=visible menu/widget index; mismatch = `UnexpectedInput`/`InvalidChoice`), `frame()->Result<Frame>`, `goto_label/call_label/return_from_call/restart`, `drain_audio()->Vec<AudioCue>`, `audio_now()->&BTreeMap<AudioChannel,AudioCue>` (looping cues only, for save restart).
- History: `HistoryEntry{who,text,pc}`, capped `HISTORY_LIMIT=250`, oldest drops. pc is language-independent; game layer re-renders who/text in current language after switch. Duplicate-guard when a GUI screen opens over a line and closes back.
- Seen: `BTreeSet<usize>` of shown say pcs, uncapped, survives history clear; skip-unseen groundwork.

## Host effects
- `HostHandler` = plain fn pointer (no allocation, never serialized, re-registered by game layer after load).
- `HostOutcome{message, action}`; constructors `message/jump/call/stay`. `HostAction`: None | Jump(label) | Call(label) (push fallthrough as return) | Return | Stay (re-render current blocking instruction; playable loop inside a screen without losing continuation).
- Unknown effect = logged no-op (`effect_log`, capped), never a crash. `HOST_UNHANDLED` sentinel.

## VmSnapshot — the vn-story ↔ vn-save boundary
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
- `vm.snapshot()->VmSnapshot`, `Vm::from_snapshot(program, snap)->Vm`.
- NOT snapshotted (runtime concerns): host handler, step limit, effect log/count, history duplicate-guard.
- **Roast bait:** pc/call_stack/seen/history are raw instruction indices, not stable label anchors. Inserting a line mid-script shifts every saved pc. Program `id` check catches wrong-script saves, not same-id edited scripts. Stable anchors are planned, not implemented.

## Invariants
- Deterministic given program+vars+choices+host handler.
- VM never blocks on IO; all output is Frame + audio cues.
- Return with empty call stack = program ended, not an error.
