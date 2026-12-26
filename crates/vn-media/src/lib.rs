//! `vn-media` — decoded image assets with a byte-budget LRU cache, path-traversal
//! protection, `.vnpak` archive loading, and a single-thread `mpsc` decode queue.
//!
//! Shells upload or blit [`DecodedImage`] pixels however their platform wants
//! (GPU texture, Canvas, softbuffer). The cache budget is in decoded RGBA bytes
//! because that is what weak Android devices run out of, not compressed file size.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use vn_bundle::{BundleError, PakArchive};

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
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    /// Pixel at `(x, y)` as `[r, g, b, a]`; returns `None` outside bounds, on
    /// arithmetic overflow, or when `rgba` is truncated relative to `width * height * 4`.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y as usize)
            .checked_mul(self.width as usize)?
            .checked_add(x as usize)?
            .checked_mul(4)?;
        let end = idx.checked_add(4)?;
        let slice = self.rgba.get(idx..end)?;
        Some([slice[0], slice[1], slice[2], slice[3]])
    }

    /// Whether any pixel is not fully opaque.
    #[must_use]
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
    /// Asset id not present in the manifest or `.vnpak` archive.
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
    /// Relative asset path attempted directory traversal or escaped the root directory.
    PathTraversal {
        /// Rejected path.
        path: PathBuf,
        /// Static explanation of why the path was rejected.
        reason: &'static str,
    },
    /// Error reading or verifying an asset inside a `.vnpak` archive.
    Pak {
        /// Asset id being loaded.
        id: String,
        /// Underlying `vn-bundle` archive error.
        source: BundleError,
    },
    /// Background decode worker thread failed to spawn or terminated unexpectedly.
    QueueClosed {
        /// Human-readable reason.
        message: String,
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
            MediaError::PathTraversal { path, reason } => {
                write!(
                    f,
                    "rejected unsafe asset path `{}`: {reason}",
                    path.display()
                )
            }
            MediaError::Pak { id, source } => {
                write!(f, "pak error loading asset `{id}`: {source}")
            }
            MediaError::QueueClosed { message } => write!(f, "decode queue error: {message}"),
        }
    }
}

impl std::error::Error for MediaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MediaError::Pak { source, .. } => Some(source),
            MediaError::Io { .. }
            | MediaError::Decode { .. }
            | MediaError::UnknownAsset(_)
            | MediaError::TooLarge { .. }
            | MediaError::PathTraversal { .. }
            | MediaError::QueueClosed { .. } => None,
        }
    }
}

/// Validates that `relative` is a safe, root-contained relative asset path.
///
/// Rejects both Unix and Windows traversal forms on every OS:
/// - empty paths or embedded NUL bytes,
/// - `..` parent traversal segments across `/` or `\`,
/// - leading `/` or `\` (absolute Unix paths, rooted Windows paths, UNC `\\server\share`),
/// - Windows drive prefixes (`C:\foo`, `C:foo`),
/// - OS `Component::ParentDir`, `Component::RootDir`, and `Component::Prefix`.
pub fn validate_relative_path(relative: &Path) -> Result<(), MediaError> {
    let Some(raw) = relative.to_str() else {
        return Err(MediaError::PathTraversal {
            path: relative.to_path_buf(),
            reason: "path is not valid UTF-8",
        });
    };
    if raw.is_empty() {
        return Err(MediaError::PathTraversal {
            path: relative.to_path_buf(),
            reason: "path is empty",
        });
    }
    if raw.bytes().any(|b| b == 0) {
        return Err(MediaError::PathTraversal {
            path: relative.to_path_buf(),
            reason: "path contains NUL byte",
        });
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(MediaError::PathTraversal {
            path: relative.to_path_buf(),
            reason: "absolute or UNC path is not permitted",
        });
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(MediaError::PathTraversal {
            path: relative.to_path_buf(),
            reason: "Windows drive prefix is not permitted",
        });
    }
    for segment in raw.split(['/', '\\']) {
        if segment == ".." {
            return Err(MediaError::PathTraversal {
                path: relative.to_path_buf(),
                reason: "parent directory traversal (`..`) is not permitted",
            });
        }
    }
    for comp in relative.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(MediaError::PathTraversal {
                    path: relative.to_path_buf(),
                    reason: "path escapes asset root",
                });
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    Ok(())
}

fn resolve_contained_path(root: &Path, relative: &Path) -> Result<PathBuf, MediaError> {
    validate_relative_path(relative)?;
    let joined = root.join(relative);
    if let (Ok(canon_root), Ok(canon_target)) = (root.canonicalize(), joined.canonicalize()) {
        if !canon_target.starts_with(&canon_root) {
            return Err(MediaError::PathTraversal {
                path: relative.to_path_buf(),
                reason: "resolved path escapes asset root",
            });
        }
    }
    Ok(joined)
}

/// Maximum permitted image width in pixels during decoding (decompression-bomb guard).
pub const MAX_IMAGE_WIDTH: u32 = 8_192;

/// Maximum permitted image height in pixels during decoding (decompression-bomb guard).
pub const MAX_IMAGE_HEIGHT: u32 = 8_192;

/// Maximum permitted memory allocation in bytes during image decoding (256 MiB).
pub const MAX_IMAGE_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;

/// Decode PNG/JPEG/WebP bytes to RGBA8 with strict dimension and allocation limits.
pub fn decode_image(label: &str, bytes: &[u8]) -> Result<DecodedImage, MediaError> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_WIDTH);
    limits.max_image_height = Some(MAX_IMAGE_HEIGHT);
    limits.max_alloc = Some(MAX_IMAGE_DECODE_ALLOC_BYTES);

    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| MediaError::Decode {
            label: label.to_string(),
            message: e.to_string(),
        })?;
    let mut reader = reader;
    reader.limits(limits);
    let image = reader.decode().map_err(|e| MediaError::Decode {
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
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `id` at `path`.
    ///
    /// Note: [`ImageCache::load`] also validates paths against traversal before
    /// touching the filesystem. Use [`Manifest::try_insert`] to reject unsafe paths eagerly.
    pub fn insert(&mut self, id: impl Into<String>, path: impl Into<PathBuf>) {
        self.entries.insert(id.into(), path.into());
    }

    /// Validate `path` against traversal and register `id` at `path`.
    pub fn try_insert(
        &mut self,
        id: impl Into<String>,
        path: impl Into<PathBuf>,
    ) -> Result<(), MediaError> {
        let path_buf = path.into();
        validate_relative_path(&path_buf)?;
        self.entries.insert(id.into(), path_buf);
        Ok(())
    }

    /// Path for `id`, if registered.
    #[must_use]
    pub fn path(&self, id: &str) -> Option<&Path> {
        self.entries.get(id).map(PathBuf::as_path)
    }

    /// All ids, sorted.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Number of registered assets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the manifest is empty.
    #[must_use]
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
    #[must_use]
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            budget: budget_bytes,
            used: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// Configured budget in bytes.
    #[must_use]
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Currently charged decoded bytes.
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.used
    }

    /// Number of cached images.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache is empty.
    #[must_use]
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

    fn insert_arc(
        &mut self,
        id: &str,
        image: Arc<DecodedImage>,
    ) -> Result<Vec<String>, MediaError> {
        let bytes = image.byte_len();
        if bytes > self.budget {
            return Err(MediaError::TooLarge {
                id: id.to_string(),
                bytes,
                budget: self.budget,
            });
        }
        if let Some(old) = self.entries.remove(id) {
            self.used = self.used.saturating_sub(old.byte_len());
            if let Some(pos) = self.order.iter().position(|x| x == id) {
                self.order.remove(pos);
            }
        }
        let mut evicted = Vec::new();
        while self.used.saturating_add(bytes) > self.budget {
            let Some(victim) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.entries.remove(&victim) {
                self.used = self.used.saturating_sub(old.byte_len());
                evicted.push(victim);
            }
        }
        self.used = self.used.saturating_add(bytes);
        self.entries.insert(id.to_string(), image);
        self.order.push_back(id.to_string());
        Ok(evicted)
    }

    /// Insert a decoded image, evicting LRU entries until it fits.
    /// Returns the evicted ids in eviction order.
    pub fn insert(&mut self, id: &str, image: DecodedImage) -> Result<Vec<String>, MediaError> {
        self.insert_arc(id, Arc::new(image))
    }

    /// Load through the manifest: cache hit returns immediately,
    /// miss validates `relative` against path traversal, reads `root/path`,
    /// decodes, inserts, and returns.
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
        let path = resolve_contained_path(root, relative)?;
        let bytes = std::fs::read(&path).map_err(|e| MediaError::Io {
            path: path.clone(),
            message: e.to_string(),
        })?;
        let image = Arc::new(decode_image(id, &bytes)?);
        self.insert_arc(id, Arc::clone(&image))?;
        Ok(image)
    }

    /// Load embedded bytes (desktop shell `include_bytes!` path).
    pub fn load_bytes(&mut self, id: &str, bytes: &[u8]) -> Result<Arc<DecodedImage>, MediaError> {
        if let Some(image) = self.get(id) {
            return Ok(image);
        }
        let image = Arc::new(decode_image(id, bytes)?);
        self.insert_arc(id, Arc::clone(&image))?;
        Ok(image)
    }

    /// Load an asset from an indexed `.vnpak` archive (file-backed or in-memory bytes).
    ///
    /// Cache hits return immediately; misses read and verify the entry's checksum,
    /// decode the image, insert it under the byte budget, and return it.
    pub fn load_from_pak(
        &mut self,
        pak: &PakArchive,
        id: &str,
    ) -> Result<Arc<DecodedImage>, MediaError> {
        if let Some(image) = self.get(id) {
            return Ok(image);
        }
        let bytes = pak.read_entry(id).map_err(|source| match source {
            BundleError::EntryNotFound { .. } => MediaError::UnknownAsset(id.to_string()),
            other => MediaError::Pak {
                id: id.to_string(),
                source: other,
            },
        })?;
        let image = Arc::new(decode_image(id, &bytes)?);
        self.insert_arc(id, Arc::clone(&image))?;
        Ok(image)
    }

    /// Drop everything (scene change / low-memory warning).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
    }
}

// ---------------------------------------------------------------------------
// Single-thread std::sync::mpsc background DecodeQueue with poll_ready budget
// ---------------------------------------------------------------------------

enum DecodeJob {
    Bytes { id: String, bytes: Vec<u8> },
    File { id: String, path: PathBuf },
}

/// Outcome of draining a decoded image into an [`ImageCache`] via [`DecodeQueue::poll_into_cache`].
#[derive(Debug)]
pub struct CachePollOutcome {
    /// Asset identifier originally enqueued.
    pub id: String,
    /// Cached image handle or typed [`MediaError`].
    pub result: Result<Arc<DecodedImage>, MediaError>,
}

/// Completed decode job returned by [`DecodeQueue::poll_ready`].
#[derive(Debug)]
pub struct DecodeOutcome {
    /// Asset identifier originally enqueued.
    pub id: String,
    /// Decoded RGBA image or typed [`MediaError`].
    pub result: Result<DecodedImage, MediaError>,
}

/// Per-frame drain budget for [`DecodeQueue::poll_ready_with_budget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollBudget {
    /// Maximum number of completed items to return in one poll call.
    pub max_items: usize,
    /// Maximum decoded RGBA bytes to drain in one poll call (`usize::MAX` for unlimited).
    pub max_bytes: usize,
}

impl PollBudget {
    /// Creates a budget capped by item count only.
    #[must_use]
    pub const fn items(max_items: usize) -> Self {
        Self {
            max_items,
            max_bytes: usize::MAX,
        }
    }

    /// Creates a budget capped by both item count and decoded RGBA bytes.
    #[must_use]
    pub const fn items_and_bytes(max_items: usize, max_bytes: usize) -> Self {
        Self {
            max_items,
            max_bytes,
        }
    }
}

/// Single-worker-thread `std::sync::mpsc` asynchronous image decoder with bounded
/// non-blocking [`DecodeQueue::poll_ready`] draining.
#[derive(Debug)]
pub struct DecodeQueue {
    tx: Option<mpsc::Sender<DecodeJob>>,
    rx: mpsc::Receiver<DecodeOutcome>,
    worker: Option<JoinHandle<()>>,
    pending: usize,
    buffered: VecDeque<DecodeOutcome>,
}

impl DecodeQueue {
    /// Spawns a single background decode thread connected via `std::sync::mpsc` channels.
    pub fn new() -> Result<Self, MediaError> {
        let (job_tx, job_rx) = mpsc::channel::<DecodeJob>();
        let (out_tx, out_rx) = mpsc::channel::<DecodeOutcome>();

        let worker = thread::Builder::new()
            .name("vn-media-decode".to_string())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let outcome = match job {
                        DecodeJob::Bytes { id, bytes } => {
                            let result = decode_image(&id, &bytes);
                            DecodeOutcome { id, result }
                        }
                        DecodeJob::File { id, path } => {
                            let result = match std::fs::read(&path) {
                                Ok(bytes) => decode_image(&id, &bytes),
                                Err(e) => Err(MediaError::Io {
                                    path,
                                    message: e.to_string(),
                                }),
                            };
                            DecodeOutcome { id, result }
                        }
                    };
                    if out_tx.send(outcome).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| MediaError::QueueClosed {
                message: format!("failed to spawn decode worker thread: {e}"),
            })?;

        Ok(Self {
            tx: Some(job_tx),
            rx: out_rx,
            worker: Some(worker),
            pending: 0,
            buffered: VecDeque::new(),
        })
    }

    /// Number of enqueued jobs that have not yet been returned by `poll_ready*`.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending
    }

    /// Enqueues raw encoded image bytes for decoding on the single worker thread.
    pub fn enqueue_bytes(
        &mut self,
        id: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Result<(), MediaError> {
        let tx = self.tx.as_ref().ok_or_else(|| MediaError::QueueClosed {
            message: "decode queue is closed".to_string(),
        })?;
        tx.send(DecodeJob::Bytes {
            id: id.into(),
            bytes,
        })
        .map_err(|_| MediaError::QueueClosed {
            message: "decode worker channel disconnected".to_string(),
        })?;
        self.pending = self.pending.saturating_add(1);
        Ok(())
    }

    /// Validates `id`'s manifest path against path traversal and enqueues file decoding
    /// on the single worker thread.
    pub fn enqueue_from_manifest(
        &mut self,
        manifest: &Manifest,
        root: &Path,
        id: &str,
    ) -> Result<(), MediaError> {
        let relative = manifest
            .path(id)
            .ok_or_else(|| MediaError::UnknownAsset(id.to_string()))?;
        let path = resolve_contained_path(root, relative)?;
        let tx = self.tx.as_ref().ok_or_else(|| MediaError::QueueClosed {
            message: "decode queue is closed".to_string(),
        })?;
        tx.send(DecodeJob::File {
            id: id.to_string(),
            path,
        })
        .map_err(|_| MediaError::QueueClosed {
            message: "decode worker channel disconnected".to_string(),
        })?;
        self.pending = self.pending.saturating_add(1);
        Ok(())
    }

    /// Reads and verifies `id` from `pak` and enqueues its bytes for background decoding.
    pub fn enqueue_from_pak(&mut self, pak: &PakArchive, id: &str) -> Result<(), MediaError> {
        let bytes = pak.read_entry(id).map_err(|source| match source {
            BundleError::EntryNotFound { .. } => MediaError::UnknownAsset(id.to_string()),
            other => MediaError::Pak {
                id: id.to_string(),
                source: other,
            },
        })?;
        self.enqueue_bytes(id.to_string(), bytes)
    }

    /// Non-blocking drain of up to `max_items` ready decode outcomes.
    pub fn poll_ready(&mut self, max_items: usize) -> Vec<DecodeOutcome> {
        self.poll_ready_with_budget(PollBudget::items(max_items))
    }

    /// Non-blocking drain bounded by both item count and decoded RGBA byte budget.
    ///
    /// If the very first ready item exceeds `budget.max_bytes` (with `budget.max_items >= 1`),
    /// it is still returned so large assets never starve the queue.
    pub fn poll_ready_with_budget(&mut self, budget: PollBudget) -> Vec<DecodeOutcome> {
        if budget.max_items == 0 {
            return Vec::new();
        }
        while let Ok(outcome) = self.rx.try_recv() {
            self.buffered.push_back(outcome);
        }

        let mut out = Vec::new();
        let mut drained_bytes: usize = 0;

        while out.len() < budget.max_items {
            let Some(front) = self.buffered.front() else {
                break;
            };
            let item_bytes = match &front.result {
                Ok(img) => img.byte_len(),
                Err(_) => 0,
            };
            if !out.is_empty() && drained_bytes.saturating_add(item_bytes) > budget.max_bytes {
                break;
            }
            if let Some(item) = self.buffered.pop_front() {
                drained_bytes = drained_bytes.saturating_add(item_bytes);
                self.pending = self.pending.saturating_sub(1);
                out.push(item);
            }
        }
        out
    }

    /// Drains up to `budget` ready outcomes and inserts successful decodes into `cache`.
    pub fn poll_into_cache(
        &mut self,
        cache: &mut ImageCache,
        budget: PollBudget,
    ) -> Vec<CachePollOutcome> {
        let ready = self.poll_ready_with_budget(budget);
        let mut results = Vec::with_capacity(ready.len());
        for outcome in ready {
            let result = match outcome.result {
                Ok(img) => {
                    let arc = Arc::new(img);
                    match cache.insert_arc(&outcome.id, Arc::clone(&arc)) {
                        Ok(_) => Ok(arc),
                        Err(err) => Err(err),
                    }
                }
                Err(err) => Err(err),
            };
            results.push(CachePollOutcome {
                id: outcome.id,
                result,
            });
        }
        results
    }
}

impl Drop for DecodeQueue {
    fn drop(&mut self) {
        // Close the sender first so the worker loop terminates cleanly.
        self.tx.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use vn_bundle::PakBuilder;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> DecodedImage {
        DecodedImage {
            width,
            height,
            rgba: rgba.repeat((width * height) as usize),
        }
    }

    fn tiny_png(r: u8, g: u8, b: u8, a: u8) -> Vec<u8> {
        let mut img = image::RgbaImage::new(2, 2);
        for p in img.pixels_mut() {
            *p = image::Rgba([r, g, b, a]);
        }
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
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

    #[test]
    fn hostile_pixel_truncated_and_overflow_returns_none_without_panic() {
        // Truncated buffer: 10x10 needs 400 bytes, only 6 bytes supplied.
        let truncated = DecodedImage {
            width: 10,
            height: 10,
            rgba: vec![1, 2, 3, 4, 5, 6],
        };
        assert_eq!(truncated.pixel(0, 0), Some([1, 2, 3, 4]));
        assert_eq!(truncated.pixel(1, 0), None);
        assert_eq!(truncated.pixel(9, 9), None);
        assert_eq!(truncated.pixel(10, 0), None);

        // Overflowing coordinates with huge dimensions must never panic.
        let huge = DecodedImage {
            width: u32::MAX,
            height: u32::MAX,
            rgba: Vec::new(),
        };
        assert_eq!(huge.pixel(u32::MAX - 1, u32::MAX - 1), None);
    }

    #[test]
    fn hostile_path_traversal_rejected_for_unix_and_windows_forms() {
        let hostile = [
            "",
            "../secret.png",
            "a/../../secret.png",
            "/etc/passwd",
            "..\\secret.png",
            "a\\..\\..\\secret.png",
            "\\Windows\\System32\\cmd.exe",
            "\\\\server\\share\\img.png",
            "C:\\Windows\\win.ini",
            "c:relative_drive.png",
            "bad\0name.png",
        ];
        let mut cache = ImageCache::new(4096);
        for raw in hostile {
            let mut manifest = Manifest::new();
            assert!(
                matches!(
                    manifest.try_insert("evil", raw),
                    Err(MediaError::PathTraversal { .. })
                ),
                "try_insert should reject `{raw}`"
            );
            // Even if inserted via unchecked `insert`, `load` must reject before I/O.
            manifest.insert("evil", raw);
            let err = cache.load(&manifest, Path::new("."), "evil").unwrap_err();
            assert!(
                matches!(err, MediaError::PathTraversal { .. }),
                "load should reject `{raw}`, got {err:?}"
            );
        }
    }

    #[test]
    fn load_from_pak_works_for_bytes_and_file_archives() {
        let png_a = tiny_png(10, 20, 30, 255);
        let png_b = tiny_png(40, 50, 60, 128);
        let mut builder = PakBuilder::new();
        builder.add_bytes("bg_a", "assets/bg_a.png", png_a).unwrap();
        builder.add_bytes("sp_b", "assets/sp_b.png", png_b).unwrap();
        let pak_bytes = builder.build_bytes().unwrap();

        // In-memory bytes archive
        let mem_pak = PakArchive::from_bytes(pak_bytes.clone()).unwrap();
        let mut cache = ImageCache::new(4096);
        let img_a = cache.load_from_pak(&mem_pak, "bg_a").unwrap();
        assert_eq!(img_a.pixel(0, 0), Some([10, 20, 30, 255]));
        assert!(!img_a.has_alpha());
        let img_b = cache.load_from_pak(&mem_pak, "sp_b").unwrap();
        assert_eq!(img_b.pixel(1, 1), Some([40, 50, 60, 128]));
        assert!(img_b.has_alpha());
        assert!(matches!(
            cache.load_from_pak(&mem_pak, "missing"),
            Err(MediaError::UnknownAsset(_))
        ));

        // File-backed archive
        let tmp_dir = std::env::temp_dir().join(format!("vn_media_pak_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let pak_path = tmp_dir.join("test.vnpak");
        std::fs::write(&pak_path, &pak_bytes).unwrap();
        let file_pak = PakArchive::open(&pak_path).unwrap();
        let mut cache2 = ImageCache::new(4096);
        let img_a2 = cache2.load_from_pak(&file_pak, "bg_a").unwrap();
        assert_eq!(img_a2.pixel(0, 0), Some([10, 20, 30, 255]));
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn decode_queue_respects_poll_ready_budget_and_handles_errors() {
        let mut queue = DecodeQueue::new().unwrap();
        queue.enqueue_bytes("img1", tiny_png(1, 2, 3, 255)).unwrap();
        queue.enqueue_bytes("img2", tiny_png(4, 5, 6, 255)).unwrap();
        queue
            .enqueue_bytes("bad", b"not-an-image".to_vec())
            .unwrap();
        assert_eq!(queue.pending_count(), 3);

        // Zero budget returns nothing immediately.
        assert!(queue.poll_ready(0).is_empty());

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut collected = Vec::new();
        while collected.len() < 3 && Instant::now() < deadline {
            let batch = queue.poll_ready(1);
            assert!(batch.len() <= 1, "poll_ready(1) must respect item budget");
            collected.extend(batch);
            if collected.len() < 3 {
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(collected.len(), 3);
        assert_eq!(queue.pending_count(), 0);
        assert!(collected[0].result.is_ok());
        assert!(collected[1].result.is_ok());
        assert!(matches!(
            collected[2].result,
            Err(MediaError::Decode { .. })
        ));
    }

    #[test]
    fn decode_queue_byte_budget_pak_enqueue_and_manifest_traversal_reject() {
        let mut builder = PakBuilder::new();
        builder
            .add_bytes("p1", "assets/p1.png", tiny_png(11, 22, 33, 255))
            .unwrap();
        builder
            .add_bytes("p2", "assets/p2.png", tiny_png(44, 55, 66, 255))
            .unwrap();
        let pak = PakArchive::from_bytes(builder.build_bytes().unwrap()).unwrap();

        let mut queue = DecodeQueue::new().unwrap();
        let mut bad_manifest = Manifest::new();
        bad_manifest.insert("evil", "..\\evil.png");
        assert!(matches!(
            queue.enqueue_from_manifest(&bad_manifest, Path::new("."), "evil"),
            Err(MediaError::PathTraversal { .. })
        ));

        queue.enqueue_from_pak(&pak, "p1").unwrap();
        queue.enqueue_from_pak(&pak, "p2").unwrap();

        // Each 2x2 RGBA image is 16 bytes; byte budget = 20 allows at most 1 image per poll.
        let mut cache = ImageCache::new(1024);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut inserted = 0usize;
        while inserted < 2 && Instant::now() < deadline {
            let batch = queue.poll_into_cache(&mut cache, PollBudget::items_and_bytes(10, 20));
            assert!(
                batch.len() <= 1,
                "byte budget 20 must cap 16-byte images to 1 per poll"
            );
            for item in batch {
                assert!(item.result.is_ok());
                inserted += 1;
            }
            if inserted < 2 {
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(inserted, 2);
        assert_eq!(
            cache.get("p1").unwrap().pixel(0, 0),
            Some([11, 22, 33, 255])
        );
        assert_eq!(
            cache.get("p2").unwrap().pixel(1, 1),
            Some([44, 55, 66, 255])
        );
    }

    #[test]
    fn decode_image_rejects_oversized_dimensions_without_allocating() {
        // Minimal PNG signature + IHDR claiming 10000x10000 RGBA8 (exceeds MAX_IMAGE_WIDTH/HEIGHT).
        let mut png = Vec::new();
        png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        png.extend_from_slice(&13u32.to_be_bytes());
        let mut ihdr = Vec::with_capacity(17);
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&10_000u32.to_be_bytes());
        ihdr.extend_from_slice(&10_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&0u32.to_be_bytes());
        let err = decode_image("bomb.png", &png).expect_err("oversized PNG must be rejected");
        assert!(matches!(err, MediaError::Decode { .. }));
    }
}
