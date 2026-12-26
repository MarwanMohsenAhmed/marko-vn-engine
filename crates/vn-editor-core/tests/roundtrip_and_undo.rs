//! Phase 1 undo/redo symmetry, capacity cap, redo-clear, and overlay diagnostic tests.

use std::path::PathBuf;

use vn_editor_core::{EditorCommand, UndoStack, Workspace, DEFAULT_UNDO_CAPACITY};

fn slice_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/last-night-cafe-slice")
        .canonicalize()
        .expect("slice directory exists")
}

#[test]
fn fifty_op_undo_redo_roundtrip_restores_exact_initial_state() {
    let mut ws = Workspace::open(slice_dir()).expect("open slice");
    let orig_title = ws.i18n().get("game.title", "en").map(ToOwned::to_owned);
    let orig_locales = ws.i18n().locales().to_vec();
    let orig_project_json = ws.text_buffers().get("project.json").cloned().unwrap();

    // Execute 50 mixed undoable commands (i18n edits + locale additions + text edits).
    let mut prev_en = orig_title.clone();
    for i in 0..40 {
        let next = Some(format!("Draft Title #{i}"));
        ws.execute(EditorCommand::EditI18nCell {
            key: "game.title".to_string(),
            locale: "en".to_string(),
            before: prev_en.clone(),
            after: next.clone(),
        })
        .unwrap();
        prev_en = next;
    }
    for code in ["fr", "zh-Hans", "ja", "ko", "es"] {
        assert!(ws.add_locale(code).unwrap());
    }
    let mut prev_json = orig_project_json.clone();
    for i in 0..5 {
        let next = prev_json.replace("Last Night", &format!("Night {i}"));
        ws.execute(EditorCommand::EditTextBuffer {
            rel_path: "project.json".to_string(),
            before: prev_json.clone(),
            after: next.clone(),
        })
        .unwrap();
        prev_json = next;
    }

    // Consecutive edits on the same i18n cell / text buffer coalesce cleanly (1 + 5 + 1 = 7).
    assert_eq!(ws.undo_stack().undo_len(), 7);
    let steps = ws.undo_stack().undo_len();

    // Undo all steps -> must match exact initial snapshot.
    for _ in 0..steps {
        assert!(ws.undo().unwrap().is_some());
    }
    assert_eq!(ws.undo_stack().undo_len(), 0);
    assert_eq!(ws.undo_stack().redo_len(), steps);
    assert_eq!(ws.i18n().get("game.title", "en"), orig_title.as_deref());
    assert_eq!(ws.i18n().locales(), orig_locales.as_slice());
    assert_eq!(
        ws.text_buffers().get("project.json").map(String::as_str),
        Some(orig_project_json.as_str())
    );

    // Redo all steps -> must restore exact final state.
    for _ in 0..steps {
        assert!(ws.redo().unwrap().is_some());
    }
    assert_eq!(ws.i18n().get("game.title", "en"), Some("Draft Title #39"));
    assert!(ws.i18n().locales().contains(&"zh-Hans".to_string()));
}

#[test]
fn undo_stack_enforces_capacity_and_clears_redo_on_new_command() {
    let mut stack = UndoStack::with_capacity(DEFAULT_UNDO_CAPACITY);
    for i in 0..(DEFAULT_UNDO_CAPACITY + 25) {
        stack.push(EditorCommand::EditI18nCell {
            key: format!("k.{i}"),
            locale: "en".to_string(),
            before: None,
            after: Some(format!("v{i}")),
        });
    }
    assert_eq!(stack.undo_len(), DEFAULT_UNDO_CAPACITY);
    assert!(stack.pop_undo().is_some());
    assert_eq!(stack.redo_len(), 1);
    stack.push(EditorCommand::AddLocale {
        locale: "de".to_string(),
    });
    assert_eq!(stack.redo_len(), 0, "new command must clear redo branch");
}

#[test]
fn invalid_locale_tag_rejected_safely() {
    let mut ws = Workspace::open(slice_dir()).expect("open slice");
    assert!(ws.add_locale("../escape").is_err());
    assert!(ws.add_locale("a/b").is_err());
    assert!(ws.add_locale("").is_err());
    assert!(ws.add_locale("zh-Hant-TW").unwrap());
}
