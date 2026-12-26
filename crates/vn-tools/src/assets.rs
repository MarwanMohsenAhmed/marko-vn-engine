//! Asset validation, auto-discovery, image header dimension decoding, decoded RGBA RAM
//! budget enforcement, path-containment enforcement, duplicate-content detection,
//! and atomic deterministic manifest packing (`pack_assets`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::StateHasher;

use crate::diagnostic::{code, Diagnostic, Diagnostics, Severity};
use crate::error::ToolError;
use crate::json::{write_json_hash, write_json_str, SourceLoc, SourcePos};

const ASSET_CONTENT_HASH_DOMAIN: &[u8] = b"vn-tools:AssetContent:v1";
const ASSET_MANIFEST_HASH_DOMAIN: &[u8] = b"vn-tools:AssetManifest:v2";

/// Name of the non-cryptographic content hash algorithm recorded in manifests.
///
/// Uses `vn_core::StateHasher` (64-bit FNV-1a with domain separation and byte length)
/// strictly for deterministic accidental-corruption and duplicate-content detection —
/// never presented as cryptographic integrity or security.
pub const ASSET_HASH_ALGORITHM: &str = "fnv1a-64-statehasher-v1";

static ATOMIC_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Logical media category for an asset entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetKind {
    /// Scene or location background image.
    Background,
    /// Actor paper-doll outfit layer or pose sprite.
    DollLayer,
    /// BGM, SFX, or voice audio track.
    Audio,
    /// Icons, UI overlays, or other miscellaneous assets.
    Other,
}

impl AssetKind {
    /// Parses an [`AssetKind`] from its schema string.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "background" => Some(Self::Background),
            "doll_layer" | "doll-layer" => Some(Self::DollLayer),
            "audio" => Some(Self::Audio),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    /// Canonical lowercase string label for JSON serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::DollLayer => "doll_layer",
            Self::Audio => "audio",
            Self::Other => "other",
        }
    }
}

/// Severity policy for asset byte-budget and decoded-RAM-budget breaches declared in `project.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BudgetPolicy {
    /// Budget breaches fail validation/compilation.
    #[default]
    Error,
    /// Budget breaches emit warnings and allow compilation to succeed.
    Warning,
}

impl BudgetPolicy {
    /// Converts the policy into a diagnostic [`Severity`].
    #[must_use]
    pub const fn severity(self) -> Severity {
        match self {
            Self::Error => Severity::Error,
            Self::Warning => Severity::Warning,
        }
    }
}

/// Optional per-kind, total disk-byte, and decoded RGBA RAM budgets declared in `project.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AssetBudgets {
    /// Whether budget breaches are errors or warnings.
    pub policy: BudgetPolicy,
    /// Optional total disk-byte cap across all declared assets.
    pub total_max_bytes: Option<u64>,
    /// Optional per-kind disk-byte caps.
    pub per_kind_max_bytes: BTreeMap<AssetKind, u64>,
    /// Optional total decoded RGBA RAM cap (`sum(width * height * 4)`) across all image assets.
    pub total_max_decoded_ram_bytes: Option<u64>,
    /// Optional per-kind decoded RGBA RAM caps.
    pub per_kind_max_decoded_ram_bytes: BTreeMap<AssetKind, u64>,
    /// Optional maximum permitted texture width or height in pixels.
    pub max_texture_dim: Option<u32>,
}

/// Raw asset declaration parsed from `assets/assets.json` or auto-discovered from `asset_root`.
#[derive(Debug, Clone)]
pub(crate) struct RawAssetEntry {
    pub id: String,
    pub path: String,
    pub kind: AssetKind,
    pub pos: SourcePos,
    pub field_path: String,
}

/// Single verified asset record in [`AssetManifest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedAsset {
    /// Stable logical asset ID.
    pub id: String,
    /// Normalized project-relative forward-slash path.
    pub path: String,
    /// Logical asset category.
    pub kind: AssetKind,
    /// Exact file size in bytes.
    pub bytes: u64,
    /// Image width in pixels parsed from file header (PNG/JPEG/WebP/BMP/GIF), if applicable.
    pub width: Option<u32>,
    /// Image height in pixels parsed from file header (PNG/JPEG/WebP/BMP/GIF), if applicable.
    pub height: Option<u32>,
    /// Estimated decoded RGBA8888 RAM footprint (`width * height * 4`), or `0` if non-image.
    pub decoded_ram_bytes: u64,
    /// Deterministic 64-bit FNV-1a content hash (`vn_core::StateHasher`).
    pub content_hash: u64,
}

/// Group of two or more asset IDs whose files have identical content hash and byte size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateContentGroup {
    /// Shared 64-bit content hash.
    pub content_hash: u64,
    /// File size in bytes.
    pub bytes: u64,
    /// Sorted logical asset IDs sharing this content.
    pub asset_ids: Vec<String>,
}

/// Deterministic packed asset manifest (v1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetManifest {
    /// Manifest schema version (`1`).
    pub format_version: u32,
    /// Hash algorithm identifier ([`ASSET_HASH_ALGORITHM`]).
    pub hash_algorithm: String,
    /// Total disk bytes across all packed assets.
    pub total_bytes: u64,
    /// Total disk bytes per [`AssetKind`].
    pub per_kind_bytes: BTreeMap<AssetKind, u64>,
    /// Total decoded RGBA8888 RAM bytes across all packed image assets.
    pub total_decoded_ram_bytes: u64,
    /// Total decoded RGBA8888 RAM bytes per [`AssetKind`].
    pub per_kind_decoded_ram_bytes: BTreeMap<AssetKind, u64>,
    /// Packed assets sorted by ascending logical `id`.
    pub assets: Vec<PackedAsset>,
    /// Duplicate-content groups sorted by `(content_hash, asset_ids)`.
    pub duplicate_groups: Vec<DuplicateContentGroup>,
    /// Deterministic 64-bit hash of the manifest itself.
    pub manifest_hash: u64,
}

impl AssetManifest {
    /// Creates an empty asset manifest.
    #[must_use]
    pub fn empty() -> Self {
        let mut m = Self {
            format_version: 1,
            hash_algorithm: ASSET_HASH_ALGORITHM.to_string(),
            total_bytes: 0,
            per_kind_bytes: BTreeMap::new(),
            total_decoded_ram_bytes: 0,
            per_kind_decoded_ram_bytes: BTreeMap::new(),
            assets: Vec::new(),
            duplicate_groups: Vec::new(),
            manifest_hash: 0,
        };
        m.manifest_hash = m.compute_hash();
        m
    }

    fn compute_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        h.write_bytes(ASSET_MANIFEST_HASH_DOMAIN);
        h.write_u32(self.format_version);
        h.write_u64(self.assets.len() as u64);
        for a in &self.assets {
            h.write_u64(a.id.len() as u64);
            h.write_bytes(a.id.as_bytes());
            h.write_u64(a.path.len() as u64);
            h.write_bytes(a.path.as_bytes());
            h.write_u8(match a.kind {
                AssetKind::Background => 0,
                AssetKind::DollLayer => 1,
                AssetKind::Audio => 2,
                AssetKind::Other => 3,
            });
            h.write_u64(a.bytes);
            h.write_u32(a.width.unwrap_or(0));
            h.write_u32(a.height.unwrap_or(0));
            h.write_u64(a.decoded_ram_bytes);
            h.write_u64(a.content_hash);
        }
        h.finish()
    }

    /// Serializes this manifest to deterministic compact UTF-8 JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"format_version\":");
        out.push_str(&self.format_version.to_string());
        out.push_str(",\"hash_algorithm\":");
        write_json_str(&mut out, &self.hash_algorithm);
        out.push_str(",\"manifest_hash\":");
        write_json_hash(&mut out, self.manifest_hash);
        out.push_str(",\"total_bytes\":");
        out.push_str(&self.total_bytes.to_string());
        out.push_str(",\"total_decoded_ram_bytes\":");
        out.push_str(&self.total_decoded_ram_bytes.to_string());
        out.push_str(",\"per_kind_bytes\":{");
        for (i, (kind, bytes)) in self.per_kind_bytes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_str(&mut out, kind.as_str());
            out.push(':');
            out.push_str(&bytes.to_string());
        }
        out.push_str("},\"per_kind_decoded_ram_bytes\":{");
        for (i, (kind, ram)) in self.per_kind_decoded_ram_bytes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_str(&mut out, kind.as_str());
            out.push(':');
            out.push_str(&ram.to_string());
        }
        out.push_str("},\"assets\":[");
        for (i, a) in self.assets.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_str("\"id\":");
            write_json_str(&mut out, &a.id);
            out.push_str(",\"path\":");
            write_json_str(&mut out, &a.path);
            out.push_str(",\"kind\":");
            write_json_str(&mut out, a.kind.as_str());
            out.push_str(",\"bytes\":");
            out.push_str(&a.bytes.to_string());
            out.push_str(",\"width\":");
            match a.width {
                Some(w) => out.push_str(&w.to_string()),
                None => out.push_str("null"),
            }
            out.push_str(",\"height\":");
            match a.height {
                Some(h) => out.push_str(&h.to_string()),
                None => out.push_str("null"),
            }
            out.push_str(",\"decoded_ram_bytes\":");
            out.push_str(&a.decoded_ram_bytes.to_string());
            out.push_str(",\"content_hash\":");
            write_json_hash(&mut out, a.content_hash);
            out.push('}');
        }
        out.push_str("],\"duplicate_groups\":[");
        for (i, g) in self.duplicate_groups.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_str("\"content_hash\":");
            write_json_hash(&mut out, g.content_hash);
            out.push_str(",\"bytes\":");
            out.push_str(&g.bytes.to_string());
            out.push_str(",\"asset_ids\":[");
            for (j, id) in g.asset_ids.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                write_json_str(&mut out, id);
            }
            out.push_str("]}");
        }
        out.push_str("]}");
        out
    }
}

/// Computes the deterministic 64-bit FNV-1a content hash for raw asset bytes.
#[must_use]
pub fn hash_asset_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = StateHasher::new();
    hasher.write_bytes(ASSET_CONTENT_HASH_DOMAIN);
    hasher.write_u64(bytes.len() as u64);
    hasher.write_bytes(bytes);
    hasher.finish()
}

/// Computes estimated decoded RGBA8888 RAM bytes (`width * height * 4`) using saturating math.
#[must_use]
pub const fn decoded_rgba_ram_bytes(width: u32, height: u32) -> u64 {
    (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(4)
}

/// Parses `(width, height)` pixel dimensions from raw image file headers without
/// third-party dependencies.
///
/// Supports PNG, JPEG (SOF0..SOF15), WebP (VP8, VP8L, VP8X), BMP, and GIF.
/// Returns `None` for non-image bytes or truncated/malformed headers (never panics).
#[must_use]
pub fn parse_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    parse_png_dims(bytes)
        .or_else(|| parse_webp_dims(bytes))
        .or_else(|| parse_jpeg_dims(bytes))
        .or_else(|| parse_gif_dims(bytes))
        .or_else(|| parse_bmp_dims(bytes))
}

fn parse_png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[0..8] != PNG_SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

fn parse_gif_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 10 || (&bytes[0..6] != b"GIF87a" && &bytes[0..6] != b"GIF89a") {
        return None;
    }
    let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
    let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

fn parse_bmp_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 26 || &bytes[0..2] != b"BM" {
        return None;
    }
    let dib_size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
    if dib_size < 40 {
        return None;
    }
    let w_signed = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let h_signed = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
    let w = w_signed.unsigned_abs();
    let h = h_signed.unsigned_abs();
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

fn parse_webp_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 16 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            if bytes.len() < 30 {
                return None;
            }
            let w = 1
                + (u32::from(bytes[24])
                    | (u32::from(bytes[25]) << 8)
                    | (u32::from(bytes[26]) << 16));
            let h = 1
                + (u32::from(bytes[27])
                    | (u32::from(bytes[28]) << 8)
                    | (u32::from(bytes[29]) << 16));
            Some((w, h))
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            Some((w, h))
        }
        b"VP8 " => {
            if bytes.len() < 30 || bytes[23] != 0x9d || bytes[24] != 0x01 || bytes[25] != 0x2a {
                return None;
            }
            let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff) as u32;
            let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff) as u32;
            if w == 0 || h == 0 {
                return None;
            }
            Some((w, h))
        }
        _ => None,
    }
}

fn parse_jpeg_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return None;
    }
    let mut i = 2usize;
    while i + 1 < bytes.len() {
        // Skip fill bytes (0xFF padding).
        if bytes[i] != 0xff {
            return None;
        }
        while i < bytes.len() && bytes[i] == 0xff {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let marker = bytes[i];
        i += 1;

        // Standalone markers without length payload.
        if marker == 0xd8 || marker == 0xd9 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            if marker == 0xd9 {
                return None;
            }
            continue;
        }

        if i + 2 > bytes.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            return None;
        }

        let is_sof = matches!(
            marker,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf
        );
        if is_sof {
            if seg_len < 7 || i + 7 > bytes.len() {
                return None;
            }
            let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
            let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            if w == 0 || h == 0 {
                return None;
            }
            return Some((w, h));
        }

        // Stop at SOS (Start of Scan).
        if marker == 0xda {
            return None;
        }
        i += seg_len;
    }
    None
}

/// Auto-discovers media asset files recursively under `asset_root` in deterministic
/// sorted order when `assets/assets.json` is absent or `auto_assets` is enabled.
pub(crate) fn discover_assets(
    project_root: &Path,
    asset_root: &str,
    diags: &mut Diagnostics,
) -> Vec<RawAssetEntry> {
    let mut entries = Vec::new();
    let Ok(canonical_root) = fs::canonicalize(project_root) else {
        return entries;
    };

    if !asset_root.is_empty() && asset_root != "." {
        let p = Path::new(asset_root);
        let invalid = asset_root.contains('\\')
            || asset_root.contains('\0')
            || p.is_absolute()
            || p.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            });
        if invalid {
            diags.push(Diagnostic::error(
                code::ASSET_PATH_ESCAPE,
                "project.json",
                1,
                1,
                "project.asset_root",
                format!("asset_root `{asset_root}` attempts path traversal outside project root"),
            ));
            return entries;
        }
    }

    let scan_root = if asset_root.is_empty() || asset_root == "." {
        canonical_root.clone()
    } else {
        canonical_root.join(asset_root)
    };
    if !scan_root.is_dir() {
        return entries;
    }

    let mut rel_files: Vec<String> = Vec::new();
    walk_asset_dir(&canonical_root, &scan_root, "", &mut rel_files, diags);
    rel_files.sort();

    for rel_path in rel_files {
        let Some(kind) = infer_asset_kind(&rel_path) else {
            continue;
        };
        let id = derive_asset_id(&rel_path);
        if id.is_empty() {
            continue;
        }
        entries.push(RawAssetEntry {
            id,
            path: rel_path.clone(),
            kind,
            pos: SourcePos::ZERO,
            field_path: format!("auto_assets.{rel_path}"),
        });
    }
    entries
}

fn walk_asset_dir(
    canonical_root: &Path,
    dir: &Path,
    rel_prefix: &str,
    out: &mut Vec<String>,
    diags: &mut Diagnostics,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<(String, PathBuf)> = Vec::new();
    for entry_res in rd {
        let Ok(entry) = entry_res else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        children.push((name, entry.path()));
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, path) in children {
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        let Ok(sym_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if sym_meta.file_type().is_symlink() {
            match fs::canonicalize(&path) {
                Ok(target) if target.starts_with(canonical_root) => {
                    if target.is_dir() {
                        walk_asset_dir(canonical_root, &target, &rel, out, diags);
                    } else if target.is_file() {
                        out.push(rel);
                    }
                }
                _ => {
                    diags.push(Diagnostic::error(
                        code::ASSET_PATH_ESCAPE,
                        "assets",
                        0,
                        0,
                        format!("auto_assets.{rel}"),
                        format!("auto-discovered symlink `{rel}` escapes project root"),
                    ));
                }
            }
            continue;
        }
        if sym_meta.is_dir() {
            walk_asset_dir(canonical_root, &path, &rel, out, diags);
        } else if sym_meta.is_file() {
            out.push(rel);
        }
    }
}

fn infer_asset_kind(rel_path: &str) -> Option<AssetKind> {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)?;
    match ext.as_str() {
        "ogg" | "wav" | "mp3" | "flac" => Some(AssetKind::Audio),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => {
            let lower = rel_path.to_ascii_lowercase();
            if lower.starts_with("bg/")
                || lower.starts_with("backgrounds/")
                || lower.starts_with("bg_")
                || lower.contains("/bg_")
            {
                Some(AssetKind::Background)
            } else if lower.starts_with("sprites/")
                || lower.starts_with("actors/")
                || lower.starts_with("dolls/")
                || lower.starts_with("poses/")
                || lower.starts_with("spr_")
                || lower.contains("/spr_")
            {
                Some(AssetKind::DollLayer)
            } else {
                Some(AssetKind::Other)
            }
        }
        _ => None,
    }
}

fn derive_asset_id(rel_path: &str) -> String {
    match rel_path.rfind('.') {
        Some(dot) if dot > 0 => rel_path[..dot].to_string(),
        _ => rel_path.to_string(),
    }
}

/// Validates that a relative path stays strictly inside `root` without `..`, absolute prefixes,
/// backslashes, or symlink escapes.
pub(crate) fn resolve_contained_path(
    canonical_root: &Path,
    base_rel: &str,
    rel_path: &str,
) -> Result<(PathBuf, String), PathContainmentError> {
    if rel_path.is_empty() {
        return Err(PathContainmentError::Escape(
            "empty relative path".to_string(),
        ));
    }
    if rel_path.contains('\\') || rel_path.contains('\0') {
        return Err(PathContainmentError::Escape(format!(
            "invalid path separator or NUL in `{rel_path}`"
        )));
    }
    let combined_rel = if base_rel.is_empty() || base_rel == "." {
        rel_path.to_string()
    } else {
        format!("{}/{rel_path}", base_rel.trim_end_matches('/'))
    };

    let p = Path::new(&combined_rel);
    if p.is_absolute() {
        return Err(PathContainmentError::Escape(format!(
            "absolute path `{rel_path}` is not allowed"
        )));
    }
    let mut normalized_parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                normalized_parts.push(seg.to_string_lossy().into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PathContainmentError::Escape(format!(
                    "path `{rel_path}` attempts traversal outside project root"
                )));
            }
        }
    }
    if normalized_parts.is_empty() {
        return Err(PathContainmentError::Escape(format!(
            "path `{rel_path}` resolves to project root directory"
        )));
    }

    let joined = canonical_root.join(normalized_parts.join("/"));
    // Check existence before canonicalize so missing files produce ASSET_MISSING_FILE
    // while broken/escaping symlinks are caught accurately.
    let sym_meta = match fs::symlink_metadata(&joined) {
        Ok(m) => m,
        Err(_) => {
            return Err(PathContainmentError::Missing(format!(
                "asset file `{}` does not exist",
                normalized_parts.join("/")
            )));
        }
    };

    let canonical_target = fs::canonicalize(&joined).map_err(|e| {
        if sym_meta.file_type().is_symlink() {
            PathContainmentError::Escape(format!(
                "symlink `{}` cannot be resolved inside project root: {e}",
                normalized_parts.join("/")
            ))
        } else {
            PathContainmentError::Missing(format!(
                "asset file `{}` could not be resolved: {e}",
                normalized_parts.join("/")
            ))
        }
    })?;

    if !canonical_target.starts_with(canonical_root) {
        return Err(PathContainmentError::Escape(format!(
            "asset path `{}` escapes project root via symlink",
            normalized_parts.join("/")
        )));
    }
    if !canonical_target.is_file() {
        return Err(PathContainmentError::Missing(format!(
            "asset path `{}` is not a regular file",
            normalized_parts.join("/")
        )));
    }

    Ok((canonical_target, normalized_parts.join("/")))
}

pub(crate) enum PathContainmentError {
    Escape(String),
    Missing(String),
}

/// Validates all declared and referenced assets, checks containment, header dimensions,
/// disk & decoded-RAM budgets, duplicates, and unused entries, returning a deterministic
/// [`AssetManifest`].
pub(crate) fn validate_and_pack_assets(
    project_root: &Path,
    asset_root: &str,
    assets_file: &str,
    raw_entries: &[RawAssetEntry],
    referenced_assets: &[(String, SourceLoc)],
    budgets: &AssetBudgets,
    diags: &mut Diagnostics,
) -> AssetManifest {
    let canonical_root = match fs::canonicalize(project_root) {
        Ok(p) => p,
        Err(e) => {
            diags.push(Diagnostic::error(
                code::IO_READ_ERROR,
                "project.json",
                1,
                1,
                "$",
                format!("failed to canonicalize project root: {e}"),
            ));
            return AssetManifest::empty();
        }
    };

    // Validate asset_root itself stays inside project root.
    if !asset_root.is_empty() && asset_root != "." {
        let p = Path::new(asset_root);
        let invalid = asset_root.contains('\\')
            || asset_root.contains('\0')
            || p.is_absolute()
            || p.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            });
        if invalid {
            diags.push(Diagnostic::error(
                code::ASSET_PATH_ESCAPE,
                "project.json",
                1,
                1,
                "project.asset_root",
                format!("asset_root `{asset_root}` attempts path traversal outside project root"),
            ));
            return AssetManifest::empty();
        }
    }

    let mut declared_ids: BTreeMap<String, &RawAssetEntry> = BTreeMap::new();
    for entry in raw_entries {
        if declared_ids.contains_key(&entry.id) {
            diags.push(Diagnostic::error(
                code::ASSET_DUPLICATE_ID,
                assets_file,
                entry.pos.line,
                entry.pos.column,
                &entry.field_path,
                format!("duplicate logical asset ID `{}`", entry.id),
            ));
        } else {
            declared_ids.insert(entry.id.clone(), entry);
        }
    }

    // Check referenced assets exist in declarations.
    let mut used_ids = BTreeSet::new();
    for (asset_id, loc) in referenced_assets {
        used_ids.insert(asset_id.as_str());
        if !declared_ids.contains_key(asset_id) {
            diags.push(Diagnostic::error(
                code::ASSET_UNKNOWN_ID,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("asset ID `{asset_id}` is not declared in `{assets_file}`"),
            ));
        }
    }

    let sev = budgets.policy.severity();
    let mut packed = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut per_kind_bytes: BTreeMap<AssetKind, u64> = BTreeMap::new();
    let mut total_decoded_ram_bytes: u64 = 0;
    let mut per_kind_decoded_ram_bytes: BTreeMap<AssetKind, u64> = BTreeMap::new();
    let mut by_hash: BTreeMap<(u64, u64), Vec<String>> = BTreeMap::new();

    for (id, entry) in &declared_ids {
        if !used_ids.contains(id.as_str()) {
            diags.push(Diagnostic::warning(
                code::ASSET_UNUSED,
                assets_file,
                entry.pos.line,
                entry.pos.column,
                &entry.field_path,
                format!("declared asset `{id}` is never referenced"),
            ));
        }

        match resolve_contained_path(&canonical_root, asset_root, &entry.path) {
            Ok((disk_path, norm_rel)) => match fs::read(&disk_path) {
                Ok(data) => {
                    let size = data.len() as u64;
                    let hash = hash_asset_bytes(&data);
                    let dims = parse_image_dimensions(&data);
                    let (width, height, decoded_ram_bytes) = match dims {
                        Some((w, h)) => (Some(w), Some(h), decoded_rgba_ram_bytes(w, h)),
                        None => (None, None, 0),
                    };

                    if let (Some(max_dim), Some((w, h))) = (budgets.max_texture_dim, dims) {
                        if w > max_dim || h > max_dim {
                            diags.push(Diagnostic {
                                severity: sev,
                                code: code::ASSET_RAM_BUDGET_EXCEEDED.to_string(),
                                file: assets_file.to_string(),
                                line: entry.pos.line,
                                column: entry.pos.column,
                                path: entry.field_path.clone(),
                                message: format!(
                                    "asset `{id}` dimensions {w}x{h} exceed max_texture_dim {max_dim}"
                                ),
                            });
                        }
                    }

                    total_bytes = total_bytes.saturating_add(size);
                    *per_kind_bytes.entry(entry.kind).or_insert(0) += size;
                    total_decoded_ram_bytes =
                        total_decoded_ram_bytes.saturating_add(decoded_ram_bytes);
                    *per_kind_decoded_ram_bytes.entry(entry.kind).or_insert(0) += decoded_ram_bytes;
                    by_hash.entry((hash, size)).or_default().push(id.clone());
                    packed.push(PackedAsset {
                        id: id.clone(),
                        path: norm_rel,
                        kind: entry.kind,
                        bytes: size,
                        width,
                        height,
                        decoded_ram_bytes,
                        content_hash: hash,
                    });
                }
                Err(e) => {
                    diags.push(Diagnostic::error(
                        code::IO_READ_ERROR,
                        assets_file,
                        entry.pos.line,
                        entry.pos.column,
                        &entry.field_path,
                        format!("failed to read asset `{}`: {e}", entry.path),
                    ));
                }
            },
            Err(PathContainmentError::Escape(msg)) => {
                diags.push(Diagnostic::error(
                    code::ASSET_PATH_ESCAPE,
                    assets_file,
                    entry.pos.line,
                    entry.pos.column,
                    &entry.field_path,
                    msg,
                ));
            }
            Err(PathContainmentError::Missing(msg)) => {
                diags.push(Diagnostic::error(
                    code::ASSET_MISSING_FILE,
                    assets_file,
                    entry.pos.line,
                    entry.pos.column,
                    &entry.field_path,
                    msg,
                ));
            }
        }
    }

    // Duplicate content groups.
    let mut duplicate_groups = Vec::new();
    for ((content_hash, bytes), mut asset_ids) in by_hash {
        if asset_ids.len() > 1 {
            asset_ids.sort();
            diags.push(Diagnostic::warning(
                code::ASSET_DUPLICATE_CONTENT,
                assets_file,
                1,
                1,
                "assets",
                format!(
                    "duplicate asset content (hash=0x{content_hash:016x}, {bytes} bytes) shared by {:?}",
                    asset_ids
                ),
            ));
            duplicate_groups.push(DuplicateContentGroup {
                content_hash,
                bytes,
                asset_ids,
            });
        }
    }

    // Disk-byte budget enforcement.
    if let Some(max_total) = budgets.total_max_bytes {
        if total_bytes > max_total {
            diags.push(Diagnostic {
                severity: sev,
                code: code::ASSET_BUDGET_EXCEEDED.to_string(),
                file: "project.json".to_string(),
                line: 1,
                column: 1,
                path: "project.asset_budgets.total_max_bytes".to_string(),
                message: format!(
                    "total asset size {total_bytes} bytes exceeds budget of {max_total} bytes"
                ),
            });
        }
    }
    for (&kind, &max_kind) in &budgets.per_kind_max_bytes {
        let actual = per_kind_bytes.get(&kind).copied().unwrap_or(0);
        if actual > max_kind {
            diags.push(Diagnostic {
                severity: sev,
                code: code::ASSET_BUDGET_EXCEEDED.to_string(),
                file: "project.json".to_string(),
                line: 1,
                column: 1,
                path: format!("project.asset_budgets.per_kind_max_bytes.{}", kind.as_str()),
                message: format!(
                    "asset kind `{}` size {actual} bytes exceeds budget of {max_kind} bytes",
                    kind.as_str()
                ),
            });
        }
    }

    // Decoded RGBA RAM budget enforcement.
    if let Some(max_ram) = budgets.total_max_decoded_ram_bytes {
        if total_decoded_ram_bytes > max_ram {
            diags.push(Diagnostic {
                severity: sev,
                code: code::ASSET_RAM_BUDGET_EXCEEDED.to_string(),
                file: "project.json".to_string(),
                line: 1,
                column: 1,
                path: "project.asset_budgets.total_max_decoded_ram_bytes".to_string(),
                message: format!(
                    "total decoded RGBA RAM {total_decoded_ram_bytes} bytes exceeds budget of {max_ram} bytes"
                ),
            });
        }
    }
    for (&kind, &max_kind_ram) in &budgets.per_kind_max_decoded_ram_bytes {
        let actual = per_kind_decoded_ram_bytes.get(&kind).copied().unwrap_or(0);
        if actual > max_kind_ram {
            diags.push(Diagnostic {
                severity: sev,
                code: code::ASSET_RAM_BUDGET_EXCEEDED.to_string(),
                file: "project.json".to_string(),
                line: 1,
                column: 1,
                path: format!(
                    "project.asset_budgets.per_kind_max_decoded_ram_bytes.{}",
                    kind.as_str()
                ),
                message: format!(
                    "asset kind `{}` decoded RGBA RAM {actual} bytes exceeds budget of {max_kind_ram} bytes",
                    kind.as_str()
                ),
            });
        }
    }

    // `declared_ids` is a BTreeMap, so `packed` is already sorted by ascending logical `id`.
    let mut manifest = AssetManifest {
        format_version: 1,
        hash_algorithm: ASSET_HASH_ALGORITHM.to_string(),
        total_bytes,
        per_kind_bytes,
        total_decoded_ram_bytes,
        per_kind_decoded_ram_bytes,
        assets: packed,
        duplicate_groups,
        manifest_hash: 0,
    };
    manifest.manifest_hash = manifest.compute_hash();
    manifest
}

/// Atomically writes `bytes` to `target` via a same-directory temporary file, `sync_all`, and
/// `rename` (plus parent directory `sync_all` on Unix), following `vn-save`'s durability pattern.
pub fn write_atomic_bytes(target: &Path, bytes: &[u8]) -> Result<(), ToolError> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.exists() {
        fs::create_dir_all(parent).map_err(|source| ToolError::Io {
            path: parent.to_path_buf(),
            operation: "create_dir_all",
            source,
        })?;
    }
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let pid = std::process::id();
    let seq = ATOMIC_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));

    let write_result = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(source) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(ToolError::Io {
            path: tmp_path,
            operation: "atomic_write_temp",
            source,
        });
    }

    if let Err(source) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(ToolError::Io {
            path: target.to_path_buf(),
            operation: "atomic_rename",
            source,
        });
    }

    #[cfg(unix)]
    {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    Ok(())
}
