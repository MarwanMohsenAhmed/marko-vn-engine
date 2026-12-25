//! vn-media — decoded image assets with a byte-budget LRU cache.
//!
//! Ideas adapted from Layla's extracted vn-media (byte-budget cache,
//! asset manifest), rebuilt around plain decoded RGBA: shells upload
//! or blit [`DecodedImage`] pixels however their platform wants
//! (GPU texture, Canvas, softbuffer). The cache budget is in decoded
//! bytes because that is what weak Android devices run out of, not
//! compressed file size.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A decoded RGBA8 image, row-major, `width * height * 4` bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// RGBA8 pixels.
    pub rgba: Vec<u8>,
}

impl DecodedImage {
    /// Decoded byte size charged against the cache budget.
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
    /// Pixel at `(x, y)` as `[r, g, b, a]`; `None` outside bounds.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 4) as usize;
        Some([
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ])
    }
    /// Whether any pixel is not fully opaque.
    pub fn has_alpha(&self) -> bool {
        self.rgba.iter().skip(3).step_by(4).any(|a| *a < 255)
    }
}

/// Media loading errors.
#[derive(Debug)]
pub enum MediaError {
    /// File could not be read.
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying IO error message.
        message: String,
    },
    /// Bytes could not be decoded as a supported image.
    Decode {
        /// Asset id or path label.
        label: String,
        /// Decoder error message.
        message: String,
    },
    /// Asset id not present in the manifest.
    UnknownAsset(String),
    /// Single image larger than the whole cache budget.
    TooLarge {
        /// Asset id.
        id: String,
        /// Decoded bytes.
        bytes: usize,
        /// Cache budget bytes.
        budget: usize,
    },
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaError::Io { path, message } => write!(f, "read {}: {message}", path.display()),
            MediaError::Decode { label, message } => write!(f, "decode {label}: {message}"),
            MediaError::UnknownAsset(id) => write!(f, "unknown asset id: {id}"),
            MediaError::TooLarge { id, bytes, budget } => {
                write!(
                    f,
                    "asset {id} decodes to {bytes} bytes, over cache budget {budget}"
                )
            }
        }
    }
}

impl std::error::Error for MediaError {}

/// Decode PNG/JPEG/WebP bytes to RGBA8.
pub fn decode_image(label: &str, bytes: &[u8]) -> Result<DecodedImage, MediaError> {
    let image = image::load_from_memory(bytes).map_err(|e| MediaError::Decode {
        label: label.to_string(),
        message: e.to_string(),
    })?;
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Ok(DecodedImage {
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

/// Asset id -> file path manifest. Ids are stable game-facing names
/// (`bg_cafe_floor_night`), paths are pack-relative.
#[derive(Clone, Debug, Default)]
pub struct Manifest {
    entries: BTreeMap<String, PathBuf>,
}

impl Manifest {
    /// Empty manifest.
    pub fn new() -> Self {
        Self::default()
    }
    /// Register `id` at `path`.
    pub fn insert(&mut self, id: impl Into<String>, path: impl Into<PathBuf>) {
        self.entries.insert(id.into(), path.into());
    }
    /// Path for `id`, if registered.
    pub fn path(&self, id: &str) -> Option<&Path> {
        self.entries.get(id).map(PathBuf::as_path)
    }
    /// All ids, sorted.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
    /// Number of registered assets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    /// Whether the manifest is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// LRU cache of decoded images bounded by total decoded bytes.
/// Eviction is least-recently-used; `get` and `insert` refresh order.
#[derive(Debug)]
pub struct ImageCache {
    budget: usize,
    used: usize,
    entries: HashMap<String, Arc<DecodedImage>>,
    order: VecDeque<String>,
}

impl ImageCache {
    /// Cache holding at most `budget_bytes` of decoded RGBA.
    /// A weak-device VN scene (1 background 1280x720 + 2 sprites
    /// 640x960) is about 8.6 MB; 32 MB is a sane default budget.
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            budget: budget_bytes,
            used: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }
    /// Configured budget in bytes.
    pub fn budget(&self) -> usize {
        self.budget
    }
    /// Currently charged decoded bytes.
    pub fn used_bytes(&self) -> usize {
        self.used
    }
    /// Number of cached images.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    fn touch(&mut self, id: &str) {
        if let Some(pos) = self.order.iter().position(|x| x == id) {
            self.order.remove(pos);
        }
        self.order.push_back(id.to_string());
    }
    /// Cached image by id; refreshes LRU order.
    pub fn get(&mut self, id: &str) -> Option<Arc<DecodedImage>> {
        let image = self.entries.get(id).cloned()?;
        self.touch(id);
        Some(image)
    }
    /// Insert a decoded image, evicting LRU entries until it fits.
    /// Returns the evicted ids in eviction order.
    pub fn insert(&mut self, id: &str, image: DecodedImage) -> Result<Vec<String>, MediaError> {
        let bytes = image.byte_len();
        if bytes > self.budget {
            return Err(MediaError::TooLarge {
                id: id.to_string(),
                bytes,
                budget: self.budget,
            });
        }
        if let Some(old) = self.entries.remove(id) {
            self.used -= old.byte_len();
            if let Some(pos) = self.order.iter().position(|x| x == id) {
                self.order.remove(pos);
            }
        }
        let mut evicted = Vec::new();
        while self.used + bytes > self.budget {
            let Some(victim) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.entries.remove(&victim) {
                self.used -= old.byte_len();
                evicted.push(victim);
            }
        }
        self.used += bytes;
        self.entries.insert(id.to_string(), Arc::new(image));
        self.order.push_back(id.to_string());
        Ok(evicted)
    }
    /// Load through the manifest: cache hit returns immediately,
    /// miss reads `root/path`, decodes, inserts, returns.
    pub fn load(
        &mut self,
        manifest: &Manifest,
        root: &Path,
        id: &str,
    ) -> Result<Arc<DecodedImage>, MediaError> {
        if let Some(image) = self.get(id) {
            return Ok(image);
        }
        let relative = manifest
            .path(id)
            .ok_or_else(|| MediaError::UnknownAsset(id.to_string()))?;
        let path = root.join(relative);
        let bytes = std::fs::read(&path).map_err(|e| MediaError::Io {
            path: path.clone(),
            message: e.to_string(),
        })?;
        let image = decode_image(id, &bytes)?;
        self.insert(id, image)?;
        Ok(self.get(id).expect("just inserted"))
    }
    /// Load embedded bytes (desktop shell `include_bytes!` path).
    pub fn load_bytes(&mut self, id: &str, bytes: &[u8]) -> Result<Arc<DecodedImage>, MediaError> {
        if let Some(image) = self.get(id) {
            return Ok(image);
        }
        let image = decode_image(id, bytes)?;
        self.insert(id, image)?;
        Ok(self.get(id).expect("just inserted"))
    }
    /// Drop everything (scene change / low-memory warning).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> DecodedImage {
        DecodedImage {
            width,
            height,
            rgba: rgba.repeat((width * height) as usize),
        }
    }

    #[test]
    fn lru_evicts_oldest_until_budget_fits() {
        // Each 10x10 image is 400 bytes; budget fits exactly two.
        let mut cache = ImageCache::new(800);
        cache.insert("a", solid(10, 10, [255, 0, 0, 255])).unwrap();
        cache.insert("b", solid(10, 10, [0, 255, 0, 255])).unwrap();
        assert!(cache.get("a").is_some()); // a now most-recent
        let evicted = cache.insert("c", solid(10, 10, [0, 0, 255, 128])).unwrap();
        assert_eq!(evicted, vec!["b".to_string()]);
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some());
        assert_eq!(cache.used_bytes(), 800);
        assert!(cache.get("c").unwrap().has_alpha());
    }

    #[test]
    fn oversized_image_is_typed_error_not_eviction_storm() {
        let mut cache = ImageCache::new(100);
        let err = cache
            .insert("big", solid(10, 10, [0, 0, 0, 255]))
            .unwrap_err();
        assert!(matches!(err, MediaError::TooLarge { .. }));
        assert!(cache.is_empty());
    }

    #[test]
    fn decode_rejects_garbage_and_unknown_ids() {
        assert!(decode_image("x", b"not an image").is_err());
        let mut cache = ImageCache::new(1024);
        let manifest = Manifest::new();
        let err = cache.load(&manifest, Path::new("."), "nope").unwrap_err();
        assert!(matches!(err, MediaError::UnknownAsset(_)));
    }
}
