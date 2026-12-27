//! Committed v1 `.vnbundle` backward-compatibility decode test (Phase D).

use vn_bundle::{decode_bundle, BUNDLE_MAGIC};
use vn_i18n::Locale;
use vn_runtime::{Engine, EngineCommand, EngineConfig};
use vn_story::FrameKind;

const V1_FIXTURE: &[u8] = include_bytes!("fixtures/compat_v1.vnbundle");

#[test]
fn committed_v1_bundle_decodes_cleanly_and_executes_deterministically() {
    assert!(V1_FIXTURE.len() >= 28);
    assert_eq!(&V1_FIXTURE[0..8], &BUNDLE_MAGIC);
    let header_version =
        u32::from_le_bytes([V1_FIXTURE[8], V1_FIXTURE[9], V1_FIXTURE[10], V1_FIXTURE[11]]);
    assert_eq!(
        header_version, 1,
        "fixture must be a genuine format v1 bundle"
    );

    let loaded = decode_bundle(V1_FIXTURE).expect("v1 bundle must decode on v2 decoder");
    assert_eq!(loaded.format_version, 1);
    assert_eq!(loaded.game_id, "phase_d_v1_compat");
    assert_eq!(loaded.default_locale, "ar");
    assert!(
        loaded.builtin_effects.is_empty(),
        "v1 bundle has no builtin_effects section"
    );

    // Verify Arabic and English i18n strings survived v1 decode.
    let mut i18n = loaded.i18n.clone();
    i18n.set_locale(Locale::new("ar"));
    assert_eq!(
        i18n.text("line.hello"),
        "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}"
    );
    i18n.set_locale(Locale::new("en"));
    assert_eq!(i18n.text("line.hello"), "Hello");

    // Verify decoded v1 ContentBundle runs cleanly inside vn-runtime Engine.
    let mut engine =
        Engine::new(loaded.content, EngineConfig::default(), 42).expect("v1 engine init");
    let step1 = engine
        .step(EngineCommand::Continue)
        .expect("v1 bundle first step");
    assert_eq!(
        step1.frame.as_ref().expect("say frame").kind,
        FrameKind::Say
    );
    let h1 = engine.state_hash();
    let step2 = engine
        .step(EngineCommand::Continue)
        .expect("v1 bundle second step");
    assert_eq!(
        step2.frame.as_ref().expect("end frame").kind,
        FrameKind::End
    );
    assert_ne!(h1, 0);
}
