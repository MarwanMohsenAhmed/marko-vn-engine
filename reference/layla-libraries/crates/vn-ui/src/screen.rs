//! Data-driven screens: the generic widget layer shells render for
//! map navigation, room hotspots, shops, wardrobe, journal, …
//!
//! A [`Screen`] is plain data (background + [`Widget`] list), built by
//! the game layer and carried in an [`Instruction::Screen`]
//! (blocking, like `Say`/`Menu`). The VM resolves each widget's
//! visibility/enabled/highlight conditions against the variables and
//! hands the shell a [`ScreenView`] in the frame; the shell draws the
//! rects over the background and forwards the tapped widget index to
//! `Vm::advance(Some(i))`. No system draws directly and no game names
//! live here — a room, a map and a shop differ only in their tables.
//!
//! Coordinates are permille of the screen (0..=1000 on both axes,
//! origin top-left), so one table fits every shell resolution.
//! Widget order is draw order: later widgets are on top, and shells
//! hit-test in reverse so the topmost hotspot wins a tap.

use vn_core::command::Effect;
use vn_core::expr::Expr;

/// Axis-aligned rectangle in permille screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    /// Rect centred on (`cx`, `cy`) — how the source game's room
    /// objects are authored (pos + centre anchor).
    pub fn centered(cx: i32, cy: i32, w: i32, h: i32) -> Self {
        Rect { x: cx - w / 2, y: cy - h / 2, w, h }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// Inside the 0..=1000 screen with positive size. Program
    /// validation rejects anything else, so a typo'd table fails at
    /// load instead of producing an untappable hotspot.
    pub fn is_valid(&self) -> bool {
        self.w > 0
            && self.h > 0
            && self.x >= 0
            && self.y >= 0
            && self.x + self.w <= 1000
            && self.y + self.h <= 1000
    }
}

/// What picking a widget does, after its effects run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenAction {
    /// Jump to a label (map destination, room object behaviour…).
    Jump(String),
    /// Call a label; `Return` there comes back to just after the
    /// screen instruction.
    Call(String),
    /// Close the screen and fall through to the next instruction
    /// (the `call screen X` shape: the script continues).
    Close,
    /// Return from the enclosing call (empty stack ends the program,
    /// matching `Instruction::Return`).
    Return,
}

impl ScreenAction {
    pub fn jump(label: impl Into<String>) -> Self {
        ScreenAction::Jump(label.into())
    }
    pub fn call(label: impl Into<String>) -> Self {
        ScreenAction::Call(label.into())
    }
    pub fn target(&self) -> Option<&str> {
        match self {
            ScreenAction::Jump(l) | ScreenAction::Call(l) => Some(l),
            ScreenAction::Close | ScreenAction::Return => None,
        }
    }
}

/// One tappable hotspot/button on a screen. Conditions are [`Expr`]s
/// over the game variables, evaluated by the VM every frame:
/// `visible_if` hides the widget entirely (a locked map location),
/// `enabled_if` shows it greyed and untappable (a busy character),
/// `highlight_if` marks it for the shell's glow/badge (unvisited).
/// An unevaluable condition counts as false, never a crash — the
/// same tolerance menus and conditional jumps already have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widget {
    pub id: String,
    pub label: String,
    pub tooltip: String,
    pub rect: Rect,
    pub action: ScreenAction,
    /// Applied on pick, before the action (set `states.room`,
    /// mark visited, …).
    pub effects: Vec<Effect>,
    /// Stage background to swap to on pick (travelling to a room
    /// whose entry label is not in the script subset yet).
    pub bg: Option<String>,
    pub visible_if: Option<Expr>,
    pub enabled_if: Option<Expr>,
    pub highlight_if: Option<Expr>,
    /// Optional bitmap the shell draws inside the rect (milestone
    /// 8c card faces); the label chip still renders over it.
    /// Game-layer decoration may also set it per frame.
    pub image: Option<String>,
}

impl Widget {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        rect: Rect,
        action: ScreenAction,
    ) -> Self {
        Widget {
            id: id.into(),
            label: label.into(),
            tooltip: String::new(),
            rect,
            action,
            effects: Vec::new(),
            bg: None,
            visible_if: None,
            enabled_if: None,
            highlight_if: None,
            image: None,
        }
    }
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = tooltip.into();
        self
    }
    pub fn effect(mut self, effect: Effect) -> Self {
        self.effects.push(effect);
        self
    }
    pub fn bg(mut self, bg: impl Into<String>) -> Self {
        self.bg = Some(bg.into());
        self
    }
    pub fn visible_if(mut self, cond: Expr) -> Self {
        self.visible_if = Some(cond);
        self
    }
    pub fn enabled_if(mut self, cond: Expr) -> Self {
        self.enabled_if = Some(cond);
        self
    }
    pub fn highlight_if(mut self, cond: Expr) -> Self {
        self.highlight_if = Some(cond);
        self
    }
    pub fn image(mut self, image: impl Into<String>) -> Self {
        self.image = Some(image.into());
        self
    }
}

/// A full screen definition: identity, title, optional background
/// (`None` keeps the stage background — room screens sit over the
/// room the script already showed) and its widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub id: String,
    pub title: String,
    pub bg: Option<String>,
    pub widgets: Vec<Widget>,
}

impl Screen {
    pub fn new(id: impl Into<String>, title: impl Into<String>, widgets: Vec<Widget>) -> Self {
        Screen { id: id.into(), title: title.into(), bg: None, widgets }
    }
    pub fn with_bg(mut self, bg: impl Into<String>) -> Self {
        self.bg = Some(bg.into());
        self
    }
}

/// A widget as the shell sees it: conditions already resolved.
/// Indices into [`ScreenView::widgets`] are what `advance` takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidgetView {
    pub id: String,
    pub label: String,
    pub tooltip: String,
    pub rect: Rect,
    pub enabled: bool,
    pub highlight: bool,
    /// Bitmap asset path for the shell, empty for none (8c).
    pub image: String,
}

/// A screen as the shell sees it (visible widgets only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenView {
    pub id: String,
    pub title: String,
    pub widgets: Vec<WidgetView>,
}

impl ScreenView {
    /// Shell wire format (frame field 9, appended after audio so
    /// older shells ignore it):
    /// `screen_id \x1e title \x1e widget;widget;…` where a widget is
    /// `id,label,tooltip,x,y,w,h,enabled,highlight,image` (image
    /// appended in 8c; older shells ignore the extra field).
    /// Labels/tooltips
    /// must not contain `,;` or the separators; any that slip through
    /// are blanked to spaces rather than corrupting the frame.
    pub fn encode(&self) -> String {
        fn clean(s: &str) -> String {
            s.chars()
                .map(|c| match c {
                    ',' | ';' | '\x1e' | '\x1f' | '|' => ' ',
                    c => c,
                })
                .collect()
        }
        let widgets = self
            .widgets
            .iter()
            .map(|w| {
                format!(
                    "{},{},{},{},{},{},{},{},{},{}",
                    clean(&w.id),
                    clean(&w.label),
                    clean(&w.tooltip),
                    w.rect.x,
                    w.rect.y,
                    w.rect.w,
                    w.rect.h,
                    if w.enabled { 1 } else { 0 },
                    if w.highlight { 1 } else { 0 },
                    clean(&w.image)
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        format!("{}\x1e{}\x1e{}", clean(&self.id), clean(&self.title), widgets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_geometry() {
        let r = Rect::centered(500, 500, 200, 100);
        assert_eq!(r, Rect::new(400, 450, 200, 100));
        assert!(r.contains(400, 450));
        assert!(r.contains(599, 549));
        assert!(!r.contains(600, 500));
        assert!(r.is_valid());
        assert!(!Rect::new(-1, 0, 10, 10).is_valid());
        assert!(!Rect::new(990, 0, 20, 10).is_valid());
        assert!(!Rect::new(0, 0, 0, 10).is_valid());
    }

    #[test]
    fn screen_view_encode() {
        let view = ScreenView {
            id: "map".into(),
            title: "الخريطة".into(),
            widgets: vec![WidgetView {
                id: "office".into(),
                label: "المكتب".into(),
                tooltip: String::new(),
                rect: Rect::new(100, 200, 150, 110),
                enabled: true,
                highlight: false,
                image: String::new(),
            }],
        };
        assert_eq!(
            view.encode(),
            "map\x1eالخريطة\x1eoffice,المكتب,,100,200,150,110,1,0,"
        );
    }
}
