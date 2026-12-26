//! Minimal virtual filesystem abstraction enabling in-memory editor overlays
//! over a project directory on disk without writing unsaved buffers.
//!
//! All relative paths are validated for strict root containment (rejecting `..`,
//! absolute/UNC paths, Windows drive prefixes, NUL bytes, and symlink escapes).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Validates `rel_path` as a strictly contained relative path beneath `root` and
/// returns the joined disk path.
///
/// Rejects empty paths, NUL bytes, leading `/` or `\`, Windows drive prefixes,
/// parent directory (`..`) segments, and symlinks whose canonical target escapes
/// `root`. Works for both existing read targets and not-yet-created write targets
/// (by verifying the nearest existing ancestor stays inside `root`).
pub fn resolve_safe_relative_path(root: &Path, rel_path: &str) -> io::Result<PathBuf> {
    if rel_path.is_empty() || rel_path.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid relative path `{rel_path}`"),
        ));
    }
    if rel_path.starts_with('/') || rel_path.starts_with('\\') {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("absolute or UNC path `{rel_path}` escapes root"),
        ));
    }
    let bytes = rel_path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("drive-qualified path `{rel_path}` escapes root"),
        ));
    }

    let mut normalized = PathBuf::new();
    for segment in rel_path.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("path traversal `..` is not permitted in `{rel_path}`"),
            ));
        }
        normalized.push(segment);
    }

    if normalized.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("relative path `{rel_path}` resolves to root itself"),
        ));
    }

    for comp in normalized.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("path `{rel_path}` escapes root"),
                ));
            }
        }
    }

    let joined = root.join(&normalized);
    if let Ok(canon_root) = fs::canonicalize(root) {
        // Inspect every prefix component from `root` down to `joined` via `symlink_metadata`
        // so dangling file or directory symlinks cannot bypass `canonicalize` (`NotFound`).
        let mut current = root.to_path_buf();
        for comp in normalized.components() {
            current.push(comp);
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        match fs::canonicalize(&current) {
                            Ok(canon_comp) if canon_comp.starts_with(&canon_root) => {}
                            _ => {
                                return Err(io::Error::new(
                                    io::ErrorKind::PermissionDenied,
                                    format!(
                                        "symlink component in `{rel_path}` escapes root or is dangling"
                                    ),
                                ));
                            }
                        }
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => break,
                Err(err) => return Err(err),
            }
        }

        if let Ok(canon_target) = fs::canonicalize(&joined) {
            if !canon_target.starts_with(&canon_root) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("resolved path `{rel_path}` escapes root via symlink"),
                ));
            }
            return Ok(canon_target);
        }
    }

    Ok(joined)
}

/// Read-only project file source used by `vn-tools` validation and compilation.
pub trait VirtualFs {
    /// Returns `true` if `rel_path` (forward-slash, project-relative) exists.
    fn exists(&self, root: &Path, rel_path: &str) -> bool;

    /// Reads the raw UTF-8/binary bytes of `rel_path`.
    fn read_bytes(&self, root: &Path, rel_path: &str) -> io::Result<Vec<u8>>;
}

/// Default filesystem-backed [`VirtualFs`].
#[derive(Debug, Default, Clone, Copy)]
pub struct DiskFs;

impl VirtualFs for DiskFs {
    fn exists(&self, root: &Path, rel_path: &str) -> bool {
        resolve_safe_relative_path(root, rel_path).is_ok_and(|p| p.exists())
    }

    fn read_bytes(&self, root: &Path, rel_path: &str) -> io::Result<Vec<u8>> {
        let safe = resolve_safe_relative_path(root, rel_path)?;
        fs::read(safe)
    }
}

/// Read-only overlay checking in-memory `overrides` first and falling back to disk.
#[derive(Debug, Clone)]
pub struct OverlayFs<'a> {
    overrides: &'a BTreeMap<String, Vec<u8>>,
}

impl<'a> OverlayFs<'a> {
    /// Creates an [`OverlayFs`] backed by `overrides` (project-relative forward-slash keys).
    #[must_use]
    pub const fn new(overrides: &'a BTreeMap<String, Vec<u8>>) -> Self {
        Self { overrides }
    }
}

impl VirtualFs for OverlayFs<'_> {
    fn exists(&self, root: &Path, rel_path: &str) -> bool {
        let Ok(safe) = resolve_safe_relative_path(root, rel_path) else {
            return false;
        };
        self.overrides.contains_key(rel_path) || safe.exists()
    }

    fn read_bytes(&self, root: &Path, rel_path: &str) -> io::Result<Vec<u8>> {
        let safe = resolve_safe_relative_path(root, rel_path)?;
        if let Some(bytes) = self.overrides.get(rel_path) {
            return Ok(bytes.clone());
        }
        fs::read(safe)
    }
}
