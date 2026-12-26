//! Data-driven UI schema validator (`ui/theme.json`, `ui/prefabs/*.json`, `ui/screens/*.json`).
//!
//! Purely additive on top of Project Format v1: projects without a `ui/` directory
//! continue validating with zero errors or warnings.

use std::path::Path;

use crate::diagnostic::{Diagnostic, Diagnostics};
use crate::json::{parse_json_bytes, JsonValue};
use crate::vfs::VirtualFs;

const ALLOWED_WIDGET_KINDS: &[&str] = &[
    "container",
    "panel",
    "scroll_view",
    "rule",
    "icon",
    "label",
    "button",
    "slider",
    "progress_bar",
    "toggle",
    "text_input",
    "image",
];

/// Validates optional `ui/theme.json`, `ui/screens/*.json`, and `ui/prefabs/*.json`
/// inside `project_root` via `vfs`.
pub fn validate_ui_dir(project_root: &Path, vfs: &dyn VirtualFs, diags: &mut Diagnostics) {
    let theme_rel = "ui/theme.json";
    if vfs.exists(project_root, theme_rel) {
        if let Ok(bytes) = vfs.read_bytes(project_root, theme_rel) {
            match parse_json_bytes(theme_rel, &bytes) {
                Ok(parsed) => {
                    if parsed.as_object().is_none() {
                        diags.push(Diagnostic::error(
                            "UI_INVALID_THEME",
                            theme_rel,
                            1,
                            1,
                            "$",
                            "ui/theme.json root must be a JSON object",
                        ));
                    }
                }
                Err(d) => diags.push(d),
            }
        }
    }

    for sub in ["ui/screens", "ui/prefabs"] {
        let dir = project_root.join(sub);
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    p.file_name()
                        .and_then(|s| s.to_str())
                        .map(|n| format!("{sub}/{n}"))
                } else {
                    None
                }
            })
            .collect();
        files.sort();

        for rel in files {
            if let Ok(bytes) = vfs.read_bytes(project_root, &rel) {
                match parse_json_bytes(&rel, &bytes) {
                    Ok(parsed) => validate_widget_node(&parsed, &rel, "$", diags),
                    Err(d) => diags.push(d),
                }
            }
        }
    }
}

fn validate_widget_node(
    node: &crate::json::SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) {
    let Some(obj) = node.as_object() else {
        diags.push(Diagnostic::error(
            "UI_INVALID_NODE",
            file,
            node.pos.line,
            node.pos.column,
            path,
            "UI node must be a JSON object",
        ));
        return;
    };

    if let Some(kind_entry) = obj.get("kind") {
        match &kind_entry.value.value {
            JsonValue::Str(kind) if ALLOWED_WIDGET_KINDS.contains(&kind.as_str()) => {}
            JsonValue::Str(kind) => {
                diags.push(Diagnostic::error(
                    "UI_UNKNOWN_WIDGET",
                    file,
                    kind_entry.value.pos.line,
                    kind_entry.value.pos.column,
                    format!("{path}.kind"),
                    format!("unknown UI widget kind `{kind}`"),
                ));
            }
            _ => {
                diags.push(Diagnostic::error(
                    "UI_INVALID_NODE",
                    file,
                    kind_entry.value.pos.line,
                    kind_entry.value.pos.column,
                    format!("{path}.kind"),
                    "UI widget `kind` must be a string",
                ));
            }
        }
    } else {
        diags.push(Diagnostic::error(
            "UI_MISSING_KIND",
            file,
            node.pos.line,
            node.pos.column,
            path,
            "UI node is missing required field `kind`",
        ));
    }

    if let Some(children) = obj.get("children") {
        if let Some(arr) = children.value.as_array() {
            for (i, child) in arr.iter().enumerate() {
                validate_widget_node(child, file, &format!("{path}.children[{i}]"), diags);
            }
        }
    }
}
