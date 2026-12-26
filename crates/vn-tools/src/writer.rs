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
        out.push_str(&format!(": {{\"x\": {sx:.1}, \"y\": {sy:.1}"));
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
