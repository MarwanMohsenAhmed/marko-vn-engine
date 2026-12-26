//! Hostile test suite for Phase 8 (`vn-ui`).
//!
//! Covers:
//! - RTL/LTR mirror symmetry (icon-buttons with `Align::Start`, sliders, progress bars, toggles).
//! - ScrollView `hit_test` clipping (scrolled-out and partially clipped hits ignored, nested clips).
//! - Balanced `PushClip` / `PopClip` commands (empty, nested, interleaved, disjoint).
//! - Slider and ProgressBar `NaN` / `±Inf` / degenerate-range clamping.

use vn_ui::{
    draw_list, focus_order, hit_test, resolve, resolve_with_safe_area, slider_clamp, slider_ratio,
    slider_value_from_x, Align, ButtonStyle, Direction, DrawCmd, Icon, Layout, Node, Rect,
    SafeAreaInsets, Size, Theme, UiState, Widget,
};

const EPS: f32 = 1e-4;

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

fn assert_rect_finite(r: Rect) {
    assert!(
        r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite(),
        "non-finite rect: {r:?}"
    );
    assert!(r.w >= 0.0 && r.h >= 0.0, "negative rect size: {r:?}");
}

fn assert_all_cmds_finite(cmds: &[DrawCmd]) {
    for cmd in cmds {
        match cmd {
            DrawCmd::PushClip { rect } => assert_rect_finite(*rect),
            DrawCmd::PopClip => {}
            DrawCmd::Rect { rect, .. } => assert_rect_finite(*rect),
            DrawCmd::Image { rect, opacity, .. } => {
                assert_rect_finite(*rect);
                assert!(opacity.is_finite());
            }
            DrawCmd::Text { rect, size, .. } => {
                assert_rect_finite(*rect);
                assert!(size.is_finite());
            }
            DrawCmd::Icon { cx, cy, size, .. } => {
                assert!(cx.is_finite() && cy.is_finite() && size.is_finite());
            }
        }
    }
}

fn assert_clips_balanced(cmds: &[DrawCmd]) -> (usize, usize) {
    let mut depth: isize = 0;
    let mut pushes = 0usize;
    let mut pops = 0usize;
    let mut stack: Vec<Rect> = Vec::new();
    for cmd in cmds {
        match cmd {
            DrawCmd::PushClip { rect } => {
                assert_rect_finite(*rect);
                if let Some(parent) = stack.last() {
                    // Nested clip must never expand outside its parent clip.
                    assert!(
                        rect.x >= parent.x - EPS
                            && rect.y >= parent.y - EPS
                            && rect.right() <= parent.right() + EPS
                            && rect.bottom() <= parent.bottom() + EPS,
                        "child clip {rect:?} escaped parent clip {parent:?}"
                    );
                }
                stack.push(*rect);
                depth += 1;
                pushes += 1;
            }
            DrawCmd::PopClip => {
                depth -= 1;
                assert!(depth >= 0, "PopClip underflow: more pops than pushes");
                stack.pop();
                pops += 1;
            }
            _ => {}
        }
    }
    assert_eq!(depth, 0, "unclosed PushClip remaining: depth={depth}");
    assert_eq!(pushes, pops, "push/pop mismatch: {pushes} vs {pops}");
    (pushes, pops)
}

#[test]
fn hostile_rtl_ltr_icon_button_align_start_and_symmetry() {
    let styles = [
        ButtonStyle::Solid,
        ButtonStyle::Underline,
        ButtonStyle::Ghost,
    ];
    let widths = [64.0, 120.0, 260.0];
    let icons = [Icon::Save, Icon::Auto, Icon::Custom(7)];

    for &style in &styles {
        for &w in &widths {
            for &icon in &icons {
                let btn = Node::button("b", "\u{062D}\u{0641}\u{0638}", true)
                    .with_button_style(style)
                    .with_icon(icon)
                    .with_active(true)
                    .with_size(Size::Fixed(w));
                let view = Rect::new(20.0, 10.0, w, 48.0);
                let theme = Theme::parchment();

                let ltr_placed = resolve(&btn, view, Direction::Ltr);
                let rtl_placed = resolve(&btn, view, Direction::Rtl);
                let ltr_cmds = draw_list(&ltr_placed, &theme, &UiState::default(), Direction::Ltr);
                let rtl_cmds = draw_list(&rtl_placed, &theme, &UiState::default(), Direction::Rtl);

                let (ltr_cx, ltr_cy, ltr_isize) = ltr_cmds
                    .iter()
                    .find_map(|c| match c {
                        DrawCmd::Icon { cx, cy, size, .. } => Some((*cx, *cy, *size)),
                        _ => None,
                    })
                    .expect("LTR icon cmd");
                let (rtl_cx, rtl_cy, rtl_isize) = rtl_cmds
                    .iter()
                    .find_map(|c| match c {
                        DrawCmd::Icon { cx, cy, size, .. } => Some((*cx, *cy, *size)),
                        _ => None,
                    })
                    .expect("RTL icon cmd");

                // Exact vertical centering and horizontal mirror symmetry around view.
                assert!(approx_eq(ltr_isize, rtl_isize));
                assert!(approx_eq(ltr_cy, view.center().1));
                assert!(approx_eq(rtl_cy, view.center().1));
                assert!(
                    approx_eq(ltr_cx - view.x, view.right() - rtl_cx),
                    "icon cx not mirrored for style={style:?} w={w}: ltr={ltr_cx} rtl={rtl_cx}"
                );

                let (ltr_trect, ltr_align) = ltr_cmds
                    .iter()
                    .find_map(|c| match c {
                        DrawCmd::Text { rect, align, .. } => Some((*rect, *align)),
                        _ => None,
                    })
                    .expect("LTR text cmd");
                let (rtl_trect, rtl_align) = rtl_cmds
                    .iter()
                    .find_map(|c| match c {
                        DrawCmd::Text { rect, align, .. } => Some((*rect, *align)),
                        _ => None,
                    })
                    .expect("RTL text cmd");

                // Both LTR and RTL icon buttons MUST use Align::Start.
                assert_eq!(ltr_align, Align::Start);
                assert_eq!(rtl_align, Align::Start);

                // Text rects must be exact horizontal mirrors with identical dimensions.
                assert!(approx_eq(ltr_trect.w, rtl_trect.w));
                assert!(approx_eq(ltr_trect.y, rtl_trect.y));
                assert!(approx_eq(ltr_trect.h, rtl_trect.h));
                assert!(approx_eq(
                    ltr_trect.x - view.x,
                    view.right() - rtl_trect.right()
                ));
                assert!(approx_eq(
                    view.right() - ltr_trect.right(),
                    rtl_trect.x - view.x
                ));

                // Icon and text must not overlap.
                let ltr_icon_right = ltr_cx + ltr_isize * 0.5;
                assert!(
                    ltr_icon_right <= ltr_trect.x + EPS,
                    "LTR icon overlaps text: icon_right={ltr_icon_right} text_x={}",
                    ltr_trect.x
                );
                let rtl_icon_left = rtl_cx - rtl_isize * 0.5;
                assert!(
                    rtl_trect.right() <= rtl_icon_left + EPS,
                    "RTL text overlaps icon: text_right={} icon_left={rtl_icon_left}",
                    rtl_trect.right()
                );
            }
        }
    }
}

#[test]
fn hostile_rtl_ltr_slider_progress_toggle_symmetry() {
    let view = Rect::new(40.0, 20.0, 240.0, 40.0);
    let theme = Theme::default();

    // Slider symmetry across ratios.
    for &val in &[0.0f32, 25.0, 50.0, 75.0, 100.0] {
        let s = Node::slider("vol", val, 0.0, 100.0, true);
        let ltr_cmds = draw_list(
            &resolve(&s, view, Direction::Ltr),
            &theme,
            &UiState::default(),
            Direction::Ltr,
        );
        let rtl_cmds = draw_list(
            &resolve(&s, view, Direction::Rtl),
            &theme,
            &UiState::default(),
            Direction::Rtl,
        );
        assert_all_cmds_finite(&ltr_cmds);
        assert_all_cmds_finite(&rtl_cmds);

        let ltr_thumb = match ltr_cmds.last().unwrap() {
            DrawCmd::Rect { rect, .. } => *rect,
            other => panic!("expected thumb Rect, got {other:?}"),
        };
        let rtl_thumb = match rtl_cmds.last().unwrap() {
            DrawCmd::Rect { rect, .. } => *rect,
            other => panic!("expected thumb Rect, got {other:?}"),
        };
        assert!(approx_eq(
            ltr_thumb.center().0 - view.x,
            view.right() - rtl_thumb.center().0
        ));
    }

    // slider_value_from_x symmetry.
    let v_ltr = slider_value_from_x(view, view.x + 60.0, 0.0, 100.0, Direction::Ltr);
    let v_rtl = slider_value_from_x(view, view.right() - 60.0, 0.0, 100.0, Direction::Rtl);
    assert!(approx_eq(v_ltr, 25.0));
    assert!(approx_eq(v_rtl, 25.0));

    // ProgressBar symmetry.
    let pb = Node::progress_bar("hp", 0.35);
    let pb_ltr = draw_list(
        &resolve(&pb, view, Direction::Ltr),
        &theme,
        &UiState::default(),
        Direction::Ltr,
    );
    let pb_rtl = draw_list(
        &resolve(&pb, view, Direction::Rtl),
        &theme,
        &UiState::default(),
        Direction::Rtl,
    );
    let fill_ltr = match &pb_ltr[1] {
        DrawCmd::Rect { rect, .. } => *rect,
        other => panic!("expected fill Rect, got {other:?}"),
    };
    let fill_rtl = match &pb_rtl[1] {
        DrawCmd::Rect { rect, .. } => *rect,
        other => panic!("expected fill Rect, got {other:?}"),
    };
    assert!(approx_eq(fill_ltr.w, fill_rtl.w));
    assert!(approx_eq(
        fill_ltr.x - view.x,
        view.right() - fill_rtl.right()
    ));

    // Toggle symmetry (with label, checked and unchecked).
    for &checked in &[false, true] {
        let tg = Node::toggle("mute", "Mute", checked, true);
        let tg_ltr = draw_list(
            &resolve(&tg, view, Direction::Ltr),
            &theme,
            &UiState::default(),
            Direction::Ltr,
        );
        let tg_rtl = draw_list(
            &resolve(&tg, view, Direction::Rtl),
            &theme,
            &UiState::default(),
            Direction::Rtl,
        );
        let (track_ltr, knob_ltr) = match (&tg_ltr[0], &tg_ltr[1]) {
            (DrawCmd::Rect { rect: t, .. }, DrawCmd::Rect { rect: k, .. }) => (*t, *k),
            _ => panic!("expected track and knob rects"),
        };
        let (track_rtl, knob_rtl) = match (&tg_rtl[0], &tg_rtl[1]) {
            (DrawCmd::Rect { rect: t, .. }, DrawCmd::Rect { rect: k, .. }) => (*t, *k),
            _ => panic!("expected track and knob rects"),
        };
        assert!(approx_eq(
            track_ltr.x - view.x,
            view.right() - track_rtl.right()
        ));
        assert!(approx_eq(
            knob_ltr.center().0 - view.x,
            view.right() - knob_rtl.center().0
        ));
        let (lbl_ltr, align_ltr) = match &tg_ltr[2] {
            DrawCmd::Text { rect, align, .. } => (*rect, *align),
            _ => panic!("expected toggle label"),
        };
        let (lbl_rtl, align_rtl) = match &tg_rtl[2] {
            DrawCmd::Text { rect, align, .. } => (*rect, *align),
            _ => panic!("expected toggle label"),
        };
        assert_eq!(align_ltr, Align::Start);
        assert_eq!(align_rtl, Align::Start);
        assert!(approx_eq(lbl_ltr.w, lbl_rtl.w));
        assert!(approx_eq(
            lbl_ltr.x - view.x,
            view.right() - lbl_rtl.right()
        ));
    }
}

#[test]
fn hostile_scrolled_hits_ignored_and_partial_clip_respected() {
    // ScrollView viewport: y = 0..120.
    // 5 buttons of height 50 each (total 250), scrolled down by 75:
    // b0: y = -75..-25 (completely clipped above)
    // b1: y = -25..25  (partially visible: y in 0..25 visible, y in -25..0 clipped)
    // b2: y = 25..75   (fully visible)
    // b3: y = 75..125  (partially visible: y in 75..120 visible, y in 120..125 clipped)
    // b4: y = 125..175 (completely clipped below)
    // Plus a sibling button below the ScrollView at y = 120..200 that MUST NOT have hits stolen by b3/b4.
    let root = Node::container(
        "root",
        Layout::Column,
        vec![
            Node::scroll_view(
                "list",
                Layout::Column,
                75.0,
                vec![
                    Node::button("b0", "0", true).with_size(Size::Fixed(50.0)),
                    Node::button("b1", "1", true).with_size(Size::Fixed(50.0)),
                    Node::button("b2", "2", true).with_size(Size::Fixed(50.0)),
                    Node::button("b3", "3", true).with_size(Size::Fixed(50.0)),
                    Node::button("b4", "4", true).with_size(Size::Fixed(50.0)),
                ],
            )
            .with_size(Size::Fixed(120.0)),
            Node::button("footer", "Footer", true).with_size(Size::Fixed(80.0)),
        ],
    );

    let placed = resolve(&root, Rect::new(0.0, 0.0, 300.0, 200.0), Direction::Ltr);

    // b0 scrolled completely above viewport -> ignored.
    let b0 = placed.iter().find(|p| p.node.id == "b0").unwrap();
    assert_eq!(
        hit_test(&placed, b0.rect.center().0, b0.rect.center().1),
        None
    );

    // b1 clipped half (y = -10) -> ignored; visible half (y = 10) -> hit!
    assert_eq!(hit_test(&placed, 150.0, -10.0), None);
    assert_eq!(hit_test(&placed, 150.0, 10.0).as_deref(), Some("b1"));

    // b2 fully visible -> hit!
    assert_eq!(hit_test(&placed, 150.0, 50.0).as_deref(), Some("b2"));

    // b3 visible half (y = 100) -> hit; clipped tail (y = 122) -> hits sibling "footer", NOT "b3"!
    assert_eq!(hit_test(&placed, 150.0, 100.0).as_deref(), Some("b3"));
    assert_eq!(hit_test(&placed, 150.0, 122.0).as_deref(), Some("footer"));

    // b4 scrolled completely below viewport (y = 150) -> hits sibling "footer", NOT "b4"!
    let b4 = placed.iter().find(|p| p.node.id == "b4").unwrap();
    assert_eq!(
        hit_test(&placed, b4.rect.center().0, b4.rect.center().1).as_deref(),
        Some("footer")
    );

    // Standalone ScrollView without footer: click on b4 returns None.
    let solo = Node::scroll_view(
        "solo",
        Layout::Column,
        75.0,
        vec![
            Node::button("s0", "0", true).with_size(Size::Fixed(50.0)),
            Node::button("s1", "1", true).with_size(Size::Fixed(50.0)),
            Node::button("s2", "2", true).with_size(Size::Fixed(50.0)),
            Node::button("s3", "3", true).with_size(Size::Fixed(50.0)),
        ],
    );
    let solo_placed = resolve(&solo, Rect::new(0.0, 0.0, 300.0, 100.0), Direction::Ltr);
    let s3 = solo_placed.iter().find(|p| p.node.id == "s3").unwrap();
    assert_eq!(
        hit_test(&solo_placed, s3.rect.center().0, s3.rect.center().1),
        None
    );

    // Non-finite scroll offsets must not produce NaN rects.
    let hostile_scroll = Node::scroll_view(
        "hs",
        Layout::Column,
        f32::NAN,
        vec![Node::button("ok", "OK", true).with_size(Size::Fixed(40.0))],
    )
    .with_scroll(f32::INFINITY, f32::NEG_INFINITY);
    let hs_placed = resolve(
        &hostile_scroll,
        Rect::new(0.0, 0.0, 200.0, 100.0),
        Direction::Rtl,
    );
    assert_eq!(hit_test(&hs_placed, 100.0, 20.0).as_deref(), Some("ok"));
}

#[test]
fn hostile_clip_balanced_nested_and_empty() {
    let theme = Theme::default();
    let state = UiState::default();

    // 1. Empty placed slice.
    let empty_cmds = draw_list(&[], &theme, &state, Direction::Ltr);
    assert_eq!(assert_clips_balanced(&empty_cmds), (0, 0));

    // 2. Single empty ScrollView.
    let empty_sv = Node::scroll_view("empty", Layout::Column, 0.0, vec![]);
    let placed_empty = resolve(&empty_sv, Rect::new(0.0, 0.0, 200.0, 200.0), Direction::Ltr);
    let cmds_empty = draw_list(&placed_empty, &theme, &state, Direction::Ltr);
    assert_eq!(assert_clips_balanced(&cmds_empty), (1, 1));

    // 3. Deeply nested ScrollViews with empty leaves, siblings, and disjoint scrolled inner view.
    let nested = Node::container(
        "root",
        Layout::Column,
        vec![
            Node::scroll_view(
                "outer",
                Layout::Column,
                0.0,
                vec![
                    Node::scroll_view("empty_child_1", Layout::Column, 10.0, vec![])
                        .with_size(Size::Fixed(40.0)),
                    Node::scroll_view(
                        "middle",
                        Layout::Column,
                        20.0,
                        vec![
                            Node::button("btn_in", "In", true).with_size(Size::Fixed(30.0)),
                            Node::scroll_view("empty_leaf", Layout::Row, 5.0, vec![])
                                .with_size(Size::Fixed(30.0)),
                        ],
                    )
                    .with_size(Size::Fixed(80.0)),
                    // Disjoint inner ScrollView positioned below outer's visible height (outer is 100px tall).
                    Node::scroll_view(
                        "disjoint_inner",
                        Layout::Column,
                        0.0,
                        vec![Node::button("hidden", "Hidden", true).with_size(Size::Fixed(40.0))],
                    )
                    .with_size(Size::Fixed(60.0)),
                ],
            )
            .with_size(Size::Fixed(100.0)),
            Node::button("after", "After", true).with_size(Size::Fixed(40.0)),
        ],
    );

    let placed_nested = resolve(&nested, Rect::new(0.0, 0.0, 300.0, 200.0), Direction::Rtl);
    let cmds_nested = draw_list(&placed_nested, &theme, &state, Direction::Rtl);
    // 5 ScrollViews total: outer, empty_child_1, middle, empty_leaf, disjoint_inner.
    assert_eq!(assert_clips_balanced(&cmds_nested), (5, 5));

    // Button inside disjoint_inner must NOT be hittable even at its own layout rect center.
    let hidden = placed_nested
        .iter()
        .find(|p| p.node.id == "hidden")
        .unwrap();
    assert_ne!(
        hit_test(
            &placed_nested,
            hidden.rect.center().0,
            hidden.rect.center().1
        )
        .as_deref(),
        Some("hidden")
    );
}

#[test]
fn hostile_slider_and_progress_nan_inf_degenerate_clamp() {
    let view = Rect::new(0.0, 0.0, 200.0, 36.0);
    let theme = Theme::default();
    let state = UiState::default();

    // Direct helper checks.
    assert_eq!(slider_clamp(f32::NAN, 10.0, 20.0), 10.0);
    assert_eq!(slider_clamp(f32::NEG_INFINITY, 10.0, 20.0), 10.0);
    assert_eq!(slider_clamp(f32::INFINITY, 10.0, 20.0), 20.0);
    assert_eq!(slider_clamp(-999.0, 10.0, 20.0), 10.0);
    assert_eq!(slider_clamp(999.0, 10.0, 20.0), 20.0);
    assert_eq!(slider_clamp(f32::NAN, f32::NAN, 20.0), 0.0);
    assert_eq!(slider_clamp(15.0, 20.0, 10.0), 20.0);

    assert_eq!(slider_ratio(f32::NAN, 0.0, 100.0), 0.0);
    assert_eq!(slider_ratio(f32::NEG_INFINITY, 0.0, 100.0), 0.0);
    assert_eq!(slider_ratio(f32::INFINITY, 0.0, 100.0), 1.0);
    assert_eq!(slider_ratio(50.0, 50.0, 50.0), 0.0);
    assert_eq!(slider_ratio(50.0, 100.0, 0.0), 0.0);
    assert_eq!(slider_ratio(0.0, -f32::MAX, f32::MAX), 0.5);

    assert_eq!(
        slider_value_from_x(view, f32::NAN, 10.0, 20.0, Direction::Ltr),
        10.0
    );
    assert_eq!(
        slider_value_from_x(view, f32::INFINITY, 10.0, 20.0, Direction::Rtl),
        10.0
    );
    assert_eq!(
        slider_value_from_x(
            Rect::new(0.0, 0.0, 0.0, 36.0),
            50.0,
            10.0,
            20.0,
            Direction::Ltr
        ),
        10.0
    );

    // Direct struct-literal Slider bypassing Node::slider constructor with NaN/Inf/degenerate bounds.
    let hostile_cases = [
        (f32::NAN, 0.0, 100.0),
        (f32::INFINITY, 0.0, 100.0),
        (f32::NEG_INFINITY, -50.0, 50.0),
        (10.0, 20.0, 10.0),
        (f32::NAN, f32::NAN, f32::INFINITY),
        (0.0, -f32::MAX, f32::MAX),
    ];

    for (idx, &(value, min, max)) in hostile_cases.iter().enumerate() {
        let mut node = Node::slider(&format!("s{idx}"), 0.0, 0.0, 1.0, true);
        node.widget = Widget::Slider {
            value,
            min,
            max,
            enabled: true,
        };
        for &dir in &[Direction::Ltr, Direction::Rtl] {
            let placed = resolve(&node, view, dir);
            let cmds = draw_list(&placed, &theme, &state, dir);
            assert!(!cmds.is_empty());
            assert_all_cmds_finite(&cmds);
        }
    }

    // ProgressBar with NaN / Inf / out-of-range.
    for &p in &[f32::NAN, f32::NEG_INFINITY, f32::INFINITY, -2.0, 5.0] {
        let mut pb = Node::progress_bar("pb", p);
        pb.widget = Widget::ProgressBar {
            progress: p,
            color: None,
        };
        for &dir in &[Direction::Ltr, Direction::Rtl] {
            let placed = resolve(&pb, view, dir);
            let cmds = draw_list(&placed, &theme, &state, dir);
            assert!(!cmds.is_empty());
            assert_all_cmds_finite(&cmds);
        }
    }
}

#[test]
fn interactive_slider_and_toggle_participate_in_hit_test_and_focus_order() {
    let root = Node::container(
        "form",
        Layout::Column,
        vec![
            Node::slider("s_on", 0.5, 0.0, 1.0, true),
            Node::slider("s_off", 0.5, 0.0, 1.0, false),
            Node::progress_bar("pb", 0.5),
            Node::toggle("t_on", "Audio", true, true),
            Node::toggle("t_off", "Locked", false, false),
        ],
    );
    let placed = resolve_with_safe_area(
        &root,
        Rect::new(0.0, 0.0, 400.0, 300.0),
        SafeAreaInsets::uniform(10.0),
        Direction::Ltr,
    );
    assert_eq!(focus_order(&placed), vec!["s_on", "t_on"]);

    let s_on = placed.iter().find(|p| p.node.id == "s_on").unwrap();
    assert_eq!(
        hit_test(&placed, s_on.rect.center().0, s_on.rect.center().1).as_deref(),
        Some("s_on")
    );
    let s_off = placed.iter().find(|p| p.node.id == "s_off").unwrap();
    assert_eq!(
        hit_test(&placed, s_off.rect.center().0, s_off.rect.center().1),
        None
    );
    let t_on = placed.iter().find(|p| p.node.id == "t_on").unwrap();
    assert_eq!(
        hit_test(&placed, t_on.rect.center().0, t_on.rect.center().1).as_deref(),
        Some("t_on")
    );
    let t_off = placed.iter().find(|p| p.node.id == "t_off").unwrap();
    assert_eq!(
        hit_test(&placed, t_off.rect.center().0, t_off.rect.center().1),
        None
    );
}
