//! Save/load: versioned JSON serialization of the full VM state
//! (pc, call stack, typed variables, stage, pending audio, looping
//! audio now sounding, ended flag), written and parsed by hand —
//! zero external crates.
//!
//! Format (version 1):
//! ```json
//! {"version":1,"program":"demo","pc":4,"call_stack":[9],
//!  "ended":false,
//!  "vars":{"gold":{"t":"int","v":5},"name":{"t":"str","v":"Ada"}},
//!  "stage":{"bg":"room.webp","sprites":[{"id":"ada","image":"ada.webp","layer":0,"x":500,"y":1000}]},
//!  "audio":[{"channel":"music","action":"play","asset":"theme.ogg","volume":1000,"loop":true,"fade_ms":0}],
//!  "audio_now":[ ... same cue objects, looping channels only ... ]}
//! ```
//! `history` (milestone 7d) is the shown-dialogue log for the
//! history screen: `[{"who":"Ada","text":"Hello.","pc":4}]`, capped
//! at 250. `pc` lets the game layer re-render entries in the
//! current language after a switch. Saves written before `history`
//! existed load with it empty.
//! `audio_now` is the music/ambience sounding at save time; on load
//! those cues are re-queued as `play` events (shells stop all audio
//! first, then drain) so a loaded game sounds like the saved one.
//! Saves written before `audio_now` existed load with it empty.
//! Variables are type-tagged so `5`, `"5"` and `true` round-trip
//! distinctly. Unknown extra fields are ignored on load, so minor
//! format additions stay readable; a different `version` is rejected
//! until a migration is written.
//!
//! [`PersistentStore`] (milestone 9b) is the Ren'Py `persistent` /
//! `achievement` analogue: cross-playthrough state the shell keeps
//! in its own `persistent.json` beside `settings.json`, never in a
//! save slot. It holds unlocked achievement ids plus the script's
//! `persistent.*` variables (`game_complete`, `gold`, endings…).
//! Merging is monotonic for achievements (an old slot that predates
//! an unlock can never re-lock it); `persistent.*` vars take the
//! live VM's value on harvest and the store's value on apply, so a
//! slot load cannot roll them back either. Only an explicit clear
//! (the GUI delete-persistent action) empties it.

use vn_core::error::{Error, Result};
use vn_story::program::{AudioAction, AudioChannel, AudioCue, Program, Sprite, Stage};
use vn_core::value::{Value, Variables};
use vn_story::vm::{HistoryEntry, Vm, VmSnapshot, HISTORY_LIMIT};
use crate::json::Json;

pub const SAVE_VERSION: i64 = 1;
pub const PERSISTENT_VERSION: i64 = 1;

/// Run-slot serialization for a [`Vm`]. A trait (not inherent
/// impl) because the VM lives in vn-story and the format lives
/// here; callers `use vn_save::RunSave` and keep the familiar
/// `vm.save_to_string()` / `Vm::load_from_string(..)` syntax.
pub trait RunSave {
    /// Serialize the complete VM state as versioned JSON.
    fn save_to_string(&self) -> String;
    /// Rebuild a VM from save data (see impl).
    fn load_from_string(program: Program, data: &str) -> Result<Vm>
    where
        Self: Sized;
}

impl RunSave for Vm {
    fn save_to_string(&self) -> String {
        let snap = self.snapshot();
        let mut out = String::new();
        out.push_str("{\"version\":");
        out.push_str(&SAVE_VERSION.to_string());
        out.push_str(",\"program\":");
        write_json_string(&mut out, &self.program().id);
        out.push_str(",\"pc\":");
        out.push_str(&snap.pc.to_string());
        out.push_str(",\"call_stack\":[");
        for (i, addr) in snap.call_stack.iter().enumerate() {
            if i > 0 { out.push(','); }
            out.push_str(&addr.to_string());
        }
        out.push_str("],\"ended\":");
        out.push_str(if snap.ended { "true" } else { "false" });

        out.push_str(",\"vars\":{");
        for (i, (name, value)) in snap.vars.iter().enumerate() {
            if i > 0 { out.push(','); }
            write_json_string(&mut out, name);
            out.push(':');
            write_typed_value(&mut out, value);
        }
        out.push('}');

        out.push_str(",\"stage\":{\"bg\":");
        match &snap.stage.bg {
            Some(bg) => write_json_string(&mut out, bg),
            None => out.push_str("null"),
        }
        out.push_str(",\"sprites\":[");
        for (i, s) in snap.stage.sprites().enumerate() {
            if i > 0 { out.push(','); }
            out.push_str("{\"id\":");
            write_json_string(&mut out, &s.id);
            out.push_str(",\"image\":");
            write_json_string(&mut out, &s.image);
            // Show tail (milestone 7a CG placement); absent in
            // pre-7a saves, which load with an empty rest.
            out.push_str(",\"rest\":");
            write_json_string(&mut out, &s.rest);
            out.push_str(&format!(",\"layer\":{},\"x\":{},\"y\":{}}}", s.layer, s.x, s.y));
        }
        out.push_str("]}");

        out.push_str(",\"history\":[");
        for (i, entry) in snap.history.iter().enumerate() {
            if i > 0 { out.push(','); }
            out.push_str("{\"who\":");
            write_json_string(&mut out, &entry.who);
            out.push_str(",\"text\":");
            write_json_string(&mut out, &entry.text);
            out.push_str(&format!(",\"pc\":{}}}", entry.pc));
        }
        out.push(']');
        out.push_str(",\"audio\":");
        write_cues(&mut out, snap.audio_queue.iter());
        out.push_str(",\"audio_now\":");
        write_cues(&mut out, snap.audio_now.values());
        // Seen say pcs (stage 2); absent in older saves, which
        // derive it from history pcs on load.
        out.push_str(",\"seen\":[");
        for (i, pc) in snap.seen.iter().enumerate() {
            if i > 0 { out.push(','); }
            out.push_str(&pc.to_string());
        }
        out.push_str("]}");
        out
    }

    /// Rebuild a VM from save data produced by `save_to_string`.
    /// The program must be the one the save was made from (checked
    /// via program id when both are non-empty); pc/call-stack entries
    /// are bounds-checked against it. Old saves (no `seen`, no
    /// `history`, no `audio_now`, plain JSON without the store
    /// envelope) load with those parts derived/empty.
    fn load_from_string(program: Program, data: &str) -> Result<Vm> {
        let data = crate::store::unwrap(data)
            .map_err(|e| Error::InvalidSave(e))?;
        let root = Json::parse(data)?;
        let version = root.get("version").and_then(Json::as_int)
            .ok_or_else(|| invalid("missing version"))?;
        if version != SAVE_VERSION {
            return Err(Error::UnsupportedSaveVersion(version));
        }
        let saved_program = root.get("program").and_then(Json::as_str).unwrap_or("");
        if !program.id.is_empty() && !saved_program.is_empty() && saved_program != program.id {
            return Err(Error::SaveProgramMismatch {
                expected: program.id.clone(),
                got: saved_program.to_string(),
            });
        }

        let pc = root.get("pc").and_then(Json::as_int)
            .ok_or_else(|| invalid("missing pc"))?;
        if pc < 0 || pc as usize > program.len() {
            return Err(invalid("pc out of bounds"));
        }
        let mut call_stack = Vec::new();
        if let Some(stack) = root.get("call_stack") {
            for entry in stack.as_array().ok_or_else(|| invalid("call_stack not an array"))? {
                let addr = entry.as_int().ok_or_else(|| invalid("call_stack entry not an int"))?;
                if addr < 0 || addr as usize > program.len() {
                    return Err(invalid("call_stack entry out of bounds"));
                }
                call_stack.push(addr as usize);
            }
        }
        let ended = root.get("ended").and_then(Json::as_bool).unwrap_or(false);

        let mut vars = Variables::new();
        if let Some(obj) = root.get("vars") {
            for (name, tagged) in obj.as_object().ok_or_else(|| invalid("vars not an object"))? {
                let value = parse_typed_value(tagged)
                    .ok_or_else(|| invalid("variable has unknown/malformed type tag"))?;
                vars.set(name.clone(), value);
            }
        }

        let mut stage = Stage::new();
        if let Some(stage_json) = root.get("stage") {
            if let Some(bg) = stage_json.get("bg").and_then(Json::as_str) {
                stage.set_bg(bg.to_string());
            }
            if let Some(sprites) = stage_json.get("sprites") {
                for s in sprites.as_array().ok_or_else(|| invalid("sprites not an array"))? {
                    let id = s.get("id").and_then(Json::as_str)
                        .ok_or_else(|| invalid("sprite missing id"))?;
                    let image = s.get("image").and_then(Json::as_str)
                        .ok_or_else(|| invalid("sprite missing image"))?;
                    let mut sprite = Sprite::new(id.to_string(), image.to_string());
                    sprite.rest = s
                        .get("rest")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_string();
                    sprite.layer = s.get("layer").and_then(Json::as_int).unwrap_or(0) as i32;
                    sprite.x = s.get("x").and_then(Json::as_int).unwrap_or(500) as i32;
                    sprite.y = s.get("y").and_then(Json::as_int).unwrap_or(1000) as i32;
                    stage.show(sprite);
                }
            }
        }

        let pending = match root.get("audio") {
            Some(audio) => parse_cues(audio)?,
            None => Vec::new(),
        };
        let mut audio_now = std::collections::BTreeMap::new();
        if let Some(now) = root.get("audio_now") {
            for cue in parse_cues(now)? {
                // Only looping plays are restorable state; anything
                // else in a hand-edited save is dropped, not replayed.
                if cue.action == AudioAction::Play && cue.looping {
                    audio_now.insert(cue.channel, cue);
                }
            }
        }
        // Re-queue the sounding loops so the shell restarts them,
        // then any cues that were still pending at save time,
        // dropping exact duplicates (a play saved before the shell
        // drained it appears in both lists).
        let mut audio_queue: Vec<AudioCue> = Vec::new();
        for cue in audio_now.values().cloned().chain(pending) {
            if !audio_queue.contains(&cue) {
                audio_queue.push(cue);
            }
        }

        // Dialogue history (7d); absent in pre-7d saves. Entries
        // past the cap keep the newest; bad pcs are kept as text
        // fallback only if in bounds, else dropped.
        let mut history = Vec::new();
        if let Some(entries) = root.get("history") {
            for entry in entries.as_array().ok_or_else(|| invalid("history not an array"))? {
                let text = entry.get("text").and_then(Json::as_str).unwrap_or("");
                let entry_pc = entry.get("pc").and_then(Json::as_int).unwrap_or(-1);
                if text.is_empty() || entry_pc < 0 || entry_pc as usize > program.len() {
                    continue;
                }
                history.push(HistoryEntry {
                    who: entry.get("who").and_then(Json::as_str).unwrap_or("").to_string(),
                    text: text.to_string(),
                    pc: entry_pc as usize,
                });
            }
            if history.len() > HISTORY_LIMIT {
                history.drain(..history.len() - HISTORY_LIMIT);
            }
        }
        // Seen say pcs (stage 2); absent in older saves -> derive
        // from history. Out-of-bounds entries are dropped.
        let mut seen: std::collections::BTreeSet<usize> =
            history.iter().map(|e| e.pc).collect();
        if let Some(entries) = root.get("seen") {
            for entry in entries.as_array().ok_or_else(|| invalid("seen not an array"))? {
                if let Some(n) = entry.as_int() {
                    if n >= 0 && n as usize <= program.len() {
                        seen.insert(n as usize);
                    }
                }
            }
        }
        Ok(Vm::from_snapshot(program, VmSnapshot {
            pc: pc as usize,
            call_stack,
            vars,
            stage,
            audio_queue,
            audio_now,
            ended,
            history,
            seen,
        }))
    }
}

/// Cross-playthrough persistent state (milestone 9b): unlocked
/// achievement ids + `persistent.*` script variables. The core owns
/// the format; shells own the `persistent.json` file (atomic write +
/// `.bak` fallback, like settings). Achievements live in VM vars as
/// `achievements.<id>.unlocked` while playing (loader sets, meta
/// screens read); this store is what makes them survive new games
/// and slot loads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistentStore {
    achievements: std::collections::BTreeSet<String>,
    vars: std::collections::BTreeMap<String, Value>,
}

impl PersistentStore {
    pub fn new() -> Self { Self::default() }

    pub fn is_empty(&self) -> bool {
        self.achievements.is_empty() && self.vars.is_empty()
    }
    pub fn unlocked_count(&self) -> usize { self.achievements.len() }
    pub fn is_unlocked(&self, id: &str) -> bool { self.achievements.contains(id) }
    pub fn unlocked_ids(&self) -> impl Iterator<Item = &str> {
        self.achievements.iter().map(String::as_str)
    }
    pub fn var(&self, name: &str) -> Option<&Value> { self.vars.get(name) }

    /// Record one unlock (script `achievements.unlock` harvest and
    /// host effects both end up here via [`Self::merge_vars`]).
    pub fn unlock(&mut self, id: impl Into<String>) {
        let id = id.into();
        if valid_achievement_id(&id) {
            self.achievements.insert(id);
        }
    }

    /// Explicit clear (GUI delete-persistent). The only way an
    /// unlock is ever removed; slot loads/new games never call it.
    pub fn clear(&mut self) {
        self.achievements.clear();
        self.vars.clear();
    }

    /// Harvest live VM vars into the store: every
    /// `achievements.<id>.unlocked == true` unions in (false never
    /// removes — an old slot cannot re-lock), and every
    /// `persistent.*` var overwrites with its live value (the VM
    /// was seeded from the store, so this only moves forward).
    pub fn merge_vars(&mut self, vars: &Variables) {
        for (name, value) in vars.iter() {
            if let Some(id) = name
                .strip_prefix("achievements.")
                .and_then(|rest| rest.strip_suffix(".unlocked"))
            {
                if *value == Value::Bool(true) {
                    self.unlock(id.to_string());
                }
            } else if name.starts_with("persistent.") && name.len() > "persistent.".len() {
                self.vars.insert(name.clone(), value.clone());
            }
        }
    }

    /// Merge another store in (applying the shell file over a
    /// live game): achievements union, `persistent.*` vars from
    /// `other` win.
    pub fn merge_store(&mut self, other: &PersistentStore) {
        self.achievements.extend(other.achievements.iter().cloned());
        for (name, value) in &other.vars {
            self.vars.insert(name.clone(), value.clone());
        }
    }

    /// Seed VM vars from the store (new game, slot load, language
    /// switch): unlocked achievements become true (locked ones are
    /// left exactly as the slot/fresh game had them), and
    /// `persistent.*` vars take the store's values.
    pub fn apply_to_vars(&self, vars: &mut Variables) {
        for id in &self.achievements {
            vars.set(format!("achievements.{id}.unlocked"), true);
        }
        for (name, value) in &self.vars {
            vars.set(name.clone(), value.clone());
        }
    }

    /// `{"version":1,"achievements":["start",…],"vars":{…typed…}}`
    /// — same type tags as save vars, deterministic order.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"version\":");
        out.push_str(&PERSISTENT_VERSION.to_string());
        out.push_str(",\"achievements\":[");
        for (i, id) in self.achievements.iter().enumerate() {
            if i > 0 { out.push(','); }
            write_json_string(&mut out, id);
        }
        out.push_str("],\"vars\":{");
        for (i, (name, value)) in self.vars.iter().enumerate() {
            if i > 0 { out.push(','); }
            write_json_string(&mut out, name);
            out.push(':');
            write_typed_value(&mut out, value);
        }
        out.push_str("}}");
        out
    }

    /// Parse a store file. Empty/whitespace = first launch (empty
    /// store). Unknown fields/ids are kept-tolerated (forward
    /// compat); malformed ids and non-`persistent.*` var names are
    /// dropped rather than failing the launch; a different version
    /// is rejected like a save.
    pub fn from_json(text: &str) -> Result<Self> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let root = Json::parse(text)?;
        let version = root.get("version").and_then(Json::as_int)
            .ok_or_else(|| invalid("persistent: missing version"))?;
        if version != PERSISTENT_VERSION {
            return Err(Error::UnsupportedSaveVersion(version));
        }
        let mut store = Self::default();
        if let Some(ids) = root.get("achievements") {
            for id in ids.as_array()
                .ok_or_else(|| invalid("persistent: achievements not an array"))?
            {
                if let Some(id) = id.as_str() {
                    store.unlock(id.to_string());
                }
            }
        }
        if let Some(obj) = root.get("vars") {
            for (name, tagged) in obj.as_object()
                .ok_or_else(|| invalid("persistent: vars not an object"))?
            {
                if !name.starts_with("persistent.") {
                    continue;
                }
                if let Some(value) = parse_typed_value(tagged) {
                    store.vars.insert(name.clone(), value);
                }
            }
        }
        Ok(store)
    }
}

/// Achievement ids are script identifiers (`start`, `Cardwin`, …):
/// no dots (they sit inside `achievements.<id>.unlocked`), bounded.
fn valid_achievement_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn write_typed_value(out: &mut String, value: &Value) {
    // Tags int/bool/str are the historic save format; null/float/
    // list/map arrived with vn-core Value (architecture v2 stage 1).
    // Floats ride as strings: the minimal save JSON parser rejects
    // non-integer numbers by design.
    match value {
        Value::Null => out.push_str("{\"t\":\"null\",\"v\":null}"),
        Value::Int(n) => out.push_str(&format!("{{\"t\":\"int\",\"v\":{n}}}")),
        Value::Bool(b) => out.push_str(&format!(
            "{{\"t\":\"bool\",\"v\":{}}}",
            if *b { "true" } else { "false" }
        )),
        Value::Float(f) => {
            out.push_str("{\"t\":\"float\",\"v\":");
            write_json_string(out, &f.to_string());
            out.push('}');
        }
        Value::Str(s) => {
            out.push_str("{\"t\":\"str\",\"v\":");
            write_json_string(out, s);
            out.push('}');
        }
        Value::List(items) => {
            out.push_str("{\"t\":\"list\",\"v\":[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 { out.push(','); }
                write_typed_value(out, item);
            }
            out.push_str("]}");
        }
        Value::Map(map) => {
            out.push_str("{\"t\":\"map\",\"v\":{");
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 { out.push(','); }
                write_json_string(out, k);
                out.push(':');
                write_typed_value(out, v);
            }
            out.push_str("}}");
        }
    }
}

fn parse_typed_value(tagged: &Json) -> Option<Value> {
    let raw = tagged.get("v")?;
    match tagged.get("t").and_then(Json::as_str)? {
        "null" => Some(Value::Null),
        "int" => raw.as_int().map(Value::Int),
        "bool" => raw.as_bool().map(Value::Bool),
        "float" => raw.as_str()?.parse::<f64>().ok().map(Value::Float),
        "str" => raw.as_str().map(|s| Value::Str(s.to_string())),
        "list" => raw
            .as_array()?
            .iter()
            .map(parse_typed_value)
            .collect::<Option<Vec<_>>>()
            .map(Value::List),
        "map" => raw
            .as_object()?
            .iter()
            .map(|(k, v)| parse_typed_value(v).map(|value| (k.clone(), value)))
            .collect::<Option<std::collections::BTreeMap<_, _>>>()
            .map(Value::Map),
        _ => None,
    }
}


fn write_cues<'a>(out: &mut String, cues: impl Iterator<Item = &'a AudioCue>) {
    out.push('[');
    for (i, cue) in cues.enumerate() {
        if i > 0 { out.push(','); }
        out.push_str("{\"channel\":");
        write_json_string(out, cue.channel.as_str());
        out.push_str(",\"action\":");
        write_json_string(out, cue.action.as_str());
        out.push_str(",\"asset\":");
        match &cue.asset {
            Some(asset) => write_json_string(out, asset),
            None => out.push_str("null"),
        }
        out.push_str(&format!(
            ",\"volume\":{},\"loop\":{},\"fade_ms\":{}}}",
            cue.volume_permille,
            if cue.looping { "true" } else { "false" },
            cue.fade_ms
        ));
    }
    out.push(']');
}

fn parse_cues(audio: &Json) -> Result<Vec<AudioCue>> {
    let mut cues = Vec::new();
    for cue in audio.as_array().ok_or_else(|| invalid("audio not an array"))? {
        let channel = cue.get("channel").and_then(Json::as_str)
            .and_then(AudioChannel::from_str)
            .ok_or_else(|| invalid("audio cue has unknown channel"))?;
        let action = cue.get("action").and_then(Json::as_str)
            .and_then(AudioAction::from_str)
            .ok_or_else(|| invalid("audio cue has unknown action"))?;
        cues.push(AudioCue {
            channel,
            action,
            asset: cue.get("asset").and_then(Json::as_str).map(str::to_string),
            volume_permille: cue.get("volume").and_then(Json::as_int)
                .unwrap_or(1000).clamp(0, 1000) as u16,
            looping: cue.get("loop").and_then(Json::as_bool).unwrap_or(false),
            fade_ms: cue.get("fade_ms").and_then(Json::as_int)
                .unwrap_or(0).max(0) as u32,
            if_changed: false,
        });
    }
    Ok(cues)
}

fn invalid(msg: &str) -> Error { Error::InvalidSave(msg.to_string()) }

fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use vn_story::program::{FrameKind, Instruction, MenuOption};
    use vn_core::expr::Expr;

    fn program() -> Program {
        Program::new(
            "demo",
            vec![
                Instruction::scene("room.webp"),
                Instruction::Audio(AudioCue::music("theme.ogg").with_fade(500)),
                Instruction::show("ada", "ada.webp"),
                Instruction::set("name", Expr::str_("Ada \"the \\\"Count\\\"\"\nline2")),
                Instruction::call("sub"),
                Instruction::menu(
                    "Again?",
                    vec![
                        MenuOption::new("Yes").goto("top"),
                        MenuOption::new("No"),
                    ],
                ),
                Instruction::End,
                Instruction::label("top"),
                Instruction::say("Ada", "Again!"),
                Instruction::End,
                Instruction::label("sub"),
                Instruction::set("gold", Expr::int(7)),
                Instruction::set("met", Expr::bool_(true)),
                Instruction::say("Ada", "In the subroutine."),
                Instruction::Return,
            ],
        )
        .unwrap()
    }

    #[test]
    fn save_load_round_trip_mid_call() {
        let mut vm = Vm::new(program()).unwrap();
        // Resting on the Say inside the subroutine: call stack depth 1.
        assert_eq!(vm.call_depth(), 1);
        assert_eq!(vm.frame().unwrap().text, "In the subroutine.");

        let saved = vm.save_to_string();
        assert!(saved.contains("\"version\":1"));

        let mut loaded = Vm::load_from_string(program(), &saved).unwrap();
        assert_eq!(loaded.call_depth(), 1);
        assert_eq!(loaded.pc(), vm.pc());
        assert_eq!(loaded.vars().get_int("gold").unwrap(), 7);
        assert!(loaded.vars().get_bool("met").unwrap());
        assert_eq!(
            loaded.vars().get_str("name").unwrap(),
            "Ada \"the \\\"Count\\\"\"\nline2"
        );
        assert_eq!(loaded.frame().unwrap(), vm.frame().unwrap());
        // Pending audio survived the round trip.
        assert_eq!(loaded.drain_audio().len(), 1);

        // Both continue identically: return lands on the menu.
        assert_eq!(vm.advance(None).unwrap().kind, FrameKind::Choice);
        assert_eq!(loaded.advance(None).unwrap().kind, FrameKind::Choice);
        assert_eq!(loaded.advance(Some(0)).unwrap().text, "Again!");
    }

    #[test]
    fn looping_audio_restarts_on_load_one_shots_do_not() {
        let prog = || {
            Program::new(
                "audio-demo",
                vec![
                    Instruction::Audio(AudioCue::music("theme.ogg")),
                    Instruction::Audio(AudioCue::play(
                        AudioChannel::Background,
                        "storm.ogg",
                    )),
                    Instruction::Audio(AudioCue::sound("door.ogg")),
                    Instruction::say("", "one"),
                    Instruction::Audio(AudioCue::stop(AudioChannel::Music)),
                    Instruction::say("", "two"),
                    Instruction::End,
                ],
            )
            .unwrap()
        };
        let mut vm = Vm::new(prog()).unwrap();
        // Shell drains after the frame, as the Android shell does.
        assert_eq!(vm.drain_audio().len(), 3);
        assert_eq!(vm.audio_now().len(), 2); // music + background, not the door

        let saved = vm.save_to_string();
        assert!(saved.contains("\"audio_now\""));
        let mut loaded = Vm::load_from_string(prog(), &saved).unwrap();
        assert_eq!(loaded.audio_now().len(), 2);
        // Load re-queues exactly the two loops for the shell to restart.
        let replay = loaded.drain_audio();
        assert_eq!(replay.len(), 2);
        assert!(replay.iter().all(|c| c.looping));
        assert!(replay.iter().any(|c| c.channel == AudioChannel::Background));

        // After `stop music`, only the background loop is saved.
        vm.advance(None).unwrap();
        vm.drain_audio();
        assert_eq!(vm.audio_now().len(), 1);
        let mut loaded = Vm::load_from_string(prog(), &vm.save_to_string()).unwrap();
        let replay = loaded.drain_audio();
        assert_eq!(replay.len(), 1);
        assert_eq!(replay[0].channel, AudioChannel::Background);

        // A pre-audio_now save (field absent) still loads.
        let legacy = "{\"version\":1,\"program\":\"audio-demo\",\"pc\":3,\"audio\":[]}";
        let loaded = Vm::load_from_string(prog(), legacy).unwrap();
        assert!(loaded.audio_now().is_empty());
    }

    #[test]
    fn sprite_rest_round_trips_and_legacy_loads() {
        // Milestone 7a: CG placement tail persists; pre-7a saves
        // without `rest` load with it empty.
        let save = "{\"version\":1,\"program\":\"demo\",\"pc\":3,\"stage\":{\"sprites\":[{\"id\":\"cg\",\"image\":\"cho_handjob eyes_open_forward\",\"rest\":\"as cg zorder 17\",\"layer\":17,\"x\":500,\"y\":1000}]}}";
        let loaded = Vm::load_from_string(program(), save).unwrap();
        let frame = loaded.frame().unwrap();
        assert_eq!(frame.sprites.len(), 1);
        assert_eq!(frame.sprites[0].image, "cho_handjob eyes_open_forward");
        assert_eq!(frame.sprites[0].rest, "as cg zorder 17");
        assert!(loaded.save_to_string().contains("as cg zorder 17"));
        let legacy = "{\"version\":1,\"program\":\"demo\",\"pc\":3,\"stage\":{\"sprites\":[{\"id\":\"ada\",\"image\":\"ada.webp\"}]}}";
        let loaded = Vm::load_from_string(program(), legacy).unwrap();
        assert_eq!(loaded.frame().unwrap().sprites[0].rest, "");
    }

    #[test]
    fn save_rejects_bad_data() {
        assert!(matches!(
            Vm::load_from_string(program(), "not json"),
            Err(Error::InvalidSave(_))
        ));
        assert_eq!(
            Vm::load_from_string(program(), "{\"version\":99,\"pc\":0}").unwrap_err(),
            Error::UnsupportedSaveVersion(99)
        );
        assert!(matches!(
            Vm::load_from_string(program(), "{\"version\":1,\"program\":\"other\",\"pc\":0}"),
            Err(Error::SaveProgramMismatch { .. })
        ));
        assert!(matches!(
            Vm::load_from_string(program(), "{\"version\":1,\"pc\":9999}"),
            Err(Error::InvalidSave(_))
        ));
        assert!(matches!(
            Vm::load_from_string(program(), "{\"version\":1,\"pc\":0,\"call_stack\":[-1]}"),
            Err(Error::InvalidSave(_))
        ));
    }

    #[test]
    fn persistent_store_round_trip_and_merge_is_monotonic() {
        // Playthrough 1 unlocks two achievements + completes game.
        let mut vars = Variables::new();
        vars.set("achievements.start.unlocked", true);
        vars.set("achievements.puzzle.unlocked", false);
        vars.set("achievements.Credits.unlocked", true);
        vars.set("persistent.game_complete", true);
        vars.set("persistent.gold", 12_345i64);
        vars.set("states.env.day", 9i64); // per-save: never harvested
        let mut store = PersistentStore::new();
        store.merge_vars(&vars);
        assert_eq!(store.unlocked_count(), 2);
        assert!(store.is_unlocked("start") && store.is_unlocked("Credits"));
        assert!(!store.is_unlocked("puzzle"));
        assert_eq!(store.var("persistent.gold"), Some(&Value::Int(12_345)));
        assert_eq!(store.var("states.env.day"), None);

        // JSON round-trip (shell persistent.json).
        let json = store.to_json();
        assert!(json.contains("\"version\":1"), "{json}");
        let mut loaded = PersistentStore::from_json(&json).unwrap();
        assert_eq!(loaded, store);
        assert_eq!(PersistentStore::from_json("").unwrap(), PersistentStore::new());
        assert!(PersistentStore::from_json("{\"version\":99}").is_err());
        assert!(PersistentStore::from_json("nope").is_err());
        // Hand-edited junk ids / foreign vars are dropped, not fatal.
        let junk = PersistentStore::from_json(
            "{\"version\":1,\"achievements\":[\"ok_id\",\"bad.id\",7],\"vars\":{\"gold\":{\"t\":\"int\",\"v\":1},\"persistent.x\":{\"t\":\"bool\",\"v\":true}}}",
        ).unwrap();
        assert_eq!(junk.unlocked_count(), 1);
        assert_eq!(junk.var("gold"), None);
        assert_eq!(junk.var("persistent.x"), Some(&Value::Bool(true)));

        // New game: fresh vars seeded from the store keep unlocks.
        let mut fresh = Variables::new();
        fresh.set("achievements.start.unlocked", false);
        fresh.set("persistent.game_complete", false);
        loaded.apply_to_vars(&mut fresh);
        assert_eq!(fresh.get_bool("achievements.start.unlocked").unwrap(), true);
        assert_eq!(fresh.get_bool("persistent.game_complete").unwrap(), true);
        assert_eq!(fresh.get_int("persistent.gold").unwrap(), 12_345);

        // Loading an old slot (all false) and harvesting it back
        // can never re-lock or roll persistent vars back once the
        // store has been applied over the slot vars.
        let mut old_slot = Variables::new();
        old_slot.set("achievements.start.unlocked", false);
        old_slot.set("persistent.game_complete", false);
        old_slot.set("persistent.gold", 10i64);
        loaded.apply_to_vars(&mut old_slot);
        loaded.merge_vars(&old_slot);
        assert!(loaded.is_unlocked("start"));
        assert_eq!(loaded.var("persistent.gold"), Some(&Value::Int(12_345)));

        // Only explicit clear empties it.
        loaded.clear();
        assert!(loaded.is_empty());
    }

    #[test]
    fn json_string_escapes() {
        // \u escape + surrogate pair (𝄞) + escaped quote.
        let parsed = Json::parse(r#"{"a":"x\u0041\"\ud834\udd1e"}"#).unwrap();
        assert_eq!(parsed.get("a").and_then(Json::as_str), Some("xA\"𝄞"));
        assert!(Json::parse("{\"a\":1.5}").is_err());
        assert!(Json::parse("{} trailing").is_err());
    }
    #[test]
    fn seen_round_trips_and_old_save_derives_it() {
        // Stage 2: seen say pcs persist; a pre-seen save derives
        // them from history pcs; enveloped saves load too.
        let mut vm = Vm::new(program()).unwrap();
        assert!(!vm.seen().is_empty());
        let saved = vm.save_to_string();
        assert!(saved.contains("\"seen\":["));
        let loaded = Vm::load_from_string(program(), &saved).unwrap();
        assert_eq!(loaded.seen(), vm.seen());
        // Checksum envelope (store::wrap) is transparent on load.
        let wrapped = crate::store::wrap(&saved);
        let loaded = Vm::load_from_string(program(), &wrapped).unwrap();
        assert_eq!(loaded.pc(), vm.pc());
        // Corrupt envelope is rejected, not silently loaded.
        let mut corrupt = wrapped.clone();
        corrupt.push('x');
        assert!(Vm::load_from_string(program(), &corrupt).is_err());

        // Old save: history present, seen absent.
        let pc = vm.pc();
        let legacy = format!(
            "{{\"version\":1,\"program\":\"demo\",\"pc\":{pc},\"history\":[{{\"who\":\"Ada\",\"text\":\"hi\",\"pc\":{pc}}}]}}"
        );
        let loaded = Vm::load_from_string(program(), &legacy).unwrap();
        assert!(loaded.has_seen(pc));
        vm.advance(None).unwrap();
    }
}
