//! `vn-editor-core` — Headless, UI-agnostic backend for the Marko VN Engine GUI editor.
//!
//! Designed with strict separation from any GUI toolkit (`egui`/`winit`/etc.) and
//! first-class **multilingual** support (Arabic, English, French, Chinese, Japanese,
//! Korean, Russian, and any arbitrary BCP-47 locale tag).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod catalogs_doc;
pub mod export;
pub mod graph_doc;
pub mod i18n_doc;
pub mod meta_screens;
pub mod play_session;
pub mod presentation;
pub mod rhai_host;
pub mod ui_doc;
pub mod undo;
pub mod watcher;
pub mod workspace;

pub use crate::catalogs_doc::{
    AchievementEntry, ActorEntry, CatalogsDoc, CurrencyEntry, DollLayerEntry, ItemEntry,
    LocationEntry, OutfitEntry, QuestEntry, MAX_DOLL_LAYERS,
};
pub use crate::export::{
    audit_project_assets, build_and_export_windows_package, escape_html, export_android_pack,
    export_web_pack, export_windows_bundle, format_android_pack_json, format_web_index_html,
    format_windows_manifest_json, format_windows_readme, import_asset, read_jpeg_sof_dims,
    read_png_ihdr_dims, read_webp_dims, resolve_cargo_target_dir, AssetInfo, BudgetLimits,
    BudgetReport, ImportedAsset, WindowsBuildOptions, WindowsExportReport,
};
pub use crate::graph_doc::{GraphDoc, GraphEdge, GraphLabel, GraphNode, GraphPort};
pub use crate::i18n_doc::{
    is_valid_locale_tag, I18nDoc, I18nFilter, I18nRowStatus, I18nRowSummary,
    TranslationImportReport,
};
pub use crate::meta_screens::ScreenTemplate;
pub use crate::play_session::{PlayError, PlaySession};
pub use crate::presentation::{
    speaker_dim_opacity, PlaybackAssist, TransitionKind, TransitionPlayer, TransitionSample,
};
pub use crate::rhai_host::{
    apply_script_mutations_transactional, build_script_snapshot, build_script_snapshot_with_sim,
    load_project_rhai_scripts, register_rhai_host, script_value_to_vn, STD_RUN_RHAI,
};
pub use crate::ui_doc::{ThemeDoc, UiDoc, UiNodeDoc, UiPlacedRect, UiSizeMode, WIDGET_KINDS};
pub use crate::undo::{EditorCommand, UndoStack, DEFAULT_UNDO_CAPACITY};
pub use crate::watcher::ProjectWatcher;
pub use crate::workspace::{
    EditorError, ExportSummary, NewProjectOptions, ProjectSummary, Workspace,
};
