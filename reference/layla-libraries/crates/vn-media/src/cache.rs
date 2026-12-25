//! Byte-budget LRU cache (critique: cache by bytes, not count;
//! 96–128 MB on a weak 3 GB Android). Generic over key/value; the
//! caller states each entry's decoded byte cost (e.g. w*h*4 for a
//! bitmap, merged doll layers counted once). Eviction is strict
//! least-recently-used and deterministic — no threads, no clock.

use std::collections::HashMap;
use std::hash::Hash;

/// Default decoded-image budget for weak Android (bytes).
pub const DEFAULT_IMAGE_BUDGET: usize = 112 * 1024 * 1024;

pub struct ByteCache<K, V> {
    budget: usize,
    used: usize,
    tick: u64,
    map: HashMap<K, (V, usize, u64)>, // value, byte cost, last-use tick
}

impl<K: Eq + Hash + Clone, V> ByteCache<K, V> {
    pub fn new(budget_bytes: usize) -> Self {
        ByteCache { budget: budget_bytes, used: 0, tick: 0, map: HashMap::new() }
    }
    pub fn budget(&self) -> usize { self.budget }
    pub fn used(&self) -> usize { self.used }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.tick += 1;
        let tick = self.tick;
        match self.map.get_mut(key) {
            Some((v, _, t)) => { *t = tick; Some(v) }
            None => None,
        }
    }

    /// Insert with decoded byte cost. An entry larger than the whole
    /// budget is not stored (caller uses it uncached). Returns true
    /// if stored. Evicts LRU entries until it fits.
    pub fn insert(&mut self, key: K, value: V, cost_bytes: usize) -> bool {
        if cost_bytes > self.budget { return false; }
        if let Some((_, old_cost, _)) = self.map.remove(&key) {
            self.used -= old_cost;
        }
        while self.used + cost_bytes > self.budget {
            let lru = self.map.iter().min_by_key(|(_, (_, _, t))| *t)
                .map(|(k, _)| k.clone());
            match lru {
                Some(k) => {
                    let (_, c, _) = self.map.remove(&k).unwrap();
                    self.used -= c;
                }
                None => break,
            }
        }
        self.tick += 1;
        self.used += cost_bytes;
        self.map.insert(key, (value, cost_bytes, self.tick));
        true
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.map.remove(key).map(|(v, c, _)| { self.used -= c; v })
    }
    pub fn clear(&mut self) { self.map.clear(); self.used = 0; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lru_evicts_by_bytes() {
        let mut c = ByteCache::new(100);
        assert!(c.insert("a", 1, 60));
        assert!(c.insert("b", 2, 40));
        assert_eq!(c.get(&"a"), Some(&1)); // a now most-recent
        assert!(c.insert("c", 3, 40)); // evicts b (LRU), a survives
        assert_eq!(c.get(&"b"), None);
        assert_eq!(c.get(&"a"), Some(&1));
        assert_eq!(c.used(), 100); // a60 + c40
    }
    #[test]
    fn oversize_not_stored_and_replace_recounts() {
        let mut c = ByteCache::new(100);
        assert!(!c.insert("big", 1, 101));
        assert!(c.is_empty());
        assert!(c.insert("a", 1, 80));
        assert!(c.insert("a", 2, 30));
        assert_eq!(c.used(), 30);
        assert_eq!(c.remove(&"a"), Some(2));
        assert_eq!(c.used(), 0);
    }
}
