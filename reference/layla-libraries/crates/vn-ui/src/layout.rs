//! Generic layout interpreter: Ren'Py-style transforms/styles resolved
//! to an original draw list shells render verbatim.
//!
//! This module replaces the synthetic navy chips shells used to draw
//! for [`crate::screen::Widget`]s: the game layer describes *what* a
//! screen looks like with [`Transform`] + [`Style`] (the same property
//! vocabulary the source game's `.rpy` screens use), this module
//! resolves that description against the logical stage into a
//! [`DrawList`] of fully-resolved [`DrawItem`]s plus separate
//! [`HitArea`]s, and [`DrawList::encode`] serialises it into one
//! extra `\x1f` frame field (field 12, appended after `cg`) that
//! older shells ignore. Shells only rasterise: image, nine-slice
//! frame, filled rect, text. No game names or logic live here.
//!
//! # Coordinate system
//!
//! The logical stage is [`STAGE_W`]x[`STAGE_H`] (1080x600, the source
//! game's resolution), origin top-left, y down. All resolved geometry
//! is in logical pixels as `f32`; shells letterbox it onto the device
//! with [`Viewport::fit`] and map taps back with
//! [`Viewport::unmap_point`]. Containers are [`RectF`]s in the same
//! space, so a transform resolves identically inside the stage, a
//! frame, or a vbox cell.
//!
//! # Ren'Py semantics reproduced
//!
//! * Position/size values are [`Len`]: `Len::Frac(f)` is a fraction of
//!   the container (Ren'Py float: `xpos 0.5`, `xpos 1.0` = right edge),
//!   `Len::Px(p)` is logical pixels (Ren'Py int: `xpos 1` = 1px, not
//!   the right edge). The distinction is load-bearing and preserved.
//! * `anchor` is a fraction of the *child's own* size (or px), so
//!   `pos (693, 277)` + `anchor (.5, .5)` centres a room object on
//!   that point.
//! * `align (x, y)` sets pos *and* anchor on both axes;
//!   `xalign`/`yalign` do one axis. Builder calls apply in call
//!   order, like Ren'Py property order: a later `xpos` overrides the
//!   pos half of an earlier `xalign` and leaves its anchor.
//! * `offset`/`xoffset`/`yoffset` are px added after anchoring
//!   (namebox: `offset (-320, -125)`, `xanchor 0`).
//! * `size`/`xysize`/`xsize`/`ysize`: an unset axis falls back to the
//!   intrinsic (measured content / image) size, aspect-preserved when
//!   only one axis is set and an intrinsic size is known; with no
//!   intrinsic size it fills the container on that axis (a textbox
//!   with only `ysize 125` is full width). Containers therefore pass
//!   their measured content size as `intrinsic`.
//! * `zoom`/`xzoom`/`yzoom` multiply the resolved size; negative
//!   zoom flips (kept as flip flags, rect stays positive).
//! * `fit`: [`Fit::Contain`]/[`Fit::Cover`]/[`Fit::Fill`] fit the
//!   intrinsic aspect into the explicit size box (or the container).
//! * `crop` is a source-image sub-rectangle, each component px or a
//!   fraction of the source dimension; resolved against `intrinsic`.
//! * `alpha` clamps to 0..=1; `rotate` is degrees clockwise on
//!   screen (y down) about the rect centre; `flip` mirrors x
//!   (`flip_y` mirrors y).
//!
//! Text measurement is a shell concern (real font metrics live
//! there): implement [`TextMeasurer`], or use [`EstimateMeasurer`]
//! for layout estimates and wrapping fallback.

/// Logical stage width (source game resolution).
pub const STAGE_W: f32 = 1080.0;
/// Logical stage height (source game resolution).
pub const STAGE_H: f32 = 600.0;

/// The full logical stage as a container rect.
pub fn stage_rect() -> RectF {
    RectF::new(0.0, 0.0, STAGE_W, STAGE_H)
}

/// A length/position component: pixels, or a fraction of a reference
/// dimension (container for pos/size, child for anchor, source image
/// for crop). Mirrors Ren'Py's int-vs-float distinction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Len {
    Px(f32),
    Frac(f32),
}

impl Len {
    /// Ren'Py int: logical pixels.
    pub fn px(v: i32) -> Self {
        Len::Px(v as f32)
    }
    /// Computed pixel value (already-resolved geometry).
    pub fn abs(v: f32) -> Self {
        Len::Px(v)
    }
    /// Ren'Py float: fraction of the reference dimension.
    pub fn frac(v: f32) -> Self {
        Len::Frac(v)
    }
    /// Resolve against a reference dimension.
    pub fn resolve(self, reference: f32) -> f32 {
        match self {
            Len::Px(p) => p,
            Len::Frac(f) => f * reference,
        }
    }
    pub fn is_frac(self) -> bool {
        matches!(self, Len::Frac(_))
    }
}

impl From<i32> for Len {
    fn from(v: i32) -> Self {
        Len::px(v)
    }
}
impl From<f32> for Len {
    /// A bare `f32` is a Ren'Py float: a fraction.
    fn from(v: f32) -> Self {
        Len::frac(v)
    }
}

/// Width/height pair in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SizeF {
    pub w: f32,
    pub h: f32,
}

impl SizeF {
    pub fn new(w: f32, h: f32) -> Self {
        SizeF { w, h }
    }
}

/// Axis-aligned rectangle in logical pixels (origin top-left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        RectF { x, y, w, h }
    }
    pub fn from_size(s: SizeF) -> Self {
        RectF::new(0.0, 0.0, s.w, s.h)
    }
    pub fn size(&self) -> SizeF {
        SizeF::new(self.w, self.h)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    /// Shrink by padding on each side (never below zero size).
    pub fn inset(&self, p: Padding) -> RectF {
        RectF::new(
            self.x + p.left,
            self.y + p.top,
            (self.w - p.left - p.right).max(0.0),
            (self.h - p.top - p.bottom).max(0.0),
        )
    }
    pub fn translated(&self, dx: f32, dy: f32) -> RectF {
        RectF::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// Permille-of-stage `(x, y, w, h)`, the legacy
    /// [`crate::screen::Rect`] space, for coordinator bridging.
    pub fn to_permille(&self) -> (i32, i32, i32, i32) {
        (
            (self.x / STAGE_W * 1000.0).round() as i32,
            (self.y / STAGE_H * 1000.0).round() as i32,
            (self.w / STAGE_W * 1000.0).round() as i32,
            (self.h / STAGE_H * 1000.0).round() as i32,
        )
    }
    pub fn from_permille(x: i32, y: i32, w: i32, h: i32) -> RectF {
        RectF::new(
            x as f32 / 1000.0 * STAGE_W,
            y as f32 / 1000.0 * STAGE_H,
            w as f32 / 1000.0 * STAGE_W,
            h as f32 / 1000.0 * STAGE_H,
        )
    }
}

/// Per-side spacing in logical pixels (style padding, box padding).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Padding {
    pub fn all(v: f32) -> Self {
        Padding { left: v, top: v, right: v, bottom: v }
    }
    /// Ren'Py `xpadding`/`ypadding` shape.
    pub fn hv(x: f32, y: f32) -> Self {
        Padding { left: x, top: y, right: x, bottom: y }
    }
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Padding { left, top, right, bottom }
    }
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// How an intrinsic aspect ratio fits a target box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// No aspect fitting: explicit size, else intrinsic, else fill.
    #[default]
    None,
    /// Scale to fit entirely inside the box (letterbox).
    Contain,
    /// Scale to cover the box (overflow cropped by the shell clip).
    Cover,
    /// Stretch to the box, ignoring aspect.
    Fill,
}

/// Source-image crop rectangle; components resolve against the
/// source (intrinsic) size, px or fraction per component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub x: Len,
    pub y: Len,
    pub w: Len,
    pub h: Len,
}

impl Crop {
    pub fn px(x: i32, y: i32, w: i32, h: i32) -> Self {
        Crop { x: Len::px(x), y: Len::px(y), w: Len::px(w), h: Len::px(h) }
    }
    pub fn frac(x: f32, y: f32, w: f32, h: f32) -> Self {
        Crop { x: Len::frac(x), y: Len::frac(y), w: Len::frac(w), h: Len::frac(h) }
    }
    /// Resolve to source pixels. Fraction components need the source
    /// size; without it they resolve against 0 (documented: callers
    /// cropping by fraction must pass `intrinsic`).
    pub fn resolve(&self, source: Option<SizeF>) -> RectF {
        let (sw, sh) = source.map(|s| (s.w, s.h)).unwrap_or((0.0, 0.0));
        RectF::new(
            self.x.resolve(sw),
            self.y.resolve(sh),
            self.w.resolve(sw),
            self.h.resolve(sh),
        )
    }
}

/// Ren'Py transform properties, unresolved. Build with the chained
/// setters (call order = Ren'Py property order), then
/// [`Transform::resolve`] against a container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub xpos: Option<Len>,
    pub ypos: Option<Len>,
    pub xanchor: Option<Len>,
    pub yanchor: Option<Len>,
    pub xoffset: f32,
    pub yoffset: f32,
    pub xsize: Option<Len>,
    pub ysize: Option<Len>,
    pub xzoom: f32,
    pub yzoom: f32,
    pub fit: Fit,
    pub crop: Option<Crop>,
    pub alpha: f32,
    /// Degrees clockwise on screen, about the rect centre.
    pub rotate: f32,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            xpos: None,
            ypos: None,
            xanchor: None,
            yanchor: None,
            xoffset: 0.0,
            yoffset: 0.0,
            xsize: None,
            ysize: None,
            xzoom: 1.0,
            yzoom: 1.0,
            fit: Fit::None,
            crop: None,
            alpha: 1.0,
            rotate: 0.0,
            flip_x: false,
            flip_y: false,
        }
    }
}

/// A transform resolved against a container: final geometry plus the
/// paint-time properties shells apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub rect: RectF,
    pub alpha: f32,
    pub rotate: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    /// Source-pixel crop, when the transform had one.
    pub crop: Option<RectF>,
}

impl Transform {
    pub fn new() -> Self {
        Transform::default()
    }
    /// `pos (x, y)`: each component px (`i32`) or fraction (`f32`).
    pub fn pos(mut self, x: impl Into<Len>, y: impl Into<Len>) -> Self {
        self.xpos = Some(x.into());
        self.ypos = Some(y.into());
        self
    }
    pub fn xpos(mut self, v: impl Into<Len>) -> Self {
        self.xpos = Some(v.into());
        self
    }
    pub fn ypos(mut self, v: impl Into<Len>) -> Self {
        self.ypos = Some(v.into());
        self
    }
    /// `anchor (x, y)`: fraction of the child's own size (or px).
    pub fn anchor(mut self, x: impl Into<Len>, y: impl Into<Len>) -> Self {
        self.xanchor = Some(x.into());
        self.yanchor = Some(y.into());
        self
    }
    pub fn xanchor(mut self, v: impl Into<Len>) -> Self {
        self.xanchor = Some(v.into());
        self
    }
    pub fn yanchor(mut self, v: impl Into<Len>) -> Self {
        self.yanchor = Some(v.into());
        self
    }
    /// `align (x, y)`: sets pos and anchor on both axes.
    pub fn align(mut self, x: f32, y: f32) -> Self {
        self = self.xalign(x);
        self.yalign(y)
    }
    pub fn xalign(mut self, v: f32) -> Self {
        self.xpos = Some(Len::frac(v));
        self.xanchor = Some(Len::frac(v));
        self
    }
    pub fn yalign(mut self, v: f32) -> Self {
        self.ypos = Some(Len::frac(v));
        self.yanchor = Some(Len::frac(v));
        self
    }
    /// `xcenter`: pos at `v`, anchor 0.5.
    pub fn xcenter(mut self, v: impl Into<Len>) -> Self {
        self.xpos = Some(v.into());
        self.xanchor = Some(Len::frac(0.5));
        self
    }
    pub fn ycenter(mut self, v: impl Into<Len>) -> Self {
        self.ypos = Some(v.into());
        self.yanchor = Some(Len::frac(0.5));
        self
    }
    /// `offset (x, y)` px, added after anchoring.
    pub fn offset(mut self, x: i32, y: i32) -> Self {
        self.xoffset = x as f32;
        self.yoffset = y as f32;
        self
    }
    pub fn xoffset(mut self, v: i32) -> Self {
        self.xoffset = v as f32;
        self
    }
    pub fn yoffset(mut self, v: i32) -> Self {
        self.yoffset = v as f32;
        self
    }
    /// `xysize (w, h)`: px (`i32`) or fraction of container (`f32`).
    pub fn xysize(mut self, w: impl Into<Len>, h: impl Into<Len>) -> Self {
        self.xsize = Some(w.into());
        self.ysize = Some(h.into());
        self
    }
    pub fn xsize(mut self, v: impl Into<Len>) -> Self {
        self.xsize = Some(v.into());
        self
    }
    pub fn ysize(mut self, v: impl Into<Len>) -> Self {
        self.ysize = Some(v.into());
        self
    }
    pub fn zoom(mut self, v: f32) -> Self {
        self.xzoom = v;
        self.yzoom = v;
        self
    }
    pub fn xzoom(mut self, v: f32) -> Self {
        self.xzoom = v;
        self
    }
    pub fn yzoom(mut self, v: f32) -> Self {
        self.yzoom = v;
        self
    }
    pub fn fit(mut self, v: Fit) -> Self {
        self.fit = v;
        self
    }
    pub fn crop(mut self, v: Crop) -> Self {
        self.crop = Some(v);
        self
    }
    pub fn alpha(mut self, v: f32) -> Self {
        self.alpha = v;
        self
    }
    pub fn rotate(mut self, degrees: f32) -> Self {
        self.rotate = degrees;
        self
    }
    /// Ren'Py `flip`: horizontal mirror.
    pub fn flip(mut self, v: bool) -> Self {
        self.flip_x = v;
        self
    }
    pub fn flip_y(mut self, v: bool) -> Self {
        self.flip_y = v;
        self
    }

    /// Resolve against `container`. `intrinsic` is the natural size
    /// (image pixels, measured text/content); `None` for containers
    /// whose size comes from `xsize`/`ysize`/fill.
    pub fn resolve(&self, container: RectF, intrinsic: Option<SizeF>) -> Resolved {
        let size = self.resolve_size(container, intrinsic);
        // Default pos/anchor are 0 (top-left), as in Ren'Py.
        let px = container.x + self.xpos.map(|l| l.resolve(container.w)).unwrap_or(0.0);
        let py = container.y + self.ypos.map(|l| l.resolve(container.h)).unwrap_or(0.0);
        let ax = self.xanchor.map(|l| l.resolve(size.w)).unwrap_or(0.0);
        let ay = self.yanchor.map(|l| l.resolve(size.h)).unwrap_or(0.0);
        Resolved {
            rect: RectF::new(px - ax + self.xoffset, py - ay + self.yoffset, size.w, size.h),
            alpha: self.alpha.clamp(0.0, 1.0),
            rotate: self.rotate,
            flip_x: self.flip_x ^ (self.xzoom < 0.0),
            flip_y: self.flip_y ^ (self.yzoom < 0.0),
            crop: self.crop.map(|c| c.resolve(intrinsic)),
        }
    }

    fn resolve_size(&self, container: RectF, intrinsic: Option<SizeF>) -> SizeF {
        let explicit_w = self.xsize.map(|l| l.resolve(container.w));
        let explicit_h = self.ysize.map(|l| l.resolve(container.h));
        let mut size = match (self.fit, intrinsic) {
            (Fit::Fill, _) => SizeF::new(
                explicit_w.unwrap_or(container.w),
                explicit_h.unwrap_or(container.h),
            ),
            (Fit::Contain, Some(i)) | (Fit::Cover, Some(i)) if i.w > 0.0 && i.h > 0.0 => {
                let box_w = explicit_w.unwrap_or(container.w);
                let box_h = explicit_h.unwrap_or(container.h);
                let s = if self.fit == Fit::Contain {
                    (box_w / i.w).min(box_h / i.h)
                } else {
                    (box_w / i.w).max(box_h / i.h)
                };
                SizeF::new(i.w * s, i.h * s)
            }
            _ => {
                // Fit::None, or contain/cover with no intrinsic size.
                let (w, h) = match (explicit_w, explicit_h, intrinsic) {
                    (Some(w), Some(h), _) => (w, h),
                    // One axis set, natural size known: keep aspect.
                    (Some(w), None, Some(i)) if i.w > 0.0 => (w, i.h * w / i.w),
                    (None, Some(h), Some(i)) if i.h > 0.0 => (i.w * h / i.h, h),
                    (Some(w), None, None) => (w, container.h),
                    (None, Some(h), None) => (container.w, h),
                    (None, None, Some(i)) => (i.w, i.h),
                    (None, None, None) => (container.w, container.h),
                    (Some(w), None, Some(_)) => (w, container.h),
                    (None, Some(h), Some(_)) => (container.w, h),
                };
                SizeF::new(w, h)
            }
        };
        size.w = (size.w * self.xzoom).abs();
        size.h = (size.h * self.yzoom).abs();
        size
    }
}

// ---- Colour / style ----

/// RGBA colour, 8 bits per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255, a: 255 };
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0, a: 255 };
    pub const TRANSPARENT: Color = Color { r: 0, g: 0, b: 0, a: 0 };

    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b, a: 255 }
    }
    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }
    /// Parse Ren'Py colour strings: `#rgb`, `#rgba`, `#rrggbb`,
    /// `#rrggbbaa` (leading `#` optional). `None` on anything else.
    pub fn parse(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        let nib = |c: u8| -> Option<u8> {
            match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                b'A'..=b'F' => Some(c - b'A' + 10),
                _ => None,
            }
        };
        let b = hex.as_bytes();
        let pair = |i: usize| -> Option<u8> { Some(nib(b[i])? * 16 + nib(b[i + 1])?) };
        match b.len() {
            3 => Some(Color::rgb(nib(b[0])? * 17, nib(b[1])? * 17, nib(b[2])? * 17)),
            4 => Some(Color::rgba(
                nib(b[0])? * 17,
                nib(b[1])? * 17,
                nib(b[2])? * 17,
                nib(b[3])? * 17,
            )),
            6 => Some(Color::rgb(pair(0)?, pair(2)?, pair(4)?)),
            8 => Some(Color::rgba(pair(0)?, pair(2)?, pair(4)?, pair(6)?)),
            _ => None,
        }
    }
    /// `#rrggbbaa`, the wire form.
    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
    }
    /// Multiply alpha by a 0..=1 factor (transform alpha).
    pub fn with_alpha_factor(&self, f: f32) -> Color {
        Color { a: (self.a as f32 * f.clamp(0.0, 1.0)).round() as u8, ..*self }
    }
}

/// Text alignment inside its rect (Ren'Py `text_align` 0 / 0.5 / 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

impl TextAlign {
    pub fn from_frac(v: f32) -> Self {
        if v <= 0.25 {
            TextAlign::Left
        } else if v >= 0.75 {
            TextAlign::Right
        } else {
            TextAlign::Center
        }
    }
    pub fn frac(&self) -> f32 {
        match self {
            TextAlign::Left | TextAlign::Justify => 0.0,
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.0,
        }
    }
    fn code(&self) -> char {
        match self {
            TextAlign::Left => 'l',
            TextAlign::Center => 'c',
            TextAlign::Right => 'r',
            TextAlign::Justify => 'j',
        }
    }
    fn from_code(c: &str) -> Option<Self> {
        match c {
            "l" => Some(TextAlign::Left),
            "c" => Some(TextAlign::Center),
            "r" => Some(TextAlign::Right),
            "j" => Some(TextAlign::Justify),
            _ => None,
        }
    }
}

/// One text outline (Ren'Py `outlines [(size, colour, xoff, yoff)]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: f32,
    pub color: Color,
    pub dx: f32,
    pub dy: f32,
}

impl Outline {
    pub fn new(width: f32, color: Color) -> Self {
        Outline { width, color, dx: 0.0, dy: 0.0 }
    }
    pub fn offset(width: f32, color: Color, dx: f32, dy: f32) -> Self {
        Outline { width, color, dx, dy }
    }
}

/// Nine-slice frame borders in source pixels (Ren'Py `Frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Borders {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Borders {
    pub fn all(v: f32) -> Self {
        Borders { left: v, top: v, right: v, bottom: v }
    }
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Borders { left, top, right, bottom }
    }
}

/// A nine-slice image: corners unscaled, edges/centre stretched
/// (or tiled when `tile`), borders in source pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame9 {
    pub image: String,
    pub borders: Borders,
    pub tile: bool,
}

impl Frame9 {
    pub fn new(image: impl Into<String>, borders: Borders) -> Self {
        Frame9 { image: image.into(), borders, tile: false }
    }
    pub fn tiled(mut self, tile: bool) -> Self {
        self.tile = tile;
        self
    }
}

/// Widget background paint.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Background {
    #[default]
    None,
    Color(Color),
    /// Stretched to the rect.
    Image(String),
    Frame9(Frame9),
}

/// Interaction state a style resolves for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Normal,
    Hover,
    Selected,
    Disabled,
}

/// Resolved text paint carried by [`DrawItem::Text`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextPaint {
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
    pub outlines: Vec<Outline>,
    pub text_align: TextAlign,
    /// Line height as a multiple of font size.
    pub line_spacing: f32,
}

impl Default for TextPaint {
    fn default() -> Self {
        TextPaint {
            font_family: String::new(),
            font_size: 24.0,
            bold: false,
            italic: false,
            color: Color::WHITE,
            outlines: Vec::new(),
            text_align: TextAlign::Left,
            line_spacing: 1.25,
        }
    }
}

/// Ren'Py style properties for one widget kind. State variants fall
/// back towards `Normal` (`hover` -> normal, `selected` -> hover ->
/// normal, `disabled` -> normal) when unset.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
    pub hover_color: Option<Color>,
    pub selected_color: Option<Color>,
    pub disabled_color: Option<Color>,
    pub outlines: Vec<Outline>,
    pub text_align: TextAlign,
    pub line_spacing: f32,
    pub background: Background,
    pub hover_background: Option<Background>,
    pub selected_background: Option<Background>,
    pub disabled_background: Option<Background>,
    pub padding: Padding,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            font_family: String::new(),
            font_size: 24.0,
            bold: false,
            italic: false,
            color: Color::WHITE,
            hover_color: None,
            selected_color: None,
            disabled_color: None,
            outlines: Vec::new(),
            text_align: TextAlign::Left,
            line_spacing: 1.25,
            background: Background::None,
            hover_background: None,
            selected_background: None,
            disabled_background: None,
            padding: Padding::default(),
        }
    }
}

impl Style {
    pub fn new() -> Self {
        Style::default()
    }
    pub fn color_for(&self, state: State) -> Color {
        match state {
            State::Normal => self.color,
            State::Hover => self.hover_color.unwrap_or(self.color),
            State::Selected => self
                .selected_color
                .or(self.hover_color)
                .unwrap_or(self.color),
            State::Disabled => self.disabled_color.unwrap_or(self.color),
        }
    }
    pub fn background_for(&self, state: State) -> &Background {
        match state {
            State::Normal => &self.background,
            State::Hover => self.hover_background.as_ref().unwrap_or(&self.background),
            State::Selected => self
                .selected_background
                .as_ref()
                .or(self.hover_background.as_ref())
                .unwrap_or(&self.background),
            State::Disabled => self
                .disabled_background
                .as_ref()
                .unwrap_or(&self.background),
        }
    }
    /// Text paint for `state`.
    pub fn text_paint(&self, state: State) -> TextPaint {
        TextPaint {
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            bold: self.bold,
            italic: self.italic,
            color: self.color_for(state),
            outlines: self.outlines.clone(),
            text_align: self.text_align,
            line_spacing: self.line_spacing,
        }
    }
    /// Background as a draw item at `rect` (`None` when transparent).
    pub fn background_item(&self, rect: RectF, state: State, alpha: f32) -> Option<DrawItem> {
        match self.background_for(state) {
            Background::None => None,
            Background::Color(c) => Some(DrawItem::Rect {
                rect,
                color: *c,
                radius: 0.0,
                alpha,
                rotate: 0.0,
            }),
            Background::Image(image) => Some(DrawItem::Image {
                rect,
                image: image.clone(),
                crop: None,
                alpha,
                rotate: 0.0,
                flip_x: false,
                flip_y: false,
            }),
            Background::Frame9(frame) => Some(DrawItem::Frame9 {
                rect,
                frame: frame.clone(),
                alpha,
                rotate: 0.0,
            }),
        }
    }
}

// ---- Draw list ----

/// One resolved paint operation, in logical stage pixels. List order
/// is paint order (later = on top). `rotate` is degrees clockwise
/// about the rect centre; `alpha` multiplies the paint's own alpha.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    Image {
        rect: RectF,
        image: String,
        /// Source-pixel sub-rectangle, `None` = whole image.
        crop: Option<RectF>,
        alpha: f32,
        rotate: f32,
        flip_x: bool,
        flip_y: bool,
    },
    Frame9 {
        rect: RectF,
        frame: Frame9,
        alpha: f32,
        rotate: f32,
    },
    Rect {
        rect: RectF,
        color: Color,
        /// Corner radius px, 0 = square.
        radius: f32,
        alpha: f32,
        rotate: f32,
    },
    Text {
        rect: RectF,
        text: String,
        paint: TextPaint,
        alpha: f32,
        rotate: f32,
    },
}

impl DrawItem {
    pub fn rect(&self) -> RectF {
        match self {
            DrawItem::Image { rect, .. }
            | DrawItem::Frame9 { rect, .. }
            | DrawItem::Rect { rect, .. }
            | DrawItem::Text { rect, .. } => *rect,
        }
    }
    /// Image item from a resolved transform.
    pub fn image(resolved: Resolved, image: impl Into<String>) -> Self {
        DrawItem::Image {
            rect: resolved.rect,
            image: image.into(),
            crop: resolved.crop,
            alpha: resolved.alpha,
            rotate: resolved.rotate,
            flip_x: resolved.flip_x,
            flip_y: resolved.flip_y,
        }
    }
}

/// A tappable region, deliberately separate from draw items: a
/// hotspot may paint nothing (room object over the background) and a
/// painted button's hit rect may differ from its art. `action` is an
/// opaque coordinator token (widget index/id) echoed back on tap.
#[derive(Clone, Debug, PartialEq)]
pub struct HitArea {
    pub id: String,
    pub rect: RectF,
    pub action: String,
    pub tooltip: String,
    pub enabled: bool,
    /// Degrees clockwise about the centre, matching the paint.
    pub rotate: f32,
    /// Optional alpha-mask asset (Ren'Py focus_mask): shells only
    /// accept the tap when the mask pixel under it is opaque, so
    /// big transparent bounding boxes (room objects) do not steal
    /// taps from objects drawn underneath. Empty = plain rect.
    pub mask: String,
    /// Disabled-but-blocking: tap consumed, no fall-through
    /// (disabled map icons / busy summons must not close the
    /// screen behind them). Decor stays non-blocking.
    pub blocking: bool,
}

impl HitArea {
    pub fn new(id: impl Into<String>, rect: RectF, action: impl Into<String>) -> Self {
        HitArea {
            id: id.into(),
            rect,
            action: action.into(),
            tooltip: String::new(),
            enabled: true,
            rotate: 0.0,
            mask: String::new(),
            blocking: false,
        }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        if self.rotate == 0.0 {
            return self.rect.contains(px, py);
        }
        // Inverse-rotate the point about the centre, then AABB test.
        let (cx, cy) = self.rect.center();
        let rad = (-self.rotate).to_radians();
        let (dx, dy) = (px - cx, py - cy);
        let (sin, cos) = rad.sin_cos();
        self.rect.contains(cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    }
}

/// A full frame's resolved paint + hit regions for the stage.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawList {
    pub stage: SizeF,
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitArea>,
}

impl Default for DrawList {
    fn default() -> Self {
        DrawList::new()
    }
}

impl DrawList {
    pub fn new() -> Self {
        DrawList { stage: SizeF::new(STAGE_W, STAGE_H), items: Vec::new(), hits: Vec::new() }
    }
    pub fn push(&mut self, item: DrawItem) -> &mut Self {
        self.items.push(item);
        self
    }
    pub fn image(&mut self, resolved: Resolved, image: impl Into<String>) -> &mut Self {
        self.push(DrawItem::image(resolved, image))
    }
    pub fn frame9(&mut self, rect: RectF, frame: Frame9, alpha: f32) -> &mut Self {
        self.push(DrawItem::Frame9 { rect, frame, alpha, rotate: 0.0 })
    }
    pub fn rect(&mut self, rect: RectF, color: Color, alpha: f32) -> &mut Self {
        self.push(DrawItem::Rect { rect, color, radius: 0.0, alpha, rotate: 0.0 })
    }
    pub fn text(
        &mut self,
        rect: RectF,
        text: impl Into<String>,
        paint: TextPaint,
        alpha: f32,
    ) -> &mut Self {
        self.push(DrawItem::Text { rect, text: text.into(), paint, alpha, rotate: 0.0 })
    }
    pub fn hit(&mut self, hit: HitArea) -> &mut Self {
        self.hits.push(hit);
        self
    }
    /// Styled button: background for `state`, label centred in the
    /// padded rect, and a hit area over the full rect. The one-call
    /// replacement for the old synthetic chip.
    pub fn button(
        &mut self,
        rect: RectF,
        style: &Style,
        state: State,
        label: &str,
        id: &str,
        action: &str,
    ) -> &mut Self {
        if let Some(bg) = style.background_item(rect, state, 1.0) {
            self.push(bg);
        }
        if !label.is_empty() {
            let mut paint = style.text_paint(state);
            paint.text_align = TextAlign::Center;
            self.text(rect.inset(style.padding), label, paint, 1.0);
        }
        let mut hit = HitArea::new(id, rect, action);
        hit.enabled = state != State::Disabled;
        self.hit(hit)
    }
    /// Topmost enabled hit area at a logical point, if any.
    pub fn hit_test(&self, px: f32, py: f32) -> Option<&HitArea> {
        self.hits.iter().rev().find(|h| h.enabled && h.contains(px, py))
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.hits.is_empty()
    }
}

// ---- Box / fixed containers ----

/// Cross-axis alignment of box children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrossAlign {
    #[default]
    Start,
    Center,
    End,
    /// Stretch to the inner cross size.
    Stretch,
}

/// Main-axis distribution of leftover space in a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainAlign {
    #[default]
    Start,
    Center,
    End,
    /// Leftover split evenly between children (spacing is a floor).
    SpaceBetween,
}

/// `hbox`/`vbox` parameters: Ren'Py `spacing`, `padding` (via
/// [`Padding`]), cross `align`, main distribution.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxLayout {
    pub spacing: f32,
    pub padding: Padding,
    pub cross_align: CrossAlign,
    pub main_align: MainAlign,
}

impl BoxLayout {
    pub fn new() -> Self {
        BoxLayout::default()
    }
    pub fn spacing(mut self, v: f32) -> Self {
        self.spacing = v;
        self
    }
    pub fn padding(mut self, v: Padding) -> Self {
        self.padding = v;
        self
    }
    pub fn cross_align(mut self, v: CrossAlign) -> Self {
        self.cross_align = v;
        self
    }
    pub fn main_align(mut self, v: MainAlign) -> Self {
        self.main_align = v;
        self
    }

    /// Content size of an hbox of `children` (for use as a parent
    /// transform's intrinsic size).
    pub fn hbox_size(&self, children: &[SizeF]) -> SizeF {
        let w: f32 = children.iter().map(|c| c.w).sum::<f32>()
            + self.spacing * children.len().saturating_sub(1) as f32
            + self.padding.horizontal();
        let h = children.iter().map(|c| c.h).fold(0.0f32, f32::max) + self.padding.vertical();
        SizeF::new(w, h)
    }
    pub fn vbox_size(&self, children: &[SizeF]) -> SizeF {
        let h: f32 = children.iter().map(|c| c.h).sum::<f32>()
            + self.spacing * children.len().saturating_sub(1) as f32
            + self.padding.vertical();
        let w = children.iter().map(|c| c.w).fold(0.0f32, f32::max) + self.padding.horizontal();
        SizeF::new(w, h)
    }

    /// Lay children left-to-right inside `container`.
    pub fn hbox(&self, container: RectF, children: &[SizeF]) -> Vec<RectF> {
        let inner = container.inset(self.padding);
        let total: f32 = children.iter().map(|c| c.w).sum::<f32>()
            + self.spacing * children.len().saturating_sub(1) as f32;
        let leftover = (inner.w - total).max(0.0);
        let (mut x, gap) = match self.main_align {
            MainAlign::Start => (inner.x, self.spacing),
            MainAlign::Center => (inner.x + leftover / 2.0, self.spacing),
            MainAlign::End => (inner.x + leftover, self.spacing),
            MainAlign::SpaceBetween => (
                inner.x,
                self.spacing
                    + if children.len() > 1 {
                        leftover / (children.len() - 1) as f32
                    } else {
                        0.0
                    },
            ),
        };
        children
            .iter()
            .map(|c| {
                let (y, h) = cross(inner.y, inner.h, c.h, self.cross_align);
                let r = RectF::new(x, y, c.w, h);
                x += c.w + gap;
                r
            })
            .collect()
    }

    /// Lay children top-to-bottom inside `container`.
    pub fn vbox(&self, container: RectF, children: &[SizeF]) -> Vec<RectF> {
        let inner = container.inset(self.padding);
        let total: f32 = children.iter().map(|c| c.h).sum::<f32>()
            + self.spacing * children.len().saturating_sub(1) as f32;
        let leftover = (inner.h - total).max(0.0);
        let (mut y, gap) = match self.main_align {
            MainAlign::Start => (inner.y, self.spacing),
            MainAlign::Center => (inner.y + leftover / 2.0, self.spacing),
            MainAlign::End => (inner.y + leftover, self.spacing),
            MainAlign::SpaceBetween => (
                inner.y,
                self.spacing
                    + if children.len() > 1 {
                        leftover / (children.len() - 1) as f32
                    } else {
                        0.0
                    },
            ),
        };
        children
            .iter()
            .map(|c| {
                let (x, w) = cross(inner.x, inner.w, c.w, self.cross_align);
                let r = RectF::new(x, y, w, c.h);
                y += c.h + gap;
                r
            })
            .collect()
    }
}

fn cross(start: f32, span: f32, child: f32, align: CrossAlign) -> (f32, f32) {
    match align {
        CrossAlign::Start => (start, child),
        CrossAlign::Center => (start + (span - child) / 2.0, child),
        CrossAlign::End => (start + span - child, child),
        CrossAlign::Stretch => (start, span),
    }
}

/// `fixed`: each child placed by its own transform inside
/// `container` (room hotspots, HUD corners).
pub fn layout_fixed(
    container: RectF,
    children: &[(Transform, Option<SizeF>)],
) -> Vec<Resolved> {
    children.iter().map(|(t, i)| t.resolve(container, *i)).collect()
}

// ---- Viewport (shell letterboxing) ----

/// Letterbox mapping from logical stage to a device surface:
/// uniform scale, centred, bars on the short axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

impl Viewport {
    pub fn fit(stage: SizeF, surface_w: f32, surface_h: f32) -> Viewport {
        let scale = (surface_w / stage.w).min(surface_h / stage.h);
        Viewport {
            scale,
            offset_x: (surface_w - stage.w * scale) / 2.0,
            offset_y: (surface_h - stage.h * scale) / 2.0,
        }
    }
    /// Logical -> device point.
    pub fn map_point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.offset_x + x * self.scale, self.offset_y + y * self.scale)
    }
    /// Device tap -> logical point (`None` in the letterbox bars is
    /// the caller's call; the raw mapping is returned regardless).
    pub fn unmap_point(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.offset_x) / self.scale, (y - self.offset_y) / self.scale)
    }
    pub fn map_rect(&self, r: RectF) -> RectF {
        let (x, y) = self.map_point(r.x, r.y);
        RectF::new(x, y, r.w * self.scale, r.h * self.scale)
    }
}

// ---- Text measurement ----

/// Measured text block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub lines: usize,
}

/// Shell font metrics abstraction. Implementors measure with real
/// fonts; the default wrapped measure word-wraps via [`wrap_text`]
/// using single-line widths.
pub trait TextMeasurer {
    /// Single-line width/height of `text` (no wrapping; `\n` splits
    /// into lines, width = widest).
    fn measure_line(&self, text: &str, paint: &TextPaint) -> SizeF;
    /// Wrapped measure at `max_width` (`None` = no wrapping).
    fn measure(&self, text: &str, paint: &TextPaint, max_width: Option<f32>) -> TextMetrics {
        let lines = match max_width {
            Some(w) if w > 0.0 => wrap_text(text, w, |s| self.measure_line(s, paint).w),
            _ => text.split('\n').map(|s| s.to_string()).collect(),
        };
        let width = lines
            .iter()
            .map(|l| self.measure_line(l, paint).w)
            .fold(0.0f32, f32::max);
        TextMetrics {
            width,
            height: lines.len() as f32 * paint.font_size * paint.line_spacing,
            lines: lines.len(),
        }
    }
    fn wrap(&self, text: &str, paint: &TextPaint, max_width: f32) -> Vec<String> {
        wrap_text(text, max_width, |s| self.measure_line(s, paint).w)
    }
}

/// Adapter turning a shell callback `Fn(&str, &TextPaint) -> SizeF`
/// into a [`TextMeasurer`].
pub struct ClosureMeasurer<F: Fn(&str, &TextPaint) -> SizeF>(pub F);

impl<F: Fn(&str, &TextPaint) -> SizeF> TextMeasurer for ClosureMeasurer<F> {
    fn measure_line(&self, text: &str, paint: &TextPaint) -> SizeF {
        (self.0)(text, paint)
    }
}

/// Fallback estimator when no shell metrics are available: average
/// glyph advance as a fraction of font size, per script class.
/// Good enough for layout/wrapping estimates, not final paint.
#[derive(Clone, Copy, Debug, Default)]
pub struct EstimateMeasurer;

impl EstimateMeasurer {
    fn char_factor(c: char) -> f32 {
        match c {
            ' ' | '\t' => 0.30,
            'i' | 'l' | 'j' | '|' | '.' | ',' | ':' | ';' | '\'' | '!' => 0.28,
            'm' | 'w' | 'M' | 'W' => 0.85,
            // Arabic block: connected script, medium advance.
            '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' => 0.55,
            // CJK / fullwidth.
            '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' => 1.0,
            c if c.is_uppercase() => 0.68,
            c if c.is_ascii_digit() => 0.56,
            _ => 0.50,
        }
    }
}

impl TextMeasurer for EstimateMeasurer {
    fn measure_line(&self, text: &str, paint: &TextPaint) -> SizeF {
        let bold = if paint.bold { 1.05 } else { 1.0 };
        let width = text
            .split('\n')
            .map(|line| {
                line.chars().map(Self::char_factor).sum::<f32>() * paint.font_size * bold
            })
            .fold(0.0f32, f32::max);
        SizeF::new(width, paint.font_size * paint.line_spacing)
    }
}

/// Greedy word wrap: breaks on spaces, honours `\n`, hard-breaks a
/// word longer than `max_width` by characters. `width_of` measures
/// a candidate line. Always returns at least one (possibly empty)
/// line.
pub fn wrap_text(text: &str, max_width: f32, width_of: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if width_of(&candidate) <= max_width || line.is_empty() && width_of(word) <= max_width
            {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // Hard-break an over-long word.
            let mut rest = word;
            while width_of(rest) > max_width && rest.chars().count() > 1 {
                let mut cut = rest.len();
                for (i, _) in rest.char_indices().skip(1) {
                    if width_of(&rest[..i]) > max_width {
                        cut = i;
                        break;
                    }
                    cut = rest.len();
                }
                // Back off to the last fitting prefix.
                let mut end = cut;
                while end > 0 && width_of(&rest[..end]) > max_width {
                    end = rest[..end].char_indices().last().map(|(i, _)| i).unwrap_or(0);
                }
                if end == 0 {
                    end = rest.char_indices().nth(1).map(|(i, _)| i).unwrap_or(rest.len());
                }
                out.push(rest[..end].to_string());
                rest = &rest[end..];
            }
            line = rest.to_string();
        }
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

// ---- Wire format ----
//
// One frame field (field 12, appended after `cg`; older shells split
// on \x1f and ignore fields they do not know). Records are joined by
// \x1e (as in ScreenView/doll/cg plans), fields within a record by
// `|`, sub-lists by `,` / `+`. Strings are backslash-escaped so any
// text survives: `\\` `\|` `\,` `\;` `\n` `\r` `\t`, other control
// chars (incl. \x1e \x1f) as `\u00XX`. Numbers are plain decimal
// (integers without a point). An empty list encodes as the empty
// string, so "no draw list" and a legacy frame look identical.
//
//   DL1|1080|600                                   header (stage)
//   I|x|y|w|h|alpha|rotate|flip|crop|image         flip bitmask x=1 y=2
//                                                  crop `x,y,w,h` or `-`
//   F|x|y|w|h|alpha|rotate|tile|l,t,r,b|image      nine-slice frame
//   R|x|y|w|h|alpha|rotate|radius|#rrggbbaa        filled rect
//   T|x|y|w|h|alpha|rotate|size|bold|italic|#rrggbbaa|align|
//     line_spacing|font_family|outlines|text       align l/c/r/j,
//                                                  outlines `w,#hex,dx,dy`
//                                                  joined by `+`, or empty
//   H|x|y|w|h|rotate|enabled|id|action|tooltip     hit area
//
// Unknown record tags are skipped on decode (forward compatible).

/// Frame field index the draw list occupies when appended.
pub const DRAW_LIST_FIELD: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    BadHeader(String),
    BadRecord(String),
    BadNumber(String),
    BadEscape(String),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayoutError::BadHeader(s) => write!(f, "bad draw-list header: {s}"),
            LayoutError::BadRecord(s) => write!(f, "bad draw-list record: {s}"),
            LayoutError::BadNumber(s) => write!(f, "bad draw-list number: {s}"),
            LayoutError::BadEscape(s) => write!(f, "bad draw-list escape: {s}"),
        }
    }
}
impl std::error::Error for LayoutError {}

fn fmt_num(v: f32) -> String {
    if v == v.trunc() && v.abs() < 1e9 {
        format!("{}", v as i64)
    } else {
        format!("{v}") // f32 Display is shortest-roundtrip
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '|' => out.push_str("\\|"),
            ',' => out.push_str("\\,"),
            ';' => out.push_str("\\;"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> Result<String, LayoutError> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('|') => out.push('|'),
            Some(',') => out.push(','),
            Some(';') => out.push(';'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                let code = u32::from_str_radix(&hex, 16)
                    .map_err(|_| LayoutError::BadEscape(s.to_string()))?;
                out.push(
                    char::from_u32(code)
                        .ok_or_else(|| LayoutError::BadEscape(s.to_string()))?,
                );
            }
            _ => return Err(LayoutError::BadEscape(s.to_string())),
        }
    }
    Ok(out)
}

/// Split on unescaped `sep`, keeping escapes intact in the pieces.
fn split_escaped(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == sep {
            parts.push(&s[start..i]);
            start = i + sep.len_utf8();
        }
    }
    parts.push(&s[start..]);
    parts
}

fn parse_num(s: &str) -> Result<f32, LayoutError> {
    s.parse::<f32>().map_err(|_| LayoutError::BadNumber(s.to_string()))
}
fn parse_bool(s: &str) -> Result<bool, LayoutError> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(LayoutError::BadRecord(s.to_string())),
    }
}
fn bool_code(b: bool) -> &'static str {
    if b { "1" } else { "0" }
}

impl DrawList {
    /// Serialise to the frame-field wire form. Empty list = `""`.
    pub fn encode(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut records = vec![format!(
            "DL1|{}|{}",
            fmt_num(self.stage.w),
            fmt_num(self.stage.h)
        )];
        for item in &self.items {
            records.push(encode_item(item));
        }
        for hit in &self.hits {
            records.push(format!(
                "H|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                fmt_num(hit.rect.x),
                fmt_num(hit.rect.y),
                fmt_num(hit.rect.w),
                fmt_num(hit.rect.h),
                fmt_num(hit.rotate),
                bool_code(hit.enabled),
                escape(&hit.id),
                escape(&hit.action),
                escape(&hit.tooltip),
                escape(&hit.mask),
                bool_code(hit.blocking),
            ));
        }
        records.join("\x1e")
    }

    /// Parse the wire form. `""` decodes to an empty list on the
    /// default stage (legacy frame with no draw-list field).
    pub fn decode(s: &str) -> Result<DrawList, LayoutError> {
        if s.is_empty() {
            return Ok(DrawList::new());
        }
        let mut records = s.split('\x1e');
        let header = records.next().unwrap_or("");
        let hf: Vec<&str> = header.split('|').collect();
        if hf.len() != 3 || hf[0] != "DL1" {
            return Err(LayoutError::BadHeader(header.to_string()));
        }
        let mut list = DrawList {
            stage: SizeF::new(parse_num(hf[1])?, parse_num(hf[2])?),
            items: Vec::new(),
            hits: Vec::new(),
        };
        for record in records {
            if record.is_empty() {
                continue;
            }
            let f = split_escaped(record, '|');
            match f[0] {
                "I" | "F" | "R" | "T" => list.items.push(decode_item(&f, record)?),
                "H" => list.hits.push(decode_hit(&f, record)?),
                _ => {} // unknown tag: skip, forward compatible
            }
        }
        Ok(list)
    }
}

fn rect_fields(r: RectF) -> String {
    format!("{}|{}|{}|{}", fmt_num(r.x), fmt_num(r.y), fmt_num(r.w), fmt_num(r.h))
}

fn encode_item(item: &DrawItem) -> String {
    match item {
        DrawItem::Image { rect, image, crop, alpha, rotate, flip_x, flip_y } => {
            let flip = (*flip_x as u8) | ((*flip_y as u8) << 1);
            let crop = match crop {
                Some(c) => format!(
                    "{},{},{},{}",
                    fmt_num(c.x),
                    fmt_num(c.y),
                    fmt_num(c.w),
                    fmt_num(c.h)
                ),
                None => "-".to_string(),
            };
            format!(
                "I|{}|{}|{}|{}|{}|{}",
                rect_fields(*rect),
                fmt_num(*alpha),
                fmt_num(*rotate),
                flip,
                crop,
                escape(image)
            )
        }
        DrawItem::Frame9 { rect, frame, alpha, rotate } => format!(
            "F|{}|{}|{}|{}|{},{},{},{}|{}",
            rect_fields(*rect),
            fmt_num(*alpha),
            fmt_num(*rotate),
            bool_code(frame.tile),
            fmt_num(frame.borders.left),
            fmt_num(frame.borders.top),
            fmt_num(frame.borders.right),
            fmt_num(frame.borders.bottom),
            escape(&frame.image)
        ),
        DrawItem::Rect { rect, color, radius, alpha, rotate } => format!(
            "R|{}|{}|{}|{}|{}",
            rect_fields(*rect),
            fmt_num(*alpha),
            fmt_num(*rotate),
            fmt_num(*radius),
            color.to_hex()
        ),
        DrawItem::Text { rect, text, paint, alpha, rotate } => {
            let outlines = paint
                .outlines
                .iter()
                .map(|o| {
                    format!(
                        "{},{},{},{}",
                        fmt_num(o.width),
                        o.color.to_hex(),
                        fmt_num(o.dx),
                        fmt_num(o.dy)
                    )
                })
                .collect::<Vec<_>>()
                .join("+");
            format!(
                "T|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                rect_fields(*rect),
                fmt_num(*alpha),
                fmt_num(*rotate),
                fmt_num(paint.font_size),
                bool_code(paint.bold),
                bool_code(paint.italic),
                paint.color.to_hex(),
                paint.text_align.code(),
                fmt_num(paint.line_spacing),
                escape(&paint.font_family),
                outlines,
                escape(text)
            )
        }
    }
}

fn need(f: &[&str], n: usize, record: &str) -> Result<(), LayoutError> {
    if f.len() < n {
        Err(LayoutError::BadRecord(record.to_string()))
    } else {
        Ok(())
    }
}

fn decode_rect(f: &[&str]) -> Result<RectF, LayoutError> {
    Ok(RectF::new(parse_num(f[1])?, parse_num(f[2])?, parse_num(f[3])?, parse_num(f[4])?))
}

fn decode_item(f: &[&str], record: &str) -> Result<DrawItem, LayoutError> {
    let bad = || LayoutError::BadRecord(record.to_string());
    match f[0] {
        "I" => {
            need(f, 10, record)?;
            let flip: u8 = f[7].parse().map_err(|_| bad())?;
            let crop = if f[8] == "-" {
                None
            } else {
                let c: Vec<&str> = f[8].split(',').collect();
                if c.len() != 4 {
                    return Err(bad());
                }
                Some(RectF::new(
                    parse_num(c[0])?,
                    parse_num(c[1])?,
                    parse_num(c[2])?,
                    parse_num(c[3])?,
                ))
            };
            Ok(DrawItem::Image {
                rect: decode_rect(f)?,
                alpha: parse_num(f[5])?,
                rotate: parse_num(f[6])?,
                flip_x: flip & 1 != 0,
                flip_y: flip & 2 != 0,
                crop,
                image: unescape(f[9])?,
            })
        }
        "F" => {
            need(f, 10, record)?;
            let b: Vec<&str> = f[8].split(',').collect();
            if b.len() != 4 {
                return Err(bad());
            }
            Ok(DrawItem::Frame9 {
                rect: decode_rect(f)?,
                alpha: parse_num(f[5])?,
                rotate: parse_num(f[6])?,
                frame: Frame9 {
                    tile: parse_bool(f[7])?,
                    borders: Borders::new(
                        parse_num(b[0])?,
                        parse_num(b[1])?,
                        parse_num(b[2])?,
                        parse_num(b[3])?,
                    ),
                    image: unescape(f[9])?,
                },
            })
        }
        "R" => {
            need(f, 9, record)?;
            Ok(DrawItem::Rect {
                rect: decode_rect(f)?,
                alpha: parse_num(f[5])?,
                rotate: parse_num(f[6])?,
                radius: parse_num(f[7])?,
                color: Color::parse(f[8]).ok_or_else(bad)?,
            })
        }
        "T" => {
            need(f, 16, record)?;
            let mut outlines = Vec::new();
            if !f[14].is_empty() {
                for part in f[14].split('+') {
                    let o: Vec<&str> = part.split(',').collect();
                    if o.len() != 4 {
                        return Err(bad());
                    }
                    outlines.push(Outline::offset(
                        parse_num(o[0])?,
                        Color::parse(o[1]).ok_or_else(bad)?,
                        parse_num(o[2])?,
                        parse_num(o[3])?,
                    ));
                }
            }
            Ok(DrawItem::Text {
                rect: decode_rect(f)?,
                alpha: parse_num(f[5])?,
                rotate: parse_num(f[6])?,
                paint: TextPaint {
                    font_size: parse_num(f[7])?,
                    bold: parse_bool(f[8])?,
                    italic: parse_bool(f[9])?,
                    color: Color::parse(f[10]).ok_or_else(bad)?,
                    text_align: TextAlign::from_code(f[11]).ok_or_else(bad)?,
                    line_spacing: parse_num(f[12])?,
                    font_family: unescape(f[13])?,
                    outlines,
                },
                text: unescape(f[15])?,
            })
        }
        _ => Err(bad()),
    }
}

fn decode_hit(f: &[&str], record: &str) -> Result<HitArea, LayoutError> {
    need(f, 10, record)?;
    Ok(HitArea {
        rect: decode_rect(f)?,
        rotate: parse_num(f[5])?,
        enabled: parse_bool(f[6])?,
        id: unescape(f[7])?,
        action: unescape(f[8])?,
        tooltip: unescape(f[9])?,
        // Field 10 (alpha mask) added v0.9.6; older wires omit it.
        mask: if f.len() > 10 { unescape(f[10])? } else { String::new() },
        blocking: if f.len() > 11 { parse_bool(f[11])? } else { false },
    })
}

/// Append/replace the draw list as frame field [`DRAW_LIST_FIELD`]
/// in an encoded `\x1f` frame. Shorter frames are padded with empty
/// fields; fields after 12 (future extensions) are preserved.
/// Older shells ignore the extra field entirely.
pub fn with_draw_list_field(frame: &str, list: &DrawList) -> String {
    let mut fields: Vec<String> = frame.split('\x1f').map(|s| s.to_string()).collect();
    while fields.len() <= DRAW_LIST_FIELD {
        fields.push(String::new());
    }
    fields[DRAW_LIST_FIELD] = list.encode();
    fields.join("\x1f")
}

/// Extract the draw list from an encoded frame, if present.
pub fn draw_list_from_frame(frame: &str) -> Result<Option<DrawList>, LayoutError> {
    match frame.split('\x1f').nth(DRAW_LIST_FIELD) {
        Some(field) if !field.is_empty() => Ok(Some(DrawList::decode(field)?)),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }
    fn rect_approx(r: RectF, x: f32, y: f32, w: f32, h: f32) {
        assert!(
            approx(r.x, x) && approx(r.y, y) && approx(r.w, w) && approx(r.h, h),
            "{r:?} != ({x},{y},{w},{h})"
        );
    }

    // ---- Ren'Py examples from the source screens ----

    #[test]
    fn textbox_ysize125_align_bottom() {
        // gui textbox: ysize 125, align (.5, 1.0), no xsize -> full width.
        let r = Transform::new().ysize(125).align(0.5, 1.0).resolve(stage_rect(), None);
        rect_approx(r.rect, 0.0, 475.0, 1080.0, 125.0);
    }

    #[test]
    fn namebox_offset_xanchor0() {
        // namebox over the textbox: offset (-320, -125), xanchor 0,
        // anchored to stage centre-bottom.
        let r = Transform::new()
            .pos(0.5f32, 1.0f32)
            .xanchor(0.0f32)
            .offset(-320, -125)
            .resolve(stage_rect(), Some(SizeF::new(200.0, 40.0)));
        rect_approx(r.rect, 220.0, 475.0, 200.0, 40.0);
    }

    #[test]
    fn main_menu_frame_xsize400_xoffset20() {
        // main menu frame: xsize 400, align (0, .5), xoffset 20;
        // height from measured vbox content (intrinsic).
        let r = Transform::new()
            .xsize(400)
            .align(0.0, 0.5)
            .xoffset(20)
            .resolve(stage_rect(), Some(SizeF::new(400.0, 300.0)));
        rect_approx(r.rect, 20.0, 150.0, 400.0, 300.0);
    }

    #[test]
    fn room_object_pos_anchor_center() {
        let r = Transform::new()
            .pos(693, 277)
            .anchor(0.5f32, 0.5f32)
            .resolve(stage_rect(), Some(SizeF::new(120.0, 80.0)));
        rect_approx(r.rect, 633.0, 237.0, 120.0, 80.0);
    }

    #[test]
    fn top_bar_ysize42_full_width() {
        let r = Transform::new().ysize(42).xalign(0.5).resolve(stage_rect(), None);
        rect_approx(r.rect, 0.0, 0.0, 1080.0, 42.0);
    }

    #[test]
    fn choice_columns_hbox_of_vboxes() {
        // Two choice columns centred in the stage: hbox spacing 40,
        // each column a vbox of 3 buttons 320x56, spacing 12.
        let btn = SizeF::new(320.0, 56.0);
        let col = BoxLayout::new().spacing(12.0);
        let col_size = col.vbox_size(&[btn, btn, btn]);
        assert_eq!(col_size, SizeF::new(320.0, 192.0));
        let row = BoxLayout::new().spacing(40.0).main_align(MainAlign::Center);
        let cols = row.hbox(RectF::new(0.0, 150.0, 1080.0, 300.0), &[col_size, col_size]);
        rect_approx(cols[0], 200.0, 150.0, 320.0, 192.0);
        rect_approx(cols[1], 560.0, 150.0, 320.0, 192.0);
        let buttons = col.vbox(cols[1], &[btn, btn, btn]);
        rect_approx(buttons[2], 560.0, 286.0, 320.0, 56.0);
    }

    // ---- Transform semantics ----

    #[test]
    fn int_pos_is_px_float_pos_is_fraction() {
        let img = Some(SizeF::new(100.0, 100.0));
        // xpos 1 (int) = 1px; xpos 1.0 (float) = right edge.
        let a = Transform::new().xpos(1).resolve(stage_rect(), img);
        let b = Transform::new().xpos(1.0f32).xanchor(1.0f32).resolve(stage_rect(), img);
        assert!(approx(a.rect.x, 1.0));
        assert!(approx(b.rect.x, 980.0));
    }

    #[test]
    fn align_then_xpos_keeps_anchor() {
        // Property order: xalign .5 then xpos 100 -> pos 100, anchor .5.
        let r = Transform::new()
            .xalign(0.5)
            .xpos(100)
            .resolve(stage_rect(), Some(SizeF::new(40.0, 40.0)));
        assert!(approx(r.rect.x, 80.0));
    }

    #[test]
    fn anchor_px_and_xcenter() {
        let img = Some(SizeF::new(100.0, 50.0));
        let r = Transform::new().pos(200, 200).anchor(10, 5).resolve(stage_rect(), img);
        rect_approx(r.rect, 190.0, 195.0, 100.0, 50.0);
        let c = Transform::new().xcenter(540).ycenter(0.5f32).resolve(stage_rect(), img);
        rect_approx(c.rect, 490.0, 275.0, 100.0, 50.0);
    }

    #[test]
    fn size_fraction_and_aspect_preserved() {
        let img = Some(SizeF::new(200.0, 100.0));
        let half = Transform::new().xsize(0.5f32).resolve(stage_rect(), img);
        rect_approx(half.rect, 0.0, 0.0, 540.0, 270.0);
        let tall = Transform::new().ysize(50).resolve(stage_rect(), img);
        rect_approx(tall.rect, 0.0, 0.0, 100.0, 50.0);
    }

    #[test]
    fn fit_contain_cover_fill() {
        let img = Some(SizeF::new(400.0, 200.0));
        let box_t = Transform::new().xysize(200, 200);
        rect_approx(box_t.fit(Fit::Contain).resolve(stage_rect(), img).rect, 0.0, 0.0, 200.0, 100.0);
        rect_approx(box_t.fit(Fit::Cover).resolve(stage_rect(), img).rect, 0.0, 0.0, 400.0, 200.0);
        rect_approx(box_t.fit(Fit::Fill).resolve(stage_rect(), img).rect, 0.0, 0.0, 200.0, 200.0);
    }

    #[test]
    fn zoom_flip_alpha_rotate_crop() {
        let img = Some(SizeF::new(100.0, 50.0));
        let r = Transform::new()
            .zoom(2.0)
            .xzoom(-2.0)
            .alpha(1.5)
            .rotate(30.0)
            .crop(Crop::frac(0.1, 0.0, 0.5, 1.0))
            .resolve(stage_rect(), img);
        rect_approx(r.rect, 0.0, 0.0, 200.0, 100.0);
        assert!(r.flip_x && !r.flip_y);
        assert!(approx(r.alpha, 1.0));
        assert!(approx(r.rotate, 30.0));
        rect_approx(r.crop.unwrap(), 10.0, 0.0, 50.0, 50.0);
        let f = Transform::new().flip(true).alpha(-0.5).resolve(stage_rect(), img);
        assert!(f.flip_x && approx(f.alpha, 0.0));
    }

    #[test]
    fn nested_container_resolution() {
        let frame = RectF::new(20.0, 150.0, 400.0, 300.0);
        let r = Transform::new().align(0.5, 0.5).resolve(frame, Some(SizeF::new(100.0, 40.0)));
        rect_approx(r.rect, 170.0, 280.0, 100.0, 40.0);
    }

    // ---- Style ----

    #[test]
    fn color_parse_and_hex() {
        assert_eq!(Color::parse("#f00"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(Color::parse("#ff8000"), Some(Color::rgb(255, 128, 0)));
        assert_eq!(Color::parse("#ff800080"), Some(Color::rgba(255, 128, 0, 128)));
        assert_eq!(Color::parse("nope"), None);
        assert_eq!(Color::rgba(1, 2, 3, 4).to_hex(), "#01020304");
    }

    #[test]
    fn style_state_fallbacks() {
        let mut s = Style::new();
        s.color = Color::WHITE;
        s.hover_color = Some(Color::rgb(255, 200, 0));
        s.background = Background::Frame9(Frame9::new("gui/frame.png", Borders::all(8.0)));
        assert_eq!(s.color_for(State::Normal), Color::WHITE);
        assert_eq!(s.color_for(State::Hover), Color::rgb(255, 200, 0));
        // Selected falls back to hover; disabled to normal.
        assert_eq!(s.color_for(State::Selected), Color::rgb(255, 200, 0));
        assert_eq!(s.color_for(State::Disabled), Color::WHITE);
        assert!(matches!(
            s.background_item(stage_rect(), State::Hover, 1.0),
            Some(DrawItem::Frame9 { .. })
        ));
        s.background = Background::None;
        assert!(s.background_item(stage_rect(), State::Normal, 1.0).is_none());
    }

    // ---- Boxes / fixed / viewport ----

    #[test]
    fn vbox_padding_spacing_cross_center() {
        let layout = BoxLayout::new()
            .spacing(10.0)
            .padding(Padding::hv(20.0, 5.0))
            .cross_align(CrossAlign::Center);
        let rects = layout.vbox(
            RectF::new(0.0, 0.0, 400.0, 300.0),
            &[SizeF::new(100.0, 50.0), SizeF::new(200.0, 50.0)],
        );
        rect_approx(rects[0], 150.0, 5.0, 100.0, 50.0);
        rect_approx(rects[1], 100.0, 65.0, 200.0, 50.0);
        assert_eq!(
            layout.vbox_size(&[SizeF::new(100.0, 50.0), SizeF::new(200.0, 50.0)]),
            SizeF::new(240.0, 120.0)
        );
    }

    #[test]
    fn hbox_space_between_and_stretch() {
        let layout = BoxLayout::new()
            .main_align(MainAlign::SpaceBetween)
            .cross_align(CrossAlign::Stretch);
        let rects = layout.hbox(
            RectF::new(0.0, 0.0, 500.0, 80.0),
            &[SizeF::new(100.0, 10.0), SizeF::new(100.0, 10.0), SizeF::new(100.0, 10.0)],
        );
        rect_approx(rects[0], 0.0, 0.0, 100.0, 80.0);
        rect_approx(rects[1], 200.0, 0.0, 100.0, 80.0);
        rect_approx(rects[2], 400.0, 0.0, 100.0, 80.0);
    }

    #[test]
    fn fixed_layout_and_viewport() {
        let placed = layout_fixed(
            stage_rect(),
            &[
                (Transform::new().align(1.0, 0.0), Some(SizeF::new(80.0, 80.0))),
                (Transform::new().pos(10, 10), Some(SizeF::new(50.0, 50.0))),
            ],
        );
        rect_approx(placed[0].rect, 1000.0, 0.0, 80.0, 80.0);
        rect_approx(placed[1].rect, 10.0, 10.0, 50.0, 50.0);

        // 2160x1200 surface: exact 2x. 1080x1080: letterboxed.
        let v = Viewport::fit(SizeF::new(STAGE_W, STAGE_H), 2160.0, 1200.0);
        assert!(approx(v.scale, 2.0) && approx(v.offset_y, 0.0));
        let v = Viewport::fit(SizeF::new(STAGE_W, STAGE_H), 1080.0, 1080.0);
        assert!(approx(v.scale, 1.0) && approx(v.offset_y, 240.0));
        let (lx, ly) = v.unmap_point(540.0, 540.0);
        assert!(approx(lx, 540.0) && approx(ly, 300.0));
    }

    // ---- Text measurement ----

    #[test]
    fn estimate_measure_and_wrap() {
        let paint = TextPaint { font_size: 20.0, ..Default::default() };
        let m = EstimateMeasurer;
        let one = m.measure("hello world", &paint, None);
        assert_eq!(one.lines, 1);
        assert!(one.width > 80.0 && one.width < 140.0, "{}", one.width);
        let wrapped = m.wrap("hello world hello world", &paint, 70.0);
        assert!(wrapped.len() >= 2, "{wrapped:?}");
        for line in &wrapped {
            assert!(m.measure_line(line, &paint).w <= 70.0, "{line}");
        }
        // Newlines honoured; Arabic measured, not zero.
        assert_eq!(m.measure("a\nb", &paint, None).lines, 2);
        assert!(m.measure_line("مرحبا بالعالم", &paint).w > 50.0);
        // Over-long word hard-breaks.
        let hard = m.wrap("aaaaaaaaaaaaaaaaaaaa", &paint, 50.0);
        assert!(hard.len() >= 3, "{hard:?}");
    }

    #[test]
    fn closure_measurer_wraps_with_shell_metrics() {
        // Fake shell metrics: exactly 10px per char.
        let shell = ClosureMeasurer(|s: &str, _p: &TextPaint| {
            SizeF::new(s.chars().count() as f32 * 10.0, 20.0)
        });
        let paint = TextPaint::default();
        assert_eq!(shell.wrap("aa bb cc", &paint, 50.0), vec!["aa bb", "cc"]);
        let metrics = shell.measure("aa bb cc", &paint, Some(50.0));
        assert_eq!(metrics.lines, 2);
        assert!(approx(metrics.width, 50.0));
    }

    // ---- Draw list / hits / wire ----

    fn sample_list() -> DrawList {
        let mut style = Style::new();
        style.font_family = "Tajawal".into();
        style.font_size = 28.0;
        style.bold = true;
        style.color = Color::WHITE;
        style.hover_color = Some(Color::rgb(255, 200, 0));
        style.outlines = vec![Outline::offset(2.0, Color::BLACK, 1.0, 1.0)];
        style.background = Background::Frame9(
            Frame9::new("gui/button.png", Borders::new(10.0, 8.0, 10.0, 8.0)).tiled(true),
        );
        style.padding = Padding::hv(16.0, 8.0);

        let mut list = DrawList::new();
        list.image(
            Transform::new().align(0.5, 1.0).ysize(125).resolve(stage_rect(), None),
            "gui/textbox.png",
        );
        list.rect(RectF::new(0.0, 0.0, 1080.0, 42.0), Color::rgba(0, 0, 0, 160), 0.9);
        list.button(
            RectF::new(20.0, 200.0, 400.0, 56.0),
            &style,
            State::Hover,
            "ابدأ | اللعبة, الآن; \\o/",
            "start",
            "0",
        );
        list.text(
            RectF::new(40.0, 490.0, 1000.0, 90.0),
            "سطر أول\nسطر ثانٍ \x1e\x1f",
            style.text_paint(State::Normal),
            1.0,
        );
        // Invisible room hotspot: hit with no paint.
        let mut hit = HitArea::new("door", RectF::new(633.0, 237.0, 120.0, 80.0), "3");
        hit.tooltip = "الباب".into();
        list.hit(hit);
        list
    }

    #[test]
    fn button_emits_background_text_and_hit() {
        let list = sample_list();
        // image + rect + button frame + button text + dialogue text
        assert_eq!(list.items.len(), 5);
        assert!(matches!(list.items[2], DrawItem::Frame9 { .. }));
        match &list.items[3] {
            DrawItem::Text { rect, paint, .. } => {
                rect_approx(*rect, 36.0, 208.0, 368.0, 40.0);
                assert_eq!(paint.color, Color::rgb(255, 200, 0)); // hover
                assert_eq!(paint.text_align, TextAlign::Center);
            }
            other => panic!("expected text, got {other:?}"),
        }
        assert_eq!(list.hit_test(100.0, 220.0).map(|h| h.id.as_str()), Some("start"));
        assert_eq!(list.hit_test(693.0, 277.0).map(|h| h.action.as_str()), Some("3"));
        assert!(list.hit_test(10.0, 590.0).is_none());
    }

    #[test]
    fn hit_test_topmost_and_disabled_and_rotated() {
        let mut list = DrawList::new();
        list.hit(HitArea::new("under", RectF::new(0.0, 0.0, 100.0, 100.0), "0"));
        let mut top = HitArea::new("top", RectF::new(0.0, 0.0, 100.0, 100.0), "1");
        top.enabled = false;
        list.hit(top);
        assert_eq!(list.hit_test(50.0, 50.0).map(|h| h.id.as_str()), Some("under"));

        // 100x20 rect rotated 90 degrees: tall on screen.
        let mut rot = HitArea::new("rot", RectF::new(0.0, 40.0, 100.0, 20.0), "2");
        rot.rotate = 90.0;
        assert!(rot.contains(50.0, 95.0));
        assert!(!rot.contains(5.0, 50.0));
    }

    #[test]
    fn wire_roundtrip_nasty_text() {
        let list = sample_list();
        let wire = list.encode();
        assert!(!wire.contains('\x1f'), "field separator leaked: {wire:?}");
        assert!(wire.starts_with("DL1|1080|600\x1e"));
        let back = DrawList::decode(&wire).unwrap();
        assert_eq!(back, list);
    }

    #[test]
    fn wire_empty_unknown_and_bad() {
        assert_eq!(DrawList::new().encode(), "");
        assert_eq!(DrawList::decode("").unwrap(), DrawList::new());
        // Unknown future record is skipped.
        let wire = "DL1|1080|600\x1eZ|whatever|1\x1eR|0|0|10|10|1|0|0|#ff0000ff";
        let list = DrawList::decode(wire).unwrap();
        assert_eq!(list.items.len(), 1);
        assert!(DrawList::decode("garbage").is_err());
        assert!(DrawList::decode("DL1|1080|600\x1eR|0|0|x|10|1|0|0|#ff0000ff").is_err());
        assert!(DrawList::decode("DL1|1080|600\x1eH|0|0|1|1|0|1|a\\q|0|").is_err());
    }

    #[test]
    fn frame_field_append_backward_compatible() {
        // Legacy 12-field frame (kind..cg); draw list becomes field 12.
        let legacy = (0..12).map(|i| i.to_string()).collect::<Vec<_>>().join("\x1f");
        let frame = with_draw_list_field(&legacy, &sample_list());
        let fields: Vec<&str> = frame.split('\x1f').collect();
        assert_eq!(fields.len(), 13);
        assert_eq!(&fields[..12], &legacy.split('\x1f').collect::<Vec<_>>()[..]);
        let back = draw_list_from_frame(&frame).unwrap().unwrap();
        assert_eq!(back, sample_list());
        // Short frame padded; no-field frame reads as None.
        let short = with_draw_list_field("say\x1fbg", &DrawList::new());
        assert_eq!(short.split('\x1f').count(), 13);
        assert_eq!(draw_list_from_frame("say\x1fbg").unwrap(), None);
    }

    #[test]
    fn permille_bridge() {
        let r = RectF::from_permille(500, 500, 250, 200);
        rect_approx(r, 540.0, 300.0, 270.0, 120.0);
        assert_eq!(r.to_permille(), (500, 500, 250, 200));
    }
}
