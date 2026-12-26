//! Save file envelope framing, header parsing, and FNV-1a 64-bit verification.
//!
//! Format:
//! ```text
//! marko-vn-save v<version> <kind> gen=<u64> fnv1a64=<16 hex digits>\n<JSON payload>
//! ```
//!
//! The checksum is computed over the exact payload bytes following the first `\n`.

use crate::checksum::fnv1a64;
use crate::error::{Result, SaveError};

/// Magic prefix identifying a Marko VN Engine save file.
pub const ENVELOPE_MAGIC: &str = "marko-vn-save";

/// Current canonical save format version.
pub const CURRENT_FORMAT_VERSION: u32 = 2;

/// Maximum permitted save file size in bytes (16 MiB).
pub const MAX_SAVE_BYTES: usize = 16 * 1024 * 1024;

/// Discriminates between a per-playthrough run save and a cross-run profile save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SaveKind {
    /// Per-playthrough run state (`GameState` + `StorySnapshot`).
    Run,
    /// Cross-run persistent player profile (`PersistentProfile`).
    Profile,
}

impl SaveKind {
    /// Returns the canonical wire string for this save kind (`"run"` or `"profile"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Profile => "profile",
        }
    }

    /// Parses a wire save kind string.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "run" => Ok(Self::Run),
            "profile" => Ok(Self::Profile),
            other => Err(SaveError::UnsupportedKind {
                found: other.to_string(),
            }),
        }
    }
}

/// Parsed fields of a save file's header line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvelopeHeader {
    /// Format version number (`v<version>`).
    pub version: u32,
    /// Save kind (`run` or `profile`).
    pub kind: SaveKind,
    /// Monotonic generation counter (`gen=<u64>`).
    pub generation: u64,
    /// Standard FNV-1a 64-bit checksum of the exact payload bytes after `\n`.
    pub fnv1a64: u64,
}

/// Formats a complete save envelope (`header + "\n" + payload`) as UTF-8 bytes.
#[must_use]
pub fn format_envelope(version: u32, kind: SaveKind, generation: u64, payload: &str) -> Vec<u8> {
    let checksum = fnv1a64(payload.as_bytes());
    let header = format!(
        "{ENVELOPE_MAGIC} v{version} {} gen={generation} fnv1a64={checksum:016x}\n",
        kind.as_str()
    );
    let mut out = Vec::with_capacity(header.len() + payload.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(payload.as_bytes());
    out
}

/// Parses only the envelope header line (`version`, `kind`, `generation`, and `fnv1a64`
/// when present) without decoding or checksumming the payload.
///
/// Used by [`crate::SaveStore`] to classify on-disk files (such as future format versions
/// or corrupt payloads with a readable header) before rotation or overwrite.
pub fn parse_envelope_header(bytes: &[u8]) -> Result<EnvelopeHeader> {
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::InputTooLarge {
            size: bytes.len(),
            limit: MAX_SAVE_BYTES,
        });
    }

    let Some(newline_idx) = bytes.iter().position(|&b| b == b'\n') else {
        return Err(SaveError::InvalidHeader {
            reason: "missing header newline",
        });
    };

    let header_line = std::str::from_utf8(&bytes[..newline_idx])
        .map_err(|source| SaveError::InvalidUtf8 { source })?;

    if header_line.ends_with('\r') {
        return Err(SaveError::InvalidHeader {
            reason: "header line must use LF (\n), not CRLF",
        });
    }

    let parts: Vec<&str> = header_line.split(' ').collect();
    if parts.len() < 4 {
        return Err(SaveError::InvalidHeader {
            reason: "header must contain at least 4 space-separated fields",
        });
    }

    if parts[0] != ENVELOPE_MAGIC {
        return Err(SaveError::InvalidHeader {
            reason: "invalid magic prefix",
        });
    }

    let version_str = parts[1].strip_prefix('v').ok_or(SaveError::InvalidHeader {
        reason: "version field must start with 'v'",
    })?;
    let version = parse_strict_u32(version_str).ok_or(SaveError::InvalidHeader {
        reason: "invalid version number",
    })?;

    let kind = SaveKind::parse(parts[2])?;

    let gen_str = parts[3]
        .strip_prefix("gen=")
        .ok_or(SaveError::InvalidHeader {
            reason: "generation field must start with 'gen='",
        })?;
    let generation = parse_strict_u64(gen_str).ok_or(SaveError::InvalidHeader {
        reason: "invalid generation number",
    })?;

    let fnv1a64 = if version <= CURRENT_FORMAT_VERSION {
        if parts.len() != 5 {
            return Err(SaveError::InvalidHeader {
                reason: "header must contain exactly 5 space-separated fields",
            });
        }
        let hex_str = parts[4]
            .strip_prefix("fnv1a64=")
            .ok_or(SaveError::InvalidHeader {
                reason: "checksum field must start with 'fnv1a64='",
            })?;
        if hex_str.len() != 16 || !hex_str.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(SaveError::InvalidHeader {
                reason: "fnv1a64 checksum must be exactly 16 ASCII hex digits",
            });
        }
        u64::from_str_radix(hex_str, 16).map_err(|_| SaveError::InvalidHeader {
            reason: "invalid fnv1a64 hex value",
        })?
    } else {
        // Future format versions may evolve the trailing checksum field.
        parts
            .get(4)
            .and_then(|field| field.strip_prefix("fnv1a64="))
            .filter(|hex| hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u64::from_str_radix(hex, 16).ok())
            .unwrap_or(0)
    };

    Ok(EnvelopeHeader {
        version,
        kind,
        generation,
        fnv1a64,
    })
}

/// Validates size, UTF-8 encoding, envelope header syntax, and FNV-1a 64-bit checksum,
/// returning the parsed [`EnvelopeHeader`] and the exact payload UTF-8 slice.
pub fn parse_envelope(bytes: &[u8]) -> Result<(EnvelopeHeader, &str)> {
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::InputTooLarge {
            size: bytes.len(),
            limit: MAX_SAVE_BYTES,
        });
    }

    let text = std::str::from_utf8(bytes).map_err(|source| SaveError::InvalidUtf8 { source })?;

    let Some(newline_idx) = text.find('\n') else {
        return Err(SaveError::InvalidHeader {
            reason: "missing header newline",
        });
    };

    let header_line = &text[..newline_idx];
    let payload = &text[newline_idx + 1..];

    if header_line.ends_with('\r') {
        return Err(SaveError::InvalidHeader {
            reason: "header line must use LF (\\n), not CRLF",
        });
    }

    let parts: Vec<&str> = header_line.split(' ').collect();
    if parts.len() != 5 {
        return Err(SaveError::InvalidHeader {
            reason: "header must contain exactly 5 space-separated fields",
        });
    }

    if parts[0] != ENVELOPE_MAGIC {
        return Err(SaveError::InvalidHeader {
            reason: "invalid magic prefix",
        });
    }

    let version_str = parts[1].strip_prefix('v').ok_or(SaveError::InvalidHeader {
        reason: "version field must start with 'v'",
    })?;
    let version = parse_strict_u32(version_str).ok_or(SaveError::InvalidHeader {
        reason: "invalid version number",
    })?;

    let kind = SaveKind::parse(parts[2])?;

    let gen_str = parts[3]
        .strip_prefix("gen=")
        .ok_or(SaveError::InvalidHeader {
            reason: "generation field must start with 'gen='",
        })?;
    let generation = parse_strict_u64(gen_str).ok_or(SaveError::InvalidHeader {
        reason: "invalid generation number",
    })?;

    let hex_str = parts[4]
        .strip_prefix("fnv1a64=")
        .ok_or(SaveError::InvalidHeader {
            reason: "checksum field must start with 'fnv1a64='",
        })?;
    if hex_str.len() != 16 || !hex_str.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SaveError::InvalidHeader {
            reason: "fnv1a64 checksum must be exactly 16 ASCII hex digits",
        });
    }
    let expected_checksum =
        u64::from_str_radix(hex_str, 16).map_err(|_| SaveError::InvalidHeader {
            reason: "invalid fnv1a64 hex value",
        })?;

    let actual_checksum = fnv1a64(payload.as_bytes());
    if actual_checksum != expected_checksum {
        return Err(SaveError::ChecksumMismatch {
            expected: expected_checksum,
            actual: actual_checksum,
        });
    }

    Ok((
        EnvelopeHeader {
            version,
            kind,
            generation,
            fnv1a64: expected_checksum,
        },
        payload,
    ))
}

fn parse_strict_u32(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return None;
    }
    raw.parse::<u32>().ok()
}

fn parse_strict_u64(raw: &str) -> Option<u64> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return None;
    }
    raw.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_roundtrip_and_checksum_check() {
        let payload = r#"{"version":2}"#;
        let bytes = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, 42, payload);
        let (header, parsed_payload) = parse_envelope(&bytes).unwrap();
        assert_eq!(header.version, CURRENT_FORMAT_VERSION);
        assert_eq!(header.kind, SaveKind::Run);
        assert_eq!(header.generation, 42);
        assert_eq!(parsed_payload, payload);

        let mut corrupted = bytes;
        let last = corrupted.len() - 1;
        corrupted[last] ^= 0x01;
        assert!(matches!(
            parse_envelope(&corrupted),
            Err(SaveError::ChecksumMismatch { .. })
        ));
    }
}
