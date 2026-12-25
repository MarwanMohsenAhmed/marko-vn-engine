//! Translation arena (moved from engine loader, stage 4): one
//! concatenated arena + sorted u32 index, binary-search lookup,
//! Rc-shared cheap clones. See `Translations`.

use std::rc::Rc;

/// Translation table in one arena (milestone 5d): every key and
/// value lives concatenated in a single `String`, indexed by a
/// key-sorted vector of `(key_off, key_len, val_off, val_len)`
/// u32 quads (16 B/entry) and looked up by binary search. The
/// previous `HashMap<String, String>` cost two heap allocations
/// per entry (~99k for the full Arabic table) plus the hash
/// table itself, all resident while the scene data loaded.
/// Cheap to clone (shared `Rc` arena): the game layer hands the
/// same table to the loader and to screen builders without
/// duplicating ~5 MB at load peak.
#[derive(Clone, Default)]
pub struct Translations {
    inner: Rc<TranslationsInner>,
}

#[derive(Clone, Default)]
struct TranslationsInner {
    arena: String,
    entries: Vec<[u32; 4]>,
}

impl TranslationsInner {
    fn key_of(&self, e: &[u32; 4]) -> &str {
        &self.arena[e[0] as usize..(e[0] + e[1]) as usize]
    }
    fn val_of(&self, e: &[u32; 4]) -> &str {
        &self.arena[e[2] as usize..(e[2] + e[3]) as usize]
    }
}

impl Translations {
    pub fn get(&self, key: &str) -> Option<&str> {
        let inner = &self.inner;
        match inner.entries.binary_search_by(|e| inner.key_of(e).cmp(key)) {
            Ok(i) => Some(inner.val_of(&inner.entries[i])),
            Err(_) => None,
        }
    }
    pub fn len(&self) -> usize {
        self.inner.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.inner.entries.is_empty()
    }
    /// Resident arena bytes (keys + values; index is 16 B/entry).
    pub fn arena_bytes(&self) -> usize {
        self.inner.arena.len()
    }
    /// Build an arena from key/value pairs (milestone 6c JSONL
    /// tables). Duplicate keys keep the last pair, matching
    /// `parse_translation_tsv`; callers that need majority-vote
    /// plain entries resolve duplicates before calling this.
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Translations {
        let cap: usize = pairs.iter().map(|(k, v)| k.len() + v.len()).sum();
        let mut arena = String::with_capacity(cap);
        let mut entries: Vec<[u32; 4]> = Vec::with_capacity(pairs.len());
        for (key, val) in &pairs {
            let key_off = arena.len() as u32;
            arena.push_str(key);
            let val_off = arena.len() as u32;
            arena.push_str(val);
            entries.push([key_off, key.len() as u32, val_off, val.len() as u32]);
        }
        entries.sort_by(|a, b| {
            arena[a[0] as usize..(a[0] + a[1]) as usize]
                .cmp(&arena[b[0] as usize..(b[0] + b[1]) as usize])
        });
        let mut write = 0usize;
        for read in 0..entries.len() {
            let e = entries[read];
            if write > 0 {
                let last = entries[write - 1];
                if arena[last[0] as usize..(last[0] + last[1]) as usize]
                    == arena[e[0] as usize..(e[0] + e[1]) as usize]
                {
                    entries[write - 1] = e;
                    continue;
                }
            }
            entries[write] = e;
            write += 1;
        }
        entries.truncate(write);
        Translations { inner: Rc::new(TranslationsInner { arena, entries }) }
    }
    /// Insert/replace one entry (small hand-built tables in tests
    /// and game layers; bulk tables use `parse_translation_tsv`).
    /// A replaced value's old arena bytes are abandoned in place.
    pub fn insert(&mut self, key: String, val: String) {
        let inner = Rc::make_mut(&mut self.inner);
        let key_off = inner.arena.len() as u32;
        inner.arena.push_str(&key);
        let val_off = inner.arena.len() as u32;
        inner.arena.push_str(&val);
        let entry = [key_off, key.len() as u32, val_off, val.len() as u32];
        match inner.entries.binary_search_by(|e| inner.key_of(e).cmp(&key)) {
            Ok(i) => inner.entries[i] = entry,
            Err(i) => inner.entries.insert(i, entry),
        }
    }
}

/// Parse a translation table (\\t \\n \\\\ escapes), one entry per line:
/// `english<TAB>arabic`, or `who<TAB>english<TAB>arabic` for a
/// speaker-specific variant (stored under a `who\u{1f}english` key).
/// Unescaping writes straight into the arena — no per-entry
/// allocation. Duplicate keys keep the last line, as the old
/// HashMap insert did.
pub fn parse_translation_tsv(tsv: &str) -> Translations {
    fn push_unesc(arena: &mut String, s: &str) {
        if !s.contains('\\') {
            arena.push_str(s);
            return;
        }
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('t') => arena.push('\t'),
                    Some('n') => arena.push('\n'),
                    Some(other) => arena.push(other),
                    None => arena.push('\\'),
                }
            } else {
                arena.push(c);
            }
        }
    }
    // Arena holds key+value bytes only (tabs/newlines dropped),
    // so the source length is a tight capacity upper bound.
    let mut arena = String::with_capacity(tsv.len());
    let mut entries: Vec<[u32; 4]> = Vec::with_capacity(tsv.lines().count());
    for line in tsv.lines() {
        let mut parts = line.split('\t');
        let (first, second, third) = (parts.next(), parts.next(), parts.next());
        if parts.next().is_some() {
            continue;
        }
        let (who, en, ar) = match (first, second, third) {
            (Some(en), Some(ar), None) => (None, en, ar),
            (Some(who), Some(en), Some(ar)) => (Some(who), en, ar),
            _ => continue,
        };
        let key_off = arena.len() as u32;
        if let Some(who) = who {
            push_unesc(&mut arena, who);
            arena.push('\u{1f}');
        }
        push_unesc(&mut arena, en);
        let key_len = arena.len() as u32 - key_off;
        let val_off = arena.len() as u32;
        push_unesc(&mut arena, ar);
        entries.push([key_off, key_len, val_off, arena.len() as u32 - val_off]);
    }
    // Stable sort so duplicates stay in file order, then keep
    // only the last of each duplicate run.
    entries.sort_by(|a, b| {
        arena[a[0] as usize..(a[0] + a[1]) as usize]
            .cmp(&arena[b[0] as usize..(b[0] + b[1]) as usize])
    });
    // In-place compaction: write index never passes read index.
    let mut write = 0usize;
    for read in 0..entries.len() {
        let e = entries[read];
        if write > 0 {
            let last = entries[write - 1];
            if arena[last[0] as usize..(last[0] + last[1]) as usize]
                == arena[e[0] as usize..(e[0] + e[1]) as usize]
            {
                entries[write - 1] = e;
                continue;
            }
        }
        entries[write] = e;
        write += 1;
    }
    entries.truncate(write);
    Translations { inner: Rc::new(TranslationsInner { arena, entries }) }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tsv_plain_speaker_duplicate_last_wins() {
        let t = parse_translation_tsv("Hello\tمرحبا\nher\tHello\tأهلا\nHello\tسلام\n");
        assert_eq!(t.get("Hello"), Some("سلام"));
        assert_eq!(t.get("her\u{1f}Hello"), Some("أهلا"));
        assert_eq!(t.len(), 2);
    }
    #[test]
    fn from_pairs_and_insert() {
        let mut t = Translations::from_pairs(vec![("a".into(),"1".into()),("a".into(),"2".into())]);
        assert_eq!(t.get("a"), Some("2"));
        t.insert("b".into(), "3".into());
        assert_eq!(t.get("b"), Some("3"));
        assert!(!t.is_empty() && t.arena_bytes() > 0);
    }
}
