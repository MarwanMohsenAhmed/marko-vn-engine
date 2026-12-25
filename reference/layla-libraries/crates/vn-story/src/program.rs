//! Program data: instructions, stage (scene/show/hide) state, audio
//! cues and the frame description shells render.
//!
//! Everything here is generic visual-novel machinery — a program is
//! plain data a transpiler or authoring format can produce, and a
//! shell only ever sees a [`Frame`] plus drained [`AudioCue`] events.

use vn_core::error::{Error, Result};
use vn_ui::screen::{Screen, ScreenView};
pub use vn_core::command::Effect;
pub use vn_media::audio::{encode_cues, AudioAction, AudioChannel, AudioCue};
use vn_core::expr::Expr;
use std::collections::BTreeMap;
use std::rc::Rc;

// ---------------------------------------------------------------- stage

/// One shown image. `image` is the full Ren'Py image spec: tag
/// word plus attribute tokens (`cho_handjob eyes_open_right
/// -effects_spitting`); `rest` is the show statement's tail
/// (`as cg zorder 17 at ... with d3`, plus ATL children after a
/// `\x1eATL\x1e` marker) for the game layer's placement parsing.
/// `x`/`y` are permille of screen width/height (0..=1000, anchor =
/// centre-bottom is the shell's convention to document; the core
/// only carries the numbers). `layer` is the draw-order key
/// (Ren'Py onlayer band + zorder, computed by the loader).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub id: String,
    pub image: String,
    pub rest: String,
    pub layer: i32,
    pub x: i32,
    pub y: i32,
    /// Attribute token -> exclusive group for this image's
    /// layeredimage family (milestone 7a), shared per family.
    /// `Stage::show` uses it for Ren'Py attribute retention: a
    /// re-show under the same tag keeps previous attributes unless
    /// a new attribute of the same group bans them or `-token`
    /// removes them. `None` = plain replace (dolls, backgrounds).
    pub attr_groups: Option<std::rc::Rc<std::collections::BTreeMap<String, String>>>,
}

impl Sprite {
    pub fn new(id: impl Into<String>, image: impl Into<String>) -> Self {
        Sprite {
            id: id.into(), image: image.into(), rest: String::new(),
            layer: 0, x: 500, y: 1000, attr_groups: None,
        }
    }
    pub fn at(mut self, layer: i32, x: i32, y: i32) -> Self {
        self.layer = layer;
        self.x = x;
        self.y = y;
        self
    }
}

/// Scene/show/hide state: one background plus named sprites.
/// `scene` replaces the background and clears sprites (Ren'Py
/// semantics); `show` inserts/replaces by id; `hide` removes by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stage {
    pub bg: Option<String>,
    sprites: BTreeMap<String, Sprite>,
}

impl Stage {
    pub fn new() -> Self { Self::default() }

    pub fn scene(&mut self, bg: impl Into<String>) {
        self.bg = Some(bg.into());
        self.sprites.clear();
    }
    pub fn set_bg(&mut self, bg: impl Into<String>) { self.bg = Some(bg.into()); }
    pub fn show(&mut self, mut sprite: Sprite) {
        // Ren'Py attribute retention (milestone 7a): re-showing a
        // tag keeps the previous image's attributes that the new
        // image knows, unless banned by a new attribute's group or
        // explicitly removed with `-token`. Pose/name attributes
        // ride the same mechanism (their group is `__name`).
        if let (Some(groups), Some(old)) =
            (&sprite.attr_groups, self.sprites.get(&sprite.id))
        {
            let new_tokens: Vec<&str> =
                sprite.image.split_whitespace().skip(1).collect();
            let removed: std::collections::BTreeSet<&str> = new_tokens
                .iter().filter_map(|t| t.strip_prefix('-')).collect();
            let added: Vec<&str> = new_tokens
                .iter().copied().filter(|t| !t.starts_with('-')).collect();
            let banned: std::collections::BTreeSet<&str> = added
                .iter().filter_map(|t| groups.get(*t).map(|g| g.as_str()))
                .collect();
            let mut merged: Vec<String> = old
                .image
                .split_whitespace()
                .skip(1)
                .filter(|tok| {
                    groups.contains_key(*tok)
                        && !removed.contains(tok)
                        && !added.contains(tok)
                        && !groups
                            .get(*tok)
                            .map(|g| banned.contains(g.as_str()))
                            .unwrap_or(false)
                })
                .map(|s| s.to_string())
                .collect();
            merged.extend(added.iter().map(|s| s.to_string()));
            let head = sprite
                .image
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            sprite.image = if merged.is_empty() {
                head
            } else {
                format!("{head} {}", merged.join(" "))
            };
            // A re-show without `at` keeps the previous transform;
            // without `zorder` it keeps the previous draw layer.
            let has_at = |r: &str| {
                r.split_whitespace().any(|w| w == "at")
            };
            if !has_at(&sprite.rest) && has_at(&old.rest) {
                sprite.rest = old.rest.clone();
            }
            if !sprite.rest.contains("zorder") && old.rest.contains("zorder") {
                sprite.layer = old.layer;
            }
        }
        self.sprites.insert(sprite.id.clone(), sprite);
    }
    pub fn hide(&mut self, id: &str) -> bool { self.sprites.remove(id).is_some() }
    pub fn clear_sprites(&mut self) { self.sprites.clear() }
    pub fn get(&self, id: &str) -> Option<&Sprite> { self.sprites.get(id) }
    pub fn is_shown(&self, id: &str) -> bool { self.sprites.contains_key(id) }

    /// Sprites in draw order: layer ascending, then id for stability.
    pub fn sprites_sorted(&self) -> Vec<Sprite> {
        let mut v: Vec<Sprite> = self.sprites.values().cloned().collect();
        v.sort_by(|a, b| a.layer.cmp(&b.layer).then_with(|| a.id.cmp(&b.id)));
        v
    }
    pub fn sprites(&self) -> impl Iterator<Item = &Sprite> { self.sprites.values() }
}

// ------------------------------------------------------------ instructions

/// A side effect applied when a menu option is picked (or standalone
/// via [`Instruction::Set`]). Kept as data for the same reason as
/// [`Expr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuOption {
    pub label: String,
    /// Option is only shown when this evaluates true (`None` = always).
    pub condition: Option<Expr>,
    /// Effects applied on selection, before any jump.
    pub effects: Vec<Effect>,
    /// Jump here on selection; `None` falls through to the next
    /// instruction after the menu.
    pub target: Option<String>,
}

impl MenuOption {
    pub fn new(label: impl Into<String>) -> Self {
        MenuOption { label: label.into(), condition: None, effects: Vec::new(), target: None }
    }
    pub fn when(mut self, condition: Expr) -> Self { self.condition = Some(condition); self }
    pub fn effect(mut self, effect: Effect) -> Self { self.effects.push(effect); self }
    pub fn goto(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }
}

/// One script instruction. `Say` and `Menu` block (wait for the
/// player); everything else executes immediately when reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Instruction {
    /// A named position jump/call can target. No-op when executed.
    Label(String),
    /// `who`/`face` are interned `Rc<str>` (milestone 5d): a full
    /// script has ~59k say lines but only dozens of distinct
    /// speaker names/faces, so per-line `String` copies were
    /// ~118k small allocations. The loader interns; hand-built
    /// programs get a fresh Rc per call via `say`/`say_face`.
    /// `attrs` (milestone 6a) is the interned raw say-call tag
    /// `who_id\x1e<args>\x1e<temporary attributes>` the loader
    /// carries through for the game layer's doll/expression state;
    /// empty for hand-built programs. The core never parses it.
    Say { who: Rc<str>, face: Rc<str>, text: String, attrs: Rc<str> },
    Menu { who: String, text: String, options: Vec<MenuOption> },
    Jump { label: String },
    JumpIf { condition: Expr, label: String },
    /// Push the return address and jump; paired with `Return`.
    Call { label: String },
    /// Pop the call stack. Returning with an empty stack ends the
    /// program (returning from the entry point).
    Return,
    Set { name: String, expr: Expr },
    /// Replace background and clear all sprites.
    Scene { bg: String },
    /// Change background only, keeping sprites.
    Background { bg: String },
    Show(Sprite),
    Hide { id: String },
    HideAll,
    Audio(AudioCue),
    /// A data-driven screen (map, room hotspots, shop…): blocks
    /// like `Menu`; `advance(Some(i))` picks visible widget `i`.
    Screen(Screen),
    /// An unimplemented/unknown effect (host system, screen, Python
    /// block from a transpiled script). The VM logs it and continues:
    /// unknown effects are no-ops, never a crash.
    Effect(String),
    End,
}

impl Instruction {
    pub fn label(name: impl Into<String>) -> Self { Instruction::Label(name.into()) }
    pub fn say(who: impl Into<Rc<str>>, text: impl Into<String>) -> Self {
        Instruction::Say {
            who: who.into(),
            face: Rc::from(""),
            text: text.into(),
            attrs: Rc::from(""),
        }
    }
    pub fn say_face(
        who: impl Into<Rc<str>>,
        face: impl Into<Rc<str>>,
        text: impl Into<String>,
    ) -> Self {
        Instruction::Say {
            who: who.into(),
            face: face.into(),
            text: text.into(),
            attrs: Rc::from(""),
        }
    }
    pub fn say_attrs(
        who: impl Into<Rc<str>>,
        face: impl Into<Rc<str>>,
        text: impl Into<String>,
        attrs: impl Into<Rc<str>>,
    ) -> Self {
        Instruction::Say {
            who: who.into(),
            face: face.into(),
            text: text.into(),
            attrs: attrs.into(),
        }
    }
    pub fn menu(text: impl Into<String>, options: Vec<MenuOption>) -> Self {
        Instruction::Menu { who: String::new(), text: text.into(), options }
    }
    pub fn jump(label: impl Into<String>) -> Self { Instruction::Jump { label: label.into() } }
    pub fn call(label: impl Into<String>) -> Self { Instruction::Call { label: label.into() } }
    pub fn set(name: impl Into<String>, expr: Expr) -> Self {
        Instruction::Set { name: name.into(), expr }
    }
    pub fn scene(bg: impl Into<String>) -> Self { Instruction::Scene { bg: bg.into() } }
    pub fn show(id: impl Into<String>, image: impl Into<String>) -> Self {
        Instruction::Show(Sprite::new(id, image))
    }
    pub fn hide(id: impl Into<String>) -> Self { Instruction::Hide { id: id.into() } }
    pub fn effect(raw: impl Into<String>) -> Self { Instruction::Effect(raw.into()) }

    pub fn is_blocking(&self) -> bool {
        matches!(
            self,
            Instruction::Say { .. }
                | Instruction::Menu { .. }
                | Instruction::Screen(_)
                | Instruction::End
        )
    }
}

// ---------------------------------------------------------------- program

/// A validated instruction list plus its label index. `id` identifies
/// the game/script build in save files; leave empty to skip the
/// save/program match check.
#[derive(Clone, Debug)]
pub struct Program {
    pub id: String,
    instructions: Vec<Instruction>,
    labels: BTreeMap<String, usize>,
}

impl Program {
    pub fn new(id: impl Into<String>, instructions: Vec<Instruction>) -> Result<Self> {
        let mut labels = BTreeMap::new();
        for (i, ins) in instructions.iter().enumerate() {
            if let Instruction::Label(name) = ins {
                if labels.insert(name.clone(), i).is_some() {
                    return Err(Error::DuplicateLabel(name.clone()));
                }
            }
        }
        let program = Program { id: id.into(), instructions, labels };
        program.validate()?;
        Ok(program)
    }

    fn validate(&self) -> Result<()> {
        for ins in &self.instructions {
            match ins {
                Instruction::Jump { label }
                | Instruction::JumpIf { label, .. }
                | Instruction::Call { label } => { self.label_index(label)?; }
                Instruction::Menu { options, .. } => {
                    if options.is_empty() {
                        return Err(Error::EmptyMenu);
                    }
                    for opt in options {
                        if let Some(target) = &opt.target {
                            self.label_index(target)?;
                        }
                    }
                }
                Instruction::Screen(screen) => {
                    if screen.widgets.is_empty() {
                        return Err(Error::InvalidProgram(format!(
                            "screen {:?} has no widgets",
                            screen.id
                        )));
                    }
                    let mut ids = std::collections::BTreeSet::new();
                    for w in &screen.widgets {
                        if !ids.insert(w.id.as_str()) {
                            return Err(Error::InvalidProgram(format!(
                                "screen {:?} duplicate widget id {:?}",
                                screen.id, w.id
                            )));
                        }
                        if !w.rect.is_valid() {
                            return Err(Error::InvalidProgram(format!(
                                "screen {:?} widget {:?} rect out of bounds: {:?}",
                                screen.id, w.id, w.rect
                            )));
                        }
                        if let Some(target) = w.action.target() {
                            self.label_index(target)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize { self.instructions.len() }
    pub fn is_empty(&self) -> bool { self.instructions.is_empty() }
    pub fn get(&self, pc: usize) -> Option<&Instruction> { self.instructions.get(pc) }
    pub fn instructions(&self) -> &[Instruction] { &self.instructions }

    pub fn label_index(&self, label: &str) -> Result<usize> {
        self.labels
            .get(label)
            .copied()
            .ok_or_else(|| Error::UnknownLabel(label.to_string()))
    }
}

// ------------------------------------------------------------------ frame

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    Say,
    Choice,
    Screen,
    End,
}

impl FrameKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            FrameKind::Say => "say",
            FrameKind::Choice => "choice",
            FrameKind::Screen => "screen",
            FrameKind::End => "end",
        }
    }
}

/// What a shell renders. The first seven [`Frame::encode`] fields are
/// the established shell format (`kind,bg,who,face,text,options,
/// progress`, `\x1f`-separated, options `|`-joined); sprites and
/// pending audio events are appended as extra fields older shells
/// simply ignore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub bg: String,
    pub who: String,
    pub face: String,
    pub text: String,
    /// Visible option labels only (conditions already applied).
    /// Choice indices passed back to the VM index into this list.
    pub options: Vec<String>,
    pub sprites: Vec<Sprite>,
    /// Audio events not yet drained by the shell.
    pub audio: Vec<AudioCue>,
    /// Resolved screen widgets when `kind == Screen` (visible
    /// only; `options` then mirrors their labels for shells that
    /// only know the choice list).
    pub screen: Option<ScreenView>,
    /// Doll composite plan wire form (`doll::CompositePlan::encode`)
    /// for the current speaker, empty when none. Filled by the game
    /// layer; shells stack/flatten the layers or fall back to `face`.
    pub doll: String,
    /// CG/box composite plans wire form (milestone 7a,
    /// `cg::plans_for_frame`): `\x1e`-joined plans in draw order,
    /// empty when no layered CG is on stage. Filled by the game
    /// layer; shells flatten/draw them under the doll plan.
    pub cg: String,
    /// Raw say-call tag of the blocking `Say` (see
    /// [`Instruction::Say`]), empty otherwise. Game-layer input for
    /// expression/equipped state; deliberately not in the wire
    /// format (the resolved `doll` plan is what shells render).
    pub say_attrs: String,
    /// 1-based instruction position / total, for progress display.
    pub progress: (usize, usize),
}

impl Frame {
    pub fn encode(&self) -> String {
        let sprites = self
            .sprites
            .iter()
            .map(|s| format!("{}={}@{},{},{}", s.id, s.image, s.layer, s.x, s.y))
            .collect::<Vec<_>>()
            .join(";");
        let audio = encode_cues(&self.audio);
        let screen = self.screen.as_ref().map(ScreenView::encode).unwrap_or_default();
        format!(
            "{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}/{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}",
            self.kind.as_str(),
            self.bg,
            self.who,
            self.face,
            self.text,
            self.options.join("|"),
            self.progress.0,
            self.progress.1,
            sprites,
            audio,
            screen,
            self.doll,
            self.cg
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_scene_show_hide() {
        let mut stage = Stage::new();
        stage.scene("room.webp");
        stage.show(Sprite::new("ada", "ada.webp").at(2, 300, 1000));
        stage.show(Sprite::new("bob", "bob.webp").at(1, 700, 1000));
        // Re-showing the same id replaces, not duplicates.
        stage.show(Sprite::new("ada", "ada_smile.webp").at(2, 300, 1000));
        let sorted = stage.sprites_sorted();
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].id, "bob"); // lower layer first
        assert_eq!(sorted[1].image, "ada_smile.webp");
        assert!(stage.hide("bob"));
        assert!(!stage.hide("bob"));
        // Scene clears sprites, keeps the new background.
        stage.scene("street.webp");
        assert_eq!(stage.bg.as_deref(), Some("street.webp"));
        assert!(stage.sprites_sorted().is_empty());
    }

    #[test]
    fn stage_attribute_retention() {
        use std::collections::BTreeMap;
        use std::rc::Rc;
        let groups: Rc<BTreeMap<String, String>> = Rc::new(
            [
                ("lean_back".into(), "__name".into()),
                ("bent_over".into(), "__name".into()),
                ("mouth_open".into(), "mouth".into()),
                ("mouth_grin".into(), "mouth".into()),
                ("eyes_down".into(), "eyes".into()),
                ("shirt".into(), "outfit".into()),
            ]
            .into_iter()
            .collect(),
        );
        let show = |image: &str| {
            let mut s = Sprite::new("cg", image);
            s.attr_groups = Some(groups.clone());
            s
        };
        let mut stage = Stage::new();
        stage.show(show("her_sex_personal lean_back mouth_open eyes_down shirt"));
        // Delta show: pose/eyes/shirt retained, mouth replaced.
        stage.show(show("her_sex_personal mouth_grin"));
        assert_eq!(
            stage.get("cg").unwrap().image,
            "her_sex_personal lean_back eyes_down shirt mouth_grin"
        );
        // New pose bans the old pose; -shirt removes the shirt.
        stage.show(show("her_sex_personal bent_over -shirt"));
        assert_eq!(
            stage.get("cg").unwrap().image,
            "her_sex_personal eyes_down mouth_grin bent_over"
        );
        // A different image under the same tag keeps only tokens
        // the new family knows (its group map has no pose token).
        let other: Rc<BTreeMap<String, String>> = Rc::new(
            [
                ("mouth_open".into(), "mouth".into()),
                ("eyes_down".into(), "eyes".into()),
            ]
            .into_iter()
            .collect(),
        );
        let mut s = Sprite::new("cg", "her_ball mouth_open");
        s.attr_groups = Some(other);
        stage.show(s);
        assert_eq!(stage.get("cg").unwrap().image, "her_ball eyes_down mouth_open");
        // Plain sprites still replace outright.
        stage.show(Sprite::new("cg", "plain.webp"));
        assert_eq!(stage.get("cg").unwrap().image, "plain.webp");
    }

    #[test]
    fn program_validation() {
        assert_eq!(
            Program::new("g", vec![Instruction::label("a"), Instruction::label("a")])
                .unwrap_err(),
            Error::DuplicateLabel("a".into())
        );
        assert_eq!(
            Program::new("g", vec![Instruction::jump("nowhere")]).unwrap_err(),
            Error::UnknownLabel("nowhere".into())
        );
        assert_eq!(
            Program::new("g", vec![Instruction::menu("?", vec![])]).unwrap_err(),
            Error::EmptyMenu
        );
        assert!(Program::new(
            "g",
            vec![
                Instruction::menu("?", vec![MenuOption::new("go").goto("there")]),
                Instruction::label("there"),
                Instruction::End,
            ],
        )
        .is_ok());
    }
    #[test]
    fn screen_validation() {
        use vn_ui::screen::{Rect, Screen, ScreenAction, Widget};
        let widget = |id: &str, rect: Rect, action: ScreenAction| {
            Widget::new(id, id, rect, action)
        };
        // Unknown widget target, duplicate id, out-of-bounds rect
        // and an empty screen all fail at program load.
        for screen in [
            Screen::new("s", "S", vec![widget(
                "a", Rect::new(0, 0, 10, 10), ScreenAction::jump("nowhere"))]),
            Screen::new("s", "S", vec![
                widget("a", Rect::new(0, 0, 10, 10), ScreenAction::Close),
                widget("a", Rect::new(20, 0, 10, 10), ScreenAction::Close),
            ]),
            Screen::new("s", "S", vec![widget(
                "a", Rect::new(995, 0, 10, 10), ScreenAction::Close)]),
            Screen::new("s", "S", vec![]),
        ] {
            assert!(Program::new("g", vec![Instruction::Screen(screen)]).is_err());
        }
        assert!(Program::new(
            "g",
            vec![
                Instruction::Screen(Screen::new("s", "S", vec![widget(
                    "a", Rect::new(0, 0, 10, 10), ScreenAction::jump("there"))])),
                Instruction::label("there"),
                Instruction::End,
            ],
        )
        .is_ok());
    }
}
