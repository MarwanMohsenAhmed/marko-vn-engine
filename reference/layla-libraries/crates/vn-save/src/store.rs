//! File persistence for save payloads (architecture v2 stage 2):
//! atomic write + `.bak` backup + checksum envelope.
//!
//! Before stage 2 each shell improvised this (Android Java wrote
//! settings/persistent with its own atomic+`.bak` logic, slots
//! plain). vn-save now owns the one implementation shells call
//! through the game layer; the payload itself stays the versioned
//! JSON from [`crate::save`] / [`crate::settings`].
//!
//! Envelope: `vn-save1 fnv1a64:<16 hex>\n<payload>`. Payloads
//! without the header (every save written before stage 2) pass
//! through unchanged on read, so old saves keep loading. A header
//! with a mismatching checksum is corruption: read falls back to
//! the `.bak` sibling, and only errors if that fails too.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const HEADER_PREFIX: &str = "vn-save1 fnv1a64:";

/// FNV-1a 64-bit: tiny, deterministic, no dependencies. This is a
/// corruption check (truncated writes, bit rot), not security.
pub fn checksum(payload: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in payload.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Wrap a payload in the checksum envelope.
pub fn wrap(payload: &str) -> String {
    format!("{HEADER_PREFIX}{:016x}\n{payload}", checksum(payload))
}

/// Unwrap an envelope, verifying the checksum. Plain payloads
/// (pre-stage-2 saves) return as-is. `Err` only for a header that
/// is present but malformed or mismatching.
pub fn unwrap(text: &str) -> Result<&str, String> {
    let Some(rest) = text.strip_prefix(HEADER_PREFIX) else {
        return Ok(text);
    };
    let (hex, payload) = rest
        .split_once('\n')
        .ok_or_else(|| "save envelope missing payload".to_string())?;
    let expected = u64::from_str_radix(hex, 16)
        .map_err(|_| "save envelope checksum malformed".to_string())?;
    if checksum(payload) != expected {
        return Err("save checksum mismatch (corrupt file)".to_string());
    }
    Ok(payload)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Atomically replace `path` with the enveloped payload: write a
/// `.tmp` sibling, fsync, copy the current file to `.bak`, then
/// rename over. A crash mid-write leaves either the old file or
/// the `.bak`, never a torn payload at `path`.
pub fn write_atomic(path: &Path, payload: &str) -> std::io::Result<()> {
    let tmp = sibling(path, ".tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(wrap(payload).as_bytes())?;
        file.sync_all()?;
    }
    if path.exists() {
        // Best-effort backup; a failed copy must not block saving.
        let _ = fs::copy(path, sibling(path, ".bak"));
    }
    fs::rename(&tmp, path)
}

/// Read and unwrap `path`; on any failure (missing, unreadable,
/// checksum mismatch) fall back to the `.bak` sibling. Errors only
/// when both fail, with both reasons.
pub fn read_with_backup(path: &Path) -> Result<String, String> {
    let primary = read_one(path);
    match primary {
        Ok(payload) => Ok(payload),
        Err(primary_err) => {
            let bak = sibling(path, ".bak");
            read_one(&bak).map_err(|bak_err| {
                format!("{}: {primary_err}; {}: {bak_err}", path.display(), bak.display())
            })
        }
    }
}

fn read_one(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    unwrap(&text).map(|payload| payload.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vn-save-test-{}-{name}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir.join("slot.json")
    }

    #[test]
    fn envelope_round_trips_and_plain_passes_through() {
        let payload = "{\"version\":1,\"pc\":4}";
        assert_eq!(unwrap(&wrap(payload)).unwrap(), payload);
        // Pre-stage-2 saves: no header, unchanged.
        assert_eq!(unwrap(payload).unwrap(), payload);
        // Arabic payload checksums over bytes.
        let ar = "{\"who\":\"ليلى\"}";
        assert_eq!(unwrap(&wrap(ar)).unwrap(), ar);
    }

    #[test]
    fn corrupt_envelope_is_rejected() {
        let mut wrapped = wrap("{\"version\":1}");
        wrapped.push('x');
        assert!(unwrap(&wrapped).is_err());
        assert!(unwrap("vn-save1 fnv1a64:zz\n{}").is_err());
        assert!(unwrap("vn-save1 fnv1a64:0123").is_err());
    }

    #[test]
    fn atomic_write_keeps_backup_and_read_falls_back() {
        let path = temp_path("atomic");
        write_atomic(&path, "{\"n\":1}").unwrap();
        assert_eq!(read_with_backup(&path).unwrap(), "{\"n\":1}");
        write_atomic(&path, "{\"n\":2}").unwrap();
        assert_eq!(read_with_backup(&path).unwrap(), "{\"n\":2}");
        // Corrupt the primary: backup (n=1) must serve.
        fs::write(&path, "vn-save1 fnv1a64:0000000000000000\n{\"n\":2}").unwrap();
        assert_eq!(read_with_backup(&path).unwrap(), "{\"n\":1}");
        // Both gone/corrupt: error names both.
        fs::remove_file(sibling(&path, ".bak")).unwrap();
        assert!(read_with_backup(&path).is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn old_plain_file_reads_and_gets_backed_up() {
        let path = temp_path("plain");
        fs::write(&path, "{\"version\":1}").unwrap();
        assert_eq!(read_with_backup(&path).unwrap(), "{\"version\":1}");
        write_atomic(&path, "{\"version\":1,\"pc\":9}").unwrap();
        // Backup holds the old plain payload, still readable.
        assert_eq!(read_one(&sibling(&path, ".bak")).unwrap(), "{\"version\":1}");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
