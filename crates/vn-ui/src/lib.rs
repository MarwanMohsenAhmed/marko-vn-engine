//! vn-ui — retained-tree UI with direction-aware layout and a
//! plain-data draw list.
//!
//! Ideas adapted from Layla's extracted vn-ui (data-driven screens,
//! layout resolving to a draw list shells rasterise verbatim, one
//! theme value, RTL helpers), rebuilt with clean boundaries: this
//! crate knows nothing about story expressions, assets, or platform
//! rendering. The game builds a [`Node`] tree, [`resolve`] lays it
//! out for a viewport and direction, [`draw_list`] turns it into
//! [`DrawCmd`]s, and the shell (e.g. `vn-gpu`) renders those commands
//! and feeds pointer/keyboard input back as hit tests against placed
//! nodes.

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
    /// Transparent black.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

/// Built-in monoline vector UI icons (16x16 logical viewBox).
/// Backends rasterise these analytically (e.g. SDF in WGSL) so they
/// stay sharp at every DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// Currency / coin.
    Coin,
    /// Energy / lightning bolt.
    Bolt,
    /// Reputation / star.
    Star,
    /// Night / crescent moon.
    Moon,
    /// Day / sun.
    Sun,
    /// Save / floppy disk.
    Save,
    /// Load / folder.
    Load,
    /// Undo / curved back arrow.
    Undo,
    /// Dialogue backlog / text lines.
    Log,
    /// Auto-advance / play triangle.
    Auto,
    /// Skip / fast-forward triangles.
    Skip,
    /// Menu / three horizontal bars.
    Menu,
}

/// Visual treatment for [`Widget::Button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonStyle {
    /// Standalone rounded button with fill, border, and hover ring.
    Solid,
    /// Quiet toolbar button with a bottom hairline rule and soft hover/active wash.
    Underline,
    /// Translucent borderless button that outlines on hover/active.
    Ghost,
}

/// What a node draws. Text is already-localized logical-order string;
/// the shell shapes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    /// Empty container (layout only).
    Container,
    /// Filled rounded panel (with optional theme gradient, inner rule, and shadow).
    Panel {
        /// Fill color override; `None` uses theme panel (and gradient).
        fill: Option<Color>,
        /// Corner radius.
        radius: f32,
    },
    /// Horizontal hairline divider rule.
    Rule {
        /// Color override; `None` uses theme inner rule / border.
        color: Option<Color>,
        /// Rule thickness in logical pixels.
        thickness: f32,
    },
    /// Crisp vector icon centered in its rect.
    Icon {
        /// Which icon to render.
        icon: Icon,
        /// Icon square size in logical pixels.
        size: f32,
        /// Color override; `None` uses theme text.
        color: Option<Color>,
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
    /// Clickable button with optional icon, style variant, and active state.
    /// `enabled=false` renders dimmed and is skipped by hit testing and focus.
    Button {
        /// Localized label.
        text: String,
        /// Whether the button can be activated.
        enabled: bool,
        /// Visual style variant.
        style: ButtonStyle,
        /// Optional leading icon (placed on the start side: left in LTR, right in RTL).
        icon: Option<Icon>,
        /// Optional label font size override; `None` uses theme default.
        text_size: Option<f32>,
        /// Active/toggled state (e.g. Auto or Skip enabled).
        active: bool,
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
                radius: 10.0,
            },
            ..Self::container(id, layout, children)
        }
    }
    /// Horizontal hairline divider rule node.
    pub fn rule(id: &str, thickness: f32, color: Option<Color>) -> Self {
        Self {
            widget: Widget::Rule { color, thickness },
            size: Size::Fixed(thickness.max(1.0)),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Vector icon node.
    pub fn icon(id: &str, icon: Icon, size: f32, color: Option<Color>) -> Self {
        Self {
            widget: Widget::Icon { icon, size, color },
            size: Size::Fixed(size),
            ..Self::container(id, Layout::Stack, Vec::new())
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
    /// Button node with fixed height (`Solid` style by default).
    pub fn button(id: &str, text: &str, enabled: bool) -> Self {
        Self {
            widget: Widget::Button {
                text: text.to_string(),
                enabled,
                style: ButtonStyle::Solid,
                icon: None,
                text_size: None,
                active: false,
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
    /// Builder: panel corner radius.
    pub fn with_radius(mut self, radius: f32) -> Self {
        if let Widget::Panel { radius: r, .. } = &mut self.widget {
            *r = radius;
        }
        self
    }
    /// Builder: label text color override.
    pub fn with_color(mut self, color: Color) -> Self {
        match &mut self.widget {
            Widget::Label { color: c, .. } => *c = Some(color),
            Widget::Icon { color: c, .. } => *c = Some(color),
            Widget::Rule { color: c, .. } => *c = Some(color),
            Widget::Panel { fill, .. } => *fill = Some(color),
            _ => {}
        }
        self
    }
    /// Builder: button visual style.
    pub fn with_button_style(mut self, style: ButtonStyle) -> Self {
        if let Widget::Button { style: s, .. } = &mut self.widget {
            *s = style;
        }
        self
    }
    /// Builder: button leading icon.
    pub fn with_icon(mut self, icon: Icon) -> Self {
        if let Widget::Button { icon: i, .. } = &mut self.widget {
            *i = Some(icon);
        }
        self
    }
    /// Builder: button label font size override.
    pub fn with_text_size(mut self, size: f32) -> Self {
        if let Widget::Button { text_size, .. } = &mut self.widget {
            *text_size = Some(size);
        }
        self
    }
    /// Builder: button active/toggled state.
    pub fn with_active(mut self, active: bool) -> Self {
        if let Widget::Button { active: a, .. } = &mut self.widget {
            *a = active;
        }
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
/// one theme value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Background clear color.
    pub clear: Color,
    /// Panel fill (bottom / flat).
    pub panel: Color,
    /// Optional panel top gradient color (`None` = flat `panel`).
    pub panel_top: Option<Color>,
    /// Panel border color.
    pub border: Color,
    /// Panel border width in logical pixels.
    pub border_width: f32,
    /// Optional inset double-rule stationery border color on panels.
    pub inner_rule: Option<Color>,
    /// Optional drop shadow color behind panels.
    pub shadow: Option<Color>,
    /// Primary text.
    pub text: Color,
    /// Dimmed text (disabled, hints).
    pub text_dim: Color,
    /// Accent (focus ring, speaker name, active toggles).
    pub accent: Color,
    /// Soft accent wash (active toolbar button background).
    pub accent_soft: Color,
    /// Button fill (bottom / flat).
    pub button: Color,
    /// Optional button top gradient color.
    pub button_top: Option<Color>,
    /// Button border color.
    pub button_border: Color,
    /// Button fill when hovered/focused (bottom / flat).
    pub button_hot: Color,
    /// Optional button hot top gradient color.
    pub button_hot_top: Option<Color>,
    /// Button fill when pressed.
    pub button_pressed: Color,
    /// Hairline underline color under resting [`ButtonStyle::Underline`] buttons.
    pub underline_dim: Color,
    /// Button label size for [`ButtonStyle::Solid`] buttons.
    pub button_text_size: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            clear: Color::rgb(10, 34, 38),
            panel: Color::rgba(10, 34, 38, 215),
            panel_top: None,
            border: Color::rgba(216, 164, 94, 160),
            border_width: 1.5,
            inner_rule: None,
            shadow: None,
            text: Color::rgb(244, 231, 205),
            text_dim: Color::rgba(244, 231, 205, 130),
            accent: Color::rgb(232, 178, 96),
            accent_soft: Color::rgba(232, 178, 96, 48),
            button: Color::rgba(16, 52, 56, 225),
            button_top: None,
            button_border: Color::rgba(216, 164, 94, 160),
            button_hot: Color::rgba(28, 78, 80, 240),
            button_hot_top: None,
            button_pressed: Color::rgba(120, 82, 40, 245),
            underline_dim: Color::rgba(216, 164, 94, 90),
            button_text_size: 24.0,
        }
    }
}

impl Theme {
    /// Warm cream-linen ledger preset: sepia ink, double-rule borders,
    /// soft elevation shadows, and terracotta wax-seal accents.
    pub fn parchment() -> Self {
        Self {
            clear: Color::rgb(31, 22, 15),
            panel: Color::rgba(241, 228, 200, 242),
            panel_top: Some(Color::rgba(250, 241, 222, 244)),
            border: Color::rgba(122, 87, 52, 232),
            border_width: 1.5,
            inner_rule: Some(Color::rgba(139, 104, 68, 72)),
            shadow: Some(Color::rgba(22, 12, 5, 86)),
            text: Color::rgb(47, 31, 18),
            text_dim: Color::rgba(75, 51, 29, 126),
            accent: Color::rgb(156, 56, 36),
            accent_soft: Color::rgba(164, 68, 44, 38),
            button: Color::rgba(225, 207, 174, 248),
            button_top: Some(Color::rgba(238, 225, 198, 248)),
            button_border: Color::rgba(125, 91, 58, 185),
            button_hot: Color::rgba(216, 190, 148, 252),
            button_hot_top: Some(Color::rgba(232, 212, 176, 252)),
            button_pressed: Color::rgba(202, 172, 134, 250),
            underline_dim: Color::rgba(112, 78, 45, 78),
            button_text_size: 20.0,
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

/// One plain-data drawing command for a shell renderer (`vn-gpu` or custom).
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    /// Anti-aliased rounded rectangle (supports gradient, uniform SDF border,
    /// optional double-rule inset line, and optional soft drop shadow).
    Rect {
        /// Destination rect.
        rect: Rect,
        /// Top fill color.
        fill_top: Color,
        /// Bottom fill color.
        fill_bot: Color,
        /// Corner radius.
        radius: f32,
        /// Border color, if any.
        border: Option<Color>,
        /// Border width in logical pixels.
        border_width: f32,
        /// Optional inset inner border rule color (double-rule stationery).
        inner_rule: Option<Color>,
        /// Optional inset offset for `inner_rule` (logical pixels).
        inner_rule_inset: f32,
        /// Optional drop shadow color.
        shadow: Option<Color>,
        /// Drop shadow blur radius (logical pixels).
        shadow_blur: f32,
        /// Drop shadow vertical offset (logical pixels).
        shadow_offset_y: f32,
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
    /// Crisp monoline vector icon centered in `rect`.
    Icon {
        /// Icon id.
        icon: Icon,
        /// Center point x in logical pixels.
        cx: f32,
        /// Center point y in logical pixels.
        cy: f32,
        /// Icon square size in logical pixels.
        size: f32,
        /// Tint color.
        color: Color,
    },
}

impl DrawCmd {
    /// Convenience constructor for a simple solid rounded rectangle with no shadow/rule.
    pub fn simple_rect(rect: Rect, fill: Color, radius: f32, border: Option<(Color, f32)>) -> Self {
        let (bc, bw) = match border {
            Some((c, w)) => (Some(c), w),
            None => (None, 0.0),
        };
        Self::Rect {
            rect,
            fill_top: fill,
            fill_bot: fill,
            radius,
            border: bc,
            border_width: bw,
            inner_rule: None,
            inner_rule_inset: 0.0,
            shadow: None,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
        }
    }
    /// Convenience constructor for a vertical-gradient rounded rectangle.
    pub fn gradient_rect(
        rect: Rect,
        fill_top: Color,
        fill_bot: Color,
        radius: f32,
        border: Option<(Color, f32)>,
    ) -> Self {
        let (bc, bw) = match border {
            Some((c, w)) => (Some(c), w),
            None => (None, 0.0),
        };
        Self::Rect {
            rect,
            fill_top,
            fill_bot,
            radius,
            border: bc,
            border_width: bw,
            inner_rule: None,
            inner_rule_inset: 0.0,
            shadow: None,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
        }
    }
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
            Widget::Panel { fill, radius } => {
                let (top, bot) = match fill {
                    Some(c) => (*c, *c),
                    None => (theme.panel_top.unwrap_or(theme.panel), theme.panel),
                };
                let r = *radius;
                let has_rule =
                    theme.inner_rule.is_some() && item.rect.w > 24.0 && item.rect.h > 24.0;
                cmds.push(DrawCmd::Rect {
                    rect: item.rect,
                    fill_top: top,
                    fill_bot: bot,
                    radius: r,
                    border: Some(theme.border),
                    border_width: theme.border_width,
                    inner_rule: if has_rule { theme.inner_rule } else { None },
                    inner_rule_inset: 4.5,
                    shadow: theme.shadow,
                    shadow_blur: 9.0,
                    shadow_offset_y: 3.0,
                });
            }
            Widget::Rule { color, thickness } => {
                let c = color.or(theme.inner_rule).unwrap_or(theme.border);
                cmds.push(DrawCmd::simple_rect(
                    Rect::new(item.rect.x, item.rect.y, item.rect.w, (*thickness).max(1.0)),
                    c,
                    0.0,
                    None,
                ));
            }
            Widget::Icon { icon, size, color } => {
                let (cx, cy) = item.rect.center();
                cmds.push(DrawCmd::Icon {
                    icon: *icon,
                    cx,
                    cy,
                    size: *size,
                    color: color.unwrap_or(theme.text),
                });
            }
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
            Widget::Button {
                text,
                enabled,
                style,
                icon,
                text_size,
                active,
            } => {
                let id = item.node.id.as_str();
                let hot =
                    state.hovered.as_deref() == Some(id) || state.focused.as_deref() == Some(id);
                let pressed = state.pressed.as_deref() == Some(id);
                let r = item.rect;

                match style {
                    ButtonStyle::Solid => {
                        let (top, bot, border, bw, inner_rule, shadow) = if !enabled {
                            (
                                theme.button.with_alpha(175),
                                theme.button.with_alpha(175),
                                theme.button_border.with_alpha(95),
                                1.0,
                                None,
                                None,
                            )
                        } else if pressed {
                            (
                                theme.button_pressed,
                                theme.button_pressed,
                                theme.accent.with_alpha(230),
                                1.6,
                                None,
                                None,
                            )
                        } else if hot || *active {
                            (
                                theme.button_hot_top.unwrap_or(theme.button_hot),
                                theme.button_hot,
                                theme.accent.with_alpha(235),
                                1.75,
                                Some(theme.accent.with_alpha(68)),
                                theme.shadow.map(|s| s.with_alpha(58)),
                            )
                        } else {
                            (
                                theme.button_top.unwrap_or(theme.button),
                                theme.button,
                                theme.button_border,
                                1.25,
                                None,
                                theme.shadow.map(|s| s.with_alpha(36)),
                            )
                        };
                        cmds.push(DrawCmd::Rect {
                            rect: r,
                            fill_top: top,
                            fill_bot: bot,
                            radius: 6.0,
                            border: Some(border),
                            border_width: bw,
                            inner_rule,
                            inner_rule_inset: 2.5,
                            shadow,
                            shadow_blur: if hot { 4.0 } else { 3.0 },
                            shadow_offset_y: 1.5,
                        });
                    }
                    ButtonStyle::Underline => {
                        if *active {
                            cmds.push(DrawCmd::simple_rect(r, theme.accent_soft, 4.0, None));
                        } else if pressed && *enabled {
                            cmds.push(DrawCmd::simple_rect(
                                r,
                                theme.border.with_alpha(54),
                                4.0,
                                None,
                            ));
                        } else if hot && *enabled {
                            cmds.push(DrawCmd::simple_rect(
                                r,
                                theme.border.with_alpha(28),
                                4.0,
                                None,
                            ));
                        }
                        let ul_color = if *active || (hot && *enabled) {
                            theme.accent.with_alpha(225)
                        } else if *enabled {
                            theme.underline_dim
                        } else {
                            theme.underline_dim.with_alpha(36)
                        };
                        let ul_h = if *active || (hot && *enabled) {
                            1.75
                        } else {
                            1.0
                        };
                        cmds.push(DrawCmd::simple_rect(
                            Rect::new(r.x + 6.0, r.bottom() - 4.0, (r.w - 12.0).max(0.0), ul_h),
                            ul_color,
                            0.5,
                            None,
                        ));
                        if *active {
                            let dot_x = if direction == Direction::Rtl {
                                r.x + 4.0
                            } else {
                                r.right() - 9.0
                            };
                            cmds.push(DrawCmd::simple_rect(
                                Rect::new(dot_x, r.y + 4.0, 5.0, 5.0),
                                theme.accent,
                                2.5,
                                None,
                            ));
                        }
                    }
                    ButtonStyle::Ghost => {
                        if *active {
                            cmds.push(DrawCmd::simple_rect(
                                r,
                                theme.accent_soft,
                                r.h * 0.5,
                                Some((theme.accent.with_alpha(200), 1.25)),
                            ));
                        } else if (hot || pressed) && *enabled {
                            cmds.push(DrawCmd::simple_rect(
                                r,
                                theme.button_hot.with_alpha(180),
                                r.h * 0.5,
                                Some((theme.accent.with_alpha(150), 1.0)),
                            ));
                        }
                    }
                }

                let ink = if !enabled {
                    theme.text_dim
                } else if *active && *style != ButtonStyle::Solid {
                    theme.accent
                } else {
                    theme.text
                };
                let font_size = text_size.unwrap_or(match style {
                    ButtonStyle::Solid => theme.button_text_size,
                    ButtonStyle::Underline | ButtonStyle::Ghost => 14.5,
                });
                if let Some(ic) = icon {
                    let icon_size = (font_size * 0.86).clamp(11.0, 18.0);
                    let (icon_cx, text_rect, align) = if direction == Direction::Rtl {
                        (
                            r.right() - 13.0,
                            Rect::new(r.x + 2.0, r.y - 1.0, (r.w - 23.0).max(16.0), r.h),
                            Align::End,
                        )
                    } else {
                        (
                            r.x + 13.0,
                            Rect::new(r.x + 21.0, r.y - 1.0, (r.w - 23.0).max(16.0), r.h),
                            Align::Start,
                        )
                    };
                    cmds.push(DrawCmd::Icon {
                        icon: *ic,
                        cx: icon_cx,
                        cy: r.y + (r.h - 2.0) * 0.5,
                        size: icon_size,
                        color: ink,
                    });
                    cmds.push(DrawCmd::Text {
                        text: text.clone(),
                        rect: text_rect,
                        size: font_size,
                        color: ink,
                        align,
                        direction,
                    });
                } else {
                    cmds.push(DrawCmd::Text {
                        text: text.clone(),
                        rect: r,
                        size: font_size,
                        color: ink,
                        align: Align::Center,
                        direction,
                    });
                }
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
    fn parchment_hud_emits_icons_underline_and_inner_rule() {
        let bar = Node::panel(
            "hud",
            Layout::Row,
            vec![
                Node::icon("c", Icon::Coin, 14.0, None),
                Node::rule("r", 1.0, None),
                Node::button("auto", "Auto", true)
                    .with_button_style(ButtonStyle::Underline)
                    .with_icon(Icon::Auto)
                    .with_active(true)
                    .with_size(Size::Fixed(86.0)),
            ],
        )
        .with_padding(6.0);
        let placed = resolve(&bar, Rect::new(0.0, 0.0, 300.0, 48.0), Direction::Ltr);
        let cmds = draw_list(
            &placed,
            &Theme::parchment(),
            &UiState::default(),
            Direction::Ltr,
        );
        assert!(cmds.iter().any(|c| matches!(
            c,
            DrawCmd::Rect {
                inner_rule: Some(_),
                shadow: Some(_),
                ..
            }
        )));
        assert_eq!(
            cmds.iter()
                .filter(|c| matches!(c, DrawCmd::Icon { .. }))
                .count(),
            2
        );
        // Active underline button emits wash + underline + wax-seal dot.
        assert!(
            cmds.iter()
                .filter(|c| matches!(c, DrawCmd::Rect { .. }))
                .count()
                >= 5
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
