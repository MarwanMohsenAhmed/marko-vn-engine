//! Deterministic atomic JSON writers for editor/toolchain round-trip persistence (`P0.6`).

use std::collections::BTreeMap;
use std::path::Path;

use crate::assets::write_atomic_bytes;
use crate::error::ToolError;
use crate::json::write_json_str;

/// Atomically writes a locale key-value table to `target` as deterministic pretty UTF-8 JSON.
pub fn write_locale_json(
    target: &Path,
    entries: &BTreeMap<String, String>,
) -> Result<(), ToolError> {
    let mut out = String::from("{\n");
    let len = entries.len();
    for (i, (k, v)) in entries.iter().enumerate() {
        out.push_str("  ");
        write_json_str(&mut out, k);
        out.push_str(": ");
        write_json_str(&mut out, v);
        if i + 1 < len {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    write_atomic_bytes(target, out.as_bytes())
}

/// Atomically writes editor node coordinates `(x, y)` and optional comments as deterministic JSON.
pub fn write_graph_layout_json(
    target: &Path,
    coords: &BTreeMap<String, (f32, f32, Option<String>)>,
) -> Result<(), ToolError> {
    let mut out = String::from("{\n  \"nodes\": {\n");
    let len = coords.len();
    for (i, (id, (x, y, comment))) in coords.iter().enumerate() {
        out.push_str("    ");
        write_json_str(&mut out, id);
        let sx = if x.is_finite() { *x } else { 0.0 };
        let sy = if y.is_finite() { *y } else { 0.0 };
        out.push_str(&format!(": {{\"x\": {sx}, \"y\": {sy}"));
        if let Some(c) = comment {
            if !c.is_empty() {
                out.push_str(", \"comment\": ");
                write_json_str(&mut out, c);
            }
        }
        out.push('}');
        if i + 1 < len {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  }\n}\n");
    write_atomic_bytes(target, out.as_bytes())
}

/// Atomically writes raw UTF-8 JSON bytes to `target` (creating parent directories if missing).
pub fn write_json_atomic(target: &Path, json: &str) -> Result<(), ToolError> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|source| ToolError::Io {
                path: parent.to_path_buf(),
                operation: "create_dir_all",
                source,
            })?;
        }
    }
    write_atomic_bytes(target, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{parse_json_str, JsonNumber, JsonValue};

    #[test]
    fn write_graph_layout_json_preserves_full_f32_precision_and_sanitizes_non_finite() {
        let dir = std::env::temp_dir().join(format!(
            "vn_tools_writer_layout_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("layout.json");

        let mut coords = BTreeMap::new();
        coords.insert(
            "n_precise".to_string(),
            (12.34567_f32, -98.7654_f32, Some("exact".to_string())),
        );
        coords.insert("n_nonfinite".to_string(), (f32::NAN, f32::INFINITY, None));
        coords.insert("n_neginf".to_string(), (f32::NEG_INFINITY, 0.25_f32, None));

        write_graph_layout_json(&target, &coords).expect("write layout");
        let raw = std::fs::read_to_string(&target).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        let parsed = parse_json_str("layout.json", &raw).expect("valid json");
        let nodes = parsed
            .as_object()
            .unwrap()
            .get("nodes")
            .unwrap()
            .value
            .as_object()
            .unwrap();

        let np = nodes.get("n_precise").unwrap().value.as_object().unwrap();
        match np.get("x").unwrap().value.value {
            JsonValue::Number(JsonNumber::Float(f)) => {
                assert!((f as f32 - 12.34567_f32).abs() < 1e-5, "got {f}");
            }
            ref other => panic!("expected float x, got {other:?}"),
        }
        match np.get("y").unwrap().value.value {
            JsonValue::Number(JsonNumber::Float(f)) => {
                assert!((f as f32 - (-98.7654_f32)).abs() < 1e-4, "got {f}");
            }
            ref other => panic!("expected float y, got {other:?}"),
        }

        let nnf = nodes.get("n_nonfinite").unwrap().value.as_object().unwrap();
        assert!(matches!(
            nnf.get("x").unwrap().value.value,
            JsonValue::Number(JsonNumber::Int(0) | JsonNumber::UInt(0))
        ));
        assert!(matches!(
            nnf.get("y").unwrap().value.value,
            JsonValue::Number(JsonNumber::Int(0) | JsonNumber::UInt(0))
        ));

        let nni = nodes.get("n_neginf").unwrap().value.as_object().unwrap();
        assert!(matches!(
            nni.get("x").unwrap().value.value,
            JsonValue::Number(JsonNumber::Int(0) | JsonNumber::UInt(0))
        ));
        match nni.get("y").unwrap().value.value {
            JsonValue::Number(JsonNumber::Float(f)) => {
                assert!((f as f32 - 0.25_f32).abs() < 1e-6, "got {f}");
            }
            ref other => panic!("expected float 0.25, got {other:?}"),
        }
    }
}
