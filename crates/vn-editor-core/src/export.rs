//! Asset inventory, path-jailed asset import, weak-Android RAM/dimension budget gate,
//! and real Windows `.exe` folder build/packaging (`Phase 7`, `Phase 8a`, & `Phase C`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use vn_tools::json::{parse_json_str, write_json_str};
use vn_tools::{resolve_safe_relative_path, write_atomic_bytes, write_json_atomic};

use crate::catalogs_doc::{CatalogsDoc, MAX_DOLL_LAYERS};
use crate::workspace::{validate_safe_filename_stem, EditorError, ExportSummary, Workspace};

/// Weak-device budget caps enforced before import and export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetLimits {
    /// Maximum background image width in pixels (`1920`).
    pub max_bg_width: u32,
    /// Maximum background image height in pixels (`1080`).
    pub max_bg_height: u32,
    /// Maximum doll layers per outfit (`6`).
    pub max_doll_layers: usize,
    /// Maximum total estimated decoded RGBA bytes across image assets (`96 MiB`).
    pub max_total_rgba_bytes: u64,
    /// Maximum individual file size in bytes (`8 MiB`).
    pub max_single_file_bytes: u64,
}

impl Default for BudgetLimits {
    fn default() -> Self {
        Self {
            max_bg_width: 1920,
            max_bg_height: 1080,
            max_doll_layers: MAX_DOLL_LAYERS,
            max_total_rgba_bytes: 96 * 1024 * 1024,
            max_single_file_bytes: 8 * 1024 * 1024,
        }
    }
}

/// Metadata & estimated decoded RAM footprint for one asset file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    /// Project-relative forward-slash path (e.g. `"assets/bg_cafe_day.png"`).
    pub rel_path: String,
    /// Asset kind (`"background"`, `"doll_layer"`, `"audio"`, `"icon"`, `"other"`).
    pub kind: String,
    /// On-disk byte length.
    pub file_bytes: u64,
    /// Image dimensions parsed from PNG IHDR or WebP header, if available.
    pub dimensions: Option<(u32, u32)>,
    /// Estimated decoded RGBA8 memory footprint (`w * h * 4`).
    pub est_rgba_bytes: u64,
    /// `true` if file has a valid PNG/WebP/JPEG/OGG/WAV header.
    pub header_valid: bool,
}

/// Result metadata returned by [`import_asset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedAsset {
    /// Registered logical asset ID in `assets/assets.json`.
    pub id: String,
    /// Project-relative forward-slash path (e.g. `"assets/bg_intro.png"`).
    pub rel_path: String,
    /// Registered asset kind (`"background"`, `"doll_layer"`, `"audio"`, `"icon"`, `"other"`).
    pub kind: String,
    /// Copied byte length on disk.
    pub file_bytes: u64,
    /// Verified image dimensions, if applicable.
    pub dimensions: Option<(u32, u32)>,
}

/// Structured output of [`audit_project_assets`].
#[derive(Debug, Clone, Default)]
pub struct BudgetReport {
    /// All scanned asset files in deterministic path order.
    pub assets: Vec<AssetInfo>,
    /// Sum of on-disk asset bytes.
    pub total_disk_bytes: u64,
    /// Sum of estimated decoded RGBA bytes.
    pub total_est_rgba_bytes: u64,
    /// Hard budget violations blocking export.
    pub violations: Vec<String>,
    /// Non-blocking informational warnings (e.g. invalid/stub asset headers).
    pub warnings: Vec<String>,
}

impl BudgetReport {
    /// Returns `true` when zero hard budget violations were detected.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    /// Serializes this report as deterministic JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\n");
        out.push_str(&format!(
            "  \"passed\": {},\n  \"asset_count\": {},\n  \"total_disk_bytes\": {},\n  \"total_est_rgba_bytes\": {},\n  \"violations\": [",
            self.passed(),
            self.assets.len(),
            self.total_disk_bytes,
            self.total_est_rgba_bytes
        ));
        for (i, v) in self.violations.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_json_str(&mut out, v);
        }
        out.push_str("],\n  \"warnings\": [");
        for (i, w) in self.warnings.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_json_str(&mut out, w);
        }
        out.push_str("]\n}\n");
        out
    }
}

/// Configuration for building & packaging a runnable Windows export folder via
/// [`build_and_export_windows_package`].
#[derive(Debug, Clone, Default)]
pub struct WindowsBuildOptions {
    /// Optional workspace directory containing `Cargo.toml` for `cargo build -p vn-app`.
    pub cargo_manifest_dir: Option<PathBuf>,
    /// Optional prebuilt `vn-app.exe` binary path (skips invoking `cargo build` when set).
    pub prebuilt_exe: Option<PathBuf>,
    /// Pass `--release` to `cargo build -p vn-app`.
    pub release: bool,
    /// Optional Cargo `--target` triple (e.g. `"x86_64-pc-windows-msvc"`).
    pub target: Option<String>,
    /// Copy project `assets/` alongside `.vnbundle` and `.vnpak` into the export folder.
    pub include_assets_dir: bool,
}

/// Summary of a completed Windows export folder build.
#[derive(Debug, Clone)]
pub struct WindowsExportReport {
    /// Bundle & pak export summary.
    pub bundles: ExportSummary,
    /// Budget audit results that passed the gate.
    pub budget: BudgetReport,
    /// Copied standalone `vn-app.exe` path, if packaged.
    pub exe_path: Option<PathBuf>,
    /// Written `export_report.json` path.
    pub report_path: PathBuf,
    /// Written `README.txt` path.
    pub readme_path: PathBuf,
    /// Number of asset files copied into `<out_dir>/assets/` (when included).
    pub copied_assets_count: usize,
}

/// Imports an external media file into `<project_root>/assets/` and updates
/// `<project_root>/assets/assets.json` atomically.
///
/// Validates:
/// - Rejects symlinks on `source_path` and symlinked `assets/` escaping `project_root`.
/// - Validates non-empty file size `<= limits.max_single_file_bytes`.
/// - Validates supported extension and magic header bytes (`.png`, `.webp`, `.jpg`/`.jpeg`, `.ogg`, `.wav`).
/// - Enforces background weak-device dimension caps (`max_bg_width x max_bg_height`).
/// - Rejects traversal characters in filenames and asset IDs.
pub fn import_asset(
    project_root: &Path,
    source_path: &Path,
    asset_id: Option<&str>,
    kind_override: Option<&str>,
    limits: &BudgetLimits,
) -> Result<ImportedAsset, EditorError> {
    let meta = std::fs::symlink_metadata(source_path).map_err(|e| EditorError::Io {
        path: source_path.to_path_buf(),
        message: e.to_string(),
    })?;
    if meta.file_type().is_symlink() {
        return Err(EditorError::InvalidAsset(format!(
            "refusing to import symlink '{}'",
            source_path.display()
        )));
    }
    if !meta.is_file() {
        return Err(EditorError::InvalidAsset(format!(
            "source '{}' is not a regular file",
            source_path.display()
        )));
    }

    let file_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| {
            EditorError::InvalidAsset("source filename must be valid UTF-8".to_string())
        })?;
    validate_safe_filename_stem(file_name)
        .map_err(|e| EditorError::InvalidAsset(format!("unsafe filename '{file_name}': {e}")))?;

    let ext = source_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    let bytes = std::fs::read(source_path).map_err(|e| EditorError::Io {
        path: source_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let file_bytes = bytes.len() as u64;
    if file_bytes == 0 {
        return Err(EditorError::InvalidAsset(format!(
            "asset '{file_name}' is empty (0 bytes)"
        )));
    }
    if file_bytes > limits.max_single_file_bytes {
        return Err(EditorError::InvalidAsset(format!(
            "asset '{file_name}' ({file_bytes} B) exceeds single-file cap {} B",
            limits.max_single_file_bytes
        )));
    }

    let (dimensions, header_ok) = validate_asset_header(&ext, &bytes)?;
    if !header_ok {
        return Err(EditorError::InvalidAsset(format!(
            "asset '{file_name}' has an invalid or corrupted .{ext} header"
        )));
    }

    let default_stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let id = asset_id.map(str::trim).unwrap_or(default_stem).to_string();
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
        || id == "."
        || id == ".."
    {
        return Err(EditorError::InvalidAsset(format!(
            "invalid asset id '{id}': must use [A-Za-z0-9_.-]"
        )));
    }

    let kind = kind_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| infer_kind(file_name, &ext));
    if !matches!(
        kind.as_str(),
        "background" | "doll_layer" | "audio" | "icon" | "other"
    ) {
        return Err(EditorError::InvalidAsset(format!(
            "unsupported asset kind '{kind}'"
        )));
    }

    if kind == "background" {
        let Some((w, h)) = dimensions else {
            return Err(EditorError::InvalidAsset(format!(
                "background '{file_name}' has unknown or unreadable image dimensions (cannot verify {}x{} weak-device cap)",
                limits.max_bg_width, limits.max_bg_height
            )));
        };
        if w > limits.max_bg_width || h > limits.max_bg_height {
            return Err(EditorError::InvalidAsset(format!(
                "background '{file_name}' ({w}x{h}) exceeds {}x{} weak-device cap",
                limits.max_bg_width, limits.max_bg_height
            )));
        }
    }

    // Verify project assets/ directory is path-jailed inside project_root.
    let assets_dir = resolve_safe_relative_path(project_root, "assets")
        .map_err(|e| EditorError::InvalidAsset(format!("unsafe project assets directory: {e}")))?;
    std::fs::create_dir_all(&assets_dir).map_err(|e| EditorError::Io {
        path: assets_dir.clone(),
        message: e.to_string(),
    })?;
    let rel_path = format!("assets/{file_name}");
    let dest = resolve_safe_relative_path(project_root, &rel_path)
        .map_err(|e| EditorError::InvalidAsset(format!("unsafe destination '{rel_path}': {e}")))?;
    if let Ok(dest_meta) = std::fs::symlink_metadata(&dest) {
        if dest_meta.file_type().is_symlink() {
            return Err(EditorError::InvalidAsset(format!(
                "refusing to overwrite symlink at '{rel_path}'"
            )));
        }
    }

    write_atomic_bytes(&dest, &bytes).map_err(|e| EditorError::Io {
        path: dest,
        message: e.to_string(),
    })?;

    // Update assets/assets.json atomically.
    let manifest_path = resolve_safe_relative_path(project_root, "assets/assets.json")
        .map_err(|e| EditorError::InvalidAsset(format!("unsafe assets manifest: {e}")))?;
    upsert_asset_manifest_entry(&manifest_path, &id, file_name, &kind)?;

    Ok(ImportedAsset {
        id,
        rel_path,
        kind,
        file_bytes,
        dimensions,
    })
}

fn validate_asset_header(
    ext: &str,
    bytes: &[u8],
) -> Result<(Option<(u32, u32)>, bool), EditorError> {
    match ext {
        "png" => Ok(match read_png_ihdr_dims(bytes) {
            Some(d) => (Some(d), true),
            None => (None, false),
        }),
        "webp" => Ok(match read_webp_dims(bytes) {
            Some(d) => (Some(d), true),
            None => (None, false),
        }),
        "jpg" | "jpeg" => Ok(match read_jpeg_sof_dims(bytes) {
            Some(d) => (Some(d), true),
            None => (None, false),
        }),
        "ogg" => Ok((None, bytes.starts_with(b"OggS"))),
        "wav" => Ok((
            None,
            bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        )),
        other => Err(EditorError::InvalidAsset(format!(
            "unsupported asset extension '.{other}' (supported: png, webp, jpg, jpeg, ogg, wav)"
        ))),
    }
}

fn upsert_asset_manifest_entry(
    manifest_path: &Path,
    id: &str,
    rel_in_assets: &str,
    kind: &str,
) -> Result<(), EditorError> {
    let mut entries: Vec<(String, String, String)> = Vec::new();
    if manifest_path.is_file() {
        let raw = std::fs::read_to_string(manifest_path).map_err(|e| EditorError::Io {
            path: manifest_path.to_path_buf(),
            message: e.to_string(),
        })?;
        let json = parse_json_str("assets/assets.json", &raw)
            .map_err(|d| EditorError::Parse(d.message))?;
        if let Some(arr) = json
            .as_object()
            .and_then(|o| o.get("assets"))
            .and_then(|e| e.value.as_array())
        {
            for item in arr {
                if let Some(obj) = item.as_object() {
                    if let (Some(eid), Some(epath), Some(ekind)) = (
                        obj.get("id").and_then(|e| e.value.as_str()),
                        obj.get("path").and_then(|e| e.value.as_str()),
                        obj.get("kind").and_then(|e| e.value.as_str()),
                    ) {
                        entries.push((eid.to_string(), epath.to_string(), ekind.to_string()));
                    }
                }
            }
        }
    }

    if let Some(existing) = entries.iter_mut().find(|(eid, _, _)| eid == id) {
        existing.1 = rel_in_assets.to_string();
        existing.2 = kind.to_string();
    } else {
        entries.push((id.to_string(), rel_in_assets.to_string(), kind.to_string()));
    }

    let mut out = String::from("{\n  \"assets\": [\n");
    let len = entries.len();
    for (i, (eid, epath, ekind)) in entries.iter().enumerate() {
        out.push_str("    {\n      \"id\": ");
        write_json_str(&mut out, eid);
        out.push_str(",\n      \"path\": ");
        write_json_str(&mut out, epath);
        out.push_str(",\n      \"kind\": ");
        write_json_str(&mut out, ekind);
        out.push_str("\n    }");
        if i + 1 < len {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");

    write_json_atomic(manifest_path, &out).map_err(|e| EditorError::Io {
        path: manifest_path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Scans `<project_root>/assets/` and `catalogs/actors.json` against `limits`.
#[must_use]
pub fn audit_project_assets(project_root: &Path, limits: &BudgetLimits) -> BudgetReport {
    let mut report = BudgetReport::default();
    let assets_dir = project_root.join("assets");
    let canon_project_root = std::fs::canonicalize(project_root).ok();

    let assets_dir_allowed = if std::fs::symlink_metadata(&assets_dir).is_ok() {
        match (&canon_project_root, std::fs::canonicalize(&assets_dir)) {
            (Some(canon_proj), Ok(canon_assets)) if canon_assets.starts_with(canon_proj) => {
                Some((canon_proj.clone(), canon_assets))
            }
            _ => {
                report
                    .violations
                    .push("assets: symlink or path escapes project root directory".to_string());
                None
            }
        }
    } else {
        None
    };

    let kind_map = resolve_safe_relative_path(project_root, "assets/assets.json")
        .map(|p| load_asset_kinds(&p))
        .unwrap_or_default();

    if let Some((canon_proj, canon_assets)) = assets_dir_allowed {
        if let Ok(entries) = std::fs::read_dir(&assets_dir) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file() && p.file_name().and_then(|s| s.to_str()) != Some("assets.json")
                })
                .collect();
            files.sort();

            for path in files {
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();
                let rel_path = format!("assets/{fname}");
                match std::fs::canonicalize(&path) {
                    Ok(canon_target)
                        if canon_target.starts_with(&canon_proj)
                            && canon_target.starts_with(&canon_assets) => {}
                    _ => {
                        report.violations.push(format!(
                            "{rel_path}: symlink or path escapes project assets directory"
                        ));
                        continue;
                    }
                }
                let bytes = std::fs::read(&path).unwrap_or_default();
                let file_bytes = bytes.len() as u64;
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();

                let kind = kind_map
                    .get(&fname)
                    .cloned()
                    .unwrap_or_else(|| infer_kind(&fname, &ext));

                let (dimensions, header_valid) = match validate_asset_header(&ext, &bytes) {
                    Ok(res) => res,
                    Err(_) => (None, true),
                };

                let est_rgba_bytes = dimensions.map_or(0, |(w, h)| u64::from(w) * u64::from(h) * 4);

                if !header_valid {
                    report
                        .warnings
                        .push(format!("{rel_path}: invalid or unreadable {ext} header"));
                }
                if file_bytes > limits.max_single_file_bytes {
                    report.violations.push(format!(
                        "{rel_path}: size {file_bytes} B exceeds single-file cap {} B",
                        limits.max_single_file_bytes
                    ));
                }
                if kind == "background" {
                    match dimensions {
                        Some((w, h)) if w > limits.max_bg_width || h > limits.max_bg_height => {
                            report.violations.push(format!(
                                "{rel_path}: background {w}x{h} exceeds {}x{} weak-device cap",
                                limits.max_bg_width, limits.max_bg_height
                            ));
                        }
                        None => {
                            report.violations.push(format!(
                                "{rel_path}: background has unknown or unreadable image dimensions (cannot verify {}x{} weak-device cap)",
                                limits.max_bg_width, limits.max_bg_height
                            ));
                        }
                        Some(_) => {}
                    }
                }

                report.total_disk_bytes = report.total_disk_bytes.saturating_add(file_bytes);
                report.total_est_rgba_bytes =
                    report.total_est_rgba_bytes.saturating_add(est_rgba_bytes);
                report.assets.push(AssetInfo {
                    rel_path,
                    kind,
                    file_bytes,
                    dimensions,
                    est_rgba_bytes,
                    header_valid,
                });
            }
        }
    }

    if report.total_est_rgba_bytes > limits.max_total_rgba_bytes {
        report.violations.push(format!(
            "Total estimated RGBA RAM {} MiB exceeds {} MiB cap",
            report.total_est_rgba_bytes / (1024 * 1024),
            limits.max_total_rgba_bytes / (1024 * 1024)
        ));
    }

    // Check actor doll layer caps from catalogs/actors.json.
    match CatalogsDoc::load_from_project(project_root) {
        Ok(cats) => {
            for actor in &cats.actors {
                for outfit in &actor.outfits {
                    if outfit.layers.len() > limits.max_doll_layers {
                        report.violations.push(format!(
                            "Actor '{}' outfit '{}' has {} layers (cap is {})",
                            actor.id,
                            outfit.id,
                            outfit.layers.len(),
                            limits.max_doll_layers
                        ));
                    }
                }
            }
        }
        Err(EditorError::Io { path, message }) => {
            report
                .violations
                .push(format!("catalogs ({}): {message}", path.display()));
        }
        Err(_) => {}
    }

    report
}

/// Runs the weak-device budget gate and exports a standalone Windows build folder
/// containing `<game_id>.vnbundle`, `<game_id>.vnpak`, `export_report.json`,
/// `manifest.json`, `launch.bat`, `README.txt`, and optionally `vn-app.exe`.
///
/// Fails loudly with [`EditorError::ExportBuildFailed`] if `vn_app_exe` is `Some`
/// but does not point to an existing non-empty file.
pub fn export_windows_bundle(
    ws: &Workspace,
    out_dir: &Path,
    vn_app_exe: Option<&Path>,
    limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    let budget = audit_project_assets(ws.root(), limits);
    if !budget.passed() {
        let mut diags = vn_tools::Diagnostics::default();
        for msg in &budget.violations {
            diags.push(vn_tools::Diagnostic::error(
                "EXPORT_BUDGET_VIOLATION",
                "assets",
                0,
                0,
                "$",
                msg.clone(),
            ));
        }
        return Err(EditorError::Validation(diags));
    }

    if let Some(src) = vn_app_exe {
        validate_exe_source(src, "vn-app executable")?;
    }

    let bundles = ws.export_bundles(out_dir)?;

    let exe_path = if let Some(src) = vn_app_exe {
        let dest = out_dir.join("vn-app.exe");
        if let Ok(dest_meta) = std::fs::symlink_metadata(&dest) {
            if dest_meta.file_type().is_symlink() {
                return Err(EditorError::ExportBuildFailed {
                    message: format!(
                        "refusing to overwrite symlinked destination '{}'",
                        dest.display()
                    ),
                });
            }
        }
        std::fs::copy(src, &dest).map_err(|e| EditorError::Io {
            path: dest.clone(),
            message: e.to_string(),
        })?;
        Some(dest)
    } else {
        None
    };

    let copied_assets_count = copy_jailed_assets_dir(ws.root(), out_dir)?;
    copy_jailed_scripts_dir(ws.root(), out_dir)?;

    let report_path = out_dir.join("export_report.json");
    write_json_atomic(&report_path, &budget.to_json()).map_err(|e| EditorError::Io {
        path: report_path.clone(),
        message: e.to_string(),
    })?;

    let manifest_path = out_dir.join("manifest.json");
    let manifest_json = format_windows_manifest_json(&ws.summary().game_id);
    write_json_atomic(&manifest_path, &manifest_json).map_err(|e| EditorError::Io {
        path: manifest_path,
        message: e.to_string(),
    })?;

    let bat_path = out_dir.join("launch.bat");
    write_atomic_bytes(&bat_path, b"@echo off\r\nvn-app.exe .\r\n").map_err(|e| {
        EditorError::Io {
            path: bat_path,
            message: e.to_string(),
        }
    })?;

    let readme_path = out_dir.join("README.txt");
    let readme = format_windows_readme(&ws.summary().game_id, exe_path.is_some());
    write_atomic_bytes(&readme_path, readme.as_bytes()).map_err(|e| EditorError::Io {
        path: readme_path.clone(),
        message: e.to_string(),
    })?;

    Ok(WindowsExportReport {
        bundles,
        budget,
        exe_path,
        report_path,
        readme_path,
        copied_assets_count,
    })
}

/// Builds `vn-app` (via `cargo build -p vn-app`, or uses `opts.prebuilt_exe` when supplied)
/// and packages a complete runnable Windows folder containing `vn-app.exe`, `.vnbundle`,
/// `.vnpak`, `assets/`, `manifest.json`, `launch.bat`, `export_report.json`, and `README.txt`.
///
/// Fails loudly with [`EditorError::ExportBuildFailed`] if `cargo build` exits non-zero or
/// the executable cannot be located.
pub fn build_and_export_windows_package(
    ws: &Workspace,
    out_dir: &Path,
    opts: &WindowsBuildOptions,
    limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    let exe_source = if let Some(prebuilt) = &opts.prebuilt_exe {
        validate_exe_source(prebuilt, "prebuilt vn-app executable")?;
        prebuilt.clone()
    } else {
        invoke_cargo_build_vn_app(opts)?
    };

    let mut report = export_windows_bundle(ws, out_dir, Some(&exe_source), limits)?;
    if !opts.include_assets_dir {
        let assets_out = out_dir.join("assets");
        if assets_out.is_dir() {
            let _ = std::fs::remove_dir_all(&assets_out);
            report.copied_assets_count = 0;
        }
    }
    Ok(report)
}

fn invoke_cargo_build_vn_app(opts: &WindowsBuildOptions) -> Result<PathBuf, EditorError> {
    let workspace_dir = opts
        .cargo_manifest_dir
        .clone()
        .or_else(find_cargo_workspace_root)
        .ok_or_else(|| EditorError::ExportBuildFailed {
            message:
                "could not locate engine Cargo.toml workspace root for `cargo build -p vn-app`"
                    .to_string(),
        })?;

    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("-p")
        .arg("vn-app")
        .current_dir(&workspace_dir);
    if opts.release {
        cmd.arg("--release");
    }
    if let Some(target) = &opts.target {
        let trimmed = target.trim();
        if !trimmed.is_empty() {
            cmd.arg("--target").arg(trimmed);
        }
    }

    let output = cmd.output().map_err(|e| EditorError::ExportBuildFailed {
        message: format!("failed to spawn `cargo build -p vn-app`: {e}"),
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr
            .lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(EditorError::ExportBuildFailed {
            message: format!(
                "`cargo build -p vn-app` exited with {}:\n{tail}",
                output.status
            ),
        });
    }

    let profile = if opts.release { "release" } else { "debug" };
    let mut bin_dir = resolve_cargo_target_dir(
        &workspace_dir,
        std::env::var_os("CARGO_TARGET_DIR").as_deref(),
    );
    if let Some(target) = opts
        .target
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        bin_dir = bin_dir.join(target);
    }
    bin_dir = bin_dir.join(profile);

    let candidates = [bin_dir.join("vn-app.exe"), bin_dir.join("vn-app")];
    candidates
        .into_iter()
        .find(|p| {
            std::fs::symlink_metadata(p)
                .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file() && m.len() > 0)
        })
        .ok_or_else(|| EditorError::ExportBuildFailed {
            message: format!(
                "`cargo build -p vn-app` succeeded but binary was not found in '{}'",
                bin_dir.display()
            ),
        })
}

fn validate_exe_source(path: &Path, label: &str) -> Result<(), EditorError> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| EditorError::ExportBuildFailed {
        message: format!("{label} '{}' not accessible: {e}", path.display()),
    })?;
    if meta.file_type().is_symlink() {
        return Err(EditorError::ExportBuildFailed {
            message: format!("refusing to package symlinked {label} '{}'", path.display()),
        });
    }
    if !meta.is_file() || meta.len() == 0 {
        return Err(EditorError::ExportBuildFailed {
            message: format!(
                "{label} '{}' is not a non-empty regular file",
                path.display()
            ),
        });
    }
    Ok(())
}

/// Resolves the Cargo target directory honoring `CARGO_TARGET_DIR` (absolute or
/// relative to `workspace_dir`), falling back to `<workspace_dir>/target`.
#[must_use]
pub fn resolve_cargo_target_dir(
    workspace_dir: &Path,
    cargo_target_dir: Option<&std::ffi::OsStr>,
) -> PathBuf {
    if let Some(raw) = cargo_target_dir.filter(|v| !v.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            return p;
        }
        return workspace_dir.join(p);
    }
    workspace_dir.join("target")
}

fn find_cargo_workspace_root() -> Option<PathBuf> {
    let mut cur = std::env::current_dir().ok()?;
    loop {
        if cur.join("Cargo.toml").is_file() && cur.join("crates").join("vn-app").is_dir() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn copy_jailed_assets_dir(project_root: &Path, out_dir: &Path) -> Result<usize, EditorError> {
    let Ok(canon_proj) = std::fs::canonicalize(project_root) else {
        return Ok(0);
    };
    let assets_src = project_root.join("assets");
    let Ok(canon_assets) = std::fs::canonicalize(&assets_src) else {
        return Ok(0);
    };
    if !canon_assets.starts_with(&canon_proj) || !canon_assets.is_dir() {
        return Ok(0);
    }
    let assets_dst = out_dir.join("assets");
    std::fs::create_dir_all(&assets_dst).map_err(|e| EditorError::Io {
        path: assets_dst.clone(),
        message: e.to_string(),
    })?;

    let mut copied = 0usize;
    let entries = std::fs::read_dir(&assets_src).map_err(|e| EditorError::Io {
        path: assets_src.clone(),
        message: e.to_string(),
    })?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
        .collect();
    names.sort();

    for name in names {
        let rel = format!("assets/{name}");
        let Ok(safe_src) = resolve_safe_relative_path(project_root, &rel) else {
            continue;
        };
        if !safe_src.is_file() {
            continue;
        }
        let dst = assets_dst.join(&name);
        std::fs::copy(&safe_src, &dst).map_err(|e| EditorError::Io {
            path: dst,
            message: e.to_string(),
        })?;
        copied += 1;
    }
    Ok(copied)
}

fn copy_jailed_scripts_dir(project_root: &Path, out_dir: &Path) -> Result<usize, EditorError> {
    let Ok(canon_proj) = std::fs::canonicalize(project_root) else {
        return Ok(0);
    };
    let scripts_src = project_root.join("scripts");
    let Ok(canon_scripts) = std::fs::canonicalize(&scripts_src) else {
        return Ok(0);
    };
    if !canon_scripts.starts_with(&canon_proj) || !canon_scripts.is_dir() {
        return Ok(0);
    }
    let scripts_dst = out_dir.join("scripts");
    std::fs::create_dir_all(&scripts_dst).map_err(|e| EditorError::Io {
        path: scripts_dst.clone(),
        message: e.to_string(),
    })?;

    let mut copied = 0usize;
    let entries = std::fs::read_dir(&scripts_src).map_err(|e| EditorError::Io {
        path: scripts_src.clone(),
        message: e.to_string(),
    })?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
        .filter(|n| n.ends_with(".rhai"))
        .collect();
    names.sort();

    for name in names {
        let rel = format!("scripts/{name}");
        let Ok(safe_src) = resolve_safe_relative_path(project_root, &rel) else {
            continue;
        };
        if !safe_src.is_file() {
            continue;
        }
        let dst = scripts_dst.join(&name);
        std::fs::copy(&safe_src, &dst).map_err(|e| EditorError::Io {
            path: dst,
            message: e.to_string(),
        })?;
        copied += 1;
    }
    Ok(copied)
}

/// Formats a plain-text `README.txt` included inside exported Windows build folders.
#[must_use]
pub fn format_windows_readme(game_id: &str, includes_exe: bool) -> String {
    let exe_note = if includes_exe {
        "Run `launch.bat` or double-click `vn-app.exe` (or run `vn-app.exe .` from a terminal)."
    } else {
        "Place `vn-app.exe` in this folder and run `launch.bat` (or `vn-app.exe .`)."
    };
    format!(
        "Marko VN Engine — Windows Build Package\n\
         ========================================\n\
         Game ID: {game_id}\n\n\
         How to Run:\n\
         {exe_note}\n\n\
         Controls:\n\
         - Left Click / Space / Enter : Advance dialogue or confirm menu choice\n\
         - Up / Down Arrows           : Move menu selection\n\
         - Number Keys 1-9            : Select menu choice directly\n\
         - Backspace                  : Rollback (Undo)\n\
         - Escape                     : Quit\n\n\
         Packaged Files:\n\
         - {game_id}.vnbundle   : Compiled deterministic story, catalogs, and localization\n\
         - {game_id}.vnpak      : Indexed binary asset archive\n\
         - manifest.json        : Launch metadata\n\
         - export_report.json   : Weak-device RAM and dimension budget report\n\
         - launch.bat           : Windows launcher script\n"
    )
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) to prevent markup or
/// attribute injection in generated HTML strings.
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            other => out.push(other),
        }
    }
    out
}

/// Formats the Windows launch `manifest.json` with strict RFC 8259 JSON string escaping.
#[must_use]
pub fn format_windows_manifest_json(game_id: &str) -> String {
    let mut out = String::from("{\n  \"game_id\": ");
    write_json_str(&mut out, game_id);
    out.push_str(",\n  \"platform\": \"windows-x64\",\n  \"bundle\": ");
    write_json_str(&mut out, &format!("{game_id}.vnbundle"));
    out.push_str(",\n  \"pak\": ");
    write_json_str(&mut out, &format!("{game_id}.vnpak"));
    out.push_str(",\n  \"exe\": \"vn-app.exe\"\n}\n");
    out
}

/// Formats an HTML-escaped title/bootstrap snippet (pure helper; Web export itself is unsupported).
#[must_use]
pub fn format_web_index_html(default_locale: &str, game_id: &str) -> String {
    let safe_locale = escape_html(default_locale);
    let safe_id = escape_html(game_id);
    format!(
        "<!doctype html>\n<html lang=\"{safe_locale}\">\n<head><meta charset=\"utf-8\"><title>{safe_id}</title></head>\n<body><canvas id=\"vn-canvas\" width=\"1280\" height=\"720\"></canvas><p>Marko VN Web Pack — bundle: {safe_id}.vnbundle</p></body>\n</html>\n"
    )
}

/// Formats Android pack metadata JSON with strict RFC 8259 escaping (pure helper; APK export itself is unsupported).
#[must_use]
pub fn format_android_pack_json(game_id: &str, limits: &BudgetLimits) -> String {
    let mut out = String::from("{\n  \"game_id\": ");
    write_json_str(&mut out, game_id);
    out.push_str(",\n  \"platform\": \"android-arm64\",\n  \"bundle\": ");
    write_json_str(&mut out, &format!("{game_id}.vnbundle"));
    out.push_str(",\n  \"pak\": ");
    write_json_str(&mut out, &format!("{game_id}.vnpak"));
    out.push_str(&format!(
        ",\n  \"max_doll_layers\": {},\n  \"max_rgba_bytes\": {}\n}}\n",
        limits.max_doll_layers, limits.max_total_rgba_bytes
    ));
    out
}

/// Web / HTML5 (WASM) export is not yet implemented with a runnable WASM player shell.
///
/// Returns an honest [`EditorError::UnsupportedExport`] instead of emitting an empty
/// non-runnable HTML shell.
pub fn export_web_pack(
    _ws: &Workspace,
    _out_dir: &Path,
    _limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    Err(EditorError::UnsupportedExport {
        target: "web",
        reason: "no runnable WASM/WebGPU player runtime exists yet; refusing to emit an empty HTML shell".to_string(),
    })
}

/// Android APK export is not yet implemented with a runnable Gradle/JNI player shell.
///
/// Returns an honest [`EditorError::UnsupportedExport`] instead of emitting a fake
/// `build-apk.ps1` script that only runs `cargo check`.
pub fn export_android_pack(
    _ws: &Workspace,
    _out_dir: &Path,
    _limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    Err(EditorError::UnsupportedExport {
        target: "android",
        reason: "no runnable Android APK/Gradle player shell exists yet; refusing to emit a stub build script".to_string(),
    })
}

/// Reads `(width, height)` directly from a PNG's IHDR chunk without decoding pixels.
#[must_use]
pub fn read_png_ihdr_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 24 || bytes[..8] != PNG_SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

/// Reads `(width, height)` directly from a WebP container header (`VP8X`, `VP8 `, `VP8L`)
/// without decoding pixel buffers.
#[must_use]
pub fn read_webp_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 25 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" if bytes.len() >= 30 => {
            let w = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let h = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            Some((w, h))
        }
        b"VP8L" if bytes.len() >= 25 && bytes[20] == 0x2f => {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            Some((w, h))
        }
        b"VP8 " if bytes.len() >= 30 && bytes[23..26] == [0x9d, 0x01, 0x2a] => {
            let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff);
            let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff);
            (w > 0 && h > 0).then_some((w, h))
        }
        _ => None,
    }
}

/// Reads `(width, height)` directly from a JPEG Start-of-Frame (`SOF0`–`SOF15`, excluding
/// `DHT`/`JPG`/`DAC`) segment without decoding pixels.
#[must_use]
pub fn read_jpeg_sof_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut pos = 2usize;
    while pos < bytes.len() {
        if bytes[pos] != 0xFF {
            return None;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let marker = bytes[pos];
        pos += 1;

        match marker {
            // Standalone markers without a length field.
            0x01 | 0xD0..=0xD8 => continue,
            // EOI or SOS before any SOF -> no dimensions found.
            0xD9 | 0xDA | 0x00 => return None,
            _ => {}
        }

        if pos + 2 > bytes.len() {
            return None;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[pos], bytes[pos + 1]]));
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return None;
        }

        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            if seg_len < 7 {
                return None;
            }
            let h = u16::from_be_bytes([bytes[pos + 3], bytes[pos + 4]]);
            let w = u16::from_be_bytes([bytes[pos + 5], bytes[pos + 6]]);
            if w == 0 || h == 0 {
                return None;
            }
            return Some((u32::from(w), u32::from(h)));
        }

        pos += seg_len;
    }
    None
}

fn load_asset_kinds(manifest_path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return map;
    };
    let Ok(json) = parse_json_str("assets/assets.json", &raw) else {
        return map;
    };
    if let Some(arr) = json
        .as_object()
        .and_then(|o| o.get("assets"))
        .and_then(|e| e.value.as_array())
    {
        for item in arr {
            if let Some(obj) = item.as_object() {
                if let (Some(p), Some(k)) = (
                    obj.get("path").and_then(|e| e.value.as_str()),
                    obj.get("kind").and_then(|e| e.value.as_str()),
                ) {
                    let fname = Path::new(p)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(p);
                    map.insert(fname.to_string(), k.to_string());
                }
            }
        }
    }
    map
}

fn infer_kind(name: &str, ext: &str) -> String {
    if ext == "ogg" || ext == "wav" {
        "audio".to_string()
    } else if name.starts_with("bg_") {
        "background".to_string()
    } else if name.starts_with("icon_") {
        "icon".to_string()
    } else if ext == "png" || ext == "webp" || ext == "jpg" || ext == "jpeg" {
        "doll_layer".to_string()
    } else {
        "other".to_string()
    }
}
