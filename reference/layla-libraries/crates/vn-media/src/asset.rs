//! Asset-pack manifest and resolution (critique: one pack, stable
//! u32 ids, content hash; no binary delta in v1). Resolution order
//! mirrors the shipped small-update system: delta/override files
//! win, then the engine package's own assets, then the installed
//! full (base) package — pure logic here, shells do the file I/O.

/// Stable asset identity inside a pack (never a line/offset).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetEntry {
    pub id: AssetId,
    pub path: String,
    pub size_bytes: u64,
    /// FNV-1a 64 of content; integrity/dedup, not security.
    pub hash: u64,
}

pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetPack {
    pub entries: Vec<AssetEntry>,
}

impl AssetPack {
    pub fn find(&self, path: &str) -> Option<&AssetEntry> {
        self.entries.iter().find(|e| e.path == path)
    }
    pub fn total_bytes(&self) -> u64 {
        self.entries.iter().map(|e| e.size_bytes).sum()
    }
    /// Duplicate ids/paths are a pack-authoring error; report the
    /// first offending path (vn-check surfaces it before shipping).
    pub fn validate(&self) -> Result<(), String> {
        for (i, e) in self.entries.iter().enumerate() {
            for o in &self.entries[..i] {
                if o.id == e.id {
                    return Err(format!("duplicate asset id {} ({})", e.id.0, e.path));
                }
                if o.path == e.path {
                    return Err(format!("duplicate asset path {}", e.path));
                }
            }
        }
        Ok(())
    }
}

/// Which layer supplies an asset, in priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetSource { Override, Own, Base }

/// Resolve `path` against the three layers' path sets.
pub fn resolve<'a>(
    path: &str,
    override_paths: &[&'a str],
    own_paths: &[&'a str],
    base_paths: &[&'a str],
) -> Option<(AssetSource, &'a str)> {
    for (src, set) in [
        (AssetSource::Override, override_paths),
        (AssetSource::Own, own_paths),
        (AssetSource::Base, base_paths),
    ] {
        if let Some(p) = set.iter().find(|p| **p == path) {
            return Some((src, p));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolution_priority_and_validation() {
        let ov = ["faces/dum2.webp"];
        let own = ["faces/dum2.webp", "Tajawal-Bold.ttf"];
        let base = ["faces/dum2.webp", "bg/castle.webp"];
        assert_eq!(resolve("faces/dum2.webp", &ov, &own, &base),
                   Some((AssetSource::Override, "faces/dum2.webp")));
        assert_eq!(resolve("bg/castle.webp", &ov, &own, &base),
                   Some((AssetSource::Base, "bg/castle.webp")));
        assert_eq!(resolve("nope.webp", &ov, &own, &base), None);
        let pack = AssetPack { entries: vec![
            AssetEntry { id: AssetId(1), path: "a.webp".into(), size_bytes: 10, hash: content_hash(b"a") },
            AssetEntry { id: AssetId(1), path: "b.webp".into(), size_bytes: 5, hash: 0 },
        ]};
        assert!(pack.validate().is_err());
        assert_eq!(pack.total_bytes(), 15);
        assert_ne!(content_hash(b"a"), content_hash(b"b"));
    }
}
