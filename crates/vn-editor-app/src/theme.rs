//! Unity 6 Dark-inspired palette, spacing, and `egui_dock` tab bar styling.

use egui::{Color32, CornerRadius, Margin, Stroke, Visuals};
use egui_dock::Style as DockStyle;

/// Unity outer window / tab well dark grey (`#282828`).
pub const BG_WELL: Color32 = Color32::from_rgb(40, 40, 40);
/// Unity main panel background grey (`#383838`).
pub const BG_PANEL: Color32 = Color32::from_rgb(56, 56, 56);
/// Unity input / button resting grey (`#2A2A2A`).
pub const BG_INPUT: Color32 = Color32::from_rgb(42, 42, 42);
/// Unity raised toolbar / button grey (`#585858`).
pub const BG_WIDGET: Color32 = Color32::from_rgb(88, 88, 88);
/// Unity button hover grey (`#676767`).
pub const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(103, 103, 103);
/// Unity button active/pressed grey (`#4E4E4E`).
pub const BG_WIDGET_ACTIVE: Color32 = Color32::from_rgb(78, 78, 78);
/// Unity hairline border (`#1E1E1E`).
pub const BORDER_DARK: Color32 = Color32::from_rgb(30, 30, 30);
/// Unity subtle internal separator (`#242424`).
pub const BORDER_MID: Color32 = Color32::from_rgb(36, 36, 36);
/// Unity selection blue (`#2C5D87`).
pub const UNITY_BLUE: Color32 = Color32::from_rgb(44, 93, 135);
/// Unity bright active accent blue (`#4C8FD6`).
pub const UNITY_BLUE_BRIGHT: Color32 = Color32::from_rgb(76, 143, 214);
/// Primary crisp text (`#DCDCDC`).
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(220, 220, 220);
/// Muted secondary text (`#A0A0A0`).
pub const TEXT_MUTED: Color32 = Color32::from_rgb(160, 160, 160);
/// Status OK green.
pub const STATUS_OK: Color32 = Color32::from_rgb(95, 198, 118);
/// Status warning amber.
pub const STATUS_WARN: Color32 = Color32::from_rgb(232, 182, 72);
/// Status error red.
pub const STATUS_ERR: Color32 = Color32::from_rgb(232, 86, 86);

/// Applies the Unity Dark look & feel globally to `ctx`.
pub fn apply_unity_dark_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();

    visuals.window_fill = BG_PANEL;
    visuals.panel_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = Color32::from_rgb(48, 48, 48);
    visuals.window_corner_radius = CornerRadius::same(3);
    visuals.menu_corner_radius = CornerRadius::same(3);
    visuals.window_stroke = Stroke::new(1.0, BORDER_DARK);

    // Selection / focus accent (Unity Blue).
    visuals.selection.bg_fill = UNITY_BLUE;
    visuals.selection.stroke = Stroke::new(1.0, UNITY_BLUE_BRIGHT);
    visuals.hyperlink_color = UNITY_BLUE_BRIGHT;

    // Non-interactive borders & labels.
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_MID);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(2);

    // Resting buttons & inputs.
    visuals.widgets.inactive.bg_fill = BG_WIDGET;
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(72, 72, 72);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_DARK);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    // Hover state.
    visuals.widgets.hovered.bg_fill = BG_WIDGET_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_WIDGET_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(130, 130, 130));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    // Active / pressed state.
    visuals.widgets.active.bg_fill = UNITY_BLUE;
    visuals.widgets.active.weak_bg_fill = BG_WIDGET_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, UNITY_BLUE_BRIGHT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);

    // Open combo box / menu.
    visuals.widgets.open.bg_fill = BG_WIDGET_ACTIVE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, UNITY_BLUE_BRIGHT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);

    ctx.set_visuals(visuals);

    // Tighter Unity-like density & crisp spacing.
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.window_margin = Margin::same(6);
        style.spacing.indent = 14.0;
        style.spacing.scroll.bar_width = 8.0;
    });
}

/// Builds a seamless Unity Pro dark tab bar style for `egui_dock`.
pub fn unity_dock_style(egui_style: &egui::Style) -> DockStyle {
    let mut style = DockStyle::from_egui(egui_style);

    style.main_surface_border_stroke = Stroke::new(1.0, BORDER_DARK);
    style.main_surface_border_rounding = CornerRadius::ZERO;

    // Sharp 2px dark dock splitters like Unity.
    style.separator.width = 2.0;
    style.separator.extra_interact_width = 4.0;
    style.separator.color_idle = BORDER_DARK;
    style.separator.color_hovered = UNITY_BLUE_BRIGHT;
    style.separator.color_dragged = UNITY_BLUE_BRIGHT;

    // Seamless tab strip blending into `#383838` panel body.
    style.tab_bar.bg_fill = BG_WELL;
    style.tab_bar.height = 24.0;
    style.tab_bar.corner_radius = CornerRadius::ZERO;
    style.tab_bar.hline_color = BORDER_DARK;
    style.tab_bar.fill_tab_bar = true;

    style.tab.spacing = 4.0;
    style.tab.active.bg_fill = BG_PANEL;
    style.tab.active.text_color = Color32::WHITE;
    style.tab.active.outline_color = BORDER_DARK;
    style.tab.active.corner_radius = CornerRadius::same(2);

    style.tab.inactive.bg_fill = Color32::from_rgb(46, 46, 46);
    style.tab.inactive.text_color = TEXT_MUTED;
    style.tab.inactive.outline_color = BORDER_DARK;
    style.tab.inactive.corner_radius = CornerRadius::same(2);

    style.tab.focused.bg_fill = BG_PANEL;
    style.tab.focused.text_color = Color32::WHITE;
    style.tab.focused.outline_color = UNITY_BLUE_BRIGHT;
    style.tab.focused.corner_radius = CornerRadius::same(2);

    style.tab.hovered.bg_fill = Color32::from_rgb(66, 66, 66);
    style.tab.hovered.text_color = Color32::WHITE;
    style.tab.hovered.outline_color = BORDER_DARK;
    style.tab.hovered.corner_radius = CornerRadius::same(2);

    style.tab.tab_body.bg_fill = BG_PANEL;
    style.tab.tab_body.stroke = Stroke::new(1.0, BORDER_DARK);
    style.tab.tab_body.corner_radius = CornerRadius::ZERO;
    style.tab.tab_body.inner_margin = Margin::same(6);

    style
}
