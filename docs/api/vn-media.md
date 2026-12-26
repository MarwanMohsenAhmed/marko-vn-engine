# `vn-media` API Summary

- **Version:** `0.1.0`
- **Purpose:** Media assets for the Marko VN engine: image decoding to plain RGBA, asset manifest, byte-budget LRU cache for weak devices, .vnpak loading, and single-thread background decode queue.
- **Workspace dependencies:** `vn-bundle`
- **External dependencies:** `image`

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-media/src/lib.rs` | `vn-media` — decoded image assets with a byte-budget LRU cache, path-traversal protection, `.vnpak` archive loading, and a single-thread `mpsc` decode queue. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `DecodedImage` | `lib` | A decoded RGBA8 image, row-major, `width * height * 4` bytes. |
| `enum` | `MediaError` | `lib` | Media loading errors. |
| `struct` | `Manifest` | `lib` | Asset id -> file path manifest. Ids are stable game-facing names (`bg_cafe_floor_night`), paths are pack-relative. |
| `struct` | `ImageCache` | `lib` | LRU cache of decoded images bounded by total decoded bytes. Eviction is least-recently-used; `get` and `insert` refresh order. |
| `struct` | `CachePollOutcome` | `lib` | Outcome of draining a decoded image into an [`ImageCache`] via [`DecodeQueue::poll_into_cache`]. |
| `struct` | `DecodeOutcome` | `lib` | Completed decode job returned by [`DecodeQueue::poll_ready`]. |
| `struct` | `PollBudget` | `lib` | Per-frame drain budget for [`DecodeQueue::poll_ready_with_budget`]. |
| `struct` | `DecodeQueue` | `lib` | Single-worker-thread `std::sync::mpsc` asynchronous image decoder with bounded non-blocking [`DecodeQueue::poll_ready`] draining. |

## Public Free Functions

- `pub fn validate_relative_path(relative: &Path) -> Result<(), MediaError>` (`lib`) — Validates that `relative` is a safe, root-contained relative asset path.
- `pub fn decode_image(label: &str, bytes: &[u8]) -> Result<DecodedImage, MediaError>` (`lib`) — Decode PNG/JPEG/WebP bytes to RGBA8.

## Type Methods

### `DecodeQueue`

- `pub fn new() -> Result<Self, MediaError>` — Spawns a single background decode thread connected via `std::sync::mpsc` channels.
- `pub fn pending_count(&self) -> usize` — Number of enqueued jobs that have not yet been returned by `poll_ready*`.
- `pub fn enqueue_bytes( &mut self, id: impl Into<String>, bytes: Vec<u8>, ) -> Result<(), MediaError>` — Enqueues raw encoded image bytes for decoding on the single worker thread.
- `pub fn enqueue_from_manifest( &mut self, manifest: &Manifest, root: &Path, id: &str, ) -> Result<(), MediaError>` — Validates `id`'s manifest path against path traversal and enqueues file decoding on the single worker thread.
- `pub fn enqueue_from_pak(&mut self, pak: &PakArchive, id: &str) -> Result<(), MediaError>` — Reads and verifies `id` from `pak` and enqueues its bytes for background decoding.
- `pub fn poll_ready(&mut self, max_items: usize) -> Vec<DecodeOutcome>` — Non-blocking drain of up to `max_items` ready decode outcomes.
- `pub fn poll_ready_with_budget(&mut self, budget: PollBudget) -> Vec<DecodeOutcome>` — Non-blocking drain bounded by both item count and decoded RGBA byte budget.
- `pub fn poll_into_cache( &mut self, cache: &mut ImageCache, budget: PollBudget, ) -> Vec<CachePollOutcome>` — Drains up to `budget` ready outcomes and inserts successful decodes into `cache`.

### `DecodedImage`

- `pub fn byte_len(&self) -> usize` — Decoded byte size charged against the cache budget.
- `pub fn pixel(&self, x: u32, y: u32) -> Option<[u8` — Pixel at `(x, y)` as `[r, g, b, a]`; returns `None` outside bounds, on arithmetic overflow, or when `rgba` is truncated relative to `width * height * 4`.
- `pub fn has_alpha(&self) -> bool` — Whether any pixel is not fully opaque.

### `ImageCache`

- `pub fn new(budget_bytes: usize) -> Self` — Cache holding at most `budget_bytes` of decoded RGBA. A weak-device VN scene (1 background 1280x720 + 2 sprites 640x960) is about 8.6 MB; 32 MB is a sane default budget.
- `pub fn budget(&self) -> usize` — Configured budget in bytes.
- `pub fn used_bytes(&self) -> usize` — Currently charged decoded bytes.
- `pub fn len(&self) -> usize` — Number of cached images.
- `pub fn is_empty(&self) -> bool` — Whether the cache is empty.
- `pub fn get(&mut self, id: &str) -> Option<Arc<DecodedImage>>` — Cached image by id; refreshes LRU order.
- `pub fn insert(&mut self, id: &str, image: DecodedImage) -> Result<Vec<String>, MediaError>` — Insert a decoded image, evicting LRU entries until it fits. Returns the evicted ids in eviction order.
- `pub fn load( &mut self, manifest: &Manifest, root: &Path, id: &str, ) -> Result<Arc<DecodedImage>, MediaError>` — Load through the manifest: cache hit returns immediately, miss validates `relative` against path traversal, reads `root/path`, decodes, inserts, and returns.
- `pub fn load_bytes(&mut self, id: &str, bytes: &[u8]) -> Result<Arc<DecodedImage>, MediaError>` — Load embedded bytes (desktop shell `include_bytes!` path).
- `pub fn load_from_pak( &mut self, pak: &PakArchive, id: &str, ) -> Result<Arc<DecodedImage>, MediaError>` — Load an asset from an indexed `.vnpak` archive (file-backed or in-memory bytes).
- `pub fn clear(&mut self)` — Drop everything (scene change / low-memory warning).

### `Manifest`

- `pub fn new() -> Self` — Empty manifest.
- `pub fn insert(&mut self, id: impl Into<String>, path: impl Into<PathBuf>)` — Register `id` at `path`.
- `pub fn try_insert( &mut self, id: impl Into<String>, path: impl Into<PathBuf>, ) -> Result<(), MediaError>` — Validate `path` against traversal and register `id` at `path`.
- `pub fn path(&self, id: &str) -> Option<&Path>` — Path for `id`, if registered.
- `pub fn ids(&self) -> impl Iterator<Item = &str>` — All ids, sorted.
- `pub fn len(&self) -> usize` — Number of registered assets.
- `pub fn is_empty(&self) -> bool` — Whether the manifest is empty.

### `PollBudget`

- `pub const fn items(max_items: usize) -> Self` — Creates a budget capped by item count only.
- `pub const fn items_and_bytes(max_items: usize, max_bytes: usize) -> Self` — Creates a budget capped by both item count and decoded RGBA bytes.
