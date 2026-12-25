//! Last Night Café — desktop main-menu proof.
//!
//! Architecture under test, end to end:
//! - `vn-i18n` resolves Arabic/English strings, direction, plurals.
//! - `vn-ui` retained tree -> direction-aware layout -> draw list.
//! - `vn-media` decodes the real Flow WebP assets into a byte-budget
//!   LRU cache.
//! - This shell only rasterises draw commands (softbuffer CPU
//!   framebuffer) and shapes text (cosmic-text: HarfBuzz-class
//!   shaping, so Arabic joins correctly). No game logic lives here.
//!
//! Run: `cargo run -p last-night-cafe-desktop`
//! Headless proof: `cargo run -p last-night-cafe-desktop -- --screenshot menu.png`
//! Keys: arrows + Enter, Esc back/quit, L toggles language.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use cosmic_text::{
    Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache,
};
use vn_i18n::{Catalog, Direction as I18nDirection, Locale, Localizer};
use vn_media::{DecodedImage, ImageCache};
use vn_ui::{
    draw_list, focus_order, hit_test, move_focus, resolve, Align, Color, Direction, DrawCmd,
    Layout, Node, Rect, Size, Theme, UiState,
};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const BG: &[u8] = include_bytes!("../assets/bg_cafe_floor_night.webp");
const HOSNY: &[u8] = include_bytes!("../assets/char_hosny_tram_uniform_standing_neutral.webp");
const SALMA: &[u8] = include_bytes!("../assets/char_salma_denim_campus_standing_excited.webp");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Main,
    Settings,
}

struct App {
    localizer: Localizer,
    theme: Theme,
    screen: Screen,
    ui: UiState,
    status: Option<String>,
    volume: u32,
    images: HashMap<String, Arc<DecodedImage>>,
    font_system: FontSystem,
    swash: SwashCache,
}

fn build_localizer() -> Localizer {
    let (ar, _) = Catalog::from_pairs(
        Locale::new("ar-EG"),
        [
            ("game.title", "مقهى آخر الليل"),
            ("game.subtitle", "حكاية دافية على كورنيش إسكندرية"),
            ("menu.new_game", "لعبة جديدة"),
            ("menu.continue", "متابعة"),
            ("menu.settings", "الإعدادات"),
            ("menu.language", "English"),
            ("menu.quit", "خروج"),
            ("menu.hint", "الأسهم للتنقل • Enter للاختيار • L للغة"),
            ("menu.no_save", "لسه مفيش حفظ — ابدأ لعبة جديدة"),
            ("menu.slice_soon", "الشريحة الأولى قيد البناء: يوم ١ وليلة ١"),
            ("settings.title", "الإعدادات"),
            ("settings.volume", "مستوى الصوت"),
            ("settings.back", "رجوع"),
            ("settings.lang_name", "اللغة: العربية"),
        ],
    );
    let (en, _) = Catalog::from_pairs(
        Locale::new("en"),
        [
            ("game.title", "Last Night Café"),
            ("game.subtitle", "A cozy tale on the Alexandria corniche"),
            ("menu.new_game", "New Game"),
            ("menu.continue", "Continue"),
            ("menu.settings", "Settings"),
            ("menu.language", "العربية"),
            ("menu.quit", "Quit"),
            (
                "menu.hint",
                "Arrows to move • Enter to select • L for language",
            ),
            ("menu.no_save", "No save yet — start a new game"),
            (
                "menu.slice_soon",
                "First slice in production: Day 1 & Night 1",
            ),
            ("settings.title", "Settings"),
            ("settings.volume", "Volume"),
            ("settings.back", "Back"),
            ("settings.lang_name", "Language: English"),
        ],
    );
    let mut localizer = Localizer::new();
    localizer.add_catalog(en);
    localizer.add_catalog(ar);
    localizer.set_locale(Locale::new("ar-EG"));
    localizer
}

impl App {
    fn new() -> Self {
        let mut cache = ImageCache::new(32 * 1024 * 1024);
        let mut images = HashMap::new();
        for (id, bytes) in [
            ("bg_cafe_floor_night", BG),
            ("char_hosny", HOSNY),
            ("char_salma", SALMA),
        ] {
            match cache.load_bytes(id, bytes) {
                Ok(image) => {
                    images.insert(id.to_string(), image);
                }
                Err(e) => eprintln!("asset {id} failed: {e}"),
            }
        }
        eprintln!(
            "vn-media cache: {} images, {:.1} MB decoded of {} MB budget",
            cache.len(),
            cache.used_bytes() as f64 / 1e6,
            cache.budget() / 1024 / 1024
        );
        Self {
            localizer: build_localizer(),
            theme: Theme::default(),
            screen: Screen::Main,
            ui: UiState {
                focused: Some("new_game".to_string()),
                ..UiState::default()
            },
            status: None,
            volume: 70,
            images,
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
        }
    }

    fn direction(&self) -> Direction {
        match self.localizer.direction() {
            I18nDirection::Rtl => Direction::Rtl,
            I18nDirection::Ltr => Direction::Ltr,
        }
    }

    fn t(&self, key: &str) -> String {
        self.localizer.text(key)
    }

    fn toggle_language(&mut self) {
        if self.localizer.locale().language() == "ar" {
            self.localizer.set_locale(Locale::new("en"));
        } else {
            self.localizer.set_locale(Locale::new("ar-EG"));
        }
        self.status = None;
    }

    fn tree(&self) -> Node {
        let sprite = Node::container(
            "sprite_area",
            Layout::Stack,
            vec![Node::image("hosny", "char_hosny", false).with_size(Size::Flex(1.0))],
        )
        .with_size(Size::Flex(1.0))
        .with_padding(18.0);

        let mut panel_children = vec![
            Node::label("title", &self.t("game.title"), 52.0, Align::Center),
            Node::label("subtitle", &self.t("game.subtitle"), 20.0, Align::Center),
        ];
        match self.screen {
            Screen::Main => {
                panel_children.push(Node::button("new_game", &self.t("menu.new_game"), true));
                panel_children.push(Node::button("continue", &self.t("menu.continue"), false));
                panel_children.push(Node::button("settings", &self.t("menu.settings"), true));
                panel_children.push(Node::button("language", &self.t("menu.language"), true));
                panel_children.push(Node::button("quit", &self.t("menu.quit"), true));
            }
            Screen::Settings => {
                panel_children.push(Node::label(
                    "settings_title",
                    &self.t("settings.title"),
                    30.0,
                    Align::Center,
                ));
                panel_children.push(Node::label(
                    "lang_name",
                    &self.t("settings.lang_name"),
                    22.0,
                    Align::Center,
                ));
                panel_children.push(Node::button("language", &self.t("menu.language"), true));
                panel_children.push(Node::label(
                    "volume_label",
                    &format!("{}: {}%", self.t("settings.volume"), self.volume),
                    22.0,
                    Align::Center,
                ));
                panel_children.push(
                    Node::container(
                        "volume_row",
                        Layout::Row,
                        vec![
                            Node::button("vol_down", "−", true).with_size(Size::Flex(1.0)),
                            Node::button("vol_up", "+", true).with_size(Size::Flex(1.0)),
                        ],
                    )
                    .with_size(Size::Fixed(56.0))
                    .with_gap(12.0),
                );
                panel_children.push(Node::button("back", &self.t("settings.back"), true));
            }
        }
        if let Some(status) = &self.status {
            panel_children.push(Node::label("status", status, 19.0, Align::Center));
        }
        panel_children.push(Node::container("spacer", Layout::Stack, vec![]));
        panel_children.push(Node::label(
            "hint",
            &self.t("menu.hint"),
            16.0,
            Align::Center,
        ));

        let panel = Node::panel("menu_panel", Layout::Column, panel_children)
            .with_size(Size::Fixed(470.0))
            .with_padding(34.0)
            .with_gap(14.0);

        // First row child sits at the start edge: right in Arabic,
        // left in English. The sprite takes the other side.
        Node::container(
            "root",
            Layout::Stack,
            vec![
                Node::image("bg", "bg_cafe_floor_night", true),
                Node::container("content", Layout::Row, vec![panel, sprite])
                    .with_padding(28.0)
                    .with_gap(10.0),
            ],
        )
    }

    fn with_placed<T>(
        &self,
        width: f32,
        height: f32,
        f: impl FnOnce(&[vn_ui::Placed<'_>]) -> T,
    ) -> T {
        let tree = self.tree();
        let placed = resolve(&tree, Rect::new(0.0, 0.0, width, height), self.direction());
        f(&placed)
    }

    fn activate(&mut self, id: &str) -> bool {
        // Returns true when the app should quit.
        match id {
            "new_game" => self.status = Some(self.t("menu.slice_soon")),
            "continue" => self.status = Some(self.t("menu.no_save")),
            "settings" => {
                self.screen = Screen::Settings;
                self.ui.focused = Some("language".to_string());
                self.status = None;
            }
            "back" => {
                self.screen = Screen::Main;
                self.ui.focused = Some("settings".to_string());
                self.status = None;
            }
            "language" => self.toggle_language(),
            "vol_down" => self.volume = self.volume.saturating_sub(10),
            "vol_up" => self.volume = (self.volume + 10).min(100),
            "quit" => return true,
            _ => {}
        }
        false
    }

    fn render(&mut self, frame: &mut [u32], width: u32, height: u32) {
        for px in frame.iter_mut() {
            *px = 0xFF0A2226;
        }
        let cmds = self.with_placed(width as f32, height as f32, |placed| {
            draw_list(placed, &self.theme, &self.ui, self.direction())
        });
        for cmd in cmds {
            match cmd {
                DrawCmd::Rect {
                    rect,
                    fill,
                    radius,
                    border,
                } => fill_rounded(frame, width, height, rect, fill, radius, border),
                DrawCmd::Image {
                    asset,
                    rect,
                    opacity,
                    cover,
                } => {
                    if let Some(image) = self.images.get(&asset).cloned() {
                        blit_image(frame, width, height, &image, rect, opacity, cover);
                    }
                }
                DrawCmd::Text {
                    text,
                    rect,
                    size,
                    color,
                    align,
                    direction,
                } => self.draw_text(
                    frame, width, height, &text, rect, size, color, align, direction,
                ),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        frame: &mut [u32],
        width: u32,
        height: u32,
        text: &str,
        rect: Rect,
        size: f32,
        color: Color,
        align: Align,
        direction: Direction,
    ) {
        let metrics = Metrics::new(size, size * 1.35);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(
            &mut self.font_system,
            Some(rect.w),
            Some(rect.h.max(size * 1.6)),
        );
        let attrs = Attrs::new().family(Family::SansSerif);
        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        // Measure shaped glyph bounds for alignment. cosmic-text
        // already right-positions RTL runs inside the buffer width,
        // so align by the actual glyph extents, not line width.
        let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                min_x = min_x.min(glyph.x);
                max_x = max_x.max(glyph.x + glyph.w);
            }
        }
        if min_x == f32::MAX {
            min_x = 0.0;
            max_x = 0.0;
        }
        let text_w = (max_x - min_x).max(0.0);
        let desired_left = match (align, direction) {
            (Align::Center, _) => rect.x + (rect.w - text_w).max(0.0) / 2.0,
            (Align::Start, Direction::Ltr) | (Align::End, Direction::Rtl) => rect.x + 6.0,
            (Align::Start, Direction::Rtl) | (Align::End, Direction::Ltr) => {
                rect.right() - text_w - 6.0
            }
        };
        let x = desired_left - min_x;
        let y = rect.y + (rect.h - size * 1.35).max(0.0) / 2.0;
        let text_color = TextColor::rgba(color.r, color.g, color.b, color.a);
        let (fw, fh) = (width as i32, height as i32);
        buffer.draw(
            &mut self.font_system,
            &mut self.swash,
            text_color,
            |gx, gy, gw, gh, glyph_color| {
                let alpha = glyph_color.a() as u32;
                if alpha == 0 {
                    return;
                }
                for dy in 0..gh as i32 {
                    for dx in 0..gw as i32 {
                        let px = x as i32 + gx + dx;
                        let py = y as i32 + gy + dy;
                        if px < 0 || py < 0 || px >= fw || py >= fh {
                            continue;
                        }
                        let idx = (py * fw + px) as usize;
                        frame[idx] = blend(
                            frame[idx],
                            glyph_color.r(),
                            glyph_color.g(),
                            glyph_color.b(),
                            alpha,
                        );
                    }
                }
            },
        );
    }
}

fn blend(dst: u32, r: u8, g: u8, b: u8, alpha: u32) -> u32 {
    let inv = 255 - alpha;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let out_r = (r as u32 * alpha + dr * inv) / 255;
    let out_g = (g as u32 * alpha + dg * inv) / 255;
    let out_b = (b as u32 * alpha + db * inv) / 255;
    0xFF00_0000 | (out_r << 16) | (out_g << 8) | out_b
}

fn fill_rounded(
    frame: &mut [u32],
    width: u32,
    height: u32,
    rect: Rect,
    fill: Color,
    radius: f32,
    border: Option<Color>,
) {
    let x0 = rect.x.max(0.0) as i32;
    let y0 = rect.y.max(0.0) as i32;
    let x1 = rect.right().min(width as f32) as i32;
    let y1 = rect.bottom().min(height as f32) as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            // Rounded-corner mask.
            let cx = if (px as f32) < rect.x + radius {
                rect.x + radius
            } else if (px as f32) > rect.right() - radius {
                rect.right() - radius
            } else {
                px as f32
            };
            let cy = if (py as f32) < rect.y + radius {
                rect.y + radius
            } else if (py as f32) > rect.bottom() - radius {
                rect.bottom() - radius
            } else {
                py as f32
            };
            let dist2 = (px as f32 - cx).powi(2) + (py as f32 - cy).powi(2);
            if dist2 > radius * radius {
                continue;
            }
            let on_border = (px as f32) < rect.x + 2.0
                || (px as f32) > rect.right() - 3.0
                || (py as f32) < rect.y + 2.0
                || (py as f32) > rect.bottom() - 3.0;
            let color = if on_border {
                border.unwrap_or(fill)
            } else {
                fill
            };
            let idx = (py * width as i32 + px) as usize;
            frame[idx] = blend(frame[idx], color.r, color.g, color.b, color.a as u32);
        }
    }
}

fn blit_image(
    frame: &mut [u32],
    width: u32,
    height: u32,
    image: &DecodedImage,
    rect: Rect,
    opacity: f32,
    cover: bool,
) {
    let aspect = image.width as f32 / image.height as f32;
    let dest = if cover {
        rect.cover_aspect(aspect)
    } else {
        rect.fit_aspect(aspect)
    };
    let x0 = dest.x.max(0.0) as i32;
    let y0 = dest.y.max(0.0) as i32;
    let x1 = dest.right().min(width as f32) as i32;
    let y1 = dest.bottom().min(height as f32) as i32;
    for py in y0..y1 {
        let v = (py as f32 - dest.y) / dest.h;
        let sy = ((v * image.height as f32) as u32).min(image.height - 1);
        for px in x0..x1 {
            let u = (px as f32 - dest.x) / dest.w;
            let sx = ((u * image.width as f32) as u32).min(image.width - 1);
            if let Some([r, g, b, a]) = image.pixel(sx, sy) {
                let alpha = (a as f32 * opacity) as u32;
                if alpha == 0 {
                    continue;
                }
                let idx = (py * width as i32 + px) as usize;
                frame[idx] = blend(frame[idx], r, g, b, alpha);
            }
        }
    }
}

struct Shell {
    app: App,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    cursor: (f32, f32),
}

impl Shell {
    fn redraw(&mut self) {
        let (Some(window), Some(surface)) = (self.window.clone(), self.surface.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        self.app.render(&mut buffer, size.width, size.height);
        let _ = buffer.present();
    }

    fn placed_ids(&self) -> Vec<String> {
        let Some(window) = &self.window else {
            return Vec::new();
        };
        let size = window.inner_size();
        self.app
            .with_placed(size.width as f32, size.height as f32, focus_order)
    }

    fn hit(&self, x: f32, y: f32) -> Option<String> {
        let window = self.window.as_ref()?;
        let size = window.inner_size();
        self.app
            .with_placed(size.width as f32, size.height as f32, |placed| {
                hit_test(placed, x, y)
            })
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("مقهى آخر الليل — Last Night Café")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        let window = Rc::new(event_loop.create_window(attrs).expect("create window"));
        let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        let surface =
            softbuffer::Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.window = Some(window);
        self.surface = Some(surface);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(_) => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let hit = self.hit(self.cursor.0, self.cursor.1);
                if hit != self.app.ui.hovered {
                    self.app.ui.hovered = hit.clone();
                    if hit.is_some() {
                        self.app.ui.focused = hit;
                    }
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let hit = self.hit(self.cursor.0, self.cursor.1);
                match state {
                    ElementState::Pressed => self.app.ui.pressed = hit,
                    ElementState::Released => {
                        let pressed = self.app.ui.pressed.take();
                        if pressed.is_some() && pressed == hit {
                            if let Some(id) = hit {
                                self.app.ui.focused = Some(id.clone());
                                if self.app.activate(&id) {
                                    event_loop.exit();
                                    return;
                                }
                            }
                        }
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                let mut quit = false;
                match logical_key {
                    Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::Tab) => {
                        let order = self.placed_ids();
                        self.app.ui.focused = move_focus(&order, self.app.ui.focused.as_deref(), 1);
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        let order = self.placed_ids();
                        self.app.ui.focused =
                            move_focus(&order, self.app.ui.focused.as_deref(), -1);
                    }
                    Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) => {
                        if let Some(id) = self.app.ui.focused.clone() {
                            quit = self.app.activate(&id);
                        }
                    }
                    Key::Named(NamedKey::Escape) => {
                        if self.app.screen == Screen::Settings {
                            quit = self.app.activate("back");
                        } else {
                            quit = true;
                        }
                    }
                    Key::Character(ref ch) if ch.eq_ignore_ascii_case("l") => {
                        self.app.toggle_language();
                    }
                    _ => {}
                }
                if quit {
                    event_loop.exit();
                    return;
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn screenshot(path: &str, english: bool) {
    let mut app = App::new();
    if english {
        app.localizer.set_locale(Locale::new("en"));
    }
    let (width, height) = (1280u32, 720u32);
    let mut frame = vec![0u32; (width * height) as usize];
    app.render(&mut frame, width, height);
    let mut rgba = Vec::with_capacity(frame.len() * 4);
    for px in frame {
        rgba.extend_from_slice(&[
            ((px >> 16) & 0xff) as u8,
            ((px >> 8) & 0xff) as u8,
            (px & 0xff) as u8,
            255,
        ]);
    }
    let image = image::RgbaImage::from_raw(width, height, rgba).expect("framebuffer");
    image.save(path).expect("save screenshot");
    println!("screenshot saved: {path} ({width}x{height})");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--screenshot") {
        let path = args.get(pos + 1).map(String::as_str).unwrap_or("menu.png");
        screenshot(path, args.iter().any(|a| a == "--en"));
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut shell = Shell {
        app: App::new(),
        window: None,
        surface: None,
        cursor: (0.0, 0.0),
    };
    event_loop.run_app(&mut shell).expect("run app");
}
