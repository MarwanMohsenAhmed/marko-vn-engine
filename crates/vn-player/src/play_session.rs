//! Live Play Mode session wrapping a real `vn_runtime::Engine`, multilingual
//! `vn_i18n::Localizer`, and canonical `vn_ui::DrawCmd` rendering & hit-testing.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use unicode_segmentation::UnicodeSegmentation;

use vn_bundle::{read_bundle_file, register_builtin_effects, BuiltinEffectBinding, PakArchive};
use vn_core::{Id, Interner, Value};
use vn_i18n::{Direction, Locale, Localizer};
use vn_runtime::{
    ContentBundle, Engine, EngineCommand, EngineConfig, EngineOutput, MinigameRegistry,
};
use vn_story::{Frame, FrameKind};
use vn_tools::{compile_project, CompiledProject};
use vn_ui::{
    draw_list_scaled, hit_test, resolve_with_measurer, Align, ButtonStyle, DrawCmd, Layout, Node,
    Rect, SafeAreaInsets, Size, TextMeasurer, Theme, UiState,
};

use crate::rhai_host::{
    apply_script_mutations_transactional, build_script_snapshot_with_sim,
    load_project_rhai_scripts, register_rhai_host,
};

/// Errors produced by [`PlaySession`].
#[derive(Debug)]
pub struct PlayError(pub String);

impl fmt::Display for PlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlayError {}

/// Default typewriter reveal speed in grapheme clusters per second.
pub const DEFAULT_TYPEWRITER_CPS: f32 = 45.0;

/// Interactive Play Mode session shared by standalone `vn-app` and editor preview.
pub struct PlaySession {
    engine: Engine,
    localizer: Localizer,
    active_locale: Locale,
    last_output: Option<EngineOutput>,
    theme: Theme,
    asset_paths: BTreeMap<String, PathBuf>,
    pak: Option<PakArchive>,
    nvl_mode: bool,
    typewriter_cps: f32,
    reveal_elapsed_secs: f32,
    reveal_total_clusters: usize,
    reveal_complete: bool,
}

impl PlaySession {
    /// Opens a source project directory (`project.json`), compiles it via `vn-tools`,
    /// loads `scripts/*.rhai`, registers path-jailed `assets/`, and boots a live session.
    pub fn open_project(
        project_dir: &Path,
        locale_override: Option<&str>,
        seed: u64,
    ) -> Result<Self, PlayError> {
        let compiled = compile_project(project_dir).map_err(|d| PlayError(d.to_human_string()))?;
        let locale = locale_override
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| compiled.default_locale.clone());
        let scripts = load_project_rhai_scripts(project_dir)
            .map_err(|e| PlayError(format!("rhai scripts load: {e}")))?;
        let mut session = Self::from_compiled_with_scripts(
            &compiled,
            compiled.i18n.clone(),
            &locale,
            seed,
            scripts,
        )?;
        session.register_project_assets(project_dir);
        Ok(session)
    }

    /// Opens an exported packaged build directory containing `manifest.json` (or a
    /// `*.vnbundle` file), an optional `.vnpak` archive, and optional `assets/` + `scripts/`.
    pub fn open_bundle_dir(
        bundle_dir: &Path,
        locale_override: Option<&str>,
        seed: u64,
    ) -> Result<Self, PlayError> {
        let (bundle_rel, pak_rel) = locate_bundle_and_pak(bundle_dir)?;
        let bundle_path = vn_tools::resolve_safe_relative_path(bundle_dir, &bundle_rel)
            .map_err(|e| PlayError(format!("unsafe bundle path '{bundle_rel}': {e}")))?;
        let loaded = read_bundle_file(&bundle_path)
            .map_err(|e| PlayError(format!("bundle load '{}': {e}", bundle_path.display())))?;
        let locale = locale_override
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| loaded.default_locale.clone());
        let scripts = load_project_rhai_scripts(bundle_dir)
            .map_err(|e| PlayError(format!("rhai scripts load: {e}")))?;
        let pak =
            if let Some(rel) = pak_rel {
                let pak_path = vn_tools::resolve_safe_relative_path(bundle_dir, &rel)
                    .map_err(|e| PlayError(format!("unsafe pak path '{rel}': {e}")))?;
                if pak_path.is_file() {
                    Some(PakArchive::open(&pak_path).map_err(|e| {
                        PlayError(format!("pak load '{}': {e}", pak_path.display()))
                    })?)
                } else {
                    None
                }
            } else {
                None
            };

        let mut session = Self::boot_content_bundle(
            loaded.content,
            &loaded.builtin_effects,
            loaded.i18n,
            &locale,
            seed,
            scripts,
            pak,
        )?;
        session.register_project_assets(bundle_dir);
        Ok(session)
    }

    /// Opens either a source project directory (when `project.json` exists) or an
    /// exported packaged build directory (`.vnbundle` + `.vnpak`).
    pub fn open_project_or_bundle(
        dir: &Path,
        locale_override: Option<&str>,
        seed: u64,
    ) -> Result<Self, PlayError> {
        if dir.join("project.json").is_file() {
            Self::open_project(dir, locale_override, seed)
        } else {
            Self::open_bundle_dir(dir, locale_override, seed)
        }
    }

    /// Boots a live [`PlaySession`] from a compiled project and `localizer`.
    ///
    /// Automatically registers the sandboxed `std.run_rhai` host effect for inline
    /// scripts. To also expose named project scripts from `scripts/*.rhai`, call
    /// [`PlaySession::from_compiled_with_scripts`].
    pub fn from_compiled(
        compiled: &CompiledProject,
        localizer: Localizer,
        locale: &str,
        seed: u64,
    ) -> Result<Self, PlayError> {
        Self::from_compiled_with_scripts(compiled, localizer, locale, seed, BTreeMap::new())
    }

    /// Boots a live [`PlaySession`] from a compiled project, `localizer`, and named
    /// Rhai `scripts` table, registering both standard built-in host effects and
    /// `std.run_rhai` so editor preview and standalone `vn-app` share identical runtime
    /// behavior.
    pub fn from_compiled_with_scripts(
        compiled: &CompiledProject,
        localizer: Localizer,
        locale: &str,
        seed: u64,
        scripts: BTreeMap<String, String>,
    ) -> Result<Self, PlayError> {
        let bundle = ContentBundle::builder(compiled.program.clone(), compiled.interner.clone())
            .actors(compiled.actors.clone())
            .world(compiled.world.clone())
            .sim(compiled.sim.clone())
            .achievements(compiled.achievements.clone())
            .external_vars(compiled.external_vars.clone())
            .required_effects(compiled.required_effects.clone())
            .minigame_registry(MinigameRegistry::new())
            .build();
        Self::boot_content_bundle(
            bundle,
            &compiled.builtin_effects,
            localizer,
            locale,
            seed,
            scripts,
            None,
        )
    }

    /// Canonical boot path shared by both source projects (`open_project`) and packaged
    /// `.vnbundle` directories (`open_bundle_dir`). Registers declared built-in host
    /// effects and the sandboxed `std.run_rhai` handler with `scripts` before starting
    /// [`vn_runtime::Engine`].
    fn boot_content_bundle(
        mut content: ContentBundle,
        builtin_effects: &[BuiltinEffectBinding],
        mut localizer: Localizer,
        locale: &str,
        seed: u64,
        scripts: BTreeMap<String, String>,
        pak: Option<PakArchive>,
    ) -> Result<Self, PlayError> {
        let mut hosts = content.host_registry;
        register_builtin_effects(builtin_effects, &mut hosts);
        register_rhai_host(&mut hosts, &mut content.interner, scripts)
            .map_err(|e| PlayError(format!("rhai host init: {e}")))?;
        content.host_registry = hosts;

        let mut engine = Engine::new(content, EngineConfig::default(), seed)
            .map_err(|e| PlayError(format!("engine init: {e}")))?;
        let active_locale = Locale::new(locale);
        localizer.set_locale(active_locale.clone());
        let first = engine
            .step(EngineCommand::Continue)
            .map_err(|e| PlayError(format!("initial step: {e}")))?;
        let mut session = Self {
            engine,
            localizer,
            active_locale,
            last_output: Some(first),
            theme: Theme::parchment(),
            asset_paths: BTreeMap::new(),
            pak,
            nvl_mode: false,
            typewriter_cps: DEFAULT_TYPEWRITER_CPS,
            reveal_elapsed_secs: 0.0,
            reveal_total_clusters: 0,
            reveal_complete: true,
        };
        session.reset_typewriter_for_current_frame();
        Ok(session)
    }

    /// Toggles full-screen **NVL mode** presentation (does not affect `GameState`).
    pub fn set_nvl_mode(&mut self, enabled: bool) {
        self.nvl_mode = enabled;
    }

    /// Whether **NVL mode** presentation is currently active.
    #[must_use]
    pub const fn is_nvl_mode(&self) -> bool {
        self.nvl_mode
    }

    /// Configured typewriter reveal speed in grapheme clusters per second (`0.0` = instant).
    #[must_use]
    pub const fn typewriter_speed(&self) -> f32 {
        self.typewriter_cps
    }

    /// Configures the typewriter reveal speed in grapheme clusters per second.
    ///
    /// Pass `0.0` (or non-finite) for instant reveal. Does not affect `GameState`.
    pub fn set_typewriter_speed(&mut self, clusters_per_sec: f32) {
        self.typewriter_cps = if clusters_per_sec.is_finite() {
            clusters_per_sec.max(0.0)
        } else {
            0.0
        };
        if self.typewriter_cps <= 0.0 {
            self.reveal_complete = true;
        } else if !self.reveal_complete {
            let shown = (self.reveal_elapsed_secs * self.typewriter_cps).floor() as usize;
            if shown >= self.reveal_total_clusters {
                self.reveal_complete = true;
            }
        }
    }

    /// Returns the active cluster reveal limit for the current `Say` line, or `None`
    /// when the line is fully revealed (or when no `Say` frame is active).
    #[must_use]
    pub fn current_reveal_clusters(&self) -> Option<usize> {
        if self.reveal_complete || self.typewriter_cps <= 0.0 || self.reveal_total_clusters == 0 {
            return None;
        }
        let shown = (self.reveal_elapsed_secs * self.typewriter_cps).floor() as usize;
        if shown >= self.reveal_total_clusters {
            None
        } else {
            Some(shown)
        }
    }

    /// Total grapheme clusters in the current `Say` line (`0` for non-`Say` frames).
    #[must_use]
    pub const fn reveal_total_clusters(&self) -> usize {
        self.reveal_total_clusters
    }

    /// Returns `true` when the current line's typewriter reveal has finished.
    #[must_use]
    pub fn is_reveal_complete(&self) -> bool {
        self.current_reveal_clusters().is_none()
    }

    /// Immediately reveals the full current `Say` line.
    ///
    /// Returns `true` if the line was still mid-reveal before this call.
    pub fn complete_reveal(&mut self) -> bool {
        if self.is_reveal_complete() {
            return false;
        }
        self.reveal_complete = true;
        true
    }

    /// Advances the presentation-only typewriter reveal clock by `dt_secs`.
    ///
    /// Returns `true` if the visible cluster count changed (caller should redraw).
    pub fn tick_typewriter(&mut self, dt_secs: f32) -> bool {
        if self.reveal_complete
            || self.typewriter_cps <= 0.0
            || !dt_secs.is_finite()
            || dt_secs <= 0.0
        {
            return false;
        }
        let before = self.current_reveal_clusters();
        self.reveal_elapsed_secs += dt_secs;
        let shown = (self.reveal_elapsed_secs * self.typewriter_cps).floor() as usize;
        if shown >= self.reveal_total_clusters {
            self.reveal_complete = true;
        }
        self.current_reveal_clusters() != before
    }

    /// Interactive click/advance handler shared by `vn-app` and `vn-editor-app`:
    /// if the current `Say` line is still revealing, completes the line first and
    /// returns `Ok(false)`; otherwise steps the story via [`Self::continue_step`]
    /// and returns `Ok(true)`.
    pub fn advance_or_complete(&mut self) -> Result<bool, PlayError> {
        if self.engine.current_frame().map(|f| f.kind) == Some(FrameKind::Say)
            && !self.is_reveal_complete()
        {
            self.complete_reveal();
            return Ok(false);
        }
        let _ = self.continue_step()?;
        Ok(true)
    }

    fn current_say_cluster_count(&self) -> usize {
        let Some(frame) = self.engine.current_frame() else {
            return 0;
        };
        if frame.kind != FrameKind::Say {
            return 0;
        }
        let interner = self.engine.interner();
        let raw_text = frame
            .text
            .and_then(|id| interner.resolve(id))
            .map(|k| self.resolve_key_with_args(k, &frame.text_args))
            .unwrap_or_default();
        let plain = vn_ui::richtext::parse_rich_text(&raw_text).plain;
        plain.graphemes(true).count()
    }

    fn reset_typewriter_for_current_frame(&mut self) {
        self.reveal_elapsed_secs = 0.0;
        self.reveal_total_clusters = self.current_say_cluster_count();
        self.reveal_complete = self.reveal_total_clusters == 0 || self.typewriter_cps <= 0.0;
    }

    fn refresh_typewriter_total(&mut self) {
        self.reveal_total_clusters = self.current_say_cluster_count();
        if self.reveal_total_clusters == 0 || self.typewriter_cps <= 0.0 {
            self.reveal_complete = true;
        } else if !self.reveal_complete {
            let shown = (self.reveal_elapsed_secs * self.typewriter_cps).floor() as usize;
            if shown >= self.reveal_total_clusters {
                self.reveal_complete = true;
            }
        }
    }

    /// Returns a clean plain-text announcement suitable for OS screen readers / TTS
    /// (`AccessKit` / self-voicing).
    #[must_use]
    pub fn accessibility_announcement(&self) -> Option<String> {
        let frame = self.engine.current_frame()?;
        let interner = self.engine.interner();
        let speaker = frame
            .speaker
            .and_then(|id| interner.resolve(id))
            .map(|k| self.resolve_key(k));
        let body = frame.text.and_then(|id| interner.resolve(id)).map(|k| {
            vn_ui::richtext::parse_rich_text(&self.resolve_key_with_args(k, &frame.text_args)).plain
        });
        match (speaker, body) {
            (Some(s), Some(b)) => Some(format!("{s}: {b}")),
            (None, Some(b)) => Some(b),
            _ => None,
        }
    }

    /// Scans `<project_root>/assets/assets.json` so [`Self::render_draw_list`] and GPU
    /// renderers can resolve background, doll, and icon IDs to real image files.
    pub fn register_project_assets(&mut self, project_root: &Path) {
        self.asset_paths.clear();
        let Ok(canon_project) = std::fs::canonicalize(project_root) else {
            return;
        };
        let assets_dir = project_root.join("assets");
        let Ok(canon_assets) = std::fs::canonicalize(&assets_dir) else {
            return;
        };
        if !canon_assets.starts_with(&canon_project) {
            return;
        }
        let Ok(manifest_path) =
            vn_tools::resolve_safe_relative_path(project_root, "assets/assets.json")
        else {
            return;
        };
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            return;
        };
        let Ok(json) = vn_tools::json::parse_json_str("assets/assets.json", &raw) else {
            return;
        };
        if let Some(arr) = json
            .as_object()
            .and_then(|o| o.get("assets"))
            .and_then(|e| e.value.as_array())
        {
            for item in arr {
                if let Some(obj) = item.as_object() {
                    if let (Some(id), Some(rel)) = (
                        obj.get("id").and_then(|e| e.value.as_str()),
                        obj.get("path").and_then(|e| e.value.as_str()),
                    ) {
                        if let Ok(full) = vn_tools::resolve_safe_relative_path(&canon_assets, rel) {
                            if full.starts_with(&canon_project) && full.is_file() {
                                self.asset_paths.insert(id.to_string(), full);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Returns the resolved disk path for `asset_id`, if registered.
    #[must_use]
    pub fn asset_path(&self, asset_id: &str) -> Option<&Path> {
        self.asset_paths.get(asset_id).map(PathBuf::as_path)
    }

    /// Reads raw bytes for `asset_id` from registered disk paths or the loaded `.vnpak`.
    #[must_use]
    pub fn read_asset_bytes(&self, asset_id: &str) -> Option<Vec<u8>> {
        if let Some(path) = self.asset_paths.get(asset_id) {
            if let Ok(bytes) = std::fs::read(path) {
                return Some(bytes);
            }
        }
        if let Some(pak) = &self.pak {
            if let Ok(bytes) = pak.read_entry(asset_id) {
                return Some(bytes);
            }
        }
        None
    }

    /// Currently active scene background asset ID tracked by `engine.stage()`.
    #[must_use]
    pub fn active_background_asset(&self) -> Option<String> {
        let bg_id = self.engine.stage().background()?;
        self.engine.interner().resolve(bg_id).map(ToOwned::to_owned)
    }

    /// Resolves a character portrait/doll asset ID for the active speaker & face expression.
    #[must_use]
    pub fn active_speaker_asset(&self) -> Option<String> {
        let frame = self.engine.current_frame()?;
        let speaker_id = frame.speaker?;
        let interner = self.engine.interner();
        let speaker_raw = interner.resolve(speaker_id)?;
        // Support both `"actor.hosny.name"` and plain `"hosny"`.
        let actor_slug = speaker_raw
            .strip_prefix("actor.")
            .and_then(|s| s.strip_suffix(".name"))
            .unwrap_or(speaker_raw);
        let face = frame
            .face
            .and_then(|id| interner.resolve(id))
            .unwrap_or("neutral");
        [
            format!("{actor_slug}_{face}"),
            format!("{actor_slug}_neutral"),
            actor_slug.to_string(),
        ]
        .into_iter()
        .find(|candidate| {
            self.asset_paths.contains_key(candidate)
                || self.pak.as_ref().is_some_and(|p| p.contains(candidate))
        })
    }

    /// Lists all `(asset_id, path)` images on disk referenced by the current resting frame.
    #[must_use]
    pub fn active_image_assets(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        if let Some(bg) = self.active_background_asset() {
            if let Some(p) = self.asset_paths.get(&bg) {
                out.push((bg, p.clone()));
            }
        }
        if let Some(doll) = self.active_speaker_asset() {
            if let Some(p) = self.asset_paths.get(&doll) {
                out.push((doll, p.clone()));
            }
        }
        out
    }

    /// Lists all active image asset IDs (whether backed by disk or `.vnpak`).
    #[must_use]
    pub fn active_image_asset_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(bg) = self.active_background_asset() {
            out.push(bg);
        }
        if let Some(doll) = self.active_speaker_asset() {
            out.push(doll);
        }
        out
    }

    /// Read-only access to the underlying [`vn_runtime::Engine`].
    #[must_use]
    pub const fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Latest [`EngineOutput`] produced by the running session.
    #[must_use]
    pub const fn last_output(&self) -> Option<&EngineOutput> {
        self.last_output.as_ref()
    }

    /// Currently active preview locale (supports any BCP-47 tag).
    #[must_use]
    pub const fn active_locale(&self) -> &Locale {
        &self.active_locale
    }

    /// Text/layout direction corresponding to the active preview locale.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.active_locale.direction()
    }

    /// Switches the preview locale without resetting [`vn_state::GameState`].
    pub fn set_locale(&mut self, locale: &str) {
        self.active_locale = Locale::new(locale);
        self.localizer.set_locale(self.active_locale.clone());
        self.refresh_typewriter_total();
    }

    /// Hot-reloads updated localization strings without resetting `GameState`.
    pub fn set_localizer(&mut self, mut localizer: Localizer) {
        localizer.set_locale(self.active_locale.clone());
        self.localizer = localizer;
        self.refresh_typewriter_total();
    }

    /// Number of selectable choices on the current frame (`0` unless resting on `FrameKind::Menu`).
    #[must_use]
    pub fn menu_option_count(&self) -> usize {
        match self.engine.current_frame() {
            Some(f) if f.kind == FrameKind::Menu => f.options.len(),
            _ => 0,
        }
    }

    /// Hit-tests `(x, y)` in logical pixels against the canonical `vn-ui` layout of the
    /// current frame, returning the menu choice index if a menu option button was hit.
    #[must_use]
    pub fn hit_test_menu_choice(&self, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        self.hit_test_menu_choice_scaled(x, y, width, height, 1.0)
    }

    /// Hit-tests `(x, y)` in physical pixels against the canonical DPI-scaled
    /// `vn-ui` layout tree, returning the menu choice index if a button was hit.
    #[must_use]
    pub fn hit_test_menu_choice_scaled(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        scale_factor: f32,
    ) -> Option<usize> {
        let frame = self.engine.current_frame()?;
        if frame.kind != FrameKind::Menu {
            return None;
        }
        let w = width.max(1.0);
        let h = height.max(1.0);
        let ui_dir = match self.direction() {
            Direction::Rtl => vn_ui::Direction::Rtl,
            Direction::Ltr => vn_ui::Direction::Ltr,
        };
        let viewport = Rect::new(0.0, 0.0, w, h);
        let root = self.build_ui_tree(Some(frame));
        let placed = resolve_with_measurer(
            &root,
            viewport,
            SafeAreaInsets::default(),
            ui_dir,
            scale_factor,
            None,
        );
        let hit_id = hit_test(&placed, x, y)?;
        let idx = hit_id.strip_prefix("opt_")?.parse::<usize>().ok()?;
        (idx < frame.options.len()).then_some(idx)
    }

    /// Advances the story by one `Continue` command.
    pub fn continue_step(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Continue)
            .map_err(|e| PlayError(humanize_ids(&e.to_string(), self.engine.interner())))?;
        self.last_output = Some(out);
        self.reset_typewriter_for_current_frame();
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Selects a menu choice index.
    pub fn choose(&mut self, index: usize) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Choose(index))
            .map_err(|e| PlayError(humanize_ids(&e.to_string(), self.engine.interner())))?;
        self.last_output = Some(out);
        self.reset_typewriter_for_current_frame();
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Undoes to the previous paired rollback checkpoint.
    pub fn undo(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Undo)
            .map_err(|e| PlayError(e.to_string()))?;
        self.last_output = Some(out);
        self.reset_typewriter_for_current_frame();
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Redoes a previously undone paired rollback checkpoint.
    pub fn redo(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Redo)
            .map_err(|e| PlayError(e.to_string()))?;
        self.last_output = Some(out);
        self.reset_typewriter_for_current_frame();
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Jumps live Play Mode execution directly to `node_name` inside the loaded program.
    pub fn jump_to_node_name(&mut self, node_name: &str) -> Result<&EngineOutput, PlayError> {
        let Some(node_id) = self.engine.interner().get(node_name) else {
            return Err(PlayError(format!("unknown story node '{node_name}'")));
        };
        let out = self
            .engine
            .jump_to_node(node_id)
            .map_err(|e| PlayError(e.to_string()))?;
        self.last_output = Some(out);
        self.reset_typewriter_for_current_frame();
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Returns the active resting story node name, if any (for highlighting in Story Graph).
    #[must_use]
    pub fn active_node_name(&self) -> Option<String> {
        let node_id = self.engine.current_frame()?.node?;
        self.engine
            .interner()
            .resolve(node_id)
            .map(ToOwned::to_owned)
    }

    /// Restarts the run with `seed`.
    pub fn new_game(&mut self, seed: u64) -> Result<&EngineOutput, PlayError> {
        let _ = self
            .engine
            .step(EngineCommand::NewGame { seed })
            .map_err(|e| PlayError(e.to_string()))?;
        self.continue_step()
    }

    /// Clears undo/redo history (`GAP-1` rollback barrier).
    pub fn rollback_barrier(&mut self) {
        self.engine.rollback_barrier();
    }

    /// Overrides a `GameState` variable for debugger testing.
    pub fn set_var_override(&mut self, var: Id, value: Value) -> Result<(), PlayError> {
        self.engine
            .set_var_override(var, value)
            .map_err(|e| PlayError(e.to_string()))
    }

    /// Parses `raw` as `bool`, `i64`, or `String` and overrides the named variable.
    pub fn set_var_override_str(&mut self, name: &str, raw: &str) -> Result<(), PlayError> {
        let var_id = self
            .engine
            .interner()
            .get(name)
            .ok_or_else(|| PlayError(format!("unknown variable '{name}'")))?;
        let parsed = if raw == "true" {
            Value::Bool(true)
        } else if raw == "false" {
            Value::Bool(false)
        } else if let Ok(i) = raw.parse::<i64>() {
            Value::Int(i)
        } else {
            Value::Str(raw.trim_matches('"').to_string())
        };
        self.set_var_override(var_id, parsed)
    }

    /// Evaluates a sandboxed Rhai script against the current `GameState` snapshot and,
    /// if `commit` is `true`, atomically applies every valid mutation via `set_var_override`.
    ///
    /// Returns an error without mutating any variable if compilation, sandbox limits,
    /// or variable validation fail.
    pub fn eval_rhai(
        &mut self,
        code: &str,
        commit: bool,
    ) -> Result<vn_script::ScriptOutput, PlayError> {
        let snap = build_script_snapshot_with_sim(
            self.engine.state(),
            self.engine.sim(),
            self.engine.interner(),
            self.engine.state_hash(),
        );
        let output = vn_script::eval_script(code, &snap).map_err(|e| PlayError(e.to_string()))?;
        if !commit {
            return Ok(output);
        }

        let committed = apply_script_mutations_transactional(
            self.engine.state(),
            self.engine.sim(),
            self.engine.interner(),
            &output.mutations,
        )
        .map_err(PlayError)?;

        let changes: Vec<(Id, Value)> = committed
            .iter()
            .filter_map(|(id, val)| {
                if self.engine.state().get(id) != Some(val) {
                    Some((id, val.clone()))
                } else {
                    None
                }
            })
            .collect();

        for (id, val) in changes {
            self.engine
                .set_var_override(id, val)
                .map_err(|e| PlayError(e.to_string()))?;
        }
        Ok(output)
    }

    /// Returns a snapshot of all current `GameState` variables sorted by name.
    #[must_use]
    pub fn inspect_vars(&self) -> Vec<(String, String)> {
        let interner = self.engine.interner();
        let mut vars: Vec<(String, String)> = self
            .engine
            .state()
            .iter()
            .map(|(id, val)| {
                let name = interner
                    .resolve(id)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("#{}", id.raw()));
                let formatted = match val {
                    Value::Null => "null".to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Int(i) => i.to_string(),
                    Value::Float(f) => format!("{}", f.get()),
                    Value::Str(s) => format!("{s:?}"),
                    Value::Id(ref_id) => interner
                        .resolve(*ref_id)
                        .map(|s| format!("{s} (#{})", ref_id.raw()))
                        .unwrap_or_else(|| format!("#{}", ref_id.raw())),
                };
                (name, formatted)
            })
            .collect();
        vars.sort_by(|a, b| a.0.cmp(&b.0));
        vars
    }

    /// Resolves a localization key using the active locale's fallback chain.
    #[must_use]
    pub fn resolve_key(&self, key: &str) -> String {
        self.localizer.text(key)
    }

    /// Resolves a localization key and interpolates `args` with Unicode BiDi isolation
    /// relative to the active locale's direction (`ar` RTL, `en`/`fr`/`zh` LTR, ...).
    #[must_use]
    pub fn resolve_key_with_args(&self, key: &str, args: &BTreeMap<Id, Value>) -> String {
        if args.is_empty() {
            return self.localizer.text(key);
        }
        let interner = self.engine.interner();
        let owned: Vec<(String, String)> = args
            .iter()
            .filter_map(|(id, val)| {
                let name = interner.resolve(*id)?.to_string();
                let rendered = match val {
                    Value::Null => "null".to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Int(i) => i.to_string(),
                    Value::Float(f) => format!("{}", f.get()),
                    Value::Str(s) => s.clone(),
                    Value::Id(ref_id) => interner
                        .resolve(*ref_id)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("#{}", ref_id.raw())),
                };
                Some((name, rendered))
            })
            .collect();
        let refs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        self.localizer.format(key, &refs)
    }

    /// Builds a [`vn_ui::DrawCmd`] list representing the current story frame (including
    /// composited scene background and active speaker doll) for `vn-gpu`.
    #[must_use]
    pub fn render_draw_list(&self, width: f32, height: f32) -> (vn_ui::Color, Vec<DrawCmd>) {
        self.render_draw_list_with_state(width, height, &UiState::default())
    }

    /// Builds the canonical [`vn_ui::DrawCmd`] list with explicit hover/focus [`UiState`].
    #[must_use]
    pub fn render_draw_list_with_state(
        &self,
        width: f32,
        height: f32,
        ui_state: &UiState,
    ) -> (vn_ui::Color, Vec<DrawCmd>) {
        self.render_draw_list_scaled(width, height, 1.0, ui_state, None)
    }

    /// Canonical DPI-scaled [`vn_ui::DrawCmd`] builder shared by standalone `vn-app`
    /// and the `vn-editor-app` preview viewport, with optional shaped [`TextMeasurer`].
    #[must_use]
    pub fn render_draw_list_scaled(
        &self,
        width: f32,
        height: f32,
        scale_factor: f32,
        ui_state: &UiState,
        measurer: Option<&dyn TextMeasurer>,
    ) -> (vn_ui::Color, Vec<DrawCmd>) {
        let w = width.max(1.0);
        let h = height.max(1.0);
        let ui_dir = match self.direction() {
            Direction::Rtl => vn_ui::Direction::Rtl,
            Direction::Ltr => vn_ui::Direction::Ltr,
        };
        let viewport = Rect::new(0.0, 0.0, w, h);
        let mut cmds = Vec::new();

        // 1. Live scene background (full-bleed cover crop).
        if let Some(bg) = self.active_background_asset() {
            cmds.push(DrawCmd::Image {
                asset: bg,
                rect: viewport,
                opacity: 1.0,
                cover: true,
            });
        }

        // 2. Active speaker character portrait positioned cleanly above the dialogue box.
        if let Some(doll) = self.active_speaker_asset() {
            let doll_h = h * 0.92;
            let doll_w = (w * 0.45).min(doll_h * 0.85);
            let doll_x = (w - doll_w) * 0.5;
            let doll_y = h - doll_h;
            cmds.push(DrawCmd::Image {
                asset: doll,
                rect: Rect::new(doll_x, doll_y, doll_w, doll_h),
                opacity: 1.0,
                cover: false,
            });
        }

        // 3. Retained `vn-ui` dialogue / menu / chrome overlay.
        let root = self.build_ui_tree(self.engine.current_frame());
        let placed = resolve_with_measurer(
            &root,
            viewport,
            SafeAreaInsets::default(),
            ui_dir,
            scale_factor,
            measurer,
        );
        cmds.extend(draw_list_scaled(
            &placed,
            &self.theme,
            ui_state,
            ui_dir,
            scale_factor,
        ));
        (self.theme.clear, cmds)
    }

    /// Builds a canonical RTL/LTR-mirrored backlog overlay [`vn_ui::DrawCmd`] list
    /// from the live `vn-runtime` backlog ring.
    #[must_use]
    pub fn render_backlog_draw_list_scaled(
        &self,
        width: f32,
        height: f32,
        scale_factor: f32,
        scroll_y: f32,
        measurer: Option<&dyn TextMeasurer>,
    ) -> (vn_ui::Color, Vec<DrawCmd>) {
        let w = width.max(1.0);
        let h = height.max(1.0);
        let ui_dir = match self.direction() {
            Direction::Rtl => vn_ui::Direction::Rtl,
            Direction::Ltr => vn_ui::Direction::Ltr,
        };
        let viewport = Rect::new(0.0, 0.0, w, h);
        let root = self.build_backlog_ui_tree(scroll_y);
        let placed = resolve_with_measurer(
            &root,
            viewport,
            SafeAreaInsets::default(),
            ui_dir,
            scale_factor,
            measurer,
        );
        let cmds = draw_list_scaled(
            &placed,
            &self.theme,
            &UiState::default(),
            ui_dir,
            scale_factor,
        );
        (self.theme.clear, cmds)
    }

    fn build_backlog_ui_tree(&self, scroll_y: f32) -> Node {
        let interner = self.engine.interner();
        let header = Node::container(
            "backlog_header",
            Layout::Row,
            vec![
                Node::label("backlog_title", "Backlog", 26.0, Align::Start)
                    .with_size(Size::Flex(1.0)),
                Node::button("backlog_close", "Close", true)
                    .with_button_style(ButtonStyle::Solid)
                    .with_size(Size::Fixed(120.0)),
            ],
        )
        .with_gap(12.0)
        .with_size(Size::Fixed(48.0));

        let mut entries = Vec::new();
        for (i, entry) in self.engine.backlog().iter().enumerate() {
            let mut row_children = Vec::new();
            if let Some(spk_id) = entry.speaker {
                let spk_raw = interner.resolve(spk_id).unwrap_or("?");
                let spk_text = self.resolve_key(spk_raw);
                row_children.push(
                    Node::label(&format!("backlog_spk_{i}"), &spk_text, 18.0, Align::Start)
                        .with_color(self.theme.accent)
                        .with_size(Size::Fixed(28.0)),
                );
            }
            let text_raw = interner
                .resolve(entry.text)
                .map(|k| self.resolve_key(k))
                .unwrap_or_default();
            let plain = vn_ui::richtext::parse_rich_text(&text_raw).plain;
            row_children.push(
                Node::label(&format!("backlog_txt_{i}"), &plain, 20.0, Align::Start)
                    .with_size(Size::Flex(1.0)),
            );
            entries.push(
                Node::panel(&format!("backlog_entry_{i}"), Layout::Column, row_children)
                    .with_padding(12.0)
                    .with_gap(6.0)
                    .with_radius(8.0)
                    .with_size(Size::Fixed(92.0)),
            );
        }

        let scroll = Node::scroll_view("backlog_scroll", Layout::Column, scroll_y, entries)
            .with_padding(12.0)
            .with_gap(10.0)
            .with_size(Size::Flex(1.0));

        Node::panel("backlog_panel", Layout::Column, vec![header, scroll])
            .with_padding(24.0)
            .with_gap(14.0)
            .with_radius(12.0)
    }

    fn build_ui_tree(&self, frame: Option<&Frame>) -> Node {
        let interner = self.engine.interner();
        let mut children = Vec::new();
        if !self.nvl_mode {
            children
                .push(Node::container("spacer", Layout::Column, vec![]).with_size(Size::Flex(1.0)));
        }

        let Some(frame) = frame else {
            children.push(
                Node::panel(
                    "empty_box",
                    Layout::Column,
                    vec![Node::label(
                        "empty_lbl",
                        "No active frame",
                        24.0,
                        Align::Center,
                    )],
                )
                .with_padding(24.0),
            );
            return Node::container("root", Layout::Column, children).with_padding(24.0);
        };

        match frame.kind {
            FrameKind::Say => {
                let mut box_children = Vec::new();
                if let Some(speaker_id) = frame.speaker {
                    let speaker_raw = interner.resolve(speaker_id).unwrap_or("?");
                    let speaker_text = self.resolve_key(speaker_raw);
                    if self.nvl_mode {
                        box_children.push(
                            Node::label("speaker", &speaker_text, 22.0, Align::Start)
                                .with_color(self.theme.accent),
                        );
                    } else {
                        // Start-aligned name box mirrors to left in LTR and right in RTL.
                        let name_box = Node::panel(
                            "name_box",
                            Layout::Column,
                            vec![Node::label("speaker", &speaker_text, 22.0, Align::Start)
                                .with_color(self.theme.accent)],
                        )
                        .with_padding(10.0)
                        .with_radius(8.0)
                        .with_size(Size::Fixed(280.0));
                        let name_row = Node::container(
                            "name_row",
                            Layout::Row,
                            vec![
                                name_box,
                                Node::container("name_spacer", Layout::Row, vec![])
                                    .with_size(Size::Flex(1.0)),
                            ],
                        )
                        .with_size(Size::Fixed(48.0));
                        children.push(name_row);
                    }
                }
                let raw_text = frame
                    .text
                    .and_then(|id| interner.resolve(id))
                    .map(|k| self.resolve_key_with_args(k, &frame.text_args))
                    .unwrap_or_default();
                let plain_text = vn_ui::richtext::parse_rich_text(&raw_text).plain;
                let text_size = if self.nvl_mode {
                    Size::Flex(1.0)
                } else {
                    Size::Fixed(96.0)
                };
                box_children.push(
                    Node::label("dialogue", &plain_text, 24.0, Align::Start)
                        .with_reveal_chars(self.current_reveal_clusters())
                        .with_size(text_size),
                );
                let box_size = if self.nvl_mode {
                    Size::Flex(1.0)
                } else {
                    Size::Fixed(176.0)
                };
                children.push(
                    Node::panel("dialogue_box", Layout::Column, box_children)
                        .with_padding(20.0)
                        .with_gap(10.0)
                        .with_radius(12.0)
                        .with_size(box_size),
                );
            }
            FrameKind::Menu => {
                let mut box_children = Vec::new();
                if let Some(prompt_id) = frame.text {
                    if let Some(k) = interner.resolve(prompt_id) {
                        box_children.push(Node::label(
                            "prompt",
                            &self.resolve_key(k),
                            22.0,
                            Align::Start,
                        ));
                    }
                }
                for (i, opt) in frame.options.iter().enumerate() {
                    let label = interner
                        .resolve(opt.label)
                        .map(|k| self.resolve_key(k))
                        .unwrap_or_else(|| format!("Option {i}"));
                    box_children.push(
                        Node::button(&format!("opt_{i}"), &label, true)
                            .with_button_style(ButtonStyle::Solid),
                    );
                }
                children.push(
                    Node::panel("menu_box", Layout::Column, box_children)
                        .with_padding(20.0)
                        .with_gap(10.0)
                        .with_radius(12.0),
                );
            }
            FrameKind::End => {
                children.push(
                    Node::panel(
                        "end_box",
                        Layout::Column,
                        vec![Node::label("end_lbl", "— END —", 28.0, Align::Center)],
                    )
                    .with_padding(24.0)
                    .with_radius(12.0)
                    .with_size(Size::Fixed(120.0)),
                );
            }
            other => {
                children.push(
                    Node::panel(
                        "other_box",
                        Layout::Column,
                        vec![Node::label(
                            "other_lbl",
                            &format!("Active frame: {other:?}"),
                            22.0,
                            Align::Center,
                        )],
                    )
                    .with_padding(20.0)
                    .with_radius(12.0)
                    .with_size(Size::Fixed(120.0)),
                );
            }
        }

        Node::container("root", Layout::Column, children).with_padding(24.0)
    }
}

fn locate_bundle_and_pak(dir: &Path) -> Result<(String, Option<String>), PlayError> {
    if let Ok(manifest_path) = vn_tools::resolve_safe_relative_path(dir, "manifest.json") {
        if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
            if let Ok(json) = vn_tools::json::parse_json_str("manifest.json", &raw) {
                if let Some(obj) = json.as_object() {
                    if let Some(bundle) = obj.get("bundle").and_then(|e| e.value.as_str()) {
                        let pak = obj
                            .get("pak")
                            .and_then(|e| e.value.as_str())
                            .map(ToOwned::to_owned);
                        return Ok((bundle.to_string(), pak));
                    }
                }
            }
        }
    }

    let entries =
        std::fs::read_dir(dir).map_err(|e| PlayError(format!("read '{}': {e}", dir.display())))?;
    let mut bundle_file: Option<String> = None;
    let mut pak_file: Option<String> = None;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
        .collect();
    names.sort();
    for name in names {
        if name.ends_with(".vnbundle") && bundle_file.is_none() {
            bundle_file = Some(name);
        } else if name.ends_with(".vnpak") && pak_file.is_none() {
            pak_file = Some(name);
        }
    }
    let bundle = bundle_file.ok_or_else(|| {
        PlayError(format!(
            "no project.json, manifest.json, or .vnbundle found in '{}'",
            dir.display()
        ))
    })?;
    Ok((bundle, pak_file))
}

/// Replaces raw `Id(N)` / `id=N` occurrences inside runtime error text with interned names.
fn humanize_ids(msg: &str, interner: &Interner) -> String {
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg;
    while let Some(pos) = rest.find("Id(").or_else(|| rest.find("id=")) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let (prefix_len, is_paren) = if after.starts_with("Id(") {
            (3, true)
        } else {
            (3, false)
        };
        let digits_start = &after[prefix_len..];
        let digit_count = digits_start.bytes().take_while(u8::is_ascii_digit).count();
        if digit_count > 0 {
            let num_str = &digits_start[..digit_count];
            let end_offset = if is_paren && digits_start.as_bytes().get(digit_count) == Some(&b')')
            {
                prefix_len + digit_count + 1
            } else {
                prefix_len + digit_count
            };
            if let Ok(raw) = num_str.parse::<u32>() {
                if let Some(name) = Id::from_raw(raw).and_then(|id| interner.resolve(id)) {
                    out.push_str(&format!("{name} (#{raw})"));
                    rest = &after[end_offset..];
                    continue;
                }
            }
        }
        out.push_str(&after[..prefix_len]);
        rest = &after[prefix_len..];
    }
    out.push_str(rest);
    out
}
