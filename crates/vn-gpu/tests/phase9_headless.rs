//! Phase 9 headless integration tests for `vn-gpu`.

use vn_gpu::GpuRenderer;
use vn_media::DecodedImage;
use vn_ui::{Align, Color, Direction, DrawCmd, Rect};

fn require_adapter() -> bool {
    std::env::var("VN_GPU_REQUIRE_ADAPTER")
        .map(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

fn headless(width: u32, height: u32, fonts: Vec<Vec<u8>>) -> Option<GpuRenderer> {
    match GpuRenderer::new_headless_with_fonts(width, height, fonts) {
        Ok(g) => Some(g),
        Err(e) => {
            if require_adapter() {
                panic!("VN_GPU_REQUIRE_ADAPTER is set, but no GPU adapter was available: {e}");
            }
            eprintln!("skipping GPU integration test (no adapter): {e}");
            None
        }
    }
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

fn load_arabic_font() -> Option<Vec<u8>> {
    let candidates = [
        "/usr/share/fonts/truetype/noto/NotoKufiArabic-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

#[test]
fn cover_uv_crop_tall_image_no_vertical_bleed() {
    let Some(mut gpu) = headless(160, 200, vec![]) else {
        return;
    };
    // 50x200 tall image: top 50px red, middle 100px blue, bottom 50px green.
    let (img_w, img_h) = (50u32, 200u32);
    let mut data = Vec::with_capacity((img_w * img_h * 4) as usize);
    for y in 0..img_h {
        let px = if y < 50 {
            [255, 0, 0, 255]
        } else if y < 150 {
            [0, 0, 255, 255]
        } else {
            [0, 255, 0, 255]
        };
        for _x in 0..img_w {
            data.extend_from_slice(&px);
        }
    }
    gpu.try_ensure_image(
        "tall",
        &DecodedImage {
            width: img_w,
            height: img_h,
            rgba: data,
        },
    )
    .unwrap();

    let cmds = vec![DrawCmd::Image {
        asset: "tall".to_string(),
        rect: Rect::new(30.0, 50.0, 100.0, 100.0),
        opacity: 1.0,
        cover: true,
    }];
    let rgba = gpu
        .render_to_rgba(&cmds, Color::rgb(0, 0, 0), 160, 200)
        .unwrap();

    let center = pixel(&rgba, 160, 80, 100);
    assert!(
        center[2] > 220 && center[0] < 20 && center[1] < 20,
        "expected blue middle band inside tall cover crop, got {center:?}"
    );
    // Above and below destination rect must remain clear black (zero bleed).
    for &(x, y) in &[
        (80, 10),
        (80, 48),
        (80, 152),
        (80, 190),
        (10, 100),
        (150, 100),
    ] {
        assert_eq!(pixel(&rgba, 160, x, y), [0, 0, 0, 255]);
    }
}

#[test]
fn hostile_unbalanced_clips_non_finite_rects_and_zero_viewport_never_panic() {
    let Some(mut gpu) = headless(0, 0, vec![]) else {
        return;
    };
    let cmds = vec![
        DrawCmd::PopClip,
        DrawCmd::PopClip,
        DrawCmd::PushClip {
            rect: Rect::new(f32::NAN, f32::INFINITY, -10.0, f32::NEG_INFINITY),
        },
        DrawCmd::simple_rect(
            Rect::new(0.0, 0.0, 50.0, 50.0),
            Color::rgb(255, 0, 0),
            0.0,
            None,
        ),
        DrawCmd::PopClip,
        DrawCmd::Image {
            asset: "missing".to_string(),
            rect: Rect::new(f32::NAN, 0.0, -5.0, 10.0),
            opacity: 1.0,
            cover: true,
        },
        DrawCmd::Text {
            text: "hi".to_string(),
            rect: Rect::new(0.0, 0.0, f32::NAN, f32::INFINITY),
            size: f32::NAN,
            color: Color::rgb(255, 255, 255),
            align: Align::Start,
            direction: Direction::Ltr,
            reveal_clusters: None,
        },
    ];
    let rgba = gpu
        .render_to_rgba(&cmds, Color::rgb(12, 34, 56), 0, 0)
        .unwrap();
    assert_eq!(rgba.len(), 4);
}

#[test]
fn text_cache_r8_lru_evicts_least_recently_used_entry() {
    let Some(font_bytes) = load_arabic_font() else {
        eprintln!("skipping text cache LRU test (no font found on host)");
        return;
    };
    let Some(mut gpu) = headless(200, 80, vec![font_bytes]) else {
        return;
    };
    let mk_cmd = |s: &str| {
        vec![DrawCmd::Text {
            text: s.to_string(),
            rect: Rect::new(10.0, 10.0, 120.0, 40.0),
            size: 20.0,
            color: Color::rgb(255, 255, 255),
            align: Align::Start,
            direction: Direction::Ltr,
            reveal_clusters: None,
        }]
    };
    let clear = Color::rgb(0, 0, 0);

    // Render one entry to measure its exact R8 byte size.
    gpu.render_offscreen_sync(&mk_cmd("alpha"), clear, 200, 80);
    let one_entry_bytes = gpu.text_cache_bytes();
    assert!(one_entry_bytes > 0);
    // R8 is 1 byte/pixel; for ~108x32 it should be well under 16 KiB (4x smaller than RGBA8).
    assert!(
        one_entry_bytes < 16 * 1024,
        "expected compact R8 texture, got {one_entry_bytes} bytes"
    );

    // Budget for exactly 2 entries.
    gpu.set_text_cache_budget(one_entry_bytes * 2);
    gpu.render_offscreen_sync(&mk_cmd("beta"), clear, 200, 80);
    assert_eq!(gpu.text_cache_len(), 2);

    // Touch "alpha", then insert "gamma" -> "beta" must be evicted, length stays 2.
    gpu.render_offscreen_sync(&mk_cmd("alpha"), clear, 200, 80);
    gpu.render_offscreen_sync(&mk_cmd("gamma"), clear, 200, 80);
    assert_eq!(gpu.text_cache_len(), 2);
    assert!(gpu.text_cache_bytes() <= one_entry_bytes * 2);

    // Re-rendering "alpha" must be a cache hit (no change in cache len or bytes).
    let bytes_before = gpu.text_cache_bytes();
    gpu.render_offscreen_sync(&mk_cmd("alpha"), clear, 200, 80);
    assert_eq!(gpu.text_cache_len(), 2);
    assert_eq!(gpu.text_cache_bytes(), bytes_before);
}

#[test]
fn arabic_lam_alef_ligature_reveal_is_cluster_stable() {
    let Some(font_bytes) = load_arabic_font() else {
        eprintln!("skipping Arabic ligature test (no Arabic TTF found on host)");
        return;
    };
    let Some(mut gpu) = headless(300, 100, vec![font_bytes]) else {
        return;
    };
    // Escaped Arabic word containing Lam-Alef ligature ("\u{0633}\u{0644}\u{0627}\u{0645}").
    let salam = "\u{0633}\u{0644}\u{0627}\u{0645}";
    let cmd = vec![DrawCmd::Text {
        text: salam.to_string(),
        rect: Rect::new(20.0, 20.0, 260.0, 60.0),
        size: 30.0,
        color: Color::rgb(255, 255, 255),
        align: Align::Start,
        direction: Direction::Rtl,
        reveal_clusters: None,
    }];
    let clear = Color::rgb(0, 0, 0);

    let r1 = gpu
        .render_to_rgba_with_reveals(&cmd, &[(0, 1)], clear, 300, 100)
        .unwrap();
    let layout_count_after_1 = gpu.layout_cache_len();
    let text_count_after_1 = gpu.text_cache_len();
    let r2 = gpu
        .render_to_rgba_with_reveals(&cmd, &[(0, 2)], clear, 300, 100)
        .unwrap();
    assert_eq!(
        gpu.layout_cache_len(),
        layout_count_after_1,
        "layout cache must not grow across typewriter reveal steps"
    );
    assert_eq!(
        gpu.text_cache_len(),
        text_count_after_1,
        "text cache must not grow across typewriter reveal steps"
    );
    let rfull = gpu
        .render_to_rgba_with_reveals(&cmd, &[], clear, 300, 100)
        .unwrap();

    let count_lit = |buf: &[u8]| -> usize {
        buf.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 40)
            .count()
    };
    let c1 = count_lit(&r1);
    let c2 = count_lit(&r2);
    let cfull = count_lit(&rfull);
    assert!(c1 > 0, "reveal=1 must render first glyph");
    assert!(c2 >= c1, "reveal=2 ({c2}) must be >= reveal=1 ({c1})");
    assert!(cfull >= c2, "full ({cfull}) must be >= reveal=2 ({c2})");

    // Every lit pixel in r2 must remain lit in rfull at the exact same position.
    for (p2, pf) in r2
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rfull.as_chunks::<4>().0.iter())
    {
        if p2[0] > 40 {
            assert!(
                pf[0] > 40,
                "ligature reveal pixel shifted or disappeared between partial and full render"
            );
        }
    }
}

#[test]
fn rgba_equality_reveal_some_total_matches_none() {
    let Some(font_bytes) = load_arabic_font() else {
        eprintln!("skipping reveal RGBA equality test (no Arabic TTF found on host)");
        return;
    };
    let Some(mut gpu) = headless(360, 120, vec![font_bytes]) else {
        return;
    };
    // Escaped Arabic with tashkeel + Lam-Alef ligature + mixed digits/Latin.
    let text = "\u{0633}\u{0644}\u{0627}\u{0645}\u{064c} 500 VIP";
    let total_clusters = text.chars().count();
    let clear = Color::rgb(12, 16, 24);

    let cmd_none = vec![DrawCmd::Text {
        text: text.to_string(),
        rect: Rect::new(20.0, 20.0, 320.0, 80.0),
        size: 28.0,
        color: Color::rgb(255, 255, 255),
        align: Align::Start,
        direction: Direction::Rtl,
        reveal_clusters: None,
    }];
    let cmd_some_total = vec![DrawCmd::Text {
        text: text.to_string(),
        rect: Rect::new(20.0, 20.0, 320.0, 80.0),
        size: 28.0,
        color: Color::rgb(255, 255, 255),
        align: Align::Start,
        direction: Direction::Rtl,
        reveal_clusters: Some(total_clusters),
    }];

    let rgba_none = gpu.render_to_rgba(&cmd_none, clear, 360, 120).unwrap();
    let rgba_some_cmd = gpu
        .render_to_rgba(&cmd_some_total, clear, 360, 120)
        .unwrap();
    let rgba_some_override = gpu
        .render_to_rgba_with_reveals(&cmd_none, &[(0, total_clusters)], clear, 360, 120)
        .unwrap();

    assert_eq!(
        rgba_some_cmd, rgba_none,
        "DrawCmd::Text with reveal_clusters=Some(total) must produce byte-identical RGBA to None"
    );
    assert_eq!(
        rgba_some_override, rgba_none,
        "render_to_rgba_with_reveals(Some(total)) must produce byte-identical RGBA to None"
    );
}
