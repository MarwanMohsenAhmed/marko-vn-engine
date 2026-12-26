//! Built-in data-driven classic VN meta-screen templates (`Sprint 5`).
//!
//! Provides ready-to-edit [`UiDoc`] presets for:
//! - Dialogue HUD
//! - Main Menu
//! - Save / Load Slots
//! - Backlog / History
//! - Preferences (BGM/SFX/Voice sliders, text speed, RTL/LTR auto-mirror)
//! - CG / Music Gallery

use crate::ui_doc::{UiDoc, UiNodeDoc, UiSizeMode};

/// Available starter screen templates selectable in the UI Designer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenTemplate {
    /// Classic bottom-anchored dialogue box.
    Dialogue,
    /// Title / Main Menu screen.
    MainMenu,
    /// Save / Load slot grid screen.
    SaveLoad,
    /// Scrollable Backlog / History screen.
    Backlog,
    /// Audio, text speed & language Preferences screen.
    Preferences,
    /// CG & Music Gallery screen.
    Gallery,
}

impl ScreenTemplate {
    /// Ordered list of all built-in templates.
    pub const ALL: [Self; 6] = [
        Self::Dialogue,
        Self::MainMenu,
        Self::SaveLoad,
        Self::Backlog,
        Self::Preferences,
        Self::Gallery,
    ];

    /// Display label for dropdown menus.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dialogue => "Dialogue",
            Self::MainMenu => "Main Menu",
            Self::SaveLoad => "Save / Load",
            Self::Backlog => "Backlog",
            Self::Preferences => "Preferences",
            Self::Gallery => "Gallery",
        }
    }

    /// Default filename under `ui/screens/`.
    #[must_use]
    pub const fn filename(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue.json",
            Self::MainMenu => "main_menu.json",
            Self::SaveLoad => "save_load.json",
            Self::Backlog => "backlog.json",
            Self::Preferences => "preferences.json",
            Self::Gallery => "gallery.json",
        }
    }

    /// Builds a clean editable [`UiDoc`] matching this template.
    #[must_use]
    pub fn build(self) -> UiDoc {
        match self {
            Self::Dialogue => UiDoc::default_dialogue_screen(),
            Self::MainMenu => build_main_menu(),
            Self::SaveLoad => build_save_load(),
            Self::Backlog => build_backlog(),
            Self::Preferences => build_preferences(),
            Self::Gallery => build_gallery(),
        }
    }
}

fn root_doc(children: Vec<UiNodeDoc>) -> UiDoc {
    let mut root = UiNodeDoc::default_of_kind("root", "container");
    root.padding = 32.0;
    root.gap = 14.0;
    root.children = children;
    UiDoc::from_root(root)
}

fn label(id: &str, text: &str, font_size: f32, align: &str) -> UiNodeDoc {
    let mut n = UiNodeDoc::default_of_kind(id, "label");
    n.text = text.to_string();
    n.font_size = font_size;
    n.align = align.to_string();
    n.size_val = font_size * 1.6;
    n
}

fn button(id: &str, text: &str) -> UiNodeDoc {
    let mut n = UiNodeDoc::default_of_kind(id, "button");
    n.text = text.to_string();
    n.size_val = 48.0;
    n
}

fn build_main_menu() -> UiDoc {
    let mut card = UiNodeDoc::default_of_kind("menu_panel", "panel");
    card.size_mode = UiSizeMode::Flex;
    card.size_val = 1.0;
    card.padding = 32.0;
    card.gap = 14.0;
    card.radius = 12.0;
    card.children = vec![
        label("title", "game.title", 42.0, "center"),
        UiNodeDoc::default_of_kind("rule_top", "rule"),
        button("btn_new_game", "New Game"),
        button("btn_continue", "Continue"),
        button("btn_load", "Load Game"),
        button("btn_gallery", "Gallery"),
        button("btn_prefs", "Preferences"),
        button("btn_quit", "Quit"),
    ];
    root_doc(vec![card])
}

fn build_save_load() -> UiDoc {
    let mut row = UiNodeDoc::default_of_kind("slots_row", "container");
    row.layout = "row".to_string();
    row.size_mode = UiSizeMode::Flex;
    row.size_val = 1.0;
    row.gap = 16.0;
    for i in 1..=3 {
        let mut slot = UiNodeDoc::default_of_kind(format!("slot_{i}"), "panel");
        slot.size_mode = UiSizeMode::Flex;
        slot.size_val = 1.0;
        slot.padding = 16.0;
        slot.gap = 10.0;
        slot.children = vec![
            label(
                &format!("slot_{i}_title"),
                &format!("Slot {i}"),
                20.0,
                "start",
            ),
            UiNodeDoc::default_of_kind(format!("slot_{i}_thumb"), "image"),
            button(&format!("slot_{i}_action"), "Save / Load"),
        ];
        row.children.push(slot);
    }
    root_doc(vec![
        label("hdr", "Save / Load", 28.0, "start"),
        row,
        button("btn_back", "Back"),
    ])
}

fn build_backlog() -> UiDoc {
    let mut scroll = UiNodeDoc::default_of_kind("backlog_scroll", "scroll_view");
    scroll.size_mode = UiSizeMode::Flex;
    scroll.size_val = 1.0;
    scroll.padding = 16.0;
    scroll.gap = 10.0;
    for i in 1..=4 {
        let mut entry = UiNodeDoc::default_of_kind(format!("entry_{i}"), "panel");
        entry.size_val = 84.0;
        entry.padding = 12.0;
        entry.children = vec![
            label(&format!("spk_{i}"), "actor.hosny.name", 16.0, "start"),
            label(&format!("txt_{i}"), "story.open.greeting", 18.0, "start"),
        ];
        scroll.children.push(entry);
    }
    root_doc(vec![
        label("hdr", "History / Backlog", 28.0, "start"),
        scroll,
        button("btn_close", "Close"),
    ])
}

fn build_preferences() -> UiDoc {
    let mut panel = UiNodeDoc::default_of_kind("prefs_panel", "panel");
    panel.size_mode = UiSizeMode::Flex;
    panel.size_val = 1.0;
    panel.padding = 24.0;
    panel.gap = 12.0;

    let mut toggle_rtl = UiNodeDoc::default_of_kind("toggle_rtl", "toggle");
    toggle_rtl.text = "Auto RTL/LTR Mirror".to_string();
    toggle_rtl.checked = true;

    let mut toggle_skip = UiNodeDoc::default_of_kind("toggle_skip_read", "toggle");
    toggle_skip.text = "Skip Read Lines Only".to_string();
    toggle_skip.checked = true;

    panel.children = vec![
        label("hdr", "Preferences", 28.0, "start"),
        label("bgm_lbl", "BGM Volume", 18.0, "start"),
        UiNodeDoc::default_of_kind("slider_bgm", "slider"),
        label("sfx_lbl", "SFX Volume", 18.0, "start"),
        UiNodeDoc::default_of_kind("slider_sfx", "slider"),
        label("voice_lbl", "Voice Volume", 18.0, "start"),
        UiNodeDoc::default_of_kind("slider_voice", "slider"),
        label("speed_lbl", "Text Speed", 18.0, "start"),
        UiNodeDoc::default_of_kind("slider_speed", "slider"),
        toggle_rtl,
        toggle_skip,
        button("btn_back", "Back"),
    ];
    root_doc(vec![panel])
}

fn build_gallery() -> UiDoc {
    let mut grid = UiNodeDoc::default_of_kind("gallery_row", "container");
    grid.layout = "row".to_string();
    grid.size_mode = UiSizeMode::Flex;
    grid.size_val = 1.0;
    grid.gap = 14.0;
    for asset in ["bg_cafe_day", "bg_market_day"] {
        let mut card = UiNodeDoc::default_of_kind(format!("cg_{asset}"), "panel");
        card.size_mode = UiSizeMode::Flex;
        card.size_val = 1.0;
        card.padding = 12.0;
        let mut img = UiNodeDoc::default_of_kind(format!("img_{asset}"), "image");
        img.asset = asset.to_string();
        img.size_mode = UiSizeMode::Flex;
        img.size_val = 1.0;
        card.children = vec![img, label(&format!("lbl_{asset}"), asset, 16.0, "center")];
        grid.children.push(card);
    }
    root_doc(vec![
        label("hdr", "CG & Music Gallery", 28.0, "start"),
        grid,
        button("btn_back", "Back"),
    ])
}
