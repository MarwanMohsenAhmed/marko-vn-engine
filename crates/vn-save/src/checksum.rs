//! Standard FNV-1a 64-bit checksum for save payload integrity.
//!
//! # Threat Model
//! FNV-1a 64-bit detects **accidental corruption, bit rot, and partial/truncated
//! writes only**. It is **not** a cryptographic hash or MAC, provides **no**
//! tamper evidence or authentication, and must never be described or relied upon
//! as a security mechanism.

/// Standard FNV-1a 64-bit offset basis (`14695981039346656037`).
pub const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Standard FNV-1a 64-bit prime (`1099511628211`).
pub const FNV1A64_PRIME: u64 = 0x0100_0000_01b3;

/// Computes the standard FNV-1a 64-bit checksum over `bytes`.
///
/// Note: Unlike [`vn_core::StateHasher`], this function emits standard FNV-1a 64
/// without a SplitMix64 finalizer so save-file checksums match the canonical
/// FNV-1a 64-bit specification.
#[must_use]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A64_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A64_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a64_matches_standard_reference_vectors() {
        // Canonical FNV-1a 64-bit test vectors from the IETF FNV draft.
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
