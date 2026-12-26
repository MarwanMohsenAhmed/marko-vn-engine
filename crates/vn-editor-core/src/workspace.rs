//! Headless project workspace wrapping `vn-tools` validation, compilation,
//! asset packing, multilingual `I18nDoc`, text file buffers, and authoring undo/redo.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use vn_tools::json::{parse_json_bytes, write_json_str, JsonValue};
use vn_tools::{
    compile_project, pack_assets_archive, resolve_safe_relative_path, validate_project,
    write_atomic_bytes, CompiledProject, Diagnostics,
};

use crate::graph_doc::GraphDoc;
use crate::i18n_doc::I18nDoc;
use crate::undo::{EditorCommand, UndoStack};

/// Errors produced by `vn-editor-core` workspace operations.
#[derive(Debug)]
pub enum EditorError {
    /// Filesystem I/O failure.
    Io {
        /// Affected path.
        path: PathBuf,
        /// Error details.
        message: String,
    },
    /// Project manifest or JSON parsing error.
    Parse(String),
    /// Validation or compilation failed with structured diagnostics.
    Validation(Diagnostics),
    /// Requested locale code is invalid or unsafe as a filename.
    InvalidLocale(String),
}

impl fmt::Display for EditorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
            Self::Validation(diags) => write!(f, "{}", diags.to_human_string()),
            Self::InvalidLocale(code) => write!(f, "invalid locale tag: '{code}'"),
        }
    }
}

impl std::error::Error for EditorError {}

/// High-level summary extracted from `project.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    /// Stable game ID from `project.json`.
    pub game_id: String,
    /// Localization key for the game title.
    pub title_key: String,
    /// Entry story label ID.
    pub entry_label: String,
    /// Default fallback locale code.
    pub default_locale: String,
    /// Relative path to `story.json` or `graph.json`.
    pub story_or_graph_file: String,
    /// `true` when `project.json` declares `graph_file`, `false` for linear `story_file`.
    pub is_graph_file: bool,
}

/// Result summary from exporting `.vnbundle` and `.vnpak` artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    /// Output `.vnbundle` path.
    pub bundle_path: PathBuf,
    /// Output `.vnbundle` size in bytes.
    pub bundle_bytes: u64,
    /// Output `.vnpak` path.
    pub pak_path: PathBuf,
    /// Output `.vnpak` size in bytes.
    pub pak_bytes: u64,
}

/// Open Marko VN project workspace (100% UI-agnostic).
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    summary: ProjectSummary,
    i18n: I18nDoc,
    graph: GraphDoc,
    text_buffers: BTreeMap<String, String>,
    dirty_buffers: std::collections::BTreeSet<String>,
    diagnostics: Diagnostics,
    undo: UndoStack,
}

impl Workspace {
    /// Opens an existing `vn-tools` project directory and loads its metadata,
    /// multilingual i18n catalogs, and initial validation diagnostics.
    pub fn open(project_dir: impl Into<PathBuf>) -> Result<Self, EditorError> {
        let root = project_dir.into();
        let manifest_path =
            resolve_safe_relative_path(&root, "project.json").map_err(|e| EditorError::Io {
                path: root.join("project.json"),
                message: format!("unsafe manifest path 'project.json': {e}"),
            })?;
        let manifest_bytes = std::fs::read(&manifest_path).map_err(|e| EditorError::Io {
            path: manifest_path.clone(),
            message: e.to_string(),
        })?;
        let parsed = parse_json_bytes("project.json", &manifest_bytes)
            .map_err(|d| EditorError::Parse(d.message))?;
        let JsonValue::Object(obj) = parsed.value else {
            return Err(EditorError::Parse(
                "project.json root must be a JSON object".to_string(),
            ));
        };

        let get_str = |k: &str| -> Option<String> {
            obj.get(k).and_then(|e| match &e.value.value {
                JsonValue::Str(s) => Some(s.clone()),
                _ => None,
            })
        };

        let game_id = get_str("game_id").unwrap_or_else(|| "untitled".to_string());
        let title_key = get_str("title_key").unwrap_or_default();
        let entry_label = get_str("entry_label").unwrap_or_default();
        let default_locale = get_str("default_locale").unwrap_or_else(|| "en".to_string());
        let graph_file = get_str("graph_file");
        let is_graph_file = graph_file.is_some();
        let story_or_graph_file = graph_file
            .or_else(|| get_str("story_file"))
            .unwrap_or_else(|| "story.json".to_string());
        resolve_safe_relative_path(&root, &story_or_graph_file).map_err(|e| EditorError::Io {
            path: root.join(&story_or_graph_file),
            message: format!("unsafe story/graph path '{story_or_graph_file}': {e}"),
        })?;

        let mut declared_locales = Vec::new();
        if let Some(entry) = obj.get("locales") {
            if let JsonValue::Array(items) = &entry.value.value {
                for item in items {
                    if let JsonValue::Str(s) = &item.value {
                        declared_locales.push(s.clone());
                    }
                }
            }
        }
        if declared_locales.is_empty() {
            declared_locales.push(default_locale.clone());
        }

        let i18n = I18nDoc::load_from_dir(&root, &default_locale, &declared_locales)?;
        let diagnostics = validate_project(&root);

        let mut text_buffers = BTreeMap::new();
        for rel in [
            "project.json",
            story_or_graph_file.as_str(),
            "catalogs/actors.json",
            "catalogs/world.json",
            "catalogs/sim.json",
            "catalogs/achievements.json",
        ] {
            let Ok(p) = resolve_safe_relative_path(&root, rel) else {
                continue;
            };
            if p.is_file() {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    text_buffers.insert(rel.to_string(), content);
                }
            }
        }

        let graph = text_buffers
            .get(&story_or_graph_file)
            .and_then(|raw| {
                GraphDoc::from_source_json(&story_or_graph_file, raw, &entry_label).ok()
            })
            .unwrap_or_default();

        Ok(Self {
            root,
            summary: ProjectSummary {
                game_id,
                title_key,
                entry_label,
                default_locale,
                story_or_graph_file,
                is_graph_file,
            },
            i18n,
            graph,
            text_buffers,
            dirty_buffers: std::collections::BTreeSet::new(),
            diagnostics,
            undo: UndoStack::default(),
        })
    }

    /// Root directory of the open project.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Summary metadata from `project.json`.
    #[must_use]
    pub const fn summary(&self) -> &ProjectSummary {
        &self.summary
    }

    /// Read-only access to the multilingual localization document.
    #[must_use]
    pub const fn i18n(&self) -> &I18nDoc {
        &self.i18n
    }

    /// Read-only access to the visual story graph document.
    #[must_use]
    pub const fn graph(&self) -> &GraphDoc {
        &self.graph
    }

    /// Mutable access to the visual story graph document (for node drags/layout).
    pub fn graph_mut(&mut self) -> &mut GraphDoc {
        &mut self.graph
    }

    /// Latest `vn-tools` diagnostics for this workspace.
    #[must_use]
    pub const fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// Read-only access to cached project JSON buffers (relative path -> content).
    #[must_use]
    pub const fn text_buffers(&self) -> &BTreeMap<String, String> {
        &self.text_buffers
    }

    /// Authoring undo/redo stack.
    #[must_use]
    pub const fn undo_stack(&self) -> &UndoStack {
        &self.undo
    }

    /// Whether any localization file or JSON text buffer has unsaved edits.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.i18n.is_dirty() || !self.dirty_buffers.is_empty()
    }

    /// Applies an [`EditorCommand`] and records it on the undo stack.
    pub fn execute(&mut self, cmd: EditorCommand) -> Result<(), EditorError> {
        self.apply_command(&cmd)?;
        self.undo.push(cmd);
        Ok(())
    }

    /// Undoes the most recent authoring command.
    pub fn undo(&mut self) -> Result<Option<String>, EditorError> {
        let Some(cmd) = self.undo.pop_undo() else {
            return Ok(None);
        };
        let label = cmd.label();
        match cmd {
            EditorCommand::AddLocale { ref locale } => {
                self.i18n.remove_locale(locale);
            }
            _ => {
                let inv = cmd.inverse();
                self.apply_command(&inv)?;
            }
        }
        Ok(Some(label))
    }

    /// Redoes the most recently undone authoring command.
    pub fn redo(&mut self) -> Result<Option<String>, EditorError> {
        let Some(cmd) = self.undo.pop_redo() else {
            return Ok(None);
        };
        let label = cmd.label();
        self.apply_command(&cmd)?;
        Ok(Some(label))
    }

    /// Validates a BCP-47 locale tag for safe use as an `i18n/<code>.json` filename
    /// and adds it via undoable [`EditorCommand::AddLocale`].
    pub fn add_locale(&mut self, raw_code: &str) -> Result<bool, EditorError> {
        let code = raw_code.trim();
        let valid = !code.is_empty()
            && code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid {
            return Err(EditorError::InvalidLocale(raw_code.to_string()));
        }
        if self.i18n.locales().iter().any(|l| l == code) {
            return Ok(false);
        }
        self.execute(EditorCommand::AddLocale {
            locale: code.to_string(),
        })?;
        Ok(true)
    }

    /// Re-runs `vn_tools::validate_project_overlay` against unsaved in-memory buffers
    /// layered over disk files.
    pub fn revalidate(&mut self) -> &Diagnostics {
        let mut overrides = BTreeMap::new();
        for rel in &self.dirty_buffers {
            if let Some(content) = self.text_buffers.get(rel) {
                overrides.insert(rel.clone(), content.as_bytes().to_vec());
            }
        }
        self.diagnostics = if overrides.is_empty() {
            validate_project(&self.root)
        } else {
            vn_tools::validate_project_overlay(&self.root, &overrides)
        };
        &self.diagnostics
    }

    /// Compiles the project directory via `vn_tools::compile_project`.
    pub fn compile(&self) -> Result<CompiledProject, EditorError> {
        compile_project(&self.root).map_err(EditorError::Validation)
    }

    /// Saves all dirty locale files and JSON text buffers atomically to disk,
    /// then refreshes `vn-tools` diagnostics.
    pub fn save_all(&mut self) -> Result<usize, EditorError> {
        let mut written = self.i18n.save_dirty(&self.root)?;
        let dirty_paths: Vec<String> = self.dirty_buffers.iter().cloned().collect();
        for rel in dirty_paths {
            if let Some(content) = self.text_buffers.get(&rel) {
                let target =
                    resolve_safe_relative_path(&self.root, &rel).map_err(|e| EditorError::Io {
                        path: self.root.join(&rel),
                        message: format!("unsafe buffer path '{rel}': {e}"),
                    })?;
                write_atomic_bytes(&target, content.as_bytes()).map_err(|e| EditorError::Io {
                    path: target,
                    message: e.to_string(),
                })?;
                written += 1;
            }
        }
        self.dirty_buffers.clear();
        self.diagnostics = validate_project(&self.root);
        Ok(written)
    }

    /// Atomically saves the visual [`GraphDoc`] back to the project's canonical
    /// `story_file` or `graph_file` (never a side export file), updating the
    /// cached text buffer and refreshing `vn-tools` validation diagnostics.
    pub fn save_graph(&mut self) -> Result<PathBuf, EditorError> {
        let rel = self.summary.story_or_graph_file.clone();
        let target = resolve_safe_relative_path(&self.root, &rel).map_err(|e| EditorError::Io {
            path: self.root.join(&rel),
            message: format!("unsafe story/graph path '{rel}': {e}"),
        })?;
        let json = if self.summary.is_graph_file {
            self.graph.to_graph_json()
        } else {
            self.graph.to_story_json()
        };
        write_atomic_bytes(&target, json.as_bytes()).map_err(|e| EditorError::Io {
            path: target.clone(),
            message: e.to_string(),
        })?;
        self.text_buffers.insert(rel.clone(), json);
        self.dirty_buffers.remove(&rel);
        self.diagnostics = validate_project(&self.root);
        Ok(target)
    }

    /// Exports deterministic `.vnbundle` and `.vnpak` artifacts into `out_dir`.
    pub fn export_bundles(&self, out_dir: &Path) -> Result<ExportSummary, EditorError> {
        validate_safe_filename_stem(&self.summary.game_id)?;
        std::fs::create_dir_all(out_dir).map_err(|e| EditorError::Io {
            path: out_dir.to_path_buf(),
            message: e.to_string(),
        })?;
        let compiled = self.compile()?;
        let bundle_name = format!("{}.vnbundle", self.summary.game_id);
        let bundle_path =
            resolve_safe_relative_path(out_dir, &bundle_name).map_err(|e| EditorError::Io {
                path: out_dir.join(&bundle_name),
                message: e.to_string(),
            })?;
        let bundle_summary = compiled
            .write_bundle(&bundle_path)
            .map_err(|e| EditorError::Parse(e.to_string()))?;

        let manifest_name = format!("{}-manifest.json", self.summary.game_id);
        let manifest_path =
            resolve_safe_relative_path(out_dir, &manifest_name).map_err(|e| EditorError::Io {
                path: out_dir.join(&manifest_name),
                message: e.to_string(),
            })?;
        let pak_name = format!("{}.vnpak", self.summary.game_id);
        let pak_path =
            resolve_safe_relative_path(out_dir, &pak_name).map_err(|e| EditorError::Io {
                path: out_dir.join(&pak_name),
                message: e.to_string(),
            })?;
        let pack_out = pack_assets_archive(&self.root, Some(&manifest_path), Some(&pak_path))
            .map_err(|e| EditorError::Parse(e.to_string()))?;
        let pak_bytes = pack_out.archive.map(|a| a.total_bytes).unwrap_or(0);

        Ok(ExportSummary {
            bundle_path,
            bundle_bytes: bundle_summary.total_bytes,
            pak_path,
            pak_bytes,
        })
    }

    /// Exports an RFC 4180 voice-recording CSV for any locale in the project.
    pub fn export_voice_csv(&self, locale: &str, out_path: &Path) -> Result<usize, EditorError> {
        let report = vn_tools::export_voice_csv(&self.root, Some(locale))
            .map_err(|e| EditorError::Parse(e.to_string()))?;
        write_atomic_bytes(out_path, report.csv.as_bytes()).map_err(|e| EditorError::Io {
            path: out_path.to_path_buf(),
            message: e.to_string(),
        })?;
        Ok(report.total_lines)
    }

    /// Formats a JSON-escaped snippet for displaying diagnostic metadata.
    #[must_use]
    pub fn format_locales_json(&self) -> String {
        let mut out = String::from("[");
        for (i, loc) in self.i18n.locales().iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_json_str(&mut out, loc);
        }
        out.push(']');
        out
    }

    fn apply_command(&mut self, cmd: &EditorCommand) -> Result<(), EditorError> {
        match cmd {
            EditorCommand::EditI18nCell {
                key, locale, after, ..
            } => {
                self.i18n.set(key, locale, after.clone());
            }
            EditorCommand::AddLocale { locale } => {
                self.i18n.add_locale(locale);
            }
            EditorCommand::AddI18nKey {
                key, locale, value, ..
            } => {
                self.i18n.set(key, locale, Some(value.clone()));
            }
            EditorCommand::EditTextBuffer {
                rel_path, after, ..
            } => {
                resolve_safe_relative_path(&self.root, rel_path).map_err(|e| EditorError::Io {
                    path: self.root.join(rel_path),
                    message: format!("unsafe buffer path '{rel_path}': {e}"),
                })?;
                self.text_buffers.insert(rel_path.clone(), after.clone());
                self.dirty_buffers.insert(rel_path.clone());
            }
        }
        Ok(())
    }
}

/// Validates that `stem` is a safe single filename component (no path separators,
/// traversal segments, NUL bytes, or Windows drive prefixes).
fn validate_safe_filename_stem(stem: &str) -> Result<(), EditorError> {
    if stem.is_empty()
        || stem == "."
        || stem == ".."
        || stem.contains('/')
        || stem.contains('\\')
        || stem.contains('\0')
        || stem.contains(':')
    {
        return Err(EditorError::Parse(format!(
            "unsafe game_id '{stem}' for output filenames"
        )));
    }
    Ok(())
}
