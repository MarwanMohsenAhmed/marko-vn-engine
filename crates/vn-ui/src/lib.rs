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

pub mod richtext;

/// Sanitize a non-negative `f32` value (non-finite or negative becomes `0.0`).
#[inline]
fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

/// Clamp a normalized `0.0..=1.0` value; `NaN` clamps to `0.0`, `+/-Inf` to `0.0`/`1.0`.
#[inline]
fn clamp_unit(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Clamp a slider `value` into `min..=max`.
///
/// `NaN` clamps to `min` (or `0.0` if `min` is non-finite).
/// `-Inf` clamps to `min`, `+Inf` clamps to `max`.
/// If `min` or `max` is non-finite or `max <= min`, returns a finite fallback
/// (`min` when finite, otherwise `0.0`).
pub fn slider_clamp(value: f32, min: f32, max: f32) -> f32 {
    if !min.is_finite() {
        return 0.0;
    }
    if !max.is_finite() || max <= min {
        return min;
    }
    if value.is_nan() {
        min
    } else {
        value.clamp(min, max)
    }
}

/// Normalized `0.0..=1.0` ratio for a slider `value` within `min..=max`.
///
/// `NaN` and degenerate ranges (`max <= min` or non-finite bounds) return `0.0`.
pub fn slider_ratio(value: f32, min: f32, max: f32) -> f32 {
    if !min.is_finite() || !max.is_finite() || max <= min || value.is_nan() {
        return 0.0;
    }
    let clamped = value.clamp(min, max);
    let span = f64::from(max) - f64::from(min);
    if !span.is_finite() || span <= 0.0 {
        return 0.0;
    }
    let ratio = ((f64::from(clamped) - f64::from(min)) / span).clamp(0.0, 1.0);
    ratio as f32
}

/// Convert a horizontal pointer coordinate `px` inside a slider `rect` to a clamped
/// value in `min..=max`, honoring `direction` (left-to-right in LTR, right-to-left in RTL).
pub fn slider_value_from_x(rect: Rect, px: f32, min: f32, max: f32, direction: Direction) -> f32 {
    if !min.is_finite() {
        return 0.0;
    }
    if !max.is_finite() || max <= min || !px.is_finite() || !rect.w.is_finite() || rect.w <= 0.0 {
        return min;
    }
    let raw = ((f64::from(px) - f64::from(rect.x)) / f64::from(rect.w)).clamp(0.0, 1.0);
    let t = match direction {
        Direction::Ltr => raw,
        Direction::Rtl => 1.0 - raw,
    };
    let val = f64::from(min) + (f64::from(max) - f64::from(min)) * t;
    (val as f32).clamp(min, max)
}

/// Return the prefix of `text` containing at most `max_chars` Unicode scalar values,
/// never splitting a multi-byte UTF-8 sequence.
///
/// Note: Do **not** call this before Arabic/RTL shaping — slicing raw text before
/// HarfBuzz shaping breaks contextual letter joining and ligatures (`\u{0644}\u{0627}`).
/// For typewriter reveal, pass full text with [`Node::with_reveal_chars`] so
/// `vn-gpu` reveals by shaped clusters.
pub fn slice_reveal_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &text[..byte_idx],
        None => text,
    }
}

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

/// Screen safe-area insets in logical pixels (e.g. mobile notches, display cutouts,
/// navigation bars, or TV overscan).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SafeAreaInsets {
    /// Inset from the top edge.
    pub top: f32,
    /// Inset from the right edge.
    pub right: f32,
    /// Inset from the bottom edge.
    pub bottom: f32,
    /// Inset from the left edge.
    pub left: f32,
}

impl SafeAreaInsets {
    /// Zero insets on all sides.
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// Construct safe-area insets (non-finite or negative values clamp to `0.0`).
    pub fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top: sanitize_non_neg(top),
            right: sanitize_non_neg(right),
            bottom: sanitize_non_neg(bottom),
            left: sanitize_non_neg(left),
        }
    }

    /// Uniform inset on all four sides (non-finite or negative values clamp to `0.0`).
    pub fn uniform(inset: f32) -> Self {
        let v = sanitize_non_neg(inset);
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    /// Apply these insets to `rect`, shrinking it and clamping width/height at `0.0`.
    pub fn apply(&self, rect: Rect) -> Rect {
        let top = sanitize_non_neg(self.top);
        let right = sanitize_non_neg(self.right);
        let bottom = sanitize_non_neg(self.bottom);
        let left = sanitize_non_neg(self.left);
        Rect::new(
            rect.x + left,
            rect.y + top,
            (rect.w - left - right).max(0.0),
            (rect.h - top - bottom).max(0.0),
        )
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
    /// Shrink by asymmetric [`SafeAreaInsets`] (clamped at zero size).
    pub fn inset_safe_area(&self, insets: SafeAreaInsets) -> Rect {
        insets.apply(*self)
    }
    /// Intersection of two rectangles (empty rect clamped inside `self` if disjoint).
    pub fn intersect(&self, other: Rect) -> Rect {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            let cx = x0.clamp(self.x, self.x + self.w.max(0.0));
            let cy = y0.clamp(self.y, self.y + self.h.max(0.0));
            Rect::new(cx, cy, 0.0, 0.0)
        } else {
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        }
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

/// Built-in monoline vector UI icons (16x16 logical viewBox) plus custom shell icon IDs.
/// Backends rasterise built-in variants analytically (e.g. SDF in WGSL) so they
/// stay sharp at every DPI, and resolve [`Icon::Custom`] from game/shell icon atlases.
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
    /// Game- or shell-defined custom icon identifier.
    Custom(u32),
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
    /// Clipped scrollable container. Children are offset by scroll coordinates and
    /// clipped to the container's inner bounds for both rendering and hit testing.
    ScrollView {
        /// Horizontal scroll offset in logical pixels (positive scrolls forward along reading direction).
        scroll_x: f32,
        /// Vertical scroll offset in logical pixels (positive scrolls content upward).
        scroll_y: f32,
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
        /// Optional typewriter reveal limit in Unicode scalar values (`None` = full text).
        reveal_chars: Option<usize>,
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
    /// Interactive horizontal value slider (`min..=max`).
    /// Non-finite values (including `NaN`) clamp safely to `min`.
    Slider {
        /// Current value (clamped to `min..=max`; `NaN` clamps to `min`).
        value: f32,
        /// Minimum value.
        min: f32,
        /// Maximum value.
        max: f32,
        /// Whether the slider can be interacted with.
        enabled: bool,
    },
    /// Non-interactive horizontal progress bar (`0.0..=1.0`).
    /// Non-finite values (including `NaN`) clamp safely to `0.0`.
    ProgressBar {
        /// Progress fraction in `0.0..=1.0`.
        progress: f32,
        /// Optional fill color override; `None` uses theme accent.
        color: Option<Color>,
    },
    /// Interactive boolean toggle switch with optional label.
    Toggle {
        /// Localized label text (may be empty for a bare switch).
        label: String,
        /// Whether the toggle is currently on.
        checked: bool,
        /// Whether the toggle can be activated.
        enabled: bool,
    },
    /// Single-line editable text input (e.g. player name entry).
    TextInput {
        /// Current logical-order text value.
        value: String,
        /// Placeholder shown dimmed when `value` is empty.
        placeholder: String,
        /// Cursor position in Unicode scalar values.
        cursor: usize,
        /// Whether the input can receive focus and edits.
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
                radius: 10.0,
            },
            ..Self::container(id, layout, children)
        }
    }
    /// Clipped scroll view node with initial vertical scroll offset.
    pub fn scroll_view(id: &str, layout: Layout, scroll_y: f32, children: Vec<Node>) -> Self {
        Self {
            widget: Widget::ScrollView {
                scroll_x: 0.0,
                scroll_y: sanitize_non_neg(scroll_y),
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
                reveal_chars: None,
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
    /// Slider node with fixed height (`value` clamped to `min..=max`, `NaN` -> `min`).
    pub fn slider(id: &str, value: f32, min: f32, max: f32, enabled: bool) -> Self {
        Self {
            widget: Widget::Slider {
                value: slider_clamp(value, min, max),
                min,
                max,
                enabled,
            },
            size: Size::Fixed(36.0),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Progress bar node with fixed height (`progress` clamped to `0.0..=1.0`, `NaN` -> `0.0`).
    pub fn progress_bar(id: &str, progress: f32) -> Self {
        Self {
            widget: Widget::ProgressBar {
                progress: clamp_unit(progress),
                color: None,
            },
            size: Size::Fixed(16.0),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Toggle switch node with fixed height.
    pub fn toggle(id: &str, label: &str, checked: bool, enabled: bool) -> Self {
        Self {
            widget: Widget::Toggle {
                label: label.to_string(),
                checked,
                enabled,
            },
            size: Size::Fixed(40.0),
            ..Self::container(id, Layout::Stack, Vec::new())
        }
    }
    /// Single-line text input node with fixed height.
    pub fn text_input(
        id: &str,
        value: &str,
        placeholder: &str,
        cursor: usize,
        enabled: bool,
    ) -> Self {
        Self {
            id: id.into(),
            widget: Widget::TextInput {
                value: value.into(),
                placeholder: placeholder.into(),
                cursor,
                enabled,
            },
            layout: Layout::Column,
            size: Size::Fixed(48.0),
            padding: 10.0,
            gap: 0.0,
            children: Vec::new(),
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
    /// Builder: color override on supported widgets (label, icon, rule, panel, progress bar).
    pub fn with_color(mut self, color: Color) -> Self {
        match &mut self.widget {
            Widget::Label { color: c, .. }
            | Widget::Icon { color: c, .. }
            | Widget::Rule { color: c, .. }
            | Widget::ProgressBar { color: c, .. } => *c = Some(color),
            Widget::Panel { fill, .. } => *fill = Some(color),
            _ => {}
        }
        self
    }
    /// Builder: limit visible characters on a [`Widget::Label`] (typewriter reveal).
    pub fn with_reveal_chars(mut self, reveal_chars: Option<usize>) -> Self {
        if let Widget::Label {
            reveal_chars: rc, ..
        } = &mut self.widget
        {
            *rc = reveal_chars;
        }
        self
    }
    /// Builder: horizontal and vertical scroll offsets on a [`Widget::ScrollView`].
    pub fn with_scroll(mut self, scroll_x: f32, scroll_y: f32) -> Self {
        if let Widget::ScrollView {
            scroll_x: sx,
            scroll_y: sy,
        } = &mut self.widget
        {
            *sx = sanitize_non_neg(scroll_x);
            *sy = sanitize_non_neg(scroll_y);
        }
        self
    }
    /// Builder: horizontal scroll offset on a [`Widget::ScrollView`].
    pub fn with_scroll_x(mut self, scroll_x: f32) -> Self {
        if let Widget::ScrollView { scroll_x: sx, .. } = &mut self.widget {
            *sx = sanitize_non_neg(scroll_x);
        }
        self
    }
    /// Builder: vertical scroll offset on a [`Widget::ScrollView`].
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        if let Widget::ScrollView { scroll_y: sy, .. } = &mut self.widget {
            *sy = sanitize_non_neg(scroll_y);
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
    /// Whether this node can receive pointer hit tests and keyboard focus
    /// (enabled button, slider, or toggle).
    pub fn is_interactive(&self) -> bool {
        matches!(
            self.widget,
            Widget::Button { enabled: true, .. }
                | Widget::Slider { enabled: true, .. }
                | Widget::Toggle { enabled: true, .. }
                | Widget::TextInput { enabled: true, .. }
        )
    }
}

/// A node after layout: borrowed node plus its resolved rect and active ancestor clip.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    /// The node.
    pub node: &'a Node,
    /// Resolved rect in viewport coordinates.
    pub rect: Rect,
    /// Depth in the tree (root = 0); later = on top.
    pub depth: usize,
    /// Effective clipping rectangle inherited from ancestor [`Widget::ScrollView`]s, if any.
    pub clip: Option<Rect>,
}

/// Lay out `root` inside `viewport` honoring `direction`.
/// Returns nodes in paint order (parents before children).
pub fn resolve<'a>(root: &'a Node, viewport: Rect, direction: Direction) -> Vec<Placed<'a>> {
    let mut out = Vec::new();
    resolve_into(root, viewport, direction, 0, None, &mut out);
    out
}

/// Optional shell-supplied text measurement hook so layout height matches shaped output
/// (e.g. `cosmic-text` / native shapers) instead of fixed estimates.
pub trait TextMeasurer {
    /// Returns `(width, height)` in logical pixels for `text` wrapped to `max_width`.
    fn measure_text(
        &self,
        text: &str,
        font_size: f32,
        max_width: f32,
        direction: Direction,
    ) -> (f32, f32);
}

/// Lay out `root` inside `viewport` shrunk by `safe_area` with HiDPI `scale_factor`
/// and optional [`TextMeasurer`] hook. Non-finite or non-positive `scale_factor`
/// falls back safely to `1.0`.
pub fn resolve_with_measurer<'a>(
    root: &'a Node,
    viewport: Rect,
    safe_area: SafeAreaInsets,
    direction: Direction,
    scale_factor: f32,
    measurer: Option<&dyn TextMeasurer>,
) -> Vec<Placed<'a>> {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let scaled_view = Rect::new(
        viewport.x / scale,
        viewport.y / scale,
        (viewport.w / scale).max(0.0),
        (viewport.h / scale).max(0.0),
    );
    let mut placed = resolve_with_safe_area(root, scaled_view, safe_area, direction);
    if let Some(m) = measurer {
        for item in &mut placed {
            if let Widget::Label { text, size, .. } = &item.node.widget {
                let (_, h) = m.measure_text(text, *size, item.rect.w.max(1.0), direction);
                if h.is_finite() && h > item.rect.h {
                    item.rect.h = h;
                }
            }
        }
    }
    if (scale - 1.0).abs() > f32::EPSILON {
        for item in &mut placed {
            item.rect.x *= scale;
            item.rect.y *= scale;
            item.rect.w *= scale;
            item.rect.h *= scale;
            if let Some(clip) = &mut item.clip {
                clip.x *= scale;
                clip.y *= scale;
                clip.w *= scale;
                clip.h *= scale;
            }
        }
    }
    placed
}

/// Lay out `root` inside `viewport` shrunk by `safe_area`, honoring `direction`.
/// Returns nodes in paint order (parents before children).
pub fn resolve_with_safe_area<'a>(
    root: &'a Node,
    viewport: Rect,
    safe_area: SafeAreaInsets,
    direction: Direction,
) -> Vec<Placed<'a>> {
    resolve(root, safe_area.apply(viewport), direction)
}

fn resolve_into<'a>(
    node: &'a Node,
    rect: Rect,
    direction: Direction,
    depth: usize,
    current_clip: Option<Rect>,
    out: &mut Vec<Placed<'a>>,
) {
    out.push(Placed {
        node,
        rect,
        depth,
        clip: current_clip,
    });
    if node.children.is_empty() {
        return;
    }
    let inner = rect.inset(node.padding);
    let (scroll_x, scroll_y, child_clip) = match node.widget {
        Widget::ScrollView { scroll_x, scroll_y } => {
            let sx = sanitize_non_neg(scroll_x);
            let sy = sanitize_non_neg(scroll_y);
            let clipped = current_clip.map_or(inner, |c| c.intersect(inner));
            (sx, sy, Some(clipped))
        }
        _ => (0.0, 0.0, current_clip),
    };
    let rtl_shift_x = if direction == Direction::Rtl {
        scroll_x
    } else {
        -scroll_x
    };
    match node.layout {
        Layout::Stack => {
            let stack_rect = Rect::new(inner.x + rtl_shift_x, inner.y - scroll_y, inner.w, inner.h);
            for child in &node.children {
                resolve_into(child, stack_rect, direction, depth + 1, child_clip, out);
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
                    Rect::new(
                        inner.x + rtl_shift_x,
                        inner.y + cursor - scroll_y,
                        inner.w,
                        extent,
                    )
                } else if rtl_row {
                    Rect::new(
                        inner.right() - cursor - extent + scroll_x,
                        inner.y - scroll_y,
                        extent,
                        inner.h,
                    )
                } else {
                    Rect::new(
                        inner.x + cursor - scroll_x,
                        inner.y - scroll_y,
                        extent,
                        inner.h,
                    )
                };
                resolve_into(child, child_rect, direction, depth + 1, child_clip, out);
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
    /// Push a scissor/clip rectangle onto the renderer's clip stack.
    /// Every `PushClip` emitted by [`draw_list`] is paired with a matching [`DrawCmd::PopClip`].
    PushClip {
        /// Clipping rectangle in logical pixels (already intersected with any ancestor clip).
        rect: Rect,
    },
    /// Pop the most recently pushed clip rectangle.
    PopClip,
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
    /// Shaped text run; shell shapes full logical-order text so contextual joining,
    /// ligatures, and line breaks remain stable across typewriter reveals.
    Text {
        /// Full logical-order UTF-8 text.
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
        /// Optional grapheme-cluster reveal cap for pre-shaped typewriter reveal.
        reveal_clusters: Option<usize>,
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
///
/// Any [`Widget::ScrollView`] emits a [`DrawCmd::PushClip`] before its descendants and
/// a matching [`DrawCmd::PopClip`] once all descendants have been emitted, guaranteeing
/// balanced clip nesting even for empty or deeply nested scroll views.
pub fn draw_list(
    placed: &[Placed<'_>],
    theme: &Theme,
    state: &UiState,
    direction: Direction,
) -> Vec<DrawCmd> {
    draw_list_scaled(placed, theme, state, direction, 1.0)
}

/// Emit a flat [`DrawCmd`] list from a resolved tree with explicit HiDPI
/// `scale_factor` so font sizes, radii, borders, icons, paddings, and clip
/// rects match [`resolve_with_measurer`] identically across editor preview and
/// standalone player. Non-finite or non-positive `scale_factor` falls back to `1.0`.
pub fn draw_list_scaled(
    placed: &[Placed<'_>],
    theme: &Theme,
    state: &UiState,
    direction: Direction,
    scale_factor: f32,
) -> Vec<DrawCmd> {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let mut cmds = Vec::new();
    let mut clip_depths: Vec<usize> = Vec::new();

    for item in placed {
        while let Some(&clip_depth) = clip_depths.last() {
            if item.depth <= clip_depth {
                cmds.push(DrawCmd::PopClip);
                clip_depths.pop();
            } else {
                break;
            }
        }

        match &item.node.widget {
            Widget::Container => {}
            Widget::ScrollView { .. } => {
                let inner = item.rect.inset(item.node.padding * scale);
                let clip_rect = item.clip.map_or(inner, |c| c.intersect(inner));
                cmds.push(DrawCmd::PushClip { rect: clip_rect });
                clip_depths.push(item.depth);
            }
            Widget::Panel { fill, radius } => {
                let (top, bot) = match fill {
                    Some(c) => (*c, *c),
                    None => (theme.panel_top.unwrap_or(theme.panel), theme.panel),
                };
                let r = *radius * scale;
                let has_rule = theme.inner_rule.is_some()
                    && item.rect.w > 24.0 * scale
                    && item.rect.h > 24.0 * scale;
                cmds.push(DrawCmd::Rect {
                    rect: item.rect,
                    fill_top: top,
                    fill_bot: bot,
                    radius: r,
                    border: Some(theme.border),
                    border_width: theme.border_width * scale,
                    inner_rule: if has_rule { theme.inner_rule } else { None },
                    inner_rule_inset: 4.5 * scale,
                    shadow: theme.shadow,
                    shadow_blur: 9.0 * scale,
                    shadow_offset_y: 3.0 * scale,
                });
            }
            Widget::Rule { color, thickness } => {
                let c = color.or(theme.inner_rule).unwrap_or(theme.border);
                cmds.push(DrawCmd::simple_rect(
                    Rect::new(
                        item.rect.x,
                        item.rect.y,
                        item.rect.w,
                        (*thickness * scale).max(1.0),
                    ),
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
                    size: *size * scale,
                    color: color.unwrap_or(theme.text),
                });
            }
            Widget::Label {
                text,
                size,
                align,
                color,
                reveal_chars,
            } => {
                cmds.push(DrawCmd::Text {
                    text: text.clone(),
                    rect: item.rect,
                    size: *size * scale,
                    color: color.unwrap_or(theme.text),
                    align: *align,
                    direction,
                    reveal_clusters: *reveal_chars,
                });
            }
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
                            radius: 6.0 * scale,
                            border: Some(border),
                            border_width: bw * scale,
                            inner_rule,
                            inner_rule_inset: 2.5 * scale,
                            shadow,
                            shadow_blur: (if hot { 4.0 } else { 3.0 }) * scale,
                            shadow_offset_y: 1.5 * scale,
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
                        let ul_h: f32 = if *active || (hot && *enabled) {
                            1.75
                        } else {
                            1.0
                        };
                        let ul_inset = (r.w * 0.07).min(6.0);
                        cmds.push(DrawCmd::simple_rect(
                            Rect::new(
                                r.x + ul_inset,
                                r.bottom() - (ul_h * 2.0).min(r.h * 0.25),
                                (r.w - 2.0 * ul_inset).max(0.0),
                                ul_h,
                            ),
                            ul_color,
                            ul_h * 0.5,
                            None,
                        ));
                        if *active {
                            let dot_size = (r.h * 0.12).clamp(4.0, 6.0).min(r.w.max(0.0));
                            let dot_inset = dot_size * 0.8;
                            let dot_x = if direction == Direction::Rtl {
                                r.x + dot_inset
                            } else {
                                r.right() - dot_inset - dot_size
                            };
                            cmds.push(DrawCmd::simple_rect(
                                Rect::new(dot_x, r.y + dot_inset, dot_size, dot_size),
                                theme.accent,
                                dot_size * 0.5,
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
                }) * scale;
                if let Some(ic) = icon {
                    let icon_size = (font_size * 0.86)
                        .clamp(11.0 * scale, 18.0 * scale)
                        .min(r.h.max(0.0));
                    let pad = (icon_size * 0.5).min(r.w * 0.25);
                    let gap = (icon_size * 0.35).min(r.w * 0.15);
                    let icon_half = icon_size * 0.5;
                    let leading = pad + icon_size + gap;
                    let text_w = (r.w - leading - pad).max(0.0);
                    let (icon_cx, text_rect) = if direction == Direction::Rtl {
                        (
                            r.right() - pad - icon_half,
                            Rect::new(r.x + pad, r.y, text_w, r.h),
                        )
                    } else {
                        (
                            r.x + pad + icon_half,
                            Rect::new(r.x + leading, r.y, text_w, r.h),
                        )
                    };
                    cmds.push(DrawCmd::Icon {
                        icon: *ic,
                        cx: icon_cx,
                        cy: r.center().1,
                        size: icon_size,
                        color: ink,
                    });
                    cmds.push(DrawCmd::Text {
                        text: text.clone(),
                        rect: text_rect,
                        size: font_size,
                        color: ink,
                        align: Align::Start,
                        direction,
                        reveal_clusters: None,
                    });
                } else {
                    cmds.push(DrawCmd::Text {
                        text: text.clone(),
                        rect: r,
                        size: font_size,
                        color: ink,
                        align: Align::Center,
                        direction,
                        reveal_clusters: None,
                    });
                }
            }
            Widget::Slider {
                value,
                min,
                max,
                enabled,
            } => {
                let id = item.node.id.as_str();
                let hot =
                    state.hovered.as_deref() == Some(id) || state.focused.as_deref() == Some(id);
                let pressed = state.pressed.as_deref() == Some(id);
                let r = item.rect;
                let ratio = slider_ratio(*value, *min, *max);

                let track_h = (r.h * 0.22)
                    .clamp(4.0 * scale, 8.0 * scale)
                    .min(r.h.max(0.0));
                let thumb_size = (r.h * 0.56)
                    .clamp(12.0 * scale, 22.0 * scale)
                    .min(r.h.max(0.0))
                    .min(r.w.max(0.0));
                let pad = thumb_size * 0.5;
                let track_w = (r.w - thumb_size).max(0.0);
                let track_x = r.x + pad;
                let track_y = r.y + (r.h - track_h) * 0.5;
                let track_radius = track_h * 0.5;

                // Track background.
                cmds.push(DrawCmd::simple_rect(
                    Rect::new(track_x, track_y, track_w, track_h),
                    if *enabled {
                        theme.button
                    } else {
                        theme.button.with_alpha(130)
                    },
                    track_radius,
                    Some((theme.button_border, 1.0)),
                ));

                // Active fill portion (left-to-right in LTR, right-to-left in RTL).
                let fill_w = track_w * ratio;
                if fill_w > 0.0 {
                    let fill_x = if direction == Direction::Rtl {
                        track_x + track_w - fill_w
                    } else {
                        track_x
                    };
                    let fill_color = if *enabled {
                        theme.accent
                    } else {
                        theme.text_dim
                    };
                    cmds.push(DrawCmd::simple_rect(
                        Rect::new(fill_x, track_y, fill_w, track_h),
                        fill_color,
                        track_radius,
                        None,
                    ));
                }

                // Thumb knob.
                let thumb_cx = if direction == Direction::Rtl {
                    track_x + track_w * (1.0 - ratio)
                } else {
                    track_x + track_w * ratio
                };
                let thumb_rect = Rect::new(
                    thumb_cx - thumb_size * 0.5,
                    r.y + (r.h - thumb_size) * 0.5,
                    thumb_size,
                    thumb_size,
                );
                let thumb_fill = if !*enabled {
                    theme.text_dim
                } else if pressed {
                    theme.button_pressed
                } else if hot {
                    theme.accent
                } else {
                    theme.text
                };
                let thumb_border = if *enabled && (hot || pressed) {
                    Some((theme.accent, 1.75))
                } else {
                    Some((theme.border, 1.25))
                };
                cmds.push(DrawCmd::simple_rect(
                    thumb_rect,
                    thumb_fill,
                    thumb_size * 0.5,
                    thumb_border,
                ));
            }
            Widget::ProgressBar { progress, color } => {
                let r = item.rect;
                let ratio = clamp_unit(*progress);
                let radius = (r.h * 0.5).min(r.w * 0.5);
                cmds.push(DrawCmd::simple_rect(
                    r,
                    theme.button,
                    radius,
                    Some((theme.button_border, 1.0)),
                ));
                let fill_w = r.w * ratio;
                if fill_w > 0.0 {
                    let fill_x = if direction == Direction::Rtl {
                        r.right() - fill_w
                    } else {
                        r.x
                    };
                    cmds.push(DrawCmd::simple_rect(
                        Rect::new(fill_x, r.y, fill_w, r.h),
                        color.unwrap_or(theme.accent),
                        radius,
                        None,
                    ));
                }
            }
            Widget::Toggle {
                label,
                checked,
                enabled,
            } => {
                let id = item.node.id.as_str();
                let hot =
                    state.hovered.as_deref() == Some(id) || state.focused.as_deref() == Some(id);
                let pressed = state.pressed.as_deref() == Some(id);
                let r = item.rect;

                let track_h = (r.h * 0.6)
                    .clamp(16.0 * scale, 28.0 * scale)
                    .min(r.h.max(0.0));
                let track_w = (track_h * 1.85).min(r.w.max(0.0));
                let knob_pad = (track_h * 0.14).max(2.0).min(track_h * 0.4);
                let knob_size = (track_h - 2.0 * knob_pad).max(0.0);
                let track_y = r.y + (r.h - track_h) * 0.5;

                let (track_x, label_rect) = if label.is_empty() {
                    (r.x + (r.w - track_w) * 0.5, None)
                } else {
                    let gap = (track_h * 0.4).min(r.w * 0.15);
                    let label_w = (r.w - track_w - gap).max(0.0);
                    if direction == Direction::Rtl {
                        (r.x, Some(Rect::new(r.x + track_w + gap, r.y, label_w, r.h)))
                    } else {
                        (r.right() - track_w, Some(Rect::new(r.x, r.y, label_w, r.h)))
                    }
                };

                let track_fill = if !*enabled {
                    theme.button.with_alpha(130)
                } else if *checked {
                    theme.accent
                } else if pressed {
                    theme.button_pressed
                } else if hot {
                    theme.button_hot
                } else {
                    theme.button
                };
                let track_border = if *enabled && (hot || pressed || *checked) {
                    Some((theme.accent, 1.5))
                } else {
                    Some((theme.button_border, 1.0))
                };
                cmds.push(DrawCmd::simple_rect(
                    Rect::new(track_x, track_y, track_w, track_h),
                    track_fill,
                    track_h * 0.5,
                    track_border,
                ));

                let knob_at_right = if direction == Direction::Rtl {
                    !*checked
                } else {
                    *checked
                };
                let knob_x = if knob_at_right {
                    track_x + track_w - knob_pad - knob_size
                } else {
                    track_x + knob_pad
                };
                let knob_y = track_y + knob_pad;
                let knob_fill = if *enabled { theme.text } else { theme.text_dim };
                cmds.push(DrawCmd::simple_rect(
                    Rect::new(knob_x, knob_y, knob_size, knob_size),
                    knob_fill,
                    knob_size * 0.5,
                    None,
                ));

                if let Some(lr) = label_rect {
                    let font_size =
                        (r.h * 0.45).clamp(12.0 * scale, theme.button_text_size * scale);
                    cmds.push(DrawCmd::Text {
                        text: label.clone(),
                        rect: lr,
                        size: font_size,
                        color: if *enabled { theme.text } else { theme.text_dim },
                        align: Align::Start,
                        direction,
                        reveal_clusters: None,
                    });
                }
            }
            Widget::TextInput {
                value,
                placeholder,
                cursor: _,
                enabled,
            } => {
                let r = item.rect;
                let focused = state.focused.as_deref() == Some(item.node.id.as_str());
                let border_col = if focused { theme.accent } else { theme.border };
                cmds.push(DrawCmd::simple_rect(
                    r,
                    theme.panel,
                    6.0 * scale,
                    Some((border_col, theme.border_width * scale)),
                ));
                let pad = 10.0 * scale;
                let text_rect = Rect::new(r.x + pad, r.y, (r.w - pad * 2.0).max(1.0), r.h);
                let (shown, color) = if value.is_empty() {
                    (placeholder.as_str(), theme.text_dim)
                } else {
                    (
                        value.as_str(),
                        if *enabled { theme.text } else { theme.text_dim },
                    )
                };
                cmds.push(DrawCmd::Text {
                    text: shown.to_string(),
                    rect: text_rect,
                    size: theme.button_text_size * scale,
                    color,
                    align: Align::Start,
                    direction,
                    reveal_clusters: None,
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

    while clip_depths.pop().is_some() {
        cmds.push(DrawCmd::PopClip);
    }

    cmds
}

/// Topmost enabled interactive widget (button, slider, or toggle) at point,
/// respecting ancestor [`Widget::ScrollView`] clip rects.
pub fn hit_test(placed: &[Placed<'_>], px: f32, py: f32) -> Option<String> {
    placed
        .iter()
        .rev()
        .find(|item| {
            item.node.is_interactive()
                && item.rect.contains(px, py)
                && item.clip.is_none_or(|c| c.contains(px, py))
        })
        .map(|item| item.node.id.clone())
}

/// Enabled interactive widget ids in tree order (focus order).
pub fn focus_order(placed: &[Placed<'_>]) -> Vec<String> {
    placed
        .iter()
        .filter(|item| item.node.is_interactive())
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

    const AR_TITLE: &str =
        "\u{0645}\u{0642}\u{0647}\u{0649} \u{0622}\u{062E}\u{0631} \u{0627}\u{0644}\u{0644}\u{064A}\u{0644}";
    const AR_NEW_GAME: &str =
        "\u{0644}\u{0639}\u{0628}\u{0629} \u{062C}\u{062F}\u{064A}\u{062F}\u{0629}";
    const AR_CONTINUE: &str = "\u{0645}\u{062A}\u{0627}\u{0628}\u{0639}\u{0629}";
    const AR_QUIT: &str = "\u{062E}\u{0631}\u{0648}\u{062C}";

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
                        Node::label("title", AR_TITLE, 44.0, Align::Center),
                        Node::button("new", AR_NEW_GAME, true),
                        Node::button("continue", AR_CONTINUE, false),
                        Node::button("quit", AR_QUIT, true),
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

    #[test]
    fn label_reveal_clusters_preserved_without_preslicing() {
        let lbl = Node::label("ar", AR_TITLE, 24.0, Align::Start).with_reveal_chars(Some(4));
        let placed = resolve(&lbl, Rect::new(0.0, 0.0, 400.0, 60.0), Direction::Rtl);
        let cmds = draw_list(
            &placed,
            &Theme::default(),
            &UiState::default(),
            Direction::Rtl,
        );
        match &cmds[0] {
            DrawCmd::Text {
                text,
                reveal_clusters,
                ..
            } => {
                assert_eq!(text, AR_TITLE);
                assert_eq!(*reveal_clusters, Some(4));
            }
            other => panic!("expected Text cmd, got {other:?}"),
        }

        // Utility helper remains UTF-8 safe for non-GPU callers.
        assert_eq!(
            slice_reveal_chars(AR_TITLE, 4),
            "\u{0645}\u{0642}\u{0647}\u{0649}"
        );
        assert!(slice_reveal_chars(AR_TITLE, 0).is_empty());
        assert_eq!(slice_reveal_chars(AR_TITLE, 999), AR_TITLE);
    }

    #[test]
    fn safe_area_insets_shrink_and_clamp() {
        let view = Rect::new(0.0, 0.0, 1080.0, 2400.0);
        let insets = SafeAreaInsets::new(48.0, 12.0, 34.0, 16.0);
        let safe = view.inset_safe_area(insets);
        assert_eq!(safe, Rect::new(16.0, 48.0, 1052.0, 2318.0));

        let root = Node::container("root", Layout::Column, vec![]);
        let placed = resolve_with_safe_area(&root, view, insets, Direction::Ltr);
        assert_eq!(placed[0].rect, safe);

        // Negative / NaN / oversize insets clamp cleanly.
        let hostile = SafeAreaInsets::new(f32::NAN, -10.0, 5000.0, f32::INFINITY);
        let applied = hostile.apply(view);
        assert_eq!(applied, Rect::new(0.0, 0.0, 1080.0, 0.0));
    }

    #[test]
    fn custom_icon_variant_renders_in_icon_and_button() {
        let root = Node::container(
            "root",
            Layout::Row,
            vec![
                Node::icon("ic", Icon::Custom(42), 20.0, None),
                Node::button("btn", "Custom", true)
                    .with_icon(Icon::Custom(99))
                    .with_size(Size::Fixed(140.0)),
            ],
        );
        let placed = resolve(&root, Rect::new(0.0, 0.0, 200.0, 48.0), Direction::Ltr);
        let cmds = draw_list(
            &placed,
            &Theme::default(),
            &UiState::default(),
            Direction::Ltr,
        );
        let icons: Vec<Icon> = cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Icon { icon, .. } => Some(*icon),
                _ => None,
            })
            .collect();
        assert_eq!(icons, vec![Icon::Custom(42), Icon::Custom(99)]);
    }

    #[test]
    fn text_measurer_scale_factor_and_text_input() {
        struct FixedMeasurer;
        impl TextMeasurer for FixedMeasurer {
            fn measure_text(
                &self,
                _text: &str,
                _font_size: f32,
                _max_width: f32,
                _direction: Direction,
            ) -> (f32, f32) {
                (120.0, 96.0)
            }
        }

        let tree = Node::container(
            "root",
            Layout::Column,
            vec![
                Node::label("lbl", "wrapped", 20.0, Align::Start),
                Node::text_input("name", "", "Enter name", 0, true),
            ],
        );
        let placed = resolve_with_measurer(
            &tree,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            SafeAreaInsets::default(),
            Direction::Ltr,
            2.0,
            Some(&FixedMeasurer),
        );
        let lbl = placed.iter().find(|p| p.node.id == "lbl").unwrap();
        assert_eq!(lbl.rect.h, 192.0);

        let inp = placed.iter().find(|p| p.node.id == "name").unwrap();
        assert!(inp.node.is_interactive());

        let cmds = draw_list(
            &placed,
            &Theme::default(),
            &UiState::default(),
            Direction::Ltr,
        );
        assert!(cmds.iter().any(|c| matches!(
            c,
            DrawCmd::Text { text, .. } if text == "Enter name"
        )));
    }

    #[test]
    fn phase_d_draw_list_scaled_scales_text_clip_and_panel_consistently() {
        let root = Node::scroll_view(
            "backlog_scroll",
            Layout::Column,
            0.0,
            vec![Node::panel(
                "card",
                Layout::Column,
                vec![
                    Node::label("ar_line", AR_TITLE, 24.0, Align::Start).with_reveal_chars(Some(3))
                ],
            )
            .with_padding(12.0)
            .with_radius(10.0)],
        )
        .with_padding(16.0);

        let view_1x = Rect::new(0.0, 0.0, 640.0, 360.0);
        let view_2x = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let placed_1x = resolve_with_measurer(
            &root,
            view_1x,
            SafeAreaInsets::default(),
            Direction::Rtl,
            1.0,
            None,
        );
        let placed_2x = resolve_with_measurer(
            &root,
            view_2x,
            SafeAreaInsets::default(),
            Direction::Rtl,
            2.0,
            None,
        );

        let cmds_1x = draw_list_scaled(
            &placed_1x,
            &Theme::default(),
            &UiState::default(),
            Direction::Rtl,
            1.0,
        );
        let cmds_2x = draw_list_scaled(
            &placed_2x,
            &Theme::default(),
            &UiState::default(),
            Direction::Rtl,
            2.0,
        );
        assert_eq!(cmds_1x.len(), cmds_2x.len());

        // PushClip rect must scale 2x in both origin and extent.
        match (&cmds_1x[0], &cmds_2x[0]) {
            (DrawCmd::PushClip { rect: r1 }, DrawCmd::PushClip { rect: r2 }) => {
                assert!((r2.x - r1.x * 2.0).abs() < 0.01);
                assert!((r2.y - r1.y * 2.0).abs() < 0.01);
                assert!((r2.w - r1.w * 2.0).abs() < 0.01);
                assert!((r2.h - r1.h * 2.0).abs() < 0.01);
            }
            other => panic!("expected PushClip, got {other:?}"),
        }

        // Panel radius and border must scale 2x.
        match (&cmds_1x[1], &cmds_2x[1]) {
            (
                DrawCmd::Rect {
                    radius: rad1,
                    border_width: bw1,
                    ..
                },
                DrawCmd::Rect {
                    radius: rad2,
                    border_width: bw2,
                    ..
                },
            ) => {
                assert!((rad2 - rad1 * 2.0).abs() < 0.01);
                assert!((bw2 - bw1 * 2.0).abs() < 0.01);
            }
            other => panic!("expected Rect, got {other:?}"),
        }

        // Label font size must scale 2x while preserving full un-sliced Arabic text + reveal_clusters.
        match (&cmds_1x[2], &cmds_2x[2]) {
            (
                DrawCmd::Text {
                    text: t1,
                    size: s1,
                    reveal_clusters: rc1,
                    direction: d1,
                    ..
                },
                DrawCmd::Text {
                    text: t2,
                    size: s2,
                    reveal_clusters: rc2,
                    direction: d2,
                    ..
                },
            ) => {
                assert_eq!(t1, AR_TITLE);
                assert_eq!(t2, AR_TITLE);
                assert_eq!(*rc1, Some(3));
                assert_eq!(*rc2, Some(3));
                assert_eq!(*d1, Direction::Rtl);
                assert_eq!(*d2, Direction::Rtl);
                assert!((s2 - s1 * 2.0).abs() < 0.01);
            }
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn phase_d_rtl_mirrors_name_box_and_menu_row_without_affecting_ltr() {
        let name_row = Node::container(
            "name_row",
            Layout::Row,
            vec![
                Node::panel(
                    "name_box",
                    Layout::Column,
                    vec![Node::label("speaker", AR_TITLE, 20.0, Align::Start)],
                )
                .with_size(Size::Fixed(220.0)),
                Node::container("name_spacer", Layout::Row, vec![]).with_size(Size::Flex(1.0)),
            ],
        )
        .with_size(Size::Fixed(44.0));

        let view = Rect::new(0.0, 0.0, 1000.0, 44.0);
        let ltr = resolve(&name_row, view, Direction::Ltr);
        let rtl = resolve(&name_row, view, Direction::Rtl);

        let nb_ltr = ltr.iter().find(|p| p.node.id == "name_box").unwrap().rect;
        let nb_rtl = rtl.iter().find(|p| p.node.id == "name_box").unwrap().rect;

        assert!((nb_ltr.x - 0.0).abs() < 0.01, "LTR name box starts at left");
        assert!(
            (nb_rtl.right() - 1000.0).abs() < 0.01,
            "RTL name box mirrors to right edge, got {nb_rtl:?}"
        );
        assert!((nb_rtl.x - 780.0).abs() < 0.01);
    }
}
