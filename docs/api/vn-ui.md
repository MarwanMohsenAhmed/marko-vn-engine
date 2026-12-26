# `vn-ui` API Summary

- **Version:** `0.1.0`
- **Purpose:** Retained-tree UI for the Marko VN engine: direction-aware layout, theme tokens, plain-data draw list shells rasterise. No platform or rendering dependencies.
- **Workspace dependencies:** None (`std`-only leaf crate)
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-ui/src/lib.rs` | vn-ui — retained-tree UI with direction-aware layout and a plain-data draw list. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `enum` | `Direction` | `lib` | Layout/text direction. |
| `struct` | `Color` | `lib` | RGBA color, 8 bits per channel. |
| `struct` | `SafeAreaInsets` | `lib` | Screen safe-area insets in logical pixels (e.g. mobile notches, display cutouts, navigation bars, or TV overscan). |
| `struct` | `Rect` | `lib` | Axis-aligned rectangle in logical pixels (f32, origin top-left). |
| `enum` | `Align` | `lib` | Horizontal text alignment within a rect. |
| `enum` | `Layout` | `lib` | How a container arranges children. |
| `enum` | `Size` | `lib` | Size request along the container's main axis. |
| `enum` | `Icon` | `lib` | Built-in monoline vector UI icons (16x16 logical viewBox) plus custom shell icon IDs. Backends rasterise built-in variants analytically (e.g. SDF in WGSL) so they stay sharp at every DPI, and resolve [`Icon::Custom`] from game/shell icon atlases. |
| `enum` | `ButtonStyle` | `lib` | Visual treatment for [`Widget::Button`]. |
| `enum` | `Widget` | `lib` | What a node draws. Text is already-localized logical-order string; the shell shapes it. |
| `struct` | `Node` | `lib` | One retained UI node. |
| `struct` | `Placed` | `lib` | A node after layout: borrowed node plus its resolved rect and active ancestor clip. |
| `struct` | `Theme` | `lib` | Theme tokens. No hardcoded colors in screens; shells/games supply one theme value. |
| `struct` | `UiState` | `lib` | Interaction state the shell tracks per frame. |
| `enum` | `DrawCmd` | `lib` | One plain-data drawing command for a shell renderer (`vn-gpu` or custom). |

## Public Free Functions

- `pub fn slider_clamp(value: f32, min: f32, max: f32) -> f32` (`lib`) — Clamp a slider `value` into `min..=max`.
- `pub fn slider_ratio(value: f32, min: f32, max: f32) -> f32` (`lib`) — Normalized `0.0..=1.0` ratio for a slider `value` within `min..=max`.
- `pub fn slider_value_from_x(rect: Rect, px: f32, min: f32, max: f32, direction: Direction) -> f32` (`lib`) — Convert a horizontal pointer coordinate `px` inside a slider `rect` to a clamped value in `min..=max`, honoring `direction` (left-to-right in LTR, right-to-left in RTL).
- `pub fn slice_reveal_chars(text: &str, max_chars: usize) -> &str` (`lib`) — Return the prefix of `text` containing at most `max_chars` Unicode scalar values, never splitting a multi-byte UTF-8 sequence.
- `pub fn resolve<'a>(root: &'a Node, viewport: Rect, direction: Direction) -> Vec<Placed<'a>>` (`lib`) — Lay out `root` inside `viewport` honoring `direction`. Returns nodes in paint order (parents before children).
- `pub fn resolve_with_safe_area<'a>( root: &'a Node, viewport: Rect, safe_area: SafeAreaInsets, direction: Direction, ) -> Vec<Placed<'a>>` (`lib`) — Lay out `root` inside `viewport` shrunk by `safe_area`, honoring `direction`. Returns nodes in paint order (parents before children).
- `pub fn draw_list( placed: &[Placed<'_>], theme: &Theme, state: &UiState, direction: Direction, ) -> Vec<DrawCmd>` (`lib`) — Build the draw list for placed nodes in paint order.
- `pub fn hit_test(placed: &[Placed<'_>], px: f32, py: f32) -> Option<String>` (`lib`) — Topmost enabled interactive widget (button, slider, or toggle) at point, respecting ancestor [`Widget::ScrollView`] clip rects.
- `pub fn focus_order(placed: &[Placed<'_>]) -> Vec<String>` (`lib`) — Enabled interactive widget ids in tree order (focus order).
- `pub fn move_focus(order: &[String], current: Option<&str>, delta: i32) -> Option<String>` (`lib`) — Next focus id after `current` in `order`, wrapping. `delta` +1/-1.

## Type Methods

### `Color`

- `pub const fn rgb(r: u8, g: u8, b: u8) -> Self` — Opaque color from RGB.
- `pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self` — Color with explicit alpha.
- `pub const fn with_alpha(self, a: u8) -> Self` — Same color at a different alpha (0-255).

### `DrawCmd`

- `pub fn simple_rect(rect: Rect, fill: Color, radius: f32, border: Option<(Color, f32)>) -> Self` — Convenience constructor for a simple solid rounded rectangle with no shadow/rule.
- `pub fn gradient_rect( rect: Rect, fill_top: Color, fill_bot: Color, radius: f32, border: Option<(Color, f32)>, ) -> Self` — Convenience constructor for a vertical-gradient rounded rectangle.

### `Node`

- `pub fn container(id: &str, layout: Layout, children: Vec<Node>) -> Self` — Container node with defaults (column, flex 1).
- `pub fn panel(id: &str, layout: Layout, children: Vec<Node>) -> Self` — Panel node.
- `pub fn scroll_view(id: &str, layout: Layout, scroll_y: f32, children: Vec<Node>) -> Self` — Clipped scroll view node with initial vertical scroll offset.
- `pub fn rule(id: &str, thickness: f32, color: Option<Color>) -> Self` — Horizontal hairline divider rule node.
- `pub fn icon(id: &str, icon: Icon, size: f32, color: Option<Color>) -> Self` — Vector icon node.
- `pub fn label(id: &str, text: &str, size: f32, align: Align) -> Self` — Label node with fixed height.
- `pub fn button(id: &str, text: &str, enabled: bool) -> Self` — Button node with fixed height (`Solid` style by default).
- `pub fn slider(id: &str, value: f32, min: f32, max: f32, enabled: bool) -> Self` — Slider node with fixed height (`value` clamped to `min..=max`, `NaN` -> `min`).
- `pub fn progress_bar(id: &str, progress: f32) -> Self` — Progress bar node with fixed height (`progress` clamped to `0.0..=1.0`, `NaN` -> `0.0`).
- `pub fn toggle(id: &str, label: &str, checked: bool, enabled: bool) -> Self` — Toggle switch node with fixed height.
- `pub fn image(id: &str, asset: &str, cover: bool) -> Self` — Image node filling its rect.
- `pub fn with_size(mut self, size: Size) -> Self` — Builder: main-axis size.
- `pub fn with_padding(mut self, padding: f32) -> Self` — Builder: padding.
- `pub fn with_gap(mut self, gap: f32) -> Self` — Builder: child gap.
- `pub fn with_radius(mut self, radius: f32) -> Self` — Builder: panel corner radius.
- `pub fn with_color(mut self, color: Color) -> Self` — Builder: color override on supported widgets (label, icon, rule, panel, progress bar).
- `pub fn with_reveal_chars(mut self, reveal_chars: Option<usize>) -> Self` — Builder: limit visible characters on a [`Widget::Label`] (typewriter reveal).
- `pub fn with_scroll(mut self, scroll_x: f32, scroll_y: f32) -> Self` — Builder: horizontal and vertical scroll offsets on a [`Widget::ScrollView`].
- `pub fn with_scroll_x(mut self, scroll_x: f32) -> Self` — Builder: horizontal scroll offset on a [`Widget::ScrollView`].
- `pub fn with_scroll_y(mut self, scroll_y: f32) -> Self` — Builder: vertical scroll offset on a [`Widget::ScrollView`].
- `pub fn with_button_style(mut self, style: ButtonStyle) -> Self` — Builder: button visual style.
- `pub fn with_icon(mut self, icon: Icon) -> Self` — Builder: button leading icon.
- `pub fn with_text_size(mut self, size: f32) -> Self` — Builder: button label font size override.
- `pub fn with_active(mut self, active: bool) -> Self` — Builder: button active/toggled state.
- `pub fn is_enabled_button(&self) -> bool` — Whether this node is an enabled button.
- `pub fn is_interactive(&self) -> bool` — Whether this node can receive pointer hit tests and keyboard focus (enabled button, slider, or toggle).

### `Rect`

- `pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self` — Rectangle from edges.
- `pub fn right(&self) -> f32` — Right edge.
- `pub fn bottom(&self) -> f32` — Bottom edge.
- `pub fn center(&self) -> (f32, f32)` — Center point.
- `pub fn contains(&self, px: f32, py: f32) -> bool` — Whether point `(px, py)` is inside (inclusive top-left, exclusive bottom-right).
- `pub fn inset(&self, pad: f32) -> Rect` — Shrink by `pad` on every side (clamped at zero size).
- `pub fn inset_safe_area(&self, insets: SafeAreaInsets) -> Rect` — Shrink by asymmetric [`SafeAreaInsets`] (clamped at zero size).
- `pub fn intersect(&self, other: Rect) -> Rect` — Intersection of two rectangles (empty rect clamped inside `self` if disjoint).
- `pub fn fit_aspect(&self, aspect: f32) -> Rect` — Largest rect with `aspect` (w/h) fitting inside, centered. Used for background plates and sprites (letterbox, no stretch).
- `pub fn cover_aspect(&self, aspect: f32) -> Rect` — Smallest rect with `aspect` covering this one, centered (background fill, crops overflow).

### `SafeAreaInsets`

- `pub fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self` — Construct safe-area insets (non-finite or negative values clamp to `0.0`).
- `pub fn uniform(inset: f32) -> Self` — Uniform inset on all four sides (non-finite or negative values clamp to `0.0`).
- `pub fn apply(&self, rect: Rect) -> Rect` — Apply these insets to `rect`, shrinking it and clamping width/height at `0.0`.

### `Theme`

- `pub fn parchment() -> Self` — Warm cream-linen ledger preset: sepia ink, double-rule borders, soft elevation shadows, and terracotta wax-seal accents.
