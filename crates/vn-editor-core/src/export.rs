//! Asset inventory, weak-Android RAM/dimension budget gate, and Windows `.exe` folder export
//! (`Phase 7` & `Phase 8a`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use vn_tools::json::{parse_json_str, write_json_str};

use crate::catalogs_doc::{CatalogsDoc, MAX_DOLL_LAYERS};
use crate::workspace::{EditorError, ExportSummary, Workspace};

/// Weak-device budget caps enforced before export.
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
    /// Image dimensions parsed from PNG IHDR header, if available.
    pub dimensions: Option<(u32, u32)>,
    /// Estimated decoded RGBA8 memory footprint (`w * h * 4`).
    pub est_rgba_bytes: u64,
    /// `true` if file is a valid PNG/OGG header, `false` for tiny stub placeholders.
    pub header_valid: bool,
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
    /// Non-blocking informational warnings (e.g. stub placeholder assets).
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

/// Summary of a completed Windows export folder build.
#[derive(Debug, Clone)]
pub struct WindowsExportReport {
    /// Bundle & pak export summary.
    pub bundles: ExportSummary,
    /// Budget audit results that passed the gate.
    pub budget: BudgetReport,
    /// Copied standalone `vn-app.exe` path, if provided.
    pub exe_path: Option<PathBuf>,
    /// Written `export_report.json` path.
    pub report_path: PathBuf,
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

    let kind_map = vn_tools::resolve_safe_relative_path(project_root, "assets/assets.json")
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

                let (dimensions, header_valid) = if ext == "png" {
                    match read_png_ihdr_dims(&bytes) {
                        Some(d) => (Some(d), true),
                        None => (None, false),
                    }
                } else if ext == "webp" {
                    match read_webp_dims(&bytes) {
                        Some(d) => (Some(d), true),
                        None => (
                            None,
                            bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
                        ),
                    }
                } else if ext == "ogg" {
                    (None, bytes.starts_with(b"OggS"))
                } else {
                    (None, true)
                };

                let est_rgba_bytes = dimensions.map_or(0, |(w, h)| u64::from(w) * u64::from(h) * 4);

                if !header_valid {
                    report
                        .warnings
                        .push(format!("{rel_path}: stub or invalid {ext} header"));
                }
                if file_bytes > limits.max_single_file_bytes {
                    report.violations.push(format!(
                        "{rel_path}: size {file_bytes} B exceeds single-file cap {} B",
                        limits.max_single_file_bytes
                    ));
                }
                if kind == "background" {
                    if let Some((w, h)) = dimensions {
                        if w > limits.max_bg_width || h > limits.max_bg_height {
                            report.violations.push(format!(
                                "{rel_path}: background {w}x{h} exceeds {}x{} weak-device cap",
                                limits.max_bg_width, limits.max_bg_height
                            ));
                        }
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
/// containing `<game_id>.vnbundle`, `<game_id>.vnpak`, `export_report.json`, and
/// optionally `vn-app.exe`.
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

    let bundles = ws.export_bundles(out_dir)?;

    let exe_path = if let Some(src) = vn_app_exe.filter(|p| p.is_file()) {
        let dest = out_dir.join("vn-app.exe");
        std::fs::copy(src, &dest).map_err(|e| EditorError::Io {
            path: dest.clone(),
            message: e.to_string(),
        })?;
        Some(dest)
    } else {
        None
    };

    let report_path = out_dir.join("export_report.json");
    vn_tools::write_json_atomic(&report_path, &budget.to_json()).map_err(|e| EditorError::Io {
        path: report_path.clone(),
        message: e.to_string(),
    })?;

    // Sprint 7: Write itch.io / Steam-friendly launch manifest & Windows launcher script.
    let manifest_path = out_dir.join("manifest.json");
    let manifest_json = format_windows_manifest_json(&ws.summary().game_id);
    vn_tools::write_json_atomic(&manifest_path, &manifest_json).map_err(|e| EditorError::Io {
        path: manifest_path,
        message: e.to_string(),
    })?;
    let bat_path = out_dir.join("launch.bat");
    vn_tools::write_atomic_bytes(&bat_path, b"@echo off\r\nvn-app.exe .\r\n").map_err(|e| {
        EditorError::Io {
            path: bat_path,
            message: e.to_string(),
        }
    })?;

    Ok(WindowsExportReport {
        bundles,
        budget,
        exe_path,
        report_path,
    })
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) to prevent markup or
/// attribute injection in generated HTML bootstrap pages.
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

/// Formats the Web/HTML5 `index.html` bootstrap page with HTML-escaped attributes and text.
#[must_use]
pub fn format_web_index_html(default_locale: &str, game_id: &str) -> String {
    let safe_locale = escape_html(default_locale);
    let safe_id = escape_html(game_id);
    format!(
        "<!doctype html>\n<html lang=\"{safe_locale}\">\n<head><meta charset=\"utf-8\"><title>{safe_id}</title></head>\n<body><canvas id=\"vn-canvas\" width=\"1280\" height=\"720\"></canvas><p>Marko VN Web Pack — bundle: {safe_id}.vnbundle</p></body>\n</html>\n"
    )
}

/// Formats the Android `android-pack.json` metadata with strict RFC 8259 JSON string escaping.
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

/// Exports a budget-gated **Web / HTML5 (WASM)** packaging folder containing
/// `.vnbundle`, `.vnpak`, `export_report.json`, and an `index.html` bootstrap page.
pub fn export_web_pack(
    ws: &Workspace,
    out_dir: &Path,
    limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    let report = export_windows_bundle(ws, out_dir, None, limits)?;
    let html = format_web_index_html(&ws.summary().default_locale, &ws.summary().game_id);
    let html_path = out_dir.join("index.html");
    vn_tools::write_atomic_bytes(&html_path, html.as_bytes()).map_err(|e| EditorError::Io {
        path: html_path,
        message: e.to_string(),
    })?;
    Ok(report)
}

/// Exports a budget-gated **Android** asset pack folder containing `.vnbundle`,
/// `.vnpak`, `export_report.json`, `android-pack.json`, and `build-apk.ps1`.
pub fn export_android_pack(
    ws: &Workspace,
    out_dir: &Path,
    limits: &BudgetLimits,
) -> Result<WindowsExportReport, EditorError> {
    let report = export_windows_bundle(ws, out_dir, None, limits)?;
    let meta = format_android_pack_json(&ws.summary().game_id, limits);
    vn_tools::write_json_atomic(&out_dir.join("android-pack.json"), &meta).map_err(|e| {
        EditorError::Io {
            path: out_dir.join("android-pack.json"),
            message: e.to_string(),
        }
    })?;
    let script = "# Requires Android SDK + cargo-ndk / gradle configured.\r\ncargo check --workspace --exclude vn-editor-app --exclude vn-app --target aarch64-linux-android\r\n";
    let ps_path = out_dir.join("build-apk.ps1");
    vn_tools::write_atomic_bytes(&ps_path, script.as_bytes()).map_err(|e| EditorError::Io {
        path: ps_path,
        message: e.to_string(),
    })?;
    Ok(report)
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
    if bytes.len() < 30 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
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
    } else if ext == "png" || ext == "webp" {
        "doll_layer".to_string()
    } else {
        "other".to_string()
    }
}
