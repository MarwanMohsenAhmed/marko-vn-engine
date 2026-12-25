//! Deterministic seeded PRNG (`SplitMix64` seed expansion + `xoshiro256**`).

use crate::error::{Error, Result};

/// Deterministic 256-bit pseudorandom number generator using `xoshiro256**`
/// seeded via `SplitMix64`.
///
/// Produces identical output streams across all platforms (Android ARM/ARM64,
/// Windows x86_64, headless Linux) for a given seed or saved state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng {
    state: [u64; 4],
}

impl Rng {
    /// Creates a new generator from a 64-bit seed expanded with `SplitMix64`.
    #[must_use]
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = seed;
        let mut next_sm = || {
            sm = sm.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = sm;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let state = [next_sm(), next_sm(), next_sm(), next_sm()];
        Self { state }
    }

    /// Returns the internal state as four plain `u64` integers for save files.
    #[must_use]
    pub const fn state(&self) -> [u64; 4] {
        self.state
    }

    /// Restores a generator from previously saved state integers.
    ///
    /// Rejects the all-zero state `[0, 0, 0, 0]`, which is a degenerate fixed point
    /// of `xoshiro256**`.
    pub fn from_state(state: [u64; 4]) -> Result<Self> {
        if state == [0, 0, 0, 0] {
            return Err(Error::InvalidArgument {
                message: "xoshiro256** state cannot be all zeros".to_string(),
            });
        }
        Ok(Self { state })
    }

    /// Advances the generator and returns the next uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);

        let t = self.state[1] << 17;

        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];

        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);

        result
    }

    /// Returns an unbiased `u64` in `[0, bound)` using rejection sampling.
    ///
    /// Caller must ensure `bound > 0`.
    fn next_u64_below(&mut self, bound: u64) -> u64 {
        debug_assert!(bound > 0);
        // Reject values below `(2^64) % bound == (-bound) % bound` so the
        // accepted region has size an exact multiple of `bound`.
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return value % bound;
            }
        }
    }

    /// Returns an unbiased random `i64` in the **half-open** range `[min, max)`.
    ///
    /// Returns [`Error::InvalidArgument`] if `min >= max`.
    pub fn next_range(&mut self, min: i64, max: i64) -> Result<i64> {
        if min >= max {
            return Err(Error::InvalidArgument {
                message: format!("empty or invalid half-open range [{min}, {max})"),
            });
        }
        let span = max.wrapping_sub(min) as u64;
        let offset = self.next_u64_below(span);
        Ok(min.wrapping_add(offset as i64))
    }

    /// Returns an unbiased random `i64` in the **inclusive** range `[min, max]`.
    ///
    /// Returns [`Error::InvalidArgument`] if `min > max`.
    pub fn next_range_inclusive(&mut self, min: i64, max: i64) -> Result<i64> {
        if min > max {
            return Err(Error::InvalidArgument {
                message: format!("empty or invalid inclusive range [{min}, {max}]"),
            });
        }
        if min == i64::MIN && max == i64::MAX {
            return Ok(self.next_u64() as i64);
        }
        let span = (max.wrapping_sub(min) as u64) + 1;
        let offset = self.next_u64_below(span);
        Ok(min.wrapping_add(offset as i64))
    }

    /// Returns a uniformly distributed boolean (50/50), using the top bit of `next_u64()`.
    pub fn next_bool(&mut self) -> bool {
        (self.next_u64() >> 63) != 0
    }

    /// Integer-only probability roll in permille (`0..=1000`, where `1000` is 100.0%).
    ///
    /// - `0` returns `Ok(false)` without consuming a draw.
    /// - `1000` returns `Ok(true)` without consuming a draw.
    /// - `1..=999` draws an unbiased integer in `[0, 1000)` and returns `< permille`.
    /// - Values `> 1000` return [`Error::InvalidArgument`].
    pub fn chance_permille(&mut self, permille: u16) -> Result<bool> {
        match permille {
            0 => Ok(false),
            1000 => Ok(true),
            1..=999 => Ok(self.next_u64_below(1000) < u64::from(permille)),
            _ => Err(Error::InvalidArgument {
                message: format!("permille must be in 0..=1000, got {permille}"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_answer_vectors_seed_zero_and_42() {
        // Pinned xoshiro256** + SplitMix64 reference vectors.
        // Changing these breaks save/replay compatibility.
        let mut rng0 = Rng::from_seed(0);
        assert_eq!(
            rng0.state(),
            [
                0xe220_a839_7b1d_cdaf,
                0x6e78_9e6a_a1b9_65f4,
                0x06c4_5d18_8009_454f,
                0xf88b_b8a8_724c_81ec,
            ]
        );
        let outputs0 = [
            rng0.next_u64(),
            rng0.next_u64(),
            rng0.next_u64(),
            rng0.next_u64(),
        ];
        assert_eq!(
            outputs0,
            [
                0x99ec_5f36_cb75_f2b4,
                0xbf6e_1f78_4956_452a,
                0x1a5f_849d_4933_e6e0,
                0x6aa5_94f1_262d_2d2c,
            ]
        );

        let mut rng42 = Rng::from_seed(42);
        let outputs42 = [rng42.next_u64(), rng42.next_u64(), rng42.next_u64()];
        assert_eq!(
            outputs42,
            [
                0x1578_0b2e_0c2e_c716,
                0x6104_d986_6d11_3a7e,
                0xae17_5332_39e4_99a1,
            ]
        );
    }

    #[test]
    fn state_save_restore_continues_identically() {
        let mut rng = Rng::from_seed(123_456);
        for _ in 0..17 {
            let _ = rng.next_u64();
        }
        let saved = rng.state();
        let mut restored = Rng::from_state(saved).unwrap();

        for _ in 0..64 {
            assert_eq!(rng.next_u64(), restored.next_u64());
        }
    }

    #[test]
    fn from_state_rejects_all_zeros() {
        let err = Rng::from_state([0, 0, 0, 0]).unwrap_err();
        assert!(matches!(err, Error::InvalidArgument { .. }));
    }

    #[test]
    fn range_validation_and_bounds() {
        let mut rng = Rng::from_seed(99);
        assert!(matches!(
            rng.next_range(5, 5),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            rng.next_range(10, 5),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            rng.next_range_inclusive(10, 5),
            Err(Error::InvalidArgument { .. })
        ));

        for _ in 0..200 {
            let v = rng.next_range(-3, 4).unwrap();
            assert!((-3..4).contains(&v));
            let vi = rng.next_range_inclusive(1, 6).unwrap();
            assert!((1..=6).contains(&vi));
        }

        assert_eq!(rng.next_range_inclusive(7, 7), Ok(7));
        // Full i64 range must not overflow or panic.
        let _ = rng.next_range_inclusive(i64::MIN, i64::MAX).unwrap();
        let _ = rng.next_range(i64::MIN, i64::MAX).unwrap();
    }

    #[test]
    fn chance_permille_bounds_and_extremes() {
        let mut rng = Rng::from_seed(7);
        assert_eq!(rng.chance_permille(0), Ok(false));
        assert_eq!(rng.chance_permille(1000), Ok(true));
        assert!(matches!(
            rng.chance_permille(1001),
            Err(Error::InvalidArgument { .. })
        ));

        let mut hits = 0u32;
        for _ in 0..10_000 {
            if rng.chance_permille(250).unwrap() {
                hits += 1;
            }
        }
        assert!((2200..=2800).contains(&hits), "hits={hits}");
    }
}
