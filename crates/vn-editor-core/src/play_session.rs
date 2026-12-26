//! Live Play Mode session wrapping a real `vn_runtime::Engine`, multilingual
//! `vn_i18n::Localizer`, and `vn_ui::DrawCmd` rendering.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use vn_core::{Id, Interner, Value};
use vn_i18n::{Direction, Locale, Localizer};
use vn_runtime::{
    ContentBundle, Engine, EngineCommand, EngineConfig, EngineOutput, MinigameRegistry,
};
use vn_story::{Frame, FrameKind};
use vn_tools::{build_builtin_host_registry, CompiledProject};
use vn_ui::{
    draw_list, resolve, Align, ButtonStyle, DrawCmd, Layout, Node, Rect, Size, Theme, UiState,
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

/// Interactive Play Mode session for editor preview and debugging.
pub struct PlaySession {
    engine: Engine,
    localizer: Localizer,
    active_locale: Locale,
    last_output: Option<EngineOutput>,
    theme: Theme,
    asset_paths: BTreeMap<String, PathBuf>,
    nvl_mode: bool,
}

impl PlaySession {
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
        mut localizer: Localizer,
        locale: &str,
        seed: u64,
        scripts: BTreeMap<String, String>,
    ) -> Result<Self, PlayError> {
        let mut hosts = build_builtin_host_registry(compiled);
        let mut interner = compiled.interner.clone();
        crate::rhai_host::register_rhai_host(&mut hosts, &mut interner, scripts)
            .map_err(|e| PlayError(format!("rhai host init: {e}")))?;
        let bundle = ContentBundle::builder(compiled.program.clone(), interner)
            .actors(compiled.actors.clone())
            .world(compiled.world.clone())
            .sim(compiled.sim.clone())
            .achievements(compiled.achievements.clone())
            .external_vars(compiled.external_vars.clone())
            .required_effects(compiled.required_effects.clone())
            .host_registry(hosts)
            .minigame_registry(MinigameRegistry::new())
            .build();
        let mut engine = Engine::new(bundle, EngineConfig::default(), seed)
            .map_err(|e| PlayError(format!("engine init: {e}")))?;
        let active_locale = Locale::new(locale);
        localizer.set_locale(active_locale.clone());
        let first = engine
            .step(EngineCommand::Continue)
            .map_err(|e| PlayError(format!("initial step: {e}")))?;
        Ok(Self {
            engine,
            localizer,
            active_locale,
            last_output: Some(first),
            theme: Theme::parchment(),
            asset_paths: BTreeMap::new(),
            nvl_mode: false,
        })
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

    /// Returns a clean plain-text announcement suitable for OS screen readers / TTS
    /// (`AccessKit` / self-voicing, Sprint 7).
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
        .find(|candidate| self.asset_paths.contains_key(candidate))
    }

    /// Lists all `(asset_id, path)` images referenced by the current resting frame.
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
    }

    /// Hot-reloads updated localization strings without resetting `GameState`.
    pub fn set_localizer(&mut self, mut localizer: Localizer) {
        localizer.set_locale(self.active_locale.clone());
        self.localizer = localizer;
    }

    /// Advances the story by one `Continue` command.
    pub fn continue_step(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Continue)
            .map_err(|e| PlayError(humanize_ids(&e.to_string(), self.engine.interner())))?;
        self.last_output = Some(out);
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Selects a menu choice index.
    pub fn choose(&mut self, index: usize) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Choose(index))
            .map_err(|e| PlayError(humanize_ids(&e.to_string(), self.engine.interner())))?;
        self.last_output = Some(out);
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Undoes to the previous paired rollback checkpoint.
    pub fn undo(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Undo)
            .map_err(|e| PlayError(e.to_string()))?;
        self.last_output = Some(out);
        Ok(self.last_output.as_ref().expect("just set"))
    }

    /// Redoes a previously undone paired rollback checkpoint.
    pub fn redo(&mut self) -> Result<&EngineOutput, PlayError> {
        let out = self
            .engine
            .step(EngineCommand::Redo)
            .map_err(|e| PlayError(e.to_string()))?;
        self.last_output = Some(out);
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
        let snap = crate::rhai_host::build_script_snapshot_with_sim(
            self.engine.state(),
            self.engine.sim(),
            self.engine.interner(),
            self.engine.state_hash(),
        );
        let output = vn_script::eval_script(code, &snap).map_err(|e| PlayError(e.to_string()))?;
        if !commit {
            return Ok(output);
        }

        // Apply all buffered mutations sequentially on a trial GameState clone using the
        // exact same SimCatalog + Interner rules as `std.run_rhai`, guaranteeing cumulative
        // updates work and any failure leaves live state untouched.
        let committed = crate::rhai_host::apply_script_mutations_transactional(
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
        let placed = resolve(&root, viewport, ui_dir);
        cmds.extend(draw_list(&placed, &self.theme, &UiState::default(), ui_dir));
        (self.theme.clear, cmds)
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
                    box_children.push(
                        Node::label("speaker", &speaker_text, 22.0, Align::Start)
                            .with_color(self.theme.accent),
                    );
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
                    Node::label("dialogue", &plain_text, 24.0, Align::Start).with_size(text_size),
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
