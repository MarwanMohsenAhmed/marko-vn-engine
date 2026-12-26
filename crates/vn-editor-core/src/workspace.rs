//! Headless project workspace wrapping `vn-tools` validation, compilation,
//! project creation, asset packing, multilingual `I18nDoc`, text file buffers,
//! and authoring undo/redo.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use vn_tools::json::{parse_json_bytes, write_json_str, JsonValue};
use vn_tools::{
    compile_project, pack_assets_archive, resolve_safe_relative_path, validate_project,
    write_atomic_bytes, CompiledProject, Diagnostics,
};

use crate::graph_doc::GraphDoc;
use crate::i18n_doc::{is_valid_locale_tag, I18nDoc};
use crate::ui_doc::{ThemeDoc, UiDoc};
use crate::undo::{EditorCommand, UndoStack};

/// Errors produced by `vn-editor-core` workspace, import, and export operations.
#[derive(Debug)]
pub enum EditorError {
    /// Filesystem I/O or path-jail failure.
    Io {
        /// Affected path.
        path: PathBuf,
        /// Error details.
        message: String,
    },
    /// Project manifest, CSV, or JSON parsing error.
    Parse(String),
    /// Validation or compilation failed with structured diagnostics.
    Validation(Diagnostics),
    /// Requested locale code is invalid or unsafe as a filename.
    InvalidLocale(String),
    /// Target directory for project creation is non-empty and `overwrite` was `false`.
    TargetNotEmpty(PathBuf),
    /// Requested export target is not supported (no fake/empty shell produced).
    UnsupportedExport {
        /// Target platform identifier (e.g. `"web"`, `"android"`).
        target: &'static str,
        /// Honest explanation of why the target is unsupported.
        reason: String,
    },
    /// Invoking `cargo build` or packaging a standalone executable failed.
    ExportBuildFailed {
        /// Detailed build/packaging failure reason (including stderr when available).
        message: String,
    },
    /// Imported asset failed type, header, size, dimension, or path-jail validation.
    InvalidAsset(String),
}

impl fmt::Display for EditorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
            Self::Validation(diags) => write!(f, "{}", diags.to_human_string()),
            Self::InvalidLocale(code) => write!(f, "invalid locale tag: '{code}'"),
            Self::TargetNotEmpty(path) => write!(
                f,
                "target directory '{}' is not empty (pass overwrite=true to replace)",
                path.display()
            ),
            Self::UnsupportedExport { target, reason } => {
                write!(f, "unsupported export target '{target}': {reason}")
            }
            Self::ExportBuildFailed { message } => write!(f, "export build failed: {message}"),
            Self::InvalidAsset(msg) => write!(f, "invalid asset: {msg}"),
        }
    }
}

impl std::error::Error for EditorError {}

/// Configuration for creating a new Marko VN project via [`Workspace::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProjectOptions {
    /// Stable project identifier (ASCII letters, digits, `_`, `-`).
    pub game_id: String,
    /// Display title written into the starter `game.title` localization key.
    pub title: String,
    /// Primary fallback locale (e.g. `"en"`, `"ar"`, `"ja"`).
    pub default_locale: String,
    /// Optional additional starter locales (each receives complete starter keys).
    pub extra_locales: Vec<String>,
    /// When `true`, writes a starter `graph.json` instead of `story.json`.
    pub use_graph_file: bool,
    /// Must be `true` to initialize inside a non-empty existing directory.
    pub overwrite: bool,
}

impl Default for NewProjectOptions {
    fn default() -> Self {
        Self {
            game_id: "my_vn_project".to_string(),
            title: "My Visual Novel".to_string(),
            default_locale: "en".to_string(),
            extra_locales: Vec::new(),
            use_graph_file: false,
            overwrite: false,
        }
    }
}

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
    dirty_buffers: BTreeSet<String>,
    diagnostics: Diagnostics,
    undo: UndoStack,
}

impl Workspace {
    /// Creates a new, valid, compilable Marko VN project skeleton inside `target_dir`
    /// and opens it ready to edit.
    ///
    /// Enforces Phase A path-jail rules:
    /// - Rejects symlinked `target_dir` or any symlinked subdirectory escaping `target_dir`.
    /// - Rejects unsafe `game_id` or invalid BCP-47 locale tags.
    /// - Refuses a non-empty `target_dir` unless `opts.overwrite` is `true`.
    pub fn create(
        target_dir: impl Into<PathBuf>,
        opts: &NewProjectOptions,
    ) -> Result<Self, EditorError> {
        let root = target_dir.into();
        let game_id = opts.game_id.trim();
        validate_safe_filename_stem(game_id)?;
        if !game_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(EditorError::Parse(format!(
                "game_id '{game_id}' must contain only ASCII letters, digits, '_', or '-'"
            )));
        }

        let default_locale = opts.default_locale.trim();
        if !is_valid_locale_tag(default_locale) {
            return Err(EditorError::InvalidLocale(opts.default_locale.clone()));
        }

        let mut locales = vec![default_locale.to_string()];
        let mut seen = BTreeSet::new();
        seen.insert(default_locale.to_string());
        for extra in &opts.extra_locales {
            let trimmed = extra.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !is_valid_locale_tag(trimmed) {
                return Err(EditorError::InvalidLocale(extra.clone()));
            }
            if seen.insert(trimmed.to_string()) {
                locales.push(trimmed.to_string());
            }
        }

        // Reject symlinked target_dir before creating or writing anything.
        if let Ok(meta) = std::fs::symlink_metadata(&root) {
            if meta.file_type().is_symlink() {
                return Err(EditorError::Io {
                    path: root,
                    message: "refusing to create project inside a symlinked directory".to_string(),
                });
            }
            if !meta.is_dir() {
                return Err(EditorError::Io {
                    path: root,
                    message: "target path exists and is not a directory".to_string(),
                });
            }
            let has_entries = std::fs::read_dir(&root)
                .map_err(|e| EditorError::Io {
                    path: root.clone(),
                    message: e.to_string(),
                })?
                .next()
                .is_some();
            if has_entries && !opts.overwrite {
                return Err(EditorError::TargetNotEmpty(root));
            }
        } else {
            std::fs::create_dir_all(&root).map_err(|e| EditorError::Io {
                path: root.clone(),
                message: e.to_string(),
            })?;
        }

        // Verify subdirectories are path-jailed inside `root`.
        for sub in ["i18n", "assets", "catalogs", "ui", "ui/screens", "scripts"] {
            let dir = resolve_safe_relative_path(&root, sub).map_err(|e| EditorError::Io {
                path: root.join(sub),
                message: format!("unsafe project subdirectory '{sub}': {e}"),
            })?;
            std::fs::create_dir_all(&dir).map_err(|e| EditorError::Io {
                path: dir,
                message: e.to_string(),
            })?;
        }

        let story_rel = if opts.use_graph_file {
            "graph.json"
        } else {
            "story.json"
        };
        let story_key = if opts.use_graph_file {
            "graph_file"
        } else {
            "story_file"
        };

        // 1. project.json
        let mut project_json = String::from("{\n  \"format_version\": 1,\n  \"game_id\": ");
        write_json_str(&mut project_json, game_id);
        project_json
            .push_str(",\n  \"title_key\": \"game.title\",\n  \"entry_label\": \"start\",\n  ");
        write_json_str(&mut project_json, story_key);
        project_json.push_str(": ");
        write_json_str(&mut project_json, story_rel);
        project_json
            .push_str(",\n  \"vars\": {\n    \"player_name\": \"Player\"\n  },\n  \"locales\": [");
        for (i, loc) in locales.iter().enumerate() {
            if i > 0 {
                project_json.push_str(", ");
            }
            write_json_str(&mut project_json, loc);
        }
        project_json.push_str("],\n  \"default_locale\": ");
        write_json_str(&mut project_json, default_locale);
        project_json.push_str(",\n  \"asset_root\": \"assets\"\n}\n");
        write_jailed_file(&root, "project.json", project_json.as_bytes())?;

        // 2. story.json or graph.json
        let story_content = if opts.use_graph_file {
            starter_graph_json()
        } else {
            starter_story_json()
        };
        write_jailed_file(&root, story_rel, story_content.as_bytes())?;

        // 3. i18n/<locale>.json for every declared locale
        let title_str = if opts.title.trim().is_empty() {
            game_id
        } else {
            opts.title.trim()
        };
        for loc in &locales {
            let mut i18n_json = String::from("{\n");
            let pairs = [
                ("actor.narrator.name", "Narrator"),
                ("game.title", title_str),
                ("story.choice.explore", "Look around"),
                ("story.choice.finish", "End scene"),
                ("story.choice.prompt", "What would you like to do?"),
                (
                    "story.explore.line",
                    "Everything is quiet and ready for your story.",
                ),
                (
                    "story.welcome",
                    "Welcome to your new visual novel, {player}!",
                ),
            ];
            for (i, (k, v)) in pairs.iter().enumerate() {
                i18n_json.push_str("  ");
                write_json_str(&mut i18n_json, k);
                i18n_json.push_str(": ");
                write_json_str(&mut i18n_json, v);
                if i + 1 < pairs.len() {
                    i18n_json.push(',');
                }
                i18n_json.push('\n');
            }
            i18n_json.push_str("}\n");
            write_jailed_file(&root, &format!("i18n/{loc}.json"), i18n_json.as_bytes())?;
        }

        // 4. assets/assets.json
        write_jailed_file(&root, "assets/assets.json", b"{\n  \"assets\": []\n}\n")?;

        // 5. catalogs/*.json
        write_jailed_file(&root, "catalogs/actors.json", b"{\n  \"actors\": []\n}\n")?;
        write_jailed_file(
            &root,
            "catalogs/world.json",
            b"{\n  \"locations\": [],\n  \"schedules\": [],\n  \"quests\": [],\n  \"triggers\": [],\n  \"clues\": []\n}\n",
        )?;
        write_jailed_file(
            &root,
            "catalogs/sim.json",
            b"{\n  \"currencies\": [],\n  \"items\": [],\n  \"shops\": [],\n  \"recipes\": [],\n  \"loot_tables\": []\n}\n",
        )?;
        write_jailed_file(
            &root,
            "catalogs/achievements.json",
            b"{\n  \"achievements\": []\n}\n",
        )?;

        // 6. ui/theme.json & ui/screens/dialogue.json
        write_jailed_file(
            &root,
            "ui/theme.json",
            ThemeDoc::default().to_json().as_bytes(),
        )?;
        write_jailed_file(
            &root,
            "ui/screens/dialogue.json",
            UiDoc::default_dialogue_screen().to_json().as_bytes(),
        )?;

        // 7. scripts/sample.rhai
        let starter_script = concat!(
            "// Deterministic integer-only Rhai starter script.\n",
            "let roll = rng_range(1, 6);\n",
            "roll\n"
        );
        write_jailed_file(&root, "scripts/sample.rhai", starter_script.as_bytes())?;

        Self::open(root)
    }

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
            dirty_buffers: BTreeSet::new(),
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

    /// Mutable access to the multilingual localization document (e.g. for bulk CSV/JSON import).
    pub fn i18n_mut(&mut self) -> &mut I18nDoc {
        &mut self.i18n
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
        if !is_valid_locale_tag(code) {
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

fn write_jailed_file(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), EditorError> {
    let target = resolve_safe_relative_path(root, rel).map_err(|e| EditorError::Io {
        path: root.join(rel),
        message: format!("unsafe project file path '{rel}': {e}"),
    })?;
    write_atomic_bytes(&target, bytes).map_err(|e| EditorError::Io {
        path: target,
        message: e.to_string(),
    })
}

fn starter_story_json() -> String {
    r#"{
  "labels": {
    "start": "n_welcome",
    "explore": "n_explore",
    "finish": "n_end"
  },
  "nodes": [
    {
      "id": "n_welcome",
      "kind": "say",
      "speaker": "actor.narrator.name",
      "text": "story.welcome",
      "args": {
        "player": "player_name"
      }
    },
    {
      "id": "n_choice",
      "kind": "menu",
      "text": "story.choice.prompt",
      "options": [
        {
          "label_key": "story.choice.explore",
          "target": "explore"
        },
        {
          "label_key": "story.choice.finish",
          "target": "finish"
        }
      ]
    },
    {
      "id": "n_explore",
      "kind": "say",
      "speaker": "actor.narrator.name",
      "text": "story.explore.line"
    },
    {
      "id": "n_end",
      "kind": "end"
    }
  ]
}
"#
    .to_string()
}

fn starter_graph_json() -> String {
    r#"{
  "labels": {
    "start": "n_welcome",
    "explore": "n_explore",
    "finish": "n_end"
  },
  "nodes": [
    {
      "id": "n_welcome",
      "kind": "say",
      "speaker": "actor.narrator.name",
      "text": "story.welcome",
      "args": {
        "player": "player_name"
      }
    },
    {
      "id": "n_choice",
      "kind": "menu",
      "text": "story.choice.prompt"
    },
    {
      "id": "n_explore",
      "kind": "say",
      "speaker": "actor.narrator.name",
      "text": "story.explore.line"
    },
    {
      "id": "n_end",
      "kind": "end"
    }
  ],
  "edges": [
    { "from": "n_welcome", "from_port": "next", "to": "n_choice", "to_port": "in" },
    { "from": "n_choice", "from_port": "option", "to": "n_explore", "to_port": "in", "label_key": "story.choice.explore" },
    { "from": "n_choice", "from_port": "option", "to": "n_end", "to_port": "in", "label_key": "story.choice.finish" },
    { "from": "n_explore", "from_port": "next", "to": "n_end", "to_port": "in" }
  ]
}
"#
    .to_string()
}

/// Validates that `stem` is a safe single filename component (no path separators,
/// traversal segments, NUL bytes, or Windows drive prefixes).
pub(crate) fn validate_safe_filename_stem(stem: &str) -> Result<(), EditorError> {
    if stem.is_empty()
        || stem == "."
        || stem == ".."
        || stem.contains('/')
        || stem.contains('\\')
        || stem.contains('\0')
        || stem.contains(':')
    {
        return Err(EditorError::Parse(format!(
            "unsafe identifier '{stem}' for output filenames"
        )));
    }
    Ok(())
}
