//! Voice-script CSV export (`voice-export`) for recording studios and localization teams.
//!
//! Exports every `Say` dialogue line in deterministic authored story order using
//! RFC 4180 CSV formatting with proper quoting and `""` escaping.

use std::path::Path;

use vn_i18n::{extract_placeholders, Locale};

use crate::compile::{compile_project, CompiledProject};
use crate::error::ToolError;
use crate::json::write_json_str;

/// Metadata for a single `Say` node captured during compilation for voice export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceLineSpec {
    /// Stable story node ID.
    pub node_id: String,
    /// Optional speaker i18n key.
    pub speaker: Option<String>,
    /// Optional portrait/face identifier.
    pub face: Option<String>,
    /// Optional voice audio asset ID.
    pub voice: Option<String>,
    /// Dialogue text i18n key.
    pub text_key: String,
}

/// A single resolved row in a voice-script CSV export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceLineRow {
    /// Stable story node ID.
    pub node_id: String,
    /// Speaker i18n key (empty for narration).
    pub speaker: String,
    /// Portrait/face identifier (empty if unset).
    pub face: String,
    /// Voice audio asset ID (empty if unvoiced).
    pub voice_id: String,
    /// Dialogue text i18n key.
    pub text_key: String,
    /// Target locale used to resolve `text`.
    pub locale: String,
    /// Localized dialogue text resolved via `vn-i18n`.
    pub text: String,
    /// Semicolon-separated sorted placeholder names present in `text`.
    pub placeholders: String,
}

/// Complete deterministic result of a `voice-export` operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceExportReport {
    /// Locale code exported.
    pub locale: String,
    /// Total `Say` lines exported.
    pub total_lines: usize,
    /// Lines with a `voice` asset ID assigned.
    pub voiced_lines: usize,
    /// Lines without a `voice` asset ID.
    pub unvoiced_lines: usize,
    /// Ordered rows in authored story order.
    pub rows: Vec<VoiceLineRow>,
    /// Complete RFC 4180 UTF-8 CSV document (including header row).
    pub csv: String,
}

impl VoiceExportReport {
    /// Serializes report metadata (without duplicating the full CSV unless embedded) as JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"locale\":");
        write_json_str(&mut out, &self.locale);
        out.push_str(",\"total_lines\":");
        out.push_str(&self.total_lines.to_string());
        out.push_str(",\"voiced_lines\":");
        out.push_str(&self.voiced_lines.to_string());
        out.push_str(",\"unvoiced_lines\":");
        out.push_str(&self.unvoiced_lines.to_string());
        out.push_str(",\"csv\":");
        write_json_str(&mut out, &self.csv);
        out.push('}');
        out
    }
}

/// Compiles `project_dir` and exports all `Say` lines as RFC 4180 CSV for `locale`
/// (defaulting to the project's `default_locale`).
pub fn export_voice_csv(
    project_dir: &Path,
    locale: Option<&str>,
) -> Result<VoiceExportReport, ToolError> {
    let compiled = compile_project(project_dir).map_err(ToolError::Diagnostics)?;
    export_voice_csv_compiled(&compiled, locale)
}

/// Exports all `Say` lines from an already-compiled [`CompiledProject`] as RFC 4180 CSV.
pub fn export_voice_csv_compiled(
    compiled: &CompiledProject,
    locale: Option<&str>,
) -> Result<VoiceExportReport, ToolError> {
    let target_locale = match locale {
        Some(code) => {
            let loc = Locale::new(code);
            if compiled.i18n.catalog(&loc).is_none() {
                return Err(ToolError::Usage {
                    message: format!("unknown locale `{code}` in project"),
                });
            }
            loc
        }
        None => compiled.i18n.default_locale().clone(),
    };

    let mut localizer = compiled.i18n.clone();
    localizer.set_locale(target_locale.clone());

    let mut rows = Vec::with_capacity(compiled.voice_lines.len());
    let mut voiced_lines = 0usize;
    let mut unvoiced_lines = 0usize;

    let mut csv = String::from("node_id,speaker,face,voice_id,text_key,locale,text,placeholders\n");

    for spec in &compiled.voice_lines {
        let text = localizer.text(&spec.text_key);
        let placeholders = extract_placeholders(&text)
            .map(|set| set.into_iter().collect::<Vec<_>>().join(";"))
            .unwrap_or_default();

        let voice_id = spec.voice.clone().unwrap_or_default();
        if voice_id.is_empty() {
            unvoiced_lines += 1;
        } else {
            voiced_lines += 1;
        }

        let row = VoiceLineRow {
            node_id: spec.node_id.clone(),
            speaker: spec.speaker.clone().unwrap_or_default(),
            face: spec.face.clone().unwrap_or_default(),
            voice_id,
            text_key: spec.text_key.clone(),
            locale: target_locale.code().to_string(),
            text,
            placeholders,
        };

        write_csv_field(&mut csv, &row.node_id);
        csv.push(',');
        write_csv_field(&mut csv, &row.speaker);
        csv.push(',');
        write_csv_field(&mut csv, &row.face);
        csv.push(',');
        write_csv_field(&mut csv, &row.voice_id);
        csv.push(',');
        write_csv_field(&mut csv, &row.text_key);
        csv.push(',');
        write_csv_field(&mut csv, &row.locale);
        csv.push(',');
        write_csv_field(&mut csv, &row.text);
        csv.push(',');
        write_csv_field(&mut csv, &row.placeholders);
        csv.push('\n');

        rows.push(row);
    }

    Ok(VoiceExportReport {
        locale: target_locale.code().to_string(),
        total_lines: rows.len(),
        voiced_lines,
        unvoiced_lines,
        rows,
        csv,
    })
}

/// Writes a single RFC 4180 CSV field, quoting and doubling internal quotes when needed.
fn write_csv_field(out: &mut String, field: &str) {
    let needs_quotes = field
        .bytes()
        .any(|b| matches!(b, b',' | b'"' | b'\n' | b'\r'));
    if !needs_quotes {
        out.push_str(field);
        return;
    }
    out.push('"');
    for ch in field.chars() {
        if ch == '"' {
            out.push('"');
            out.push('"');
        } else {
            out.push(ch);
        }
    }
    out.push('"');
}
