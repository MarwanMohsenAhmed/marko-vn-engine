//! Data-driven UI screen document (`UiDoc`) for the Phase 5 drag-drop `vn-ui` designer.
//!
//! Uses the exact 12 widget kinds validated by `vn_tools::ui_schema::validate_ui_dir`
//! and lowers directly into [`vn_ui::Node`] so editor previews share identical
//! layout math (`vn_ui::resolve` + `vn_ui::draw_list`) with standalone `vn-app`.

use std::collections::BTreeMap;

use vn_tools::json::{parse_json_str, write_json_str, JsonNumber, JsonValue, SpannedEntry};
use vn_ui::{
    draw_list, resolve, Align, ButtonStyle, Direction, DrawCmd, Icon, Layout, Node, Rect, Size,
    Theme, UiState,
};

/// Owned layout bounds for a single placed widget returned by [`UiDoc::render_draw_list`].
#[derive(Debug, Clone, PartialEq)]
pub struct UiPlacedRect {
    /// Widget ID.
    pub id: String,
    /// Resolved rectangle in logical viewport coordinates.
    pub rect: Rect,
    /// Tree depth (`0` = root, higher = rendered on top).
    pub depth: usize,
}

use crate::workspace::EditorError;

/// Canonical widget kinds accepted by `vn_tools::ui_schema::validate_ui_dir`.
pub const WIDGET_KINDS: &[&str] = &[
    "container",
    "panel",
    "scroll_view",
    "rule",
    "icon",
    "label",
    "button",
    "slider",
    "progress_bar",
    "toggle",
    "text_input",
    "image",
];

/// Main-axis sizing mode for a [`UiNodeDoc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiSizeMode {
    /// Fixed logical pixel size.
    Fixed,
    /// Weighted share of remaining space.
    Flex,
}

/// Editable UI widget node mirroring `vn_ui::Node` and `ui/screens/*.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct UiNodeDoc {
    /// Stable node identifier inside the screen tree.
    pub id: String,
    /// One of [`WIDGET_KINDS`].
    pub kind: String,
    /// Child layout mode (`"column"`, `"row"`, `"stack"`).
    pub layout: String,
    /// Main-axis sizing mode (`Fixed` or `Flex`).
    pub size_mode: UiSizeMode,
    /// Fixed pixel height/width or flex weight.
    pub size_val: f32,
    /// Inner padding in logical pixels.
    pub padding: f32,
    /// Gap between children in logical pixels.
    pub gap: f32,
    /// Corner radius (for `panel`).
    pub radius: f32,
    /// Text content or localization key (`label`, `button`, `toggle`, `text_input`).
    pub text: String,
    /// Placeholder text (`text_input`).
    pub placeholder: String,
    /// Font size in logical pixels (`label`).
    pub font_size: f32,
    /// Text alignment (`"start"`, `"center"`, `"end"`).
    pub align: String,
    /// Image asset name (`image`).
    pub asset: String,
    /// Enabled flag (`button`, `slider`, `toggle`, `text_input`).
    pub enabled: bool,
    /// Checked flag (`toggle`).
    pub checked: bool,
    /// Numeric value (`slider`, `progress_bar`).
    pub value: f32,
    /// Minimum bound (`slider`).
    pub min: f32,
    /// Maximum bound (`slider`).
    pub max: f32,
    /// Ordered child widgets.
    pub children: Vec<UiNodeDoc>,
}

impl UiNodeDoc {
    /// Constructs a sensible default node for the given `kind`.
    #[must_use]
    pub fn default_of_kind(id: impl Into<String>, kind: &str) -> Self {
        let id = id.into();
        let (size_mode, size_val, text, padding, gap, radius, font_size, value) = match kind {
            "container" => (UiSizeMode::Flex, 1.0, "", 12.0, 8.0, 0.0, 18.0, 0.5),
            "panel" => (UiSizeMode::Fixed, 160.0, "", 16.0, 10.0, 12.0, 18.0, 0.5),
            "scroll_view" => (UiSizeMode::Flex, 1.0, "", 8.0, 6.0, 0.0, 18.0, 0.5),
            "rule" => (UiSizeMode::Fixed, 2.0, "", 0.0, 0.0, 0.0, 18.0, 0.5),
            "icon" => (UiSizeMode::Fixed, 24.0, "", 0.0, 0.0, 0.0, 18.0, 0.5),
            "label" => (UiSizeMode::Fixed, 36.0, "Label", 0.0, 0.0, 0.0, 20.0, 0.5),
            "button" => (UiSizeMode::Fixed, 48.0, "Button", 0.0, 0.0, 8.0, 18.0, 0.5),
            "slider" => (UiSizeMode::Fixed, 36.0, "", 0.0, 0.0, 0.0, 18.0, 0.65),
            "progress_bar" => (UiSizeMode::Fixed, 16.0, "", 0.0, 0.0, 0.0, 18.0, 0.5),
            "toggle" => (UiSizeMode::Fixed, 40.0, "Toggle", 0.0, 0.0, 0.0, 18.0, 0.5),
            "text_input" => (UiSizeMode::Fixed, 48.0, "", 10.0, 0.0, 6.0, 18.0, 0.5),
            "image" => (UiSizeMode::Fixed, 140.0, "", 0.0, 0.0, 0.0, 18.0, 0.5),
            _ => (UiSizeMode::Fixed, 48.0, "", 8.0, 4.0, 0.0, 18.0, 0.5),
        };
        Self {
            id,
            kind: kind.to_string(),
            layout: "column".to_string(),
            size_mode,
            size_val,
            padding,
            gap,
            radius,
            text: text.to_string(),
            placeholder: "Type here...".to_string(),
            font_size,
            align: "start".to_string(),
            asset: String::new(),
            enabled: true,
            checked: false,
            value,
            min: 0.0,
            max: 1.0,
            children: Vec::new(),
        }
    }

    /// Returns `true` if this widget can hold child widgets.
    #[must_use]
    pub fn is_container(&self) -> bool {
        matches!(self.kind.as_str(), "container" | "panel" | "scroll_view")
    }

    /// Lowers this editable node into a real [`vn_ui::Node`] using `resolve_text`
    /// to resolve optional localization keys.
    #[must_use]
    pub fn to_vn_ui_node(&self, resolve_text: &dyn Fn(&str) -> String) -> Node {
        let layout = match self.layout.as_str() {
            "row" => Layout::Row,
            "stack" => Layout::Stack,
            _ => Layout::Column,
        };
        let size = match self.size_mode {
            UiSizeMode::Fixed => Size::Fixed(self.size_val.max(1.0)),
            UiSizeMode::Flex => Size::Flex(self.size_val.max(0.01)),
        };
        let align = match self.align.as_str() {
            "center" => Align::Center,
            "end" => Align::End,
            _ => Align::Start,
        };
        let children: Vec<Node> = self
            .children
            .iter()
            .map(|c| c.to_vn_ui_node(resolve_text))
            .collect();
        let text = resolve_text(&self.text);

        let node = match self.kind.as_str() {
            "panel" => Node::panel(&self.id, layout, children)
                .with_padding(self.padding)
                .with_gap(self.gap)
                .with_radius(self.radius)
                .with_size(size),
            "scroll_view" => Node::scroll_view(&self.id, layout, 0.0, children)
                .with_padding(self.padding)
                .with_gap(self.gap)
                .with_size(size),
            "rule" => Node::rule(&self.id, self.size_val.max(1.0), None),
            "icon" => Node::icon(&self.id, Icon::Star, self.size_val.max(12.0), None),
            "label" => Node::label(&self.id, &text, self.font_size.max(8.0), align).with_size(size),
            "button" => Node::button(&self.id, &text, self.enabled)
                .with_button_style(ButtonStyle::Solid)
                .with_size(size),
            "slider" => {
                Node::slider(&self.id, self.value, self.min, self.max, self.enabled).with_size(size)
            }
            "progress_bar" => Node::progress_bar(&self.id, self.value).with_size(size),
            "toggle" => Node::toggle(&self.id, &text, self.checked, self.enabled).with_size(size),
            "text_input" => {
                let ph = resolve_text(&self.placeholder);
                Node::text_input(&self.id, &text, &ph, text.chars().count(), self.enabled)
                    .with_size(size)
            }
            "image" => Node::image(&self.id, &self.asset, true).with_size(size),
            _ => Node::container(&self.id, layout, children)
                .with_padding(self.padding)
                .with_gap(self.gap)
                .with_size(size),
        };
        node
    }
}

/// Editable screen document (`ui/screens/<name>.json`).
#[derive(Debug, Clone, PartialEq)]
pub struct UiDoc {
    /// Root widget tree.
    pub root: UiNodeDoc,
    next_id: usize,
}

impl Default for UiDoc {
    fn default() -> Self {
        Self::default_dialogue_screen()
    }
}

impl UiDoc {
    /// Constructs a [`UiDoc`] directly from a prepared root [`UiNodeDoc`].
    #[must_use]
    pub const fn from_root(root: UiNodeDoc) -> Self {
        Self { root, next_id: 1 }
    }

    /// Builds a clean starter dialogue screen exercising containers, labels, buttons, and inputs.
    #[must_use]
    pub fn default_dialogue_screen() -> Self {
        let mut root = UiNodeDoc::default_of_kind("root", "container");
        root.padding = 24.0;
        root.gap = 12.0;

        let mut header = UiNodeDoc::default_of_kind("header_row", "container");
        header.layout = "row".to_string();
        header.size_mode = UiSizeMode::Fixed;
        header.size_val = 44.0;
        header.padding = 4.0;
        header.gap = 12.0;
        let mut title = UiNodeDoc::default_of_kind("title_lbl", "label");
        title.text = "game.title".to_string();
        title.size_mode = UiSizeMode::Flex;
        title.size_val = 1.0;
        title.font_size = 20.0;
        let mut log_btn = UiNodeDoc::default_of_kind("btn_log", "button");
        log_btn.text = "Log".to_string();
        log_btn.size_mode = UiSizeMode::Fixed;
        log_btn.size_val = 96.0;
        let mut save_btn = UiNodeDoc::default_of_kind("btn_save", "button");
        save_btn.text = "Save".to_string();
        save_btn.size_mode = UiSizeMode::Fixed;
        save_btn.size_val = 96.0;
        header.children = vec![title, log_btn, save_btn];

        let mut spacer = UiNodeDoc::default_of_kind("stage_spacer", "container");
        spacer.size_mode = UiSizeMode::Flex;
        spacer.size_val = 1.0;

        let mut dlg = UiNodeDoc::default_of_kind("dialogue_panel", "panel");
        dlg.size_mode = UiSizeMode::Fixed;
        dlg.size_val = 190.0;
        dlg.padding = 20.0;
        dlg.gap = 10.0;
        dlg.radius = 12.0;

        let mut speaker = UiNodeDoc::default_of_kind("speaker_lbl", "label");
        speaker.text = "actor.hosny.name".to_string();
        speaker.font_size = 20.0;
        speaker.size_val = 30.0;

        let mut body = UiNodeDoc::default_of_kind("body_lbl", "label");
        body.text = "story.open.greeting".to_string();
        body.font_size = 22.0;
        body.size_mode = UiSizeMode::Flex;
        body.size_val = 1.0;

        let bar = UiNodeDoc::default_of_kind("progress", "progress_bar");
        dlg.children = vec![speaker, body, bar];

        root.children = vec![header, spacer, dlg];
        Self { root, next_id: 1 }
    }

    /// Parses a `ui/screens/*.json` file into a [`UiDoc`].
    pub fn from_json(file_name: &str, raw_json: &str) -> Result<Self, EditorError> {
        let parsed = parse_json_str(file_name, raw_json)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        let root = decode_node(&parsed, "root")?;
        Ok(Self { root, next_id: 1 })
    }

    /// Serializes this document as deterministic `vn-tools`-valid JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        encode_node(&mut out, &self.root, 0);
        out.push('\n');
        out
    }

    /// Generates a unique widget ID derived from `prefix`.
    pub fn alloc_id(&mut self, prefix: &str) -> String {
        loop {
            let candidate = format!("{prefix}_{}", self.next_id);
            self.next_id += 1;
            if self.find(&candidate).is_none() {
                return candidate;
            }
        }
    }

    /// Finds a node by `id` (immutable).
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&UiNodeDoc> {
        find_rec(&self.root, id)
    }

    /// Finds a node by `id` (mutable).
    pub fn find_mut(&mut self, id: &str) -> Option<&mut UiNodeDoc> {
        find_mut_rec(&mut self.root, id)
    }

    /// Appends a new default widget of `kind` inside `parent_id` (or root if not a container).
    /// Returns the newly created widget ID.
    pub fn add_child(&mut self, parent_id: &str, kind: &str) -> String {
        let new_id = self.alloc_id(kind);
        let child = UiNodeDoc::default_of_kind(new_id.clone(), kind);
        if let Some(target) = self.find_mut(parent_id) {
            if target.is_container() {
                target.children.push(child);
                return new_id;
            }
        }
        self.root.children.push(child);
        new_id
    }

    /// Removes the node with `id` (refuses to remove the root node).
    pub fn remove_node(&mut self, id: &str) -> bool {
        if self.root.id == id {
            return false;
        }
        remove_rec(&mut self.root, id).is_some()
    }

    /// Reorders `id` earlier or later within its parent (`delta = -1` or `+1`).
    pub fn move_sibling(&mut self, id: &str, delta: isize) -> bool {
        move_sibling_rec(&mut self.root, id, delta)
    }

    /// Moves `node_id` into `new_parent_id` (preventing cycles or self-reparenting).
    pub fn reparent_node(&mut self, node_id: &str, new_parent_id: &str) -> bool {
        if node_id == self.root.id || node_id == new_parent_id {
            return false;
        }
        // Prevent moving a container into one of its own descendants.
        if let Some(src) = self.find(node_id) {
            if find_rec(src, new_parent_id).is_some() {
                return false;
            }
        } else {
            return false;
        }
        if !self
            .find(new_parent_id)
            .is_some_and(UiNodeDoc::is_container)
        {
            return false;
        }
        let Some(detached) = remove_rec(&mut self.root, node_id) else {
            return false;
        };
        if let Some(parent) = self.find_mut(new_parent_id) {
            parent.children.push(detached);
            return true;
        }
        false
    }

    /// Resolves layout using `Theme::parchment()` and produces `DrawCmd`s + owned rects.
    #[must_use]
    pub fn render_draw_list(
        &self,
        width: f32,
        height: f32,
        direction: Direction,
        resolve_text: &dyn Fn(&str) -> String,
    ) -> (vn_ui::Color, Vec<DrawCmd>, Vec<UiPlacedRect>) {
        self.render_draw_list_with_theme(
            width,
            height,
            direction,
            &Theme::parchment(),
            resolve_text,
        )
    }

    /// Resolves layout using a custom [`Theme`] and produces `DrawCmd`s + owned rects.
    #[must_use]
    pub fn render_draw_list_with_theme(
        &self,
        width: f32,
        height: f32,
        direction: Direction,
        theme: &Theme,
        resolve_text: &dyn Fn(&str) -> String,
    ) -> (vn_ui::Color, Vec<DrawCmd>, Vec<UiPlacedRect>) {
        let viewport = Rect::new(0.0, 0.0, width.max(1.0), height.max(1.0));
        let vn_root = self.root.to_vn_ui_node(resolve_text);
        let placed = resolve(&vn_root, viewport, direction);
        let cmds = draw_list(&placed, theme, &UiState::default(), direction);
        let owned_rects = placed
            .into_iter()
            .map(|p| UiPlacedRect {
                id: p.node.id.clone(),
                rect: p.rect,
                depth: p.depth,
            })
            .collect();
        (theme.clear, cmds, owned_rects)
    }
}

/// Editable color & sizing tokens persisted to `ui/theme.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeDoc {
    /// Background clear color `[r, g, b, a]`.
    pub clear: [u8; 4],
    /// Panel fill color `[r, g, b, a]`.
    pub panel: [u8; 4],
    /// Border color `[r, g, b, a]`.
    pub border: [u8; 4],
    /// Primary text color `[r, g, b, a]`.
    pub text: [u8; 4],
    /// Accent color `[r, g, b, a]`.
    pub accent: [u8; 4],
    /// Button fill color `[r, g, b, a]`.
    pub button: [u8; 4],
    /// Panel border width in logical pixels.
    pub border_width: f32,
}

impl Default for ThemeDoc {
    fn default() -> Self {
        let t = Theme::parchment();
        Self {
            clear: [t.clear.r, t.clear.g, t.clear.b, t.clear.a],
            panel: [t.panel.r, t.panel.g, t.panel.b, t.panel.a],
            border: [t.border.r, t.border.g, t.border.b, t.border.a],
            text: [t.text.r, t.text.g, t.text.b, t.text.a],
            accent: [t.accent.r, t.accent.g, t.accent.b, t.accent.a],
            button: [t.button.r, t.button.g, t.button.b, t.button.a],
            border_width: t.border_width,
        }
    }
}

impl ThemeDoc {
    /// Converts this document into a runtime [`vn_ui::Theme`].
    #[must_use]
    pub fn to_vn_ui_theme(&self) -> Theme {
        let mut t = Theme::parchment();
        let c = |a: [u8; 4]| vn_ui::Color::rgba(a[0], a[1], a[2], a[3]);
        t.clear = c(self.clear);
        t.panel = c(self.panel);
        t.panel_top = None;
        t.border = c(self.border);
        t.text = c(self.text);
        t.accent = c(self.accent);
        t.button = c(self.button);
        t.button_top = None;
        t.border_width = self.border_width.max(0.0);
        t
    }

    /// Parses `ui/theme.json`.
    pub fn from_json(raw_json: &str) -> Result<Self, EditorError> {
        let parsed = parse_json_str("ui/theme.json", raw_json)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        let Some(obj) = parsed.as_object() else {
            return Err(EditorError::Parse(
                "ui/theme.json root must be an object".to_string(),
            ));
        };
        let mut doc = Self::default();
        if let Some(c) = obj_rgba(obj, "clear") {
            doc.clear = c;
        }
        if let Some(c) = obj_rgba(obj, "panel") {
            doc.panel = c;
        }
        if let Some(c) = obj_rgba(obj, "border") {
            doc.border = c;
        }
        if let Some(c) = obj_rgba(obj, "text") {
            doc.text = c;
        }
        if let Some(c) = obj_rgba(obj, "accent") {
            doc.accent = c;
        }
        if let Some(c) = obj_rgba(obj, "button") {
            doc.button = c;
        }
        if let Some(bw) = obj_f32(obj, "border_width") {
            doc.border_width = bw;
        }
        Ok(doc)
    }

    /// Serializes this theme to deterministic JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let fmt = |c: [u8; 4]| format!("[{}, {}, {}, {}]", c[0], c[1], c[2], c[3]);
        format!(
            "{{\n  \"clear\": {},\n  \"panel\": {},\n  \"border\": {},\n  \"text\": {},\n  \"accent\": {},\n  \"button\": {},\n  \"border_width\": {:.1}\n}}\n",
            fmt(self.clear),
            fmt(self.panel),
            fmt(self.border),
            fmt(self.text),
            fmt(self.accent),
            fmt(self.button),
            finite_f32(self.border_width)
        )
    }
}

fn obj_rgba(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<[u8; 4]> {
    let arr = obj.get(key)?.value.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    let ch = |i: usize, def: u8| -> u8 {
        arr.get(i)
            .and_then(|v| match v.value {
                JsonValue::Number(JsonNumber::Int(n)) => u8::try_from(n).ok(),
                JsonValue::Number(JsonNumber::UInt(n)) => u8::try_from(n).ok(),
                _ => None,
            })
            .unwrap_or(def)
    };
    Some([ch(0, 0), ch(1, 0), ch(2, 0), ch(3, 255)])
}

fn find_rec<'a>(node: &'a UiNodeDoc, id: &str) -> Option<&'a UiNodeDoc> {
    if node.id == id {
        return Some(node);
    }
    for c in &node.children {
        if let Some(found) = find_rec(c, id) {
            return Some(found);
        }
    }
    None
}

fn find_mut_rec<'a>(node: &'a mut UiNodeDoc, id: &str) -> Option<&'a mut UiNodeDoc> {
    if node.id == id {
        return Some(node);
    }
    for c in &mut node.children {
        if let Some(found) = find_mut_rec(c, id) {
            return Some(found);
        }
    }
    None
}

fn remove_rec(parent: &mut UiNodeDoc, id: &str) -> Option<UiNodeDoc> {
    if let Some(pos) = parent.children.iter().position(|c| c.id == id) {
        return Some(parent.children.remove(pos));
    }
    for c in &mut parent.children {
        if let Some(removed) = remove_rec(c, id) {
            return Some(removed);
        }
    }
    None
}

fn move_sibling_rec(parent: &mut UiNodeDoc, id: &str, delta: isize) -> bool {
    if let Some(pos) = parent.children.iter().position(|c| c.id == id) {
        let next = pos as isize + delta;
        if next < 0 || next as usize >= parent.children.len() {
            return false;
        }
        parent.children.swap(pos, next as usize);
        return true;
    }
    for c in &mut parent.children {
        if move_sibling_rec(c, id, delta) {
            return true;
        }
    }
    false
}

fn decode_node(
    json: &vn_tools::json::SpannedJson,
    fallback_id: &str,
) -> Result<UiNodeDoc, EditorError> {
    let Some(obj) = json.as_object() else {
        return Err(EditorError::Parse("UI node must be an object".to_string()));
    };
    let kind = obj_str(obj, "kind").unwrap_or_else(|| "container".to_string());
    let id = obj_str(obj, "id").unwrap_or_else(|| fallback_id.to_string());
    let mut node = UiNodeDoc::default_of_kind(id, &kind);
    if let Some(l) = obj_str(obj, "layout") {
        node.layout = l;
    }
    if let Some(sm) = obj_str(obj, "size_mode") {
        node.size_mode = if sm == "flex" {
            UiSizeMode::Flex
        } else {
            UiSizeMode::Fixed
        };
    }
    if let Some(v) = obj_f32(obj, "size") {
        node.size_val = v;
    }
    if let Some(v) = obj_f32(obj, "padding") {
        node.padding = v;
    }
    if let Some(v) = obj_f32(obj, "gap") {
        node.gap = v;
    }
    if let Some(v) = obj_f32(obj, "radius") {
        node.radius = v;
    }
    if let Some(t) = obj_str(obj, "text") {
        node.text = t;
    }
    if let Some(ph) = obj_str(obj, "placeholder") {
        node.placeholder = ph;
    }
    if let Some(fs) = obj_f32(obj, "font_size") {
        node.font_size = fs;
    }
    if let Some(a) = obj_str(obj, "align") {
        node.align = a;
    }
    if let Some(asset) = obj_str(obj, "asset") {
        node.asset = asset;
    }
    if let Some(b) = obj_bool(obj, "enabled") {
        node.enabled = b;
    }
    if let Some(b) = obj_bool(obj, "checked") {
        node.checked = b;
    }
    if let Some(v) = obj_f32(obj, "value") {
        node.value = v;
    }
    if let Some(v) = obj_f32(obj, "min") {
        node.min = v;
    }
    if let Some(v) = obj_f32(obj, "max") {
        node.max = v;
    }
    if let Some(arr) = obj.get("children").and_then(|c| c.value.as_array()) {
        node.children.clear();
        for (i, item) in arr.iter().enumerate() {
            node.children
                .push(decode_node(item, &format!("{}_{i}", node.id))?);
        }
    }
    Ok(node)
}

fn encode_node(out: &mut String, node: &UiNodeDoc, indent: usize) {
    let pad = "  ".repeat(indent);
    let inner = "  ".repeat(indent + 1);
    out.push_str(&pad);
    out.push_str("{\n");
    out.push_str(&inner);
    out.push_str("\"id\": ");
    write_json_str(out, &node.id);
    out.push_str(",\n");
    out.push_str(&inner);
    out.push_str("\"kind\": ");
    write_json_str(out, &node.kind);
    out.push_str(",\n");
    out.push_str(&inner);
    out.push_str("\"layout\": ");
    write_json_str(out, &node.layout);
    out.push_str(",\n");
    out.push_str(&inner);
    out.push_str("\"size_mode\": ");
    write_json_str(
        out,
        match node.size_mode {
            UiSizeMode::Fixed => "fixed",
            UiSizeMode::Flex => "flex",
        },
    );
    out.push_str(",\n");
    out.push_str(&format!(
        "{inner}\"size\": {:.2},\n",
        finite_f32(node.size_val)
    ));
    if node.is_container() {
        out.push_str(&format!(
            "{inner}\"padding\": {:.1},\n",
            finite_f32(node.padding)
        ));
        out.push_str(&format!("{inner}\"gap\": {:.1},\n", finite_f32(node.gap)));
    }
    if node.kind == "panel" {
        out.push_str(&format!(
            "{inner}\"radius\": {:.1},\n",
            finite_f32(node.radius)
        ));
    }
    if matches!(
        node.kind.as_str(),
        "label" | "button" | "toggle" | "text_input"
    ) {
        out.push_str(&inner);
        out.push_str("\"text\": ");
        write_json_str(out, &node.text);
        out.push_str(",\n");
    }
    if node.kind == "text_input" {
        out.push_str(&inner);
        out.push_str("\"placeholder\": ");
        write_json_str(out, &node.placeholder);
        out.push_str(",\n");
    }
    if node.kind == "label" {
        out.push_str(&format!(
            "{inner}\"font_size\": {:.1},\n",
            finite_f32(node.font_size)
        ));
        out.push_str(&inner);
        out.push_str("\"align\": ");
        write_json_str(out, &node.align);
        out.push_str(",\n");
    }
    if node.kind == "image" {
        out.push_str(&inner);
        out.push_str("\"asset\": ");
        write_json_str(out, &node.asset);
        out.push_str(",\n");
    }
    if matches!(
        node.kind.as_str(),
        "button" | "slider" | "toggle" | "text_input"
    ) {
        out.push_str(&format!("{inner}\"enabled\": {},\n", node.enabled));
    }
    if node.kind == "toggle" {
        out.push_str(&format!("{inner}\"checked\": {},\n", node.checked));
    }
    if matches!(node.kind.as_str(), "slider" | "progress_bar") {
        out.push_str(&format!(
            "{inner}\"value\": {:.3},\n",
            finite_f32(node.value)
        ));
    }
    if node.kind == "slider" {
        out.push_str(&format!(
            "{inner}\"min\": {:.2},\n{inner}\"max\": {:.2},\n",
            finite_f32(node.min),
            finite_f32(node.max)
        ));
    }
    out.push_str(&inner);
    out.push_str("\"children\": [");
    if !node.children.is_empty() {
        out.push('\n');
        for (i, c) in node.children.iter().enumerate() {
            encode_node(out, c, indent + 2);
            if i + 1 < node.children.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(&inner);
    }
    out.push_str("]\n");
    out.push_str(&pad);
    out.push('}');
}

fn obj_str(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|e| e.value.as_str())
        .map(ToOwned::to_owned)
}

fn obj_bool(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<bool> {
    obj.get(key).and_then(|e| match e.value.value {
        JsonValue::Bool(b) => Some(b),
        _ => None,
    })
}

fn obj_f32(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<f32> {
    obj.get(key).and_then(|e| match e.value.value {
        JsonValue::Number(JsonNumber::Int(i)) => Some(i as f32),
        JsonValue::Number(JsonNumber::UInt(u)) => Some(u as f32),
        JsonValue::Number(JsonNumber::Float(f)) if f.is_finite() => Some(f as f32),
        _ => None,
    })
}

fn finite_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}
