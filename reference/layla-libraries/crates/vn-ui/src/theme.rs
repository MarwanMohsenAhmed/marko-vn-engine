//! Our own theme (architecture v2 stage 3): one data value the game
//! pack supplies — colours, font names, corner radius, dialogue
//! geometry — instead of cloning the source game's GUI chrome.
//! Shells read the theme; no screen hard-codes a colour.

/// RGBA colour, 0..=255 per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self { Color(r, g, b, 255) }
    /// `#rrggbb` / `#rrggbbaa` for shell wire formats.
    pub fn to_hex(self) -> String {
        if self.3 == 255 {
            format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.0, self.1, self.2, self.3)
        }
    }
}

/// Text direction a screen lays out in. Arabic is RTL-native:
/// dialogue/name/choices align to the right and the shell shapes
/// logical-order text; LTR languages mirror back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Ltr, Rtl }

impl Direction {
    pub fn for_language(code: &str) -> Direction {
        match code {
            "ar" | "fa" | "ur" | "he" => Direction::Rtl,
            _ => Direction::Ltr,
        }
    }
    pub fn is_rtl(self) -> bool { self == Direction::Rtl }
    /// Horizontal anchor fraction for dialogue text: right in RTL.
    pub fn text_anchor_x(self) -> f32 { if self.is_rtl() { 1.0 } else { 0.0 } }
}

/// The whole look in one value. Defaults are *our* design (deep
/// ink panels, warm accent), deliberately not the source GUI.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub panel: Color,
    pub panel_alpha: u8,
    pub accent: Color,
    pub text: Color,
    pub muted_text: Color,
    pub font_regular: String,
    pub font_bold: String,
    pub corner_radius_px: f32,
    /// Dialogue box height as a fraction of stage height.
    pub dialogue_height_frac: f32,
    pub direction: Direction,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            panel: Color::rgb(0x14, 0x18, 0x24),
            panel_alpha: 215,
            accent: Color::rgb(0xe8, 0xb4, 0x4a),
            text: Color::rgb(0xf2, 0xee, 0xe4),
            muted_text: Color::rgb(0xa8, 0xa2, 0x94),
            font_regular: "Tajawal-Regular".into(),
            font_bold: "Tajawal-Bold".into(),
            corner_radius_px: 14.0,
            dialogue_height_frac: 0.24,
            direction: Direction::Rtl,
        }
    }
}

impl Theme {
    pub fn for_language(code: &str) -> Theme {
        Theme { direction: Direction::for_language(code), ..Theme::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction_and_hex() {
        assert_eq!(Direction::for_language("ar"), Direction::Rtl);
        assert_eq!(Direction::for_language("en"), Direction::Ltr);
        assert_eq!(Direction::Rtl.text_anchor_x(), 1.0);
        assert_eq!(Color::rgb(0xe8, 0xb4, 0x4a).to_hex(), "#e8b44a");
        assert_eq!(Theme::for_language("ar").direction, Direction::Rtl);
    }
}
