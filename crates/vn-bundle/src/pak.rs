//! Indexed, versioned, checksummed, deterministic `.vnpak` asset archive format.
//!
//! # Binary Layout (Little-Endian)
//! - Header (40 bytes):
//!   - `0..8`: Magic `b"VNPAK\0\0\0"`
//!   - `8..12`: Format version `u32` (`1`)
//!   - `12..16`: Flags `u32` (`0`)
//!   - `16..20`: Entry count `u32`
//!   - `20..28`: Index offset `u64` (`40`)
//!   - `28..32`: Index byte length `u32`
//!   - `32..40`: Whole-archive FNV-1a 64-bit checksum over `header[0..32]` + index + data
//! - Index table (entries sorted strictly ascending by `id`):
//!   - `id: str` (`u32` len + UTF-8)
//!   - `rel_path: str` (`u32` len + UTF-8, validated relative path)
//!   - `data_offset: u64` (absolute offset from start of archive)
//!   - `data_len: u64`
//!   - `entry_checksum: u64` (FNV-1a 64-bit checksum of entry payload)
//! - Data section (contiguous entry payloads in exact index order).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::checksum::{fnv1a64, Fnv1a64};
use crate::error::BundleError;
use crate::wire::{write_atomic, Reader, Writer};

/// 8-byte magic header identifying `.vnpak` archives.
pub const PAK_MAGIC: [u8; 8] = *b"VNPAK\0\0\0";

/// Current `.vnpak` binary format version.
pub const PAK_FORMAT_VERSION: u32 = 1;

/// Fixed byte length of the `.vnpak` header.
pub const PAK_HEADER_LEN: usize = 40;

const MAX_PAK_ENTRIES: usize = 100_000;
const MAX_PAK_STR_LEN: usize = 4 * 1024;
const MAX_PAK_INDEX_BYTES: usize = 32 * 1024 * 1024;
const STREAM_BUF_LEN: usize = 64 * 1024;

/// Metadata for a single indexed entry inside a [`PakArchive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PakEntry {
    /// Stable logical asset identifier.
    pub id: String,
    /// Normalized forward-slash relative path inside the project/archive.
    pub rel_path: String,
    /// Absolute byte offset of the entry payload inside the `.vnpak` stream.
    pub data_offset: u64,
    /// Exact byte length of the entry payload.
    pub data_len: u64,
    /// Standard FNV-1a 64-bit checksum of the entry payload bytes.
    pub checksum: u64,
}

/// Summary returned when writing a `.vnpak` archive to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PakSummary {
    /// Number of indexed asset entries written.
    pub entry_count: usize,
    /// Total byte size of the written `.vnpak` archive.
    pub total_bytes: u64,
    /// Whole-archive FNV-1a 64-bit checksum.
    pub archive_checksum: u64,
}

/// Validates a relative path for `.vnpak` storage, rejecting traversal, absolute,
/// Windows drive/UNC, NUL, and backslash forms on all platforms.
pub fn validate_archive_path(path: &str) -> Result<String, BundleError> {
    if path.is_empty() {
        return Err(BundleError::InvalidPath {
            path: path.to_string(),
            reason: "path is empty",
        });
    }
    if path.bytes().any(|b| b == 0) {
        return Err(BundleError::InvalidPath {
            path: path.to_string(),
            reason: "path contains NUL byte",
        });
    }
    if path.contains('\\') {
        return Err(BundleError::InvalidPath {
            path: path.to_string(),
            reason: "backslash separator is not permitted in archive paths",
        });
    }
    if path.starts_with('/') {
        return Err(BundleError::InvalidPath {
            path: path.to_string(),
            reason: "absolute Unix path is not permitted",
        });
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(BundleError::InvalidPath {
            path: path.to_string(),
            reason: "Windows drive prefix is not permitted",
        });
    }
    let mut normalized = Vec::new();
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            return Err(BundleError::InvalidPath {
                path: path.to_string(),
                reason: "empty or dot segment is not permitted",
            });
        }
        if seg == ".." {
            return Err(BundleError::InvalidPath {
                path: path.to_string(),
                reason: "parent directory traversal (`..`) is not permitted",
            });
        }
        normalized.push(seg);
    }
    Ok(normalized.join("/"))
}

/// Deterministic builder for `.vnpak` indexed asset archives.
#[derive(Debug, Default)]
pub struct PakBuilder {
    entries: BTreeMap<String, (String, Vec<u8>)>,
}

impl PakBuilder {
    /// Creates an empty `.vnpak` builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an in-memory asset entry to the archive.
    pub fn add_bytes(
        &mut self,
        id: impl Into<String>,
        rel_path: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Result<&mut Self, BundleError> {
        let id = id.into();
        if id.is_empty() || id.len() > MAX_PAK_STR_LEN {
            return Err(BundleError::InvalidData {
                context: "vnpak.id",
                message: "entry id must be non-empty and within length cap".to_string(),
            });
        }
        if self.entries.contains_key(&id) {
            return Err(BundleError::DuplicateEntry { id });
        }
        let rel_path = validate_archive_path(&rel_path.into())?;
        if rel_path.len() > MAX_PAK_STR_LEN {
            return Err(BundleError::InvalidData {
                context: "vnpak.rel_path",
                message: "relative path exceeds length cap".to_string(),
            });
        }
        self.entries.insert(id, (rel_path, bytes));
        Ok(self)
    }

    /// Reads `disk_path` from disk and adds it as an archive entry.
    pub fn add_file(
        &mut self,
        id: impl Into<String>,
        rel_path: impl Into<String>,
        disk_path: &Path,
    ) -> Result<&mut Self, BundleError> {
        let bytes = std::fs::read(disk_path).map_err(|source| BundleError::Io {
            path: Some(disk_path.to_path_buf()),
            operation: "read_asset",
            source,
        })?;
        self.add_bytes(id, rel_path, bytes)
    }

    /// Returns the number of entries staged in this builder.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries have been staged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Encodes all staged entries into a deterministic `.vnpak` byte vector.
    pub fn build_bytes(&self) -> Result<Vec<u8>, BundleError> {
        if self.entries.len() > MAX_PAK_ENTRIES {
            return Err(BundleError::InvalidData {
                context: "vnpak.entry_count",
                message: format!(
                    "entry count {} exceeds cap {MAX_PAK_ENTRIES}",
                    self.entries.len()
                ),
            });
        }

        // First pass: measure exact serialized index byte length so absolute data offsets are exact.
        let mut index_len_usize: usize = 0;
        for (id, (rel_path, _)) in &self.entries {
            // u32 len + id + u32 len + rel_path + u64 offset + u64 len + u64 checksum
            let rec_len = 4usize
                .checked_add(id.len())
                .and_then(|v| v.checked_add(4))
                .and_then(|v| v.checked_add(rel_path.len()))
                .and_then(|v| v.checked_add(24))
                .ok_or_else(|| BundleError::InvalidData {
                    context: "vnpak.index",
                    message: "index size overflow".to_string(),
                })?;
            index_len_usize =
                index_len_usize
                    .checked_add(rec_len)
                    .ok_or_else(|| BundleError::InvalidData {
                        context: "vnpak.index",
                        message: "index size overflow".to_string(),
                    })?;
        }
        let index_len_u32 =
            u32::try_from(index_len_usize).map_err(|_| BundleError::InvalidData {
                context: "vnpak.index_len",
                message: "index exceeds u32::MAX bytes".to_string(),
            })?;
        let index_offset: u64 = PAK_HEADER_LEN as u64;
        let data_start: u64 = index_offset
            .checked_add(u64::from(index_len_u32))
            .ok_or_else(|| BundleError::InvalidData {
                context: "vnpak.data_start",
                message: "data offset overflow".to_string(),
            })?;

        // Second pass: serialize index in deterministic ascending `id` order.
        let mut index_writer = Writer::new();
        let mut cursor = data_start;
        for (id, (rel_path, data)) in &self.entries {
            let data_len = data.len() as u64;
            let entry_checksum = fnv1a64(data);
            index_writer.write_str(id, "vnpak.id")?;
            index_writer.write_str(rel_path, "vnpak.rel_path")?;
            index_writer.write_u64(cursor);
            index_writer.write_u64(data_len);
            index_writer.write_u64(entry_checksum);
            cursor = cursor
                .checked_add(data_len)
                .ok_or_else(|| BundleError::InvalidData {
                    context: "vnpak.data_offset",
                    message: "archive size overflow".to_string(),
                })?;
        }
        let index_bytes = index_writer.into_bytes();

        let entry_count =
            u32::try_from(self.entries.len()).map_err(|_| BundleError::InvalidData {
                context: "vnpak.entry_count",
                message: "entry count exceeds u32::MAX".to_string(),
            })?;

        // Build header prefix (bytes 0..32) and compute whole-archive checksum.
        let mut header_prefix = [0u8; 32];
        header_prefix[0..8].copy_from_slice(&PAK_MAGIC);
        header_prefix[8..12].copy_from_slice(&PAK_FORMAT_VERSION.to_le_bytes());
        header_prefix[12..16].copy_from_slice(&0u32.to_le_bytes());
        header_prefix[16..20].copy_from_slice(&entry_count.to_le_bytes());
        header_prefix[20..28].copy_from_slice(&index_offset.to_le_bytes());
        header_prefix[28..32].copy_from_slice(&index_len_u32.to_le_bytes());

        let mut hasher = Fnv1a64::new();
        hasher.update(&header_prefix);
        hasher.update(&index_bytes);
        for (_, data) in self.entries.values() {
            hasher.update(data);
        }
        let archive_checksum = hasher.finish();

        let total_usize = usize::try_from(cursor).map_err(|_| BundleError::InvalidData {
            context: "vnpak.total_size",
            message: "archive exceeds platform addressable memory".to_string(),
        })?;
        let mut out = Vec::with_capacity(total_usize);
        out.extend_from_slice(&header_prefix);
        out.extend_from_slice(&archive_checksum.to_le_bytes());
        out.extend_from_slice(&index_bytes);
        for (_, data) in self.entries.values() {
            out.extend_from_slice(data);
        }
        Ok(out)
    }

    /// Builds and atomically writes the `.vnpak` archive to `path`.
    pub fn write_file(&self, path: &Path) -> Result<PakSummary, BundleError> {
        let bytes = self.build_bytes()?;
        write_atomic(path, &bytes)?;
        let checksum_slice = &bytes[32..40];
        let archive_checksum = u64::from_le_bytes([
            checksum_slice[0],
            checksum_slice[1],
            checksum_slice[2],
            checksum_slice[3],
            checksum_slice[4],
            checksum_slice[5],
            checksum_slice[6],
            checksum_slice[7],
        ]);
        Ok(PakSummary {
            entry_count: self.entries.len(),
            total_bytes: bytes.len() as u64,
            archive_checksum,
        })
    }
}

#[derive(Debug, Clone)]
enum PakBacking {
    Bytes(Arc<[u8]>),
    File(PathBuf),
}

/// Verified, indexed `.vnpak` asset archive supporting both in-memory bytes and file-backed reads.
#[derive(Debug, Clone)]
pub struct PakArchive {
    format_version: u32,
    archive_checksum: u64,
    entries: BTreeMap<String, PakEntry>,
    backing: PakBacking,
}

struct ParsedPakHeader {
    version: u32,
    entry_count: usize,
    index_offset: u64,
    index_len: usize,
    archive_checksum: u64,
}

fn parse_pak_header(header: &[u8]) -> Result<ParsedPakHeader, BundleError> {
    if header.len() < PAK_HEADER_LEN {
        return Err(BundleError::Truncated {
            context: "vnpak.header",
            expected: PAK_HEADER_LEN,
            actual: header.len(),
        });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&header[0..8]);
    if magic != PAK_MAGIC {
        return Err(BundleError::InvalidMagic {
            format: "vnpak",
            expected: PAK_MAGIC,
            found: magic,
        });
    }
    let version = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
    if version == 0 || version > PAK_FORMAT_VERSION {
        return Err(BundleError::UnsupportedVersion {
            format: "vnpak",
            found: version,
            max_supported: PAK_FORMAT_VERSION,
        });
    }
    let flags = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
    if flags != 0 {
        return Err(BundleError::InvalidData {
            context: "vnpak.flags",
            message: format!("unsupported non-zero flags 0x{flags:08x}"),
        });
    }
    let entry_count = u32::from_le_bytes([header[16], header[17], header[18], header[19]]) as usize;
    if entry_count > MAX_PAK_ENTRIES {
        return Err(BundleError::InvalidData {
            context: "vnpak.entry_count",
            message: format!("entry count {entry_count} exceeds cap {MAX_PAK_ENTRIES}"),
        });
    }
    let index_offset = u64::from_le_bytes([
        header[20], header[21], header[22], header[23], header[24], header[25], header[26],
        header[27],
    ]);
    if index_offset != PAK_HEADER_LEN as u64 {
        return Err(BundleError::InvalidData {
            context: "vnpak.index_offset",
            message: format!("expected index offset {PAK_HEADER_LEN}, found {index_offset}"),
        });
    }
    let index_len = u32::from_le_bytes([header[28], header[29], header[30], header[31]]) as usize;
    if index_len > MAX_PAK_INDEX_BYTES {
        return Err(BundleError::InvalidData {
            context: "vnpak.index_len",
            message: format!("index byte length {index_len} exceeds cap {MAX_PAK_INDEX_BYTES}"),
        });
    }
    let archive_checksum = u64::from_le_bytes([
        header[32], header[33], header[34], header[35], header[36], header[37], header[38],
        header[39],
    ]);
    Ok(ParsedPakHeader {
        version,
        entry_count,
        index_offset,
        index_len,
        archive_checksum,
    })
}

fn parse_pak_index(
    index_bytes: &[u8],
    entry_count: usize,
    data_start: u64,
    total_len: u64,
) -> Result<BTreeMap<String, PakEntry>, BundleError> {
    let mut reader = Reader::new(index_bytes);
    let mut entries = BTreeMap::new();
    let mut prev_id: Option<String> = None;
    let mut expected_offset = data_start;

    for _ in 0..entry_count {
        let id = reader.read_str(MAX_PAK_STR_LEN, "vnpak.entry.id")?;
        if id.is_empty() {
            return Err(BundleError::InvalidData {
                context: "vnpak.entry.id",
                message: "empty entry id".to_string(),
            });
        }
        if let Some(ref prev) = prev_id {
            if id <= *prev {
                return Err(BundleError::InvalidData {
                    context: "vnpak.entry.order",
                    message: format!("entries not strictly sorted by id (`{id}` after `{prev}`)"),
                });
            }
        }
        let rel_path_raw = reader.read_str(MAX_PAK_STR_LEN, "vnpak.entry.rel_path")?;
        let rel_path = validate_archive_path(&rel_path_raw)?;
        let data_offset = reader.read_u64("vnpak.entry.data_offset")?;
        let data_len = reader.read_u64("vnpak.entry.data_len")?;
        let checksum = reader.read_u64("vnpak.entry.checksum")?;

        if data_offset != expected_offset {
            return Err(BundleError::InvalidData {
                context: "vnpak.entry.data_offset",
                message: format!(
                    "entry `{id}` offset {data_offset} does not match expected contiguous offset {expected_offset}"
                ),
            });
        }
        let end_offset =
            data_offset
                .checked_add(data_len)
                .ok_or_else(|| BundleError::InvalidData {
                    context: "vnpak.entry.data_len",
                    message: format!("entry `{id}` end offset overflow"),
                })?;
        if end_offset > total_len {
            return Err(BundleError::Truncated {
                context: "vnpak.data",
                expected: usize::try_from(end_offset).unwrap_or(usize::MAX),
                actual: usize::try_from(total_len).unwrap_or(usize::MAX),
            });
        }

        prev_id = Some(id.clone());
        expected_offset = end_offset;
        entries.insert(
            id.clone(),
            PakEntry {
                id,
                rel_path,
                data_offset,
                data_len,
                checksum,
            },
        );
    }
    reader.ensure_eof("vnpak")?;

    if expected_offset < total_len {
        let trailing = usize::try_from(total_len - expected_offset).unwrap_or(usize::MAX);
        return Err(BundleError::TrailingBytes {
            format: "vnpak",
            count: trailing,
        });
    }

    Ok(entries)
}

impl PakArchive {
    /// Opens and verifies a `.vnpak` archive from an in-memory byte buffer.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Result<Self, BundleError> {
        let vec = bytes.into();
        let total_len = vec.len() as u64;
        let header = parse_pak_header(&vec)?;

        let index_end = PAK_HEADER_LEN
            .checked_add(header.index_len)
            .ok_or_else(|| BundleError::InvalidData {
                context: "vnpak.index_len",
                message: "index end offset overflow".to_string(),
            })?;
        if index_end > vec.len() {
            return Err(BundleError::Truncated {
                context: "vnpak.index",
                expected: index_end,
                actual: vec.len(),
            });
        }

        // Verify whole-archive checksum before trusting index or data.
        let mut hasher = Fnv1a64::new();
        hasher.update(&vec[0..32]);
        hasher.update(&vec[PAK_HEADER_LEN..]);
        let computed = hasher.finish();
        if computed != header.archive_checksum {
            return Err(BundleError::ChecksumMismatch {
                context: "vnpak".to_string(),
                expected: header.archive_checksum,
                actual: computed,
            });
        }

        let data_start = header
            .index_offset
            .checked_add(header.index_len as u64)
            .ok_or_else(|| BundleError::InvalidData {
                context: "vnpak.data_start",
                message: "data start overflow".to_string(),
            })?;
        let entries = parse_pak_index(
            &vec[PAK_HEADER_LEN..index_end],
            header.entry_count,
            data_start,
            total_len,
        )?;

        Ok(Self {
            format_version: header.version,
            archive_checksum: header.archive_checksum,
            entries,
            backing: PakBacking::Bytes(Arc::from(vec)),
        })
    }

    /// Opens and verifies a `.vnpak` archive from a file on disk without loading
    /// the entire data section into RAM.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, BundleError> {
        let path_buf = path.as_ref().to_path_buf();
        let mut file = File::open(&path_buf).map_err(|source| BundleError::Io {
            path: Some(path_buf.clone()),
            operation: "open_pak",
            source,
        })?;
        let total_len = file
            .metadata()
            .map_err(|source| BundleError::Io {
                path: Some(path_buf.clone()),
                operation: "metadata_pak",
                source,
            })?
            .len();

        let mut header_buf = [0u8; PAK_HEADER_LEN];
        if total_len < PAK_HEADER_LEN as u64 {
            return Err(BundleError::Truncated {
                context: "vnpak.header",
                expected: PAK_HEADER_LEN,
                actual: total_len as usize,
            });
        }
        file.read_exact(&mut header_buf)
            .map_err(|source| BundleError::Io {
                path: Some(path_buf.clone()),
                operation: "read_pak_header",
                source,
            })?;
        let header = parse_pak_header(&header_buf)?;

        let data_start = header
            .index_offset
            .checked_add(header.index_len as u64)
            .ok_or_else(|| BundleError::InvalidData {
                context: "vnpak.data_start",
                message: "data start overflow".to_string(),
            })?;
        if data_start > total_len {
            return Err(BundleError::Truncated {
                context: "vnpak.index",
                expected: usize::try_from(data_start).unwrap_or(usize::MAX),
                actual: usize::try_from(total_len).unwrap_or(usize::MAX),
            });
        }

        let mut index_bytes = vec![0u8; header.index_len];
        file.read_exact(&mut index_bytes)
            .map_err(|source| BundleError::Io {
                path: Some(path_buf.clone()),
                operation: "read_pak_index",
                source,
            })?;

        // Stream-verify whole-archive checksum over header[0..32] + index + remaining data.
        let mut hasher = Fnv1a64::new();
        hasher.update(&header_buf[0..32]);
        hasher.update(&index_bytes);
        let mut chunk = [0u8; STREAM_BUF_LEN];
        let mut remaining_data = total_len - data_start;
        while remaining_data > 0 {
            let to_read = usize::try_from(remaining_data.min(STREAM_BUF_LEN as u64))
                .unwrap_or(STREAM_BUF_LEN);
            file.read_exact(&mut chunk[..to_read])
                .map_err(|source| BundleError::Io {
                    path: Some(path_buf.clone()),
                    operation: "verify_pak_checksum",
                    source,
                })?;
            hasher.update(&chunk[..to_read]);
            remaining_data -= to_read as u64;
        }
        let computed = hasher.finish();
        if computed != header.archive_checksum {
            return Err(BundleError::ChecksumMismatch {
                context: "vnpak".to_string(),
                expected: header.archive_checksum,
                actual: computed,
            });
        }

        let entries = parse_pak_index(&index_bytes, header.entry_count, data_start, total_len)?;

        Ok(Self {
            format_version: header.version,
            archive_checksum: header.archive_checksum,
            entries,
            backing: PakBacking::File(path_buf),
        })
    }

    /// Returns the `.vnpak` format version.
    #[must_use]
    pub const fn format_version(&self) -> u32 {
        self.format_version
    }

    /// Returns the verified whole-archive FNV-1a 64-bit checksum.
    #[must_use]
    pub const fn archive_checksum(&self) -> u64 {
        self.archive_checksum
    }

    /// Returns the number of indexed entries in this archive.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the archive contains no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` if `id` is indexed in this archive.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }

    /// Looks up indexed metadata for `id`.
    #[must_use]
    pub fn entry(&self, id: &str) -> Option<&PakEntry> {
        self.entries.get(id)
    }

    /// Iterates over all entries in deterministic ascending `id` order.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &PakEntry> {
        self.entries.values()
    }

    /// Iterates over all entry IDs in deterministic ascending order.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Reads and verifies the payload bytes for `id` using its per-entry checksum.
    pub fn read_entry(&self, id: &str) -> Result<Vec<u8>, BundleError> {
        let meta = self
            .entries
            .get(id)
            .ok_or_else(|| BundleError::EntryNotFound { id: id.to_string() })?;

        let bytes = match &self.backing {
            PakBacking::Bytes(buf) => {
                let start =
                    usize::try_from(meta.data_offset).map_err(|_| BundleError::InvalidData {
                        context: "vnpak.read_entry",
                        message: "entry offset out of range".to_string(),
                    })?;
                let len = usize::try_from(meta.data_len).map_err(|_| BundleError::InvalidData {
                    context: "vnpak.read_entry",
                    message: "entry length out of range".to_string(),
                })?;
                let end = start
                    .checked_add(len)
                    .ok_or_else(|| BundleError::Truncated {
                        context: "vnpak.read_entry",
                        expected: len,
                        actual: buf.len().saturating_sub(start),
                    })?;
                let slice = buf.get(start..end).ok_or_else(|| BundleError::Truncated {
                    context: "vnpak.read_entry",
                    expected: end,
                    actual: buf.len(),
                })?;
                slice.to_vec()
            }
            PakBacking::File(path) => {
                let mut file = File::open(path).map_err(|source| BundleError::Io {
                    path: Some(path.clone()),
                    operation: "open_pak_entry",
                    source,
                })?;
                file.seek(SeekFrom::Start(meta.data_offset))
                    .map_err(|source| BundleError::Io {
                        path: Some(path.clone()),
                        operation: "seek_pak_entry",
                        source,
                    })?;
                let len = usize::try_from(meta.data_len).map_err(|_| BundleError::InvalidData {
                    context: "vnpak.read_entry",
                    message: "entry length exceeds platform memory".to_string(),
                })?;
                let mut data = vec![0u8; len];
                file.read_exact(&mut data)
                    .map_err(|source| BundleError::Io {
                        path: Some(path.clone()),
                        operation: "read_pak_entry",
                        source,
                    })?;
                data
            }
        };

        let computed = fnv1a64(&bytes);
        if computed != meta.checksum {
            return Err(BundleError::ChecksumMismatch {
                context: format!("vnpak.entry:{id}"),
                expected: meta.checksum,
                actual: computed,
            });
        }
        Ok(bytes)
    }
}
