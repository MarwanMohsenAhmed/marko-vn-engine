//! Seeded RNG (vn-core).
//!
//! Deterministic and save-friendly: the whole state is one `u64`
//! the save file carries, so a reloaded game reproduces the same
//! rolls. The step function is the Numerical Recipes LCG the WTS
//! game layer already used for weather/house-points/repeatable
//! events (`__ev.rng` in variables), so migrating callers onto
//! this type does not change any existing sequence.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const DEFAULT_SEED: u64 = 0x2545_F491;

    pub fn new(seed: u64) -> Self { Rng { state: seed } }

    /// Restore from a saved state (see [`Rng::state`]).
    pub fn from_state(state: u64) -> Self { Rng { state } }

    pub fn state(&self) -> u64 { self.state }

    /// Next value; identical sequence to the legacy game-layer LCG:
    /// `state = state * 6364136223846793005 + 1442695040888963407`,
    /// output and stored state are `state >> 11`.
    pub fn next_u64(&mut self) -> u64 {
        let next = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state = next >> 11;
        self.state
    }

    /// Inclusive `randint(low, high)`; swaps if low > high.
    pub fn range(&mut self, low: i64, high: i64) -> i64 {
        let (low, high) = if low <= high { (low, high) } else { (high, low) };
        let span = (high - low + 1).max(1) as u64;
        low + (self.next_u64() % span) as i64
    }

    /// Uniform float in [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() % 1_000_000) as f64 / 1_000_000.0
    }

    /// True with probability `p` (clamped to [0, 1]).
    pub fn chance(&mut self, p: f64) -> bool {
        self.next_f64() < p.clamp(0.0, 1.0)
    }

    /// Pick an index into a slice of `len`, or None when empty.
    pub fn pick_index(&mut self, len: usize) -> Option<usize> {
        if len == 0 {
            None
        } else {
            Some((self.next_u64() % len as u64) as usize)
        }
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next_u64() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

impl Default for Rng {
    fn default() -> Self { Rng::new(Self::DEFAULT_SEED) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut c = Rng::new(43);
        assert_ne!(Rng::new(42).next_u64(), c.next_u64());
    }

    #[test]
    fn state_save_restore_continues_sequence() {
        let mut rng = Rng::default();
        for _ in 0..10 {
            rng.next_u64();
        }
        let saved = rng.state();
        let expected: Vec<u64> = (0..5).map(|_| rng.next_u64()).collect();
        let mut restored = Rng::from_state(saved);
        let got: Vec<u64> = (0..5).map(|_| restored.next_u64()).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn range_bounds_and_swap() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            let v = rng.range(3, 9);
            assert!((3..=9).contains(&v));
            let w = rng.range(9, 3);
            assert!((3..=9).contains(&w));
        }
        assert_eq!(rng.range(5, 5), 5);
    }

    #[test]
    fn chance_and_pick_and_shuffle() {
        let mut rng = Rng::new(1);
        assert!(!rng.chance(0.0));
        assert!(rng.chance(1.0));
        assert_eq!(rng.pick_index(0), None);
        assert!(rng.pick_index(4).unwrap() < 4);
        let mut items = vec![1, 2, 3, 4, 5];
        let mut rng2 = Rng::new(99);
        rng2.shuffle(&mut items);
        let mut sorted = items.clone();
        sorted.sort();
        assert_eq!(sorted, vec![1, 2, 3, 4, 5]);
        let mut items2 = vec![1, 2, 3, 4, 5];
        Rng::new(99).shuffle(&mut items2);
        assert_eq!(items, items2);
    }
}
