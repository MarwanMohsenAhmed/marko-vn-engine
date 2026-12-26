//! Minimal virtual filesystem abstraction enabling in-memory editor overlays
//! over a project directory on disk without writing unsaved buffers.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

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
        root.join(rel_path).exists()
    }

    fn read_bytes(&self, root: &Path, rel_path: &str) -> io::Result<Vec<u8>> {
        fs::read(root.join(rel_path))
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
        self.overrides.contains_key(rel_path) || root.join(rel_path).exists()
    }

    fn read_bytes(&self, root: &Path, rel_path: &str) -> io::Result<Vec<u8>> {
        if let Some(bytes) = self.overrides.get(rel_path) {
            return Ok(bytes.clone());
        }
        fs::read(root.join(rel_path))
    }
}
