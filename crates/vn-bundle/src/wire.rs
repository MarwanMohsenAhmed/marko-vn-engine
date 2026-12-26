//! Deterministic little-endian binary reader and writer with bounds and cap enforcement.

use std::path::Path;

use vn_core::Id;

use crate::error::BundleError;

/// Deterministic little-endian byte writer.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub(crate) fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub(crate) fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub(crate) fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn write_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn write_len(
        &mut self,
        len: usize,
        context: &'static str,
    ) -> Result<(), BundleError> {
        let len_u32 = u32::try_from(len).map_err(|_| BundleError::InvalidData {
            context,
            message: format!("length {len} exceeds u32::MAX"),
        })?;
        self.write_u32(len_u32);
        Ok(())
    }

    pub(crate) fn write_str(&mut self, s: &str, context: &'static str) -> Result<(), BundleError> {
        self.write_len(s.len(), context)?;
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }

    pub(crate) fn write_id(&mut self, id: Id, context: &'static str) -> Result<(), BundleError> {
        if !id.is_valid() {
            return Err(BundleError::InvalidData {
                context,
                message: "encountered Id::INVALID (0)".to_string(),
            });
        }
        self.write_u32(id.raw());
        Ok(())
    }

    pub(crate) fn write_opt_id(
        &mut self,
        id: Option<Id>,
        context: &'static str,
    ) -> Result<(), BundleError> {
        match id {
            None => {
                self.write_u32(0);
                Ok(())
            }
            Some(v) => self.write_id(v, context),
        }
    }
}

/// Bounds-checked, panic-free little-endian byte reader.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub(crate) fn read_exact(
        &mut self,
        len: usize,
        context: &'static str,
    ) -> Result<&'a [u8], BundleError> {
        let rem = self.remaining();
        if len > rem {
            return Err(BundleError::Truncated {
                context,
                expected: len,
                actual: rem,
            });
        }
        let end = self.pos.checked_add(len).ok_or(BundleError::Truncated {
            context,
            expected: len,
            actual: rem,
        })?;
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub(crate) fn read_u8(&mut self, context: &'static str) -> Result<u8, BundleError> {
        let s = self.read_exact(1, context)?;
        Ok(s[0])
    }

    pub(crate) fn read_bool(&mut self, context: &'static str) -> Result<bool, BundleError> {
        match self.read_u8(context)? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(BundleError::InvalidData {
                context,
                message: format!("invalid boolean byte {other}"),
            }),
        }
    }

    pub(crate) fn read_u16(&mut self, context: &'static str) -> Result<u16, BundleError> {
        let s = self.read_exact(2, context)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    pub(crate) fn read_u32(&mut self, context: &'static str) -> Result<u32, BundleError> {
        let s = self.read_exact(4, context)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    pub(crate) fn read_i32(&mut self, context: &'static str) -> Result<i32, BundleError> {
        let s = self.read_exact(4, context)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    pub(crate) fn read_u64(&mut self, context: &'static str) -> Result<u64, BundleError> {
        let s = self.read_exact(8, context)?;
        Ok(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    pub(crate) fn read_i64(&mut self, context: &'static str) -> Result<i64, BundleError> {
        let s = self.read_exact(8, context)?;
        Ok(i64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    /// Reads a collection count, validating against both `max_count` and the
    /// remaining byte budget (`count * min_elem_bytes <= remaining`) before allocation.
    pub(crate) fn read_count(
        &mut self,
        max_count: usize,
        min_elem_bytes: usize,
        context: &'static str,
    ) -> Result<usize, BundleError> {
        let raw = self.read_u32(context)? as usize;
        if raw > max_count {
            return Err(BundleError::InvalidData {
                context,
                message: format!("count {raw} exceeds maximum allowed {max_count}"),
            });
        }
        let min_needed =
            raw.checked_mul(min_elem_bytes)
                .ok_or_else(|| BundleError::InvalidData {
                    context,
                    message: "element byte size overflow".to_string(),
                })?;
        let rem = self.remaining();
        if min_needed > rem {
            return Err(BundleError::Truncated {
                context,
                expected: min_needed,
                actual: rem,
            });
        }
        Ok(raw)
    }

    pub(crate) fn read_str(
        &mut self,
        max_len: usize,
        context: &'static str,
    ) -> Result<String, BundleError> {
        let len = self.read_count(max_len, 1, context)?;
        let bytes = self.read_exact(len, context)?;
        let s = std::str::from_utf8(bytes).map_err(|e| BundleError::InvalidData {
            context,
            message: format!("invalid UTF-8: {e}"),
        })?;
        Ok(s.to_string())
    }

    pub(crate) fn read_id(&mut self, context: &'static str) -> Result<Id, BundleError> {
        let raw = self.read_u32(context)?;
        Id::from_raw(raw).ok_or_else(|| BundleError::InvalidData {
            context,
            message: "decoded Id::INVALID (0)".to_string(),
        })
    }

    pub(crate) fn read_opt_id(&mut self, context: &'static str) -> Result<Option<Id>, BundleError> {
        let raw = self.read_u32(context)?;
        Ok(Id::from_raw(raw))
    }

    pub(crate) fn ensure_eof(&self, format: &'static str) -> Result<(), BundleError> {
        let rem = self.remaining();
        if rem > 0 {
            return Err(BundleError::TrailingBytes { format, count: rem });
        }
        Ok(())
    }
}

/// Atomically writes `bytes` to `path` via a sibling temporary file and rename.
static BUNDLE_TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), BundleError> {
    use std::io::Write as _;
    use std::sync::atomic::Ordering;

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.exists() {
        std::fs::create_dir_all(parent).map_err(|source| BundleError::Io {
            path: Some(parent.to_path_buf()),
            operation: "create_dir_all",
            source,
        })?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bundle");
    let pid = std::process::id();
    let seq = BUNDLE_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(source) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(BundleError::Io {
            path: Some(tmp_path),
            operation: "write_temp",
            source,
        });
    }
    if let Err(source) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(BundleError::Io {
            path: Some(path.to_path_buf()),
            operation: "rename_atomic",
            source,
        });
    }
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}
