//! Multilingual font registration for `egui` so Arabic (RTL), French/European
//! Latin accents, Chinese (CJK), Japanese, Korean, Cyrillic, and symbols render
//! cleanly without tofu boxes (`□□□`).

use std::path::PathBuf;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

const BUNDLED_NOTO_NASKH_ARABIC: &[u8] =
    include_bytes!("../assets/fonts/NotoNaskhArabic-Regular.ttf");

/// Registers bundled and available system multilingual fallback fonts into `ctx`.
///
/// Order matters:
/// 1. Default `egui` Latin fonts stay primary for crisp UI chrome.
/// 2. Bundled `NotoNaskhArabic-Regular.ttf` guarantees Arabic RTL joining even on
///    fresh Linux/CI machines with zero OS Arabic fonts installed.
/// 3. System Arabic / BiDi / European Extended / CJK fonts follow for full coverage
///    across French, Simplified/Traditional Chinese, Japanese, Korean, Cyrillic, etc.
pub fn install_multilingual_fonts(ctx: &egui::Context) -> usize {
    let mut fonts = FontDefinitions::default();
    let mut loaded = 0usize;

    // Register bundled Arabic font first so every platform renders Arabic without tofu.
    fonts.font_data.insert(
        "bundled_noto_naskh_arabic".to_string(),
        Arc::new(FontData::from_static(BUNDLED_NOTO_NASKH_ARABIC)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push("bundled_noto_naskh_arabic".to_string());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("bundled_noto_naskh_arabic".to_string());
    loaded += 1;

    for (name, path) in candidate_system_fonts() {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push(name.to_string());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push(name.to_string());
            loaded += 1;
        }
    }

    ctx.set_fonts(fonts);
    loaded
}

fn candidate_system_fonts() -> Vec<(&'static str, PathBuf)> {
    #[cfg(target_os = "windows")]
    {
        let root = PathBuf::from(r"C:\Windows\Fonts");
        vec![
            ("sys_segoe_ui", root.join("segoeui.ttf")),
            ("sys_tahoma", root.join("tahoma.ttf")),
            ("sys_arial", root.join("arial.ttf")),
            ("sys_yahei_cjk", root.join("msyh.ttc")),
            ("sys_yugothic_jp", root.join("YuGothR.ttc")),
            ("sys_malgun_kr", root.join("malgun.ttf")),
            ("sys_nirmala", root.join("Nirmala.ttf")),
            ("sys_symbols", root.join("seguisym.ttf")),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            (
                "sys_sf_arabic",
                PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
            ),
            (
                "sys_geez_fallback",
                PathBuf::from("/System/Library/Fonts/Supplemental/Tahoma.ttf"),
            ),
            (
                "sys_pingfang_cjk",
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            ),
            (
                "sys_hiragino_jp",
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            ),
        ]
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        vec![
            (
                "sys_noto_arabic",
                PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf"),
            ),
            (
                "sys_dejavu",
                PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            ),
            (
                "sys_noto_cjk",
                PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
            ),
        ]
    }
}
