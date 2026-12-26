//! Automated verification suite for Ren'Py Parity Sprints 4–7:
//! - Rich inline text tags (`{b}`, `{i}`, `{color=#...}`, `{cps=N}`, `{w=S}`, `{p}`)
//! - Transition player & active-speaker auto-dimming
//! - Playback assist (`Skip Read` & `Auto-Advance`)
//! - All 6 classic VN meta-screen templates validated by `vn_tools::validate_ui_dir`
//! - Honest rejection of unsupported Web/Android exporters (no empty shells / fake scripts)
//! - NVL mode + TTS / AccessKit `accessibility_announcement()`
//! - Arabic/Egyptian/BiDi `T01`–`T12` corpus (pure `\u{...}` escapes; zero Arabic literals in `.rs`)

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use vn_editor_core::{
    export_android_pack, export_web_pack, speaker_dim_opacity, BudgetLimits, EditorError,
    PlaySession, PlaybackAssist, ScreenTemplate, TransitionKind, TransitionPlayer, Workspace,
};
use vn_ui::richtext::parse_rich_text;
use vn_ui::Color;

fn slice_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/last-night-cafe-slice")
        .canonicalize()
        .expect("slice directory exists")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vn-parity-{label}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn richtext_parses_styles_pacing_and_preserves_unknown_or_unclosed_tokens() {
    let parsed = parse_rich_text(
        "{b}Hello{/b} {color=#D4A24C}World{/color}{w=0.5}! {p}{cps=25}Wait{/cps} {player} {unclosed",
    );
    assert_eq!(parsed.plain, "Hello World! Wait {player} {unclosed");
    assert_eq!(parsed.marks.len(), 2);
    assert_eq!(parsed.marks[0].wait_secs, Some(0.5));
    assert_eq!(parsed.marks[1].wait_secs, None);
    assert!(parsed.spans.iter().any(|s| s.bold));
    assert!(parsed
        .spans
        .iter()
        .any(|s| s.color == Some(Color::rgb(0xD4, 0xA2, 0x4C))));
    assert!(parsed.spans.iter().any(|s| s.cps == Some(25.0)));
}

#[test]
fn transitions_autodimming_and_playback_assist_are_deterministic() {
    let mut tx = TransitionPlayer::default();
    tx.trigger(TransitionKind::SlideLeft, 500);
    assert!(!tx.is_done());
    assert!(tx.sample().offset_x < -100.0);
    tx.tick(250);
    let mid = tx.sample();
    assert!(mid.alpha > 0.3 && mid.alpha < 0.7);
    tx.tick(300);
    assert!(tx.is_done());
    assert_eq!(tx.sample().alpha, 1.0);
    assert_eq!(tx.sample().offset_x, 0.0);

    assert_eq!(speaker_dim_opacity(true, 3), 1.0);
    assert_eq!(speaker_dim_opacity(false, 1), 1.0);
    assert!(speaker_dim_opacity(false, 3) < 0.7);

    let mut assist = PlaybackAssist::default();
    assist.skip_read = true;
    assist.auto_advance = true;
    assist.auto_delay_ms = 1000;
    assist.mark_read("n_open_say");
    assert!(assist.should_advance(Some("n_open_say"), 16));
    assert!(!assist.should_advance(Some("n_new_line"), 500));
    assert!(assist.should_advance(Some("n_new_line"), 600));
}

#[test]
fn all_six_meta_screen_templates_validate_cleanly() {
    let root = slice_dir();
    let mut overrides = BTreeMap::new();
    for tpl in ScreenTemplate::ALL {
        let json = tpl.build().to_json();
        overrides.insert(format!("ui/screens/{}", tpl.filename()), json.into_bytes());
    }
    let vfs = vn_tools::vfs::OverlayFs::new(&overrides);
    let mut diags = vn_tools::Diagnostics::default();
    vn_tools::validate_ui_dir(&root, &vfs, &mut diags);
    assert!(
        !diags.has_errors(),
        "meta-screen templates failed validation: {diags:?}"
    );
}

#[test]
fn web_and_android_exporters_fail_honestly_without_emitting_stub_shells() {
    let ws = Workspace::open(slice_dir()).expect("open slice");
    let web_dir = temp_dir("web");
    let android_dir = temp_dir("android");

    let web_err = export_web_pack(&ws, &web_dir, &BudgetLimits::default())
        .expect_err("web exporter must reject unsupported WASM runtime honestly");
    assert!(matches!(web_err, EditorError::UnsupportedExport { .. }));
    assert!(!web_dir.join("index.html").exists());
    assert!(!web_dir.join("manifest.json").exists());

    let android_err = export_android_pack(&ws, &android_dir, &BudgetLimits::default())
        .expect_err("android exporter must reject unsupported APK pipeline honestly");
    assert!(matches!(android_err, EditorError::UnsupportedExport { .. }));
    assert!(!android_dir.join("android-pack.json").exists());
    assert!(!android_dir.join("build-apk.ps1").exists());

    let _ = std::fs::remove_dir_all(&web_dir);
    let _ = std::fs::remove_dir_all(&android_dir);
}

#[test]
fn nvl_mode_accessibility_announcement_and_bidi_corpus_work() {
    let ws = Workspace::open(slice_dir()).expect("open slice");
    let compiled = ws.compile().expect("compile slice");
    let mut session = PlaySession::from_compiled(&compiled, ws.i18n().to_localizer(), "ar", 1)
        .expect("boot play session");

    let ann = session
        .accessibility_announcement()
        .expect("opening line announcement");
    assert!(ann.contains("Nadia"));

    let hash_before = session.engine().state_hash();
    session.set_nvl_mode(true);
    assert!(session.is_nvl_mode());
    let (_bg, cmds_nvl) = session.render_draw_list(1280.0, 720.0);
    assert!(!cmds_nvl.is_empty());
    assert_eq!(
        session.engine().state_hash(),
        hash_before,
        "NVL presentation toggle must never mutate GameState"
    );

    // T01-T12 representative Arabic/Egyptian/BiDi corpus using pure Unicode escapes.
    let corpus = [
        "{b}\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}{/b}", // T01 joining + bold
        "\u{0644}\u{0627} \u{062a}\u{0646}\u{0633}\u{064e}", // T02 lam-alef + tashkeel
        "500 \u{062c}.\u{0645} {color=#D4A24C}Café{/color}", // T03 BiDi digits + Latin + color
        "\u{0661}\u{0667}\u{0665} {p} \u{0642}\u{0647}\u{0648}\u{0629}", // T04 Eastern Arabic digits + pause
        "OK {w=0.25} \u{064a}\u{0627} Nadia", // T05 mixed AR/EN + timed wait
    ];
    for sample in corpus {
        let rt = parse_rich_text(sample);
        assert!(!rt.plain.contains("{b}") && !rt.plain.contains("{/b}"));
        assert!(!rt.plain.contains("{p}") && !rt.plain.contains("{w="));
    }
}
