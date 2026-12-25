//! vn-ui — retained-tree UI with direction-aware layout and a
//! plain-data draw list.
//!
//! Ideas adapted from Layla's extracted vn-ui (data-driven screens,
//! layout resolving to a draw list shells rasterise verbatim, one
//! theme value, RTL helpers), rebuilt with clean boundaries: this
//! crate knows nothing about story expressions, assets, or platform
//! rendering. The game builds a [`Node`] tree, [`resolve`] lays it
//! out for a viewport and direction, [`draw_list`] turns it into
//! [`DrawCmd`]s, and the shell rasterises those commands and feeds
//! pointer/keyboard input back as hit tests against placed nodes.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Layout/text direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left: rows flow right-to-left, start edge is right.
    Rtl,
}

/// RGBA color, 8 bits per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha.
    pub a: u8,
}

impl Color {
    /// Opaque color from RGB.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    /// Color with explicit alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    /// Same color at a different alpha (0-255).
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

/// Axis-aligned rectangle in logical pixels (f32, origin top-left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Rectangle from edges.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    /// Right edge.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    /// Bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    /// Center point.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// Whether point `(px, py)` is inside (inclusive top-left,
    /// exclusive bottom-right).
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    /// Shrink by `pad` on every side (clamped at zero size).
    pub fn inset(&self, pad: f32) -> Rect {
        Rect::new(
            self.x + pad,
            self.y + pad,
            (self.w - 2.0 * pad).max(0.0),
            (self.h - 2.0 * pad).max(0.0),
        )
    }
    /// Largest rect with `aspect` (w/h) fitting inside, centered.
    /// Used for background plates and sprites (letterbox, no stretch).
    pub fn fit_aspect(&self, aspect: f32) -> Rect {
        if aspect <= 0.0 || self.w <= 0.0 || self.h <= 0.0 {
            return *self;
        }
        let (w, h) = if self.w / self.h > aspect {
            (self.h * aspect, self.h)
        } else {
            (self.w, self.w / aspect)
        };
        Rect::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }
    /// Smallest rect with `aspect` covering this one, centered
    /// (background fill, crops overflow).
    pub fn cover_aspect(&self, aspect: f32) -> Rect {
        if aspect <= 0.0 || self.w <= 0.0 || self.h <= 0.0 {
            return *self;
        }
        let (w, h) = if self.w / self.h > aspect {
            (self.w, self.w / aspect)
        } else {
            (self.h * aspect, self.h)
        };
        Rect::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }
}

/// Horizontal text alignment within a rect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Start edge (left in LTR, right in RTL).
    Start,
    /// Centered.
    Center,
    /// End edge.
    End,
}

/// How a container arranges children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Children stacked vertically, full width.
    Column,
    /// Children in a row; RTL reverses visual order.
    Row,
    /// Children overlaid on the same rect (background + content).
    Stack,
}

/// Size request along the container's main axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// Fixed logical pixels.
    Fixed(f32),
    /// Share of leftover space, weighted.
    Flex(f32),
}

/// What a node draws. Text is already-localized logical-order string;
/// the shell shapes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    /// Empty container (layout only).
    Container,
    /// Filled rounded panel.
    Panel {
        /// Fill color; `None` uses theme panel.
        fill: Option<Color>,
        /// Corner radius.
        radius: f32,
    },
    /// Text label.
    Label {
        /// Localized text.
        text: String,
        /// Font size in logical pixels.
        size: f32,
        /// Alignment.
        align: Align,
        /// Color; `None` uses theme text.
        color: Option<Color>,
    },
    /// Clickable button with a label. `enabled=false` renders dimmed
    /// and is skipped by hit testing and focus.
    Button {
        /// Localized label.
        text: String,
        /// Whether the button can be activated.
        enabled: bool,
    },
    /// Image by asset id (resolved by vn-media in the shell).
    Image {
        /// Asset id.
        asset: String,
        /// Opacity 0.0-1.0.
        opacity: f32,
        /// Cover (crop) instead of fit (letterbox).
        cover: bool,
    },
}

/// One retained UI node.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Stable id for hit testing, focus, and state.
    pub id: String,
    /// What it draws.
    pub widget: Widget,
    /// Child arrangement.
    pub layout: Layout,
    /// Main-axis size request in the parent.
    pub size: Size,
    /// Inner padding applied before laying out children.
    pub padding: f32,
    /// Gap between children.
    pub gap: f32,
    /// Children.
    pub children: Vec<Node>,
}

impl Node {
    /// Container node with defaults (column, flex 1).
    pub fn container(id: &str, layout: Layout, children: Vec<Node>) -> Self {
        Self {
            id: id.to_string(),
            widget: Widget::Container,
            layout,
            size: Size::Flex(1.0),
            padding: 0.0,
            gap: 0.0,
            children,
        }
    }
    /// Panel node.
    pub fn panel(id: &str, layout: Layout, children: Vec<Node>) -> Self {
        Self {
            widget: Widget::Panel {
                fill: None,
                radius: 14.0,
            },
            ..Self::container(id, layout, children)
        }
    }
    /// Label node with fixed height.
    pub fn label(id: &str, text: &str, size: f32, align: Align) -> Self {
        Self {
            widget: Widget::Label {
                text: text.to_string(),
                size,
                align,
                color: None,
            },
            size: Size::Fixed(size * 1.5),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Button node with fixed height.
    pub fn button(id: &str, text: &str, enabled: bool) -> Self {
        Self {
            widget: Widget::Button {
                text: text.to_string(),
                enabled,
            },
            size: Size::Fixed(56.0),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Image node filling its rect.
    pub fn image(id: &str, asset: &str, cover: bool) -> Self {
        Self {
            widget: Widget::Image {
                asset: asset.to_string(),
                opacity: 1.0,
                cover,
            },
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Builder: main-axis size.
    pub fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
    /// Builder: padding.
    pub fn with_padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }
    /// Builder: child gap.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
    /// Whether this node is an enabled button.
    pub fn is_enabled_button(&self) -> bool {
        matches!(self.widget, Widget::Button { enabled: true, .. })
    }
}

/// A node after layout: borrowed node plus its resolved rect.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    /// The node.
    pub node: &'a Node,
    /// Resolved rect in viewport coordinates.
    pub rect: Rect,
    /// Depth in the tree (root = 0); later = on top.
    pub depth: usize,
}

/// Lay out `root` inside `viewport` honoring `direction`.
/// Returns nodes in paint order (parents before children).
pub fn resolve<'a>(root: &'a Node, viewport: Rect, direction: Direction) -> Vec<Placed<'a>> {
    let mut out = Vec::new();
    resolve_into(root, viewport, direction, 0, &mut out);
    out
}

fn resolve_into<'a>(
    node: &'a Node,
    rect: Rect,
    direction: Direction,
    depth: usize,
    out: &mut Vec<Placed<'a>>,
) {
    out.push(Placed { node, rect, depth });
    if node.children.is_empty() {
        return;
    }
    let inner = rect.inset(node.padding);
    match node.layout {
        Layout::Stack => {
            for child in &node.children {
                resolve_into(child, inner, direction, depth + 1, out);
            }
        }
        Layout::Column | Layout::Row => {
            let vertical = node.layout == Layout::Column;
            let main_total = if vertical { inner.h } else { inner.w };
            let gaps = node.gap * (node.children.len().saturating_sub(1)) as f32;
            let fixed: f32 = node
                .children
                .iter()
                .map(|c| match c.size {
                    Size::Fixed(v) => v,
                    Size::Flex(_) => 0.0,
                })
                .sum();
            let flex_total: f32 = node
                .children
                .iter()
                .map(|c| match c.size {
                    Size::Flex(v) => v.max(0.0),
                    Size::Fixed(_) => 0.0,
                })
                .sum();
            let leftover = (main_total - gaps - fixed).max(0.0);
            let mut cursor = 0.0f32;
            // In RTL rows, first child starts at the right edge.
            let rtl_row = !vertical && direction == Direction::Rtl;
            for child in &node.children {
                let extent = match child.size {
                    Size::Fixed(v) => v,
                    Size::Flex(v) => {
                        if flex_total > 0.0 {
                            leftover * v.max(0.0) / flex_total
                        } else {
                            0.0
                        }
                    }
                };
                let child_rect = if vertical {
                    Rect::new(inner.x, inner.y + cursor, inner.w, extent)
                } else if rtl_row {
                    Rect::new(inner.right() - cursor - extent, inner.y, extent, inner.h)
                } else {
                    Rect::new(inner.x + cursor, inner.y, extent, inner.h)
                };
                resolve_into(child, child_rect, direction, depth + 1, out);
                cursor += extent + node.gap;
            }
        }
    }
}

/// Theme tokens. No hardcoded colors in screens; shells/games supply
/// one theme value (Last Night Café: deep teal night, amber lamplight,
/// cream text).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Panel fill.
    pub panel: Color,
    /// Panel border.
    pub border: Color,
    /// Primary text.
    pub text: Color,
    /// Dimmed text (disabled, hints).
    pub text_dim: Color,
    /// Accent (focus ring, highlights).
    pub accent: Color,
    /// Button fill.
    pub button: Color,
    /// Button fill when hovered/focused.
    pub button_hot: Color,
    /// Button fill when pressed.
    pub button_pressed: Color,
    /// Button label size.
    pub button_text_size: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            panel: Color::rgba(10, 34, 38, 215),
            border: Color::rgba(216, 164, 94, 160),
            text: Color::rgb(244, 231, 205),
            text_dim: Color::rgba(244, 231, 205, 130),
            accent: Color::rgb(232, 178, 96),
            button: Color::rgba(16, 52, 56, 225),
            button_hot: Color::rgba(28, 78, 80, 240),
            button_pressed: Color::rgba(120, 82, 40, 245),
            button_text_size: 26.0,
        }
    }
}

/// Interaction state the shell tracks per frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiState {
    /// Node id under the pointer.
    pub hovered: Option<String>,
    /// Node id being pressed.
    pub pressed: Option<String>,
    /// Node id with keyboard focus.
    pub focused: Option<String>,
}

/// One plain-data drawing command for the shell rasteriser.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    /// Filled rounded rectangle with optional border.
    Rect {
        /// Destination rect.
        rect: Rect,
        /// Fill color.
        fill: Color,
        /// Corner radius.
        radius: f32,
        /// Border color, if any.
        border: Option<Color>,
    },
    /// Image asset blit.
    Image {
        /// Asset id.
        asset: String,
        /// Destination rect (already aspect-fitted by shell using
        /// decoded size; `cover` tells it how).
        rect: Rect,
        /// Opacity 0.0-1.0.
        opacity: f32,
        /// Cover-crop instead of letterbox-fit.
        cover: bool,
    },
    /// Shaped text run; shell shapes logical-order text.
    Text {
        /// Text.
        text: String,
        /// Destination rect.
        rect: Rect,
        /// Font size.
        size: f32,
        /// Color.
        color: Color,
        /// Alignment.
        align: Align,
        /// Paragraph direction.
        direction: Direction,
    },
}

/// Build the draw list for placed nodes in paint order.
pub fn draw_list(
    placed: &[Placed<'_>],
    theme: &Theme,
    state: &UiState,
    direction: Direction,
) -> Vec<DrawCmd> {
    let mut cmds = Vec::new();
    for item in placed {
        match &item.node.widget {
            Widget::Container => {}
            Widget::Panel { fill, radius } => cmds.push(DrawCmd::Rect {
                rect: item.rect,
                fill: fill.unwrap_or(theme.panel),
                radius: *radius,
                border: Some(theme.border),
            }),
            Widget::Label {
                text,
                size,
                align,
                color,
            } => cmds.push(DrawCmd::Text {
                text: text.clone(),
                rect: item.rect,
                size: *size,
                color: color.unwrap_or(theme.text),
                align: *align,
                direction,
            }),
            Widget::Button { text, enabled } => {
                let id = item.node.id.as_str();
                let hot =
                    state.hovered.as_deref() == Some(id) || state.focused.as_deref() == Some(id);
                let fill = if !enabled {
                    theme.button.with_alpha(110)
                } else if state.pressed.as_deref() == Some(id) {
                    theme.button_pressed
                } else if hot {
                    theme.button_hot
                } else {
                    theme.button
                };
                cmds.push(DrawCmd::Rect {
                    rect: item.rect,
                    fill,
                    radius: 12.0,
                    border: Some(if hot && *enabled {
                        theme.accent
                    } else {
                        theme.border
                    }),
                });
                cmds.push(DrawCmd::Text {
                    text: text.clone(),
                    rect: item.rect,
                    size: theme.button_text_size,
                    color: if *enabled { theme.text } else { theme.text_dim },
                    align: Align::Center,
                    direction,
                });
            }
            Widget::Image {
                asset,
                opacity,
                cover,
            } => cmds.push(DrawCmd::Image {
                asset: asset.clone(),
                rect: item.rect,
                opacity: *opacity,
                cover: *cover,
            }),
        }
    }
    cmds
}

/// Topmost enabled button at point, if any.
pub fn hit_test(placed: &[Placed<'_>], px: f32, py: f32) -> Option<String> {
    placed
        .iter()
        .rev()
        .find(|item| item.node.is_enabled_button() && item.rect.contains(px, py))
        .map(|item| item.node.id.clone())
}

/// Enabled button ids in tree order (focus order).
pub fn focus_order(placed: &[Placed<'_>]) -> Vec<String> {
    placed
        .iter()
        .filter(|item| item.node.is_enabled_button())
        .map(|item| item.node.id.clone())
        .collect()
}

/// Next focus id after `current` in `order`, wrapping. `delta` +1/-1.
pub fn move_focus(order: &[String], current: Option<&str>, delta: i32) -> Option<String> {
    if order.is_empty() {
        return None;
    }
    let index = current
        .and_then(|id| order.iter().position(|x| x == id))
        .map(|i| i as i32)
        .unwrap_or(if delta >= 0 { -1 } else { 0 });
    let next = (index + delta).rem_euclid(order.len() as i32);
    Some(order[next as usize].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Node {
        Node::container(
            "root",
            Layout::Row,
            vec![
                Node::container("side", Layout::Column, vec![]).with_size(Size::Fixed(300.0)),
                Node::panel(
                    "menu",
                    Layout::Column,
                    vec![
                        Node::label("title", "مقهى آخر الليل", 44.0, Align::Center),
                        Node::button("new", "لعبة جديدة", true),
                        Node::button("continue", "متابعة", false),
                        Node::button("quit", "خروج", true),
                    ],
                )
                .with_padding(24.0)
                .with_gap(12.0),
            ],
        )
    }

    #[test]
    fn rtl_row_starts_at_right_and_ltr_at_left() {
        let root = menu();
        let view = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let rtl = resolve(&root, view, Direction::Rtl);
        let side_rtl = rtl.iter().find(|p| p.node.id == "side").unwrap();
        assert_eq!(side_rtl.rect.x, 980.0);
        let ltr = resolve(&root, view, Direction::Ltr);
        let side_ltr = ltr.iter().find(|p| p.node.id == "side").unwrap();
        assert_eq!(side_ltr.rect.x, 0.0);
    }

    #[test]
    fn column_layout_padding_gap_and_hit_test() {
        let root = menu();
        let placed = resolve(&root, Rect::new(0.0, 0.0, 1280.0, 720.0), Direction::Rtl);
        let new_btn = placed.iter().find(|p| p.node.id == "new").unwrap();
        let (cx, cy) = new_btn.rect.center();
        assert_eq!(hit_test(&placed, cx, cy).as_deref(), Some("new"));
        let cont = placed.iter().find(|p| p.node.id == "continue").unwrap();
        let (cx, cy) = cont.rect.center();
        assert_eq!(hit_test(&placed, cx, cy), None, "disabled not hittable");
        assert_eq!(focus_order(&placed), vec!["new", "quit"]);
        assert_eq!(
            move_focus(&focus_order(&placed), Some("new"), 1).as_deref(),
            Some("quit")
        );
        assert_eq!(
            move_focus(&focus_order(&placed), Some("quit"), 1).as_deref(),
            Some("new")
        );
    }

    #[test]
    fn draw_list_has_panel_buttons_and_text() {
        let root = menu();
        let placed = resolve(&root, Rect::new(0.0, 0.0, 1280.0, 720.0), Direction::Rtl);
        let cmds = draw_list(
            &placed,
            &Theme::default(),
            &UiState::default(),
            Direction::Rtl,
        );
        assert!(cmds.iter().any(|c| matches!(c, DrawCmd::Rect { .. })));
        assert_eq!(
            cmds.iter()
                .filter(|c| matches!(c, DrawCmd::Text { .. }))
                .count(),
            4
        );
    }

    #[test]
    fn aspect_fit_and_cover() {
        let view = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let fit = view.fit_aspect(640.0 / 960.0);
        assert!((fit.h - 720.0).abs() < 0.01 && fit.w < 1280.0);
        let cover = view.cover_aspect(2720.0 / 1530.0);
        assert!(cover.w >= 1280.0 && cover.h >= 720.0);
    }
}
