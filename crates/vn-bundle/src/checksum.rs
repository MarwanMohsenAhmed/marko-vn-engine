//! Standard FNV-1a 64-bit checksum for `.vnbundle` and `.vnpak` integrity.
//!
//! # Threat Model
//! FNV-1a 64-bit detects **accidental corruption, bit rot, and partial/truncated
//! writes only**. It is **not** a cryptographic hash or MAC and provides no
//! adversarial tamper resistance.

/// Standard FNV-1a 64-bit offset basis (`14695981039346656037`).
pub const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Standard FNV-1a 64-bit prime (`1099511628211`).
pub const FNV1A64_PRIME: u64 = 0x0100_0000_01b3;

/// Streaming FNV-1a 64-bit hasher for multi-slice or chunked file checksums.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1a64 {
    state: u64,
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv1a64 {
    /// Creates a new FNV-1a 64-bit hasher initialized to the standard offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV1A64_OFFSET_BASIS,
        }
    }

    /// Feeds `bytes` into the running FNV-1a 64-bit state.
    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u64::from(byte);
            self.state = self.state.wrapping_mul(FNV1A64_PRIME);
        }
    }

    /// Finalizes and returns the 64-bit checksum.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

/// Computes the standard FNV-1a 64-bit checksum over `bytes`.
#[must_use]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.update(bytes);
    hasher.finish()
}
