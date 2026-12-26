//! Structured, deterministically sorted diagnostics for content validation and compilation.

use std::fmt;

use crate::json::write_json_str;

/// Diagnostic severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Fails compilation / validation with exit code 1.
    Error,
    /// Advisory issue (unreachable content, unused keys/assets/vars, missing non-default translation);
    /// does not fail compilation.
    Warning,
}

impl Severity {
    /// Returns the canonical lowercase string label (`"error"` or `"warning"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Stable machine-readable diagnostic codes emitted by `vn-tools`.
pub mod code {
    // --- I/O & JSON syntax ---
    /// Required project file could not be read or does not exist.
    pub const IO_READ_ERROR: &str = "IO_READ_ERROR";
    /// File exceeded the maximum permitted input size cap.
    pub const JSON_SIZE_LIMIT: &str = "JSON_SIZE_LIMIT";
    /// File is not valid UTF-8.
    pub const JSON_INVALID_UTF8: &str = "JSON_INVALID_UTF8";
    /// Malformed JSON syntax, invalid escape, lone surrogate, or trailing data.
    pub const JSON_SYNTAX: &str = "JSON_SYNTAX";
    /// Duplicate key encountered in a JSON object.
    pub const JSON_DUPLICATE_KEY: &str = "JSON_DUPLICATE_KEY";
    /// JSON container nesting exceeded `MAX_JSON_DEPTH`.
    pub const JSON_DEPTH_LIMIT: &str = "JSON_DEPTH_LIMIT";
    /// JSON number overflowed `i64`/`u64`, was non-finite, or lost precision.
    pub const JSON_NUMBER_INVALID: &str = "JSON_NUMBER_INVALID";

    // --- Schema ---
    /// Unexpected JSON value type for a schema field.
    pub const SCHEMA_TYPE_MISMATCH: &str = "SCHEMA_TYPE_MISMATCH";
    /// Required schema field was omitted.
    pub const SCHEMA_MISSING_FIELD: &str = "SCHEMA_MISSING_FIELD";
    /// Unrecognized field in a JSON object (typo catcher).
    pub const SCHEMA_UNKNOWN_FIELD: &str = "SCHEMA_UNKNOWN_FIELD";
    /// Field value violated a domain constraint (empty ID, negative count, invalid enum, etc.).
    pub const SCHEMA_INVALID_VALUE: &str = "SCHEMA_INVALID_VALUE";

    // --- Manifest ---
    /// Unsupported `format_version` in `project.json`.
    pub const MANIFEST_UNSUPPORTED_VERSION: &str = "MANIFEST_UNSUPPORTED_VERSION";
    /// Both `story_file` and `graph_file` were specified in `project.json`.
    pub const MANIFEST_AMBIGUOUS_STORY_SOURCE: &str = "MANIFEST_AMBIGUOUS_STORY_SOURCE";
    /// `default_locale` is not listed in `locales`.
    pub const MANIFEST_INVALID_DEFAULT_LOCALE: &str = "MANIFEST_INVALID_DEFAULT_LOCALE";
    /// Duplicate locale, external variable, or required host effect in `project.json`.
    pub const MANIFEST_DUPLICATE_ENTRY: &str = "MANIFEST_DUPLICATE_ENTRY";
    /// Built-in host effect declaration does not match its `arg_kind` or references an unknown catalog entity.
    pub const MANIFEST_INVALID_BUILTIN_EFFECT: &str = "MANIFEST_INVALID_BUILTIN_EFFECT";

    // --- Expressions & Variables ---
    /// Expression string failed `vn-core::Expr::parse`.
    pub const EXPR_PARSE_ERROR: &str = "EXPR_PARSE_ERROR";
    /// Variable referenced in an expression is not owned, story-set, or declared external.
    pub const VAR_UNDECLARED: &str = "VAR_UNDECLARED";
    /// Two catalogs claim ownership of the same `GameState` variable.
    pub const VAR_OWNED_COLLISION: &str = "VAR_OWNED_COLLISION";
    /// Declared external variable is never referenced anywhere in the project.
    pub const VAR_UNUSED_EXTERNAL: &str = "VAR_UNUSED_EXTERNAL";

    // --- Host Effects ---
    /// Story, graph, or trigger uses a host effect not declared in `project.json`.
    pub const HOST_UNDECLARED_EFFECT: &str = "HOST_UNDECLARED_EFFECT";
    /// Host effect invocation supplies or omits an argument incompatible with its declared `ArgKind`.
    pub const HOST_ARG_MISMATCH: &str = "HOST_ARG_MISMATCH";
    /// Declared required host effect is never used by story, graph, or triggers.
    pub const HOST_UNUSED_EFFECT: &str = "HOST_UNUSED_EFFECT";

    // --- Story ---
    /// Story has zero nodes.
    pub const STORY_EMPTY: &str = "STORY_EMPTY";
    /// Duplicate stable node ID in story.
    pub const STORY_DUPLICATE_NODE: &str = "STORY_DUPLICATE_NODE";
    /// Duplicate label in story.
    pub const STORY_DUPLICATE_LABEL: &str = "STORY_DUPLICATE_LABEL";
    /// Jump, jump_if, call, menu option, or entry_label references an undefined label.
    pub const STORY_DANGLING_LABEL: &str = "STORY_DANGLING_LABEL";
    /// Label points to an undefined node ID.
    pub const STORY_DANGLING_LABEL_TARGET: &str = "STORY_DANGLING_LABEL_TARGET";
    /// Menu instruction has zero options.
    pub const STORY_EMPTY_MENU: &str = "STORY_EMPTY_MENU";
    /// Menu has options whose static conditions all evaluate to `false`.
    pub const STORY_MENU_ALWAYS_EMPTY: &str = "STORY_MENU_ALWAYS_EMPTY";
    /// Menu has only conditional options (no unconditional fallback; may error at runtime).
    pub const STORY_MENU_ALL_CONDITIONAL: &str = "STORY_MENU_ALL_CONDITIONAL";
    /// Story node is not statically reachable from `entry_label`.
    pub const STORY_UNREACHABLE_NODE: &str = "STORY_UNREACHABLE_NODE";
    /// `Call` argument count does not match target label formal parameter count.
    pub const STORY_CALL_ARITY_MISMATCH: &str = "STORY_CALL_ARITY_MISMATCH";
    /// `Switch` instruction has zero match cases.
    pub const STORY_EMPTY_SWITCH: &str = "STORY_EMPTY_SWITCH";
    /// `vn-story::ProgramBuilder::build` rejected the program.
    pub const STORY_BUILD_ERROR: &str = "STORY_BUILD_ERROR";

    // --- Node Graph ---
    /// Duplicate node ID in graph.
    pub const GRAPH_DUPLICATE_NODE: &str = "GRAPH_DUPLICATE_NODE";
    /// Graph edge references a non-existent source or target node.
    pub const GRAPH_DANGLING_EDGE: &str = "GRAPH_DANGLING_EDGE";
    /// Graph edge uses an invalid port kind for its source or target node.
    pub const GRAPH_INVALID_PORT: &str = "GRAPH_INVALID_PORT";
    /// Graph node is missing a required outgoing `next` or `option` edge, or has duplicate `next` edges.
    pub const GRAPH_MISSING_OR_DUPLICATE_EDGE: &str = "GRAPH_MISSING_OR_DUPLICATE_EDGE";
    /// Graph `next`/`option` edges form a cycle (cycles require explicit `jump`/`jump_if`/`call` nodes).
    pub const GRAPH_CYCLE: &str = "GRAPH_CYCLE";
    /// Graph node is unreachable from `entry_label`.
    pub const GRAPH_UNREACHABLE_NODE: &str = "GRAPH_UNREACHABLE_NODE";
    /// Multiple `next` edges merge into the same node without an explicit `jump`.
    pub const GRAPH_MERGE_REQUIRES_JUMP: &str = "GRAPH_MERGE_REQUIRES_JUMP";

    // --- Catalogs & Runtime Startup ---
    /// `ActorCatalogBuilder::build` rejected the actor catalog.
    pub const CATALOG_ACTOR_ERROR: &str = "CATALOG_ACTOR_ERROR";
    /// `WorldCatalogBuilder::build` rejected the world catalog.
    pub const CATALOG_WORLD_ERROR: &str = "CATALOG_WORLD_ERROR";
    /// `SimCatalogBuilder::build` rejected the sim catalog.
    pub const CATALOG_SIM_ERROR: &str = "CATALOG_SIM_ERROR";
    /// Quest stage is unreachable from `entry_stage`.
    pub const WORLD_UNREACHABLE_QUEST_STAGE: &str = "WORLD_UNREACHABLE_QUEST_STAGE";
    /// Runtime cross-catalog startup validation (`vn-runtime::Engine::new`) reported an issue.
    pub const RUNTIME_STARTUP_ISSUE: &str = "RUNTIME_STARTUP_ISSUE";

    // --- i18n ---
    /// Referenced i18n key is missing from the default locale table.
    pub const I18N_MISSING_KEY: &str = "I18N_MISSING_KEY";
    /// Default-locale key is missing from a non-default locale table.
    pub const I18N_MISSING_TRANSLATION: &str = "I18N_MISSING_TRANSLATION";
    /// Non-default locale contains a key absent from the default locale.
    pub const I18N_EXTRA_TRANSLATION: &str = "I18N_EXTRA_TRANSLATION";
    /// Interpolation placeholders in a non-default locale do not match the default locale.
    pub const I18N_PLACEHOLDER_MISMATCH: &str = "I18N_PLACEHOLDER_MISMATCH";
    /// Malformed `{...}` placeholder syntax in a localization string.
    pub const I18N_INVALID_PLACEHOLDER: &str = "I18N_INVALID_PLACEHOLDER";
    /// Empty or whitespace-only i18n value rejected by `vn-i18n::Catalog`.
    pub const I18N_EMPTY_VALUE: &str = "I18N_EMPTY_VALUE";
    /// Default-locale key is never referenced by manifest, story, graph, or catalogs.
    pub const I18N_UNUSED_KEY: &str = "I18N_UNUSED_KEY";

    // --- Assets ---
    /// Story cue or catalog references an asset ID not declared in `assets/assets.json`.
    pub const ASSET_UNKNOWN_ID: &str = "ASSET_UNKNOWN_ID";
    /// Duplicate logical asset ID in `assets/assets.json`.
    pub const ASSET_DUPLICATE_ID: &str = "ASSET_DUPLICATE_ID";
    /// Declared asset file does not exist on disk or is not a regular file.
    pub const ASSET_MISSING_FILE: &str = "ASSET_MISSING_FILE";
    /// Asset path attempts directory traversal (`..`), is absolute, or escapes project root via symlink.
    pub const ASSET_PATH_ESCAPE: &str = "ASSET_PATH_ESCAPE";
    /// Asset total or per-kind byte size exceeded the manifest budget.
    pub const ASSET_BUDGET_EXCEEDED: &str = "ASSET_BUDGET_EXCEEDED";
    /// Asset decoded RGBA RAM size or texture dimensions exceeded the manifest budget.
    pub const ASSET_RAM_BUDGET_EXCEEDED: &str = "ASSET_RAM_BUDGET_EXCEEDED";
    /// Multiple asset IDs point to byte-identical files (detected by content hash).
    pub const ASSET_DUPLICATE_CONTENT: &str = "ASSET_DUPLICATE_CONTENT";
    /// Declared asset ID is never referenced by story cues or catalogs.
    pub const ASSET_UNUSED: &str = "ASSET_UNUSED";

    // --- CFG Staging Scanner ---
    /// Dialogue or actor show cue is reachable with no background or scene set.
    pub const STAGE_NO_BACKGROUND: &str = "STAGE_NO_BACKGROUND";
    /// Hide cue targets an actor not currently on stage.
    pub const STAGE_HIDE_NOT_SHOWN: &str = "STAGE_HIDE_NOT_SHOWN";
    /// Stop-audio cue targets an audio channel not currently playing.
    pub const STAGE_STOP_AUDIO_NOT_PLAYING: &str = "STAGE_STOP_AUDIO_NOT_PLAYING";
    /// Control-flow merge point joins branches with inconsistent stage state.
    pub const STAGE_BRANCH_MISMATCH: &str = "STAGE_BRANCH_MISMATCH";

    // --- Playthrough ---
    /// Playthrough references a custom host effect with no registered handler.
    pub const PLAY_UNBOUND_HOST_EFFECT: &str = "PLAY_UNBOUND_HOST_EFFECT";
    /// Playthrough step expectation did not match actual engine output.
    pub const PLAY_EXPECTATION_MISMATCH: &str = "PLAY_EXPECTATION_MISMATCH";
    /// Playthrough command failed at runtime.
    pub const PLAY_RUNTIME_ERROR: &str = "PLAY_RUNTIME_ERROR";
}

/// A single structured diagnostic with source location and JSON-style content path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error or Warning.
    pub severity: Severity,
    /// Stable machine-readable code from [`code`].
    pub code: String,
    /// Project-relative forward-slash file path (e.g. `"story.json"`).
    pub file: String,
    /// 1-based line number (`0` when not tied to a specific line).
    pub line: usize,
    /// 1-based UTF-8 column number (`0` when not tied to a specific column).
    pub column: usize,
    /// JSON-path-style content path (e.g. `"story.nodes[3].options[1].label_key"`).
    pub path: String,
    /// Human-readable diagnostic explanation.
    pub message: String,
}

impl Diagnostic {
    /// Creates an [`Severity::Error`] diagnostic.
    #[must_use]
    pub fn error(
        code: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        column: usize,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code: code.into(),
            file: file.into(),
            line,
            column,
            path: path.into(),
            message: message.into(),
        }
    }

    /// Creates a [`Severity::Warning`] diagnostic.
    #[must_use]
    pub fn warning(
        code: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        column: usize,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code: code.into(),
            file: file.into(),
            line,
            column,
            path: path.into(),
            message: message.into(),
        }
    }

    /// Formats this diagnostic as a deterministic JSON object.
    pub fn write_json(&self, out: &mut String) {
        out.push('{');
        out.push_str("\"severity\":");
        write_json_str(out, self.severity.as_str());
        out.push_str(",\"code\":");
        write_json_str(out, &self.code);
        out.push_str(",\"file\":");
        write_json_str(out, &self.file);
        out.push_str(",\"line\":");
        out.push_str(&self.line.to_string());
        out.push_str(",\"column\":");
        out.push_str(&self.column.to_string());
        out.push_str(",\"path\":");
        write_json_str(out, &self.path);
        out.push_str(",\"message\":");
        write_json_str(out, &self.message);
        out.push('}');
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "{}[{}] {}:{}:{} ({}): {}",
                self.severity,
                self.code,
                self.file,
                self.line,
                self.column,
                self.path,
                self.message
            )
        } else {
            write!(
                f,
                "{}[{}] {} ({}): {}",
                self.severity, self.code, self.file, self.path, self.message
            )
        }
    }
}

/// Deterministically ordered collection of [`Diagnostic`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
}

impl Diagnostics {
    /// Creates an empty diagnostic collection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a diagnostic.
    pub fn push(&mut self, diag: Diagnostic) {
        self.items.push(diag);
    }

    /// Appends all diagnostics from another collection.
    pub fn extend_from(&mut self, other: Diagnostics) {
        self.items.extend(other.items);
    }

    /// Sorts diagnostics deterministically by `(file, line, column, code, path, severity, message)`.
    pub fn sort_deterministic(&mut self) {
        self.items.sort_by(|a, b| {
            a.file
                .cmp(&b.file)
                .then_with(|| a.line.cmp(&b.line))
                .then_with(|| a.column.cmp(&b.column))
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.severity.cmp(&b.severity))
                .then_with(|| a.message.cmp(&b.message))
        });
    }

    /// Returns all diagnostics as a slice.
    #[must_use]
    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    /// Consumes the collection and returns the underlying vector.
    #[must_use]
    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.items
    }

    /// Returns `true` if there are no diagnostics (neither errors nor warnings).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns total number of diagnostics.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if at least one [`Severity::Error`] diagnostic is present.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.items.iter().any(|d| d.severity == Severity::Error)
    }

    /// Returns the number of [`Severity::Error`] diagnostics.
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.items
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// Returns the number of [`Severity::Warning`] diagnostics.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.items
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count()
    }

    /// Serializes the diagnostic list as a deterministic JSON array.
    #[must_use]
    pub fn to_json_array(&self) -> String {
        let mut out = String::new();
        out.push('[');
        for (i, d) in self.items.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            d.write_json(&mut out);
        }
        out.push(']');
        out
    }

    /// Formats all diagnostics as human-readable lines.
    #[must_use]
    pub fn to_human_string(&self) -> String {
        let mut out = String::new();
        for d in &self.items {
            out.push_str(&d.to_string());
            out.push('\n');
        }
        out
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_human_string())
    }
}

impl std::error::Error for Diagnostics {}
