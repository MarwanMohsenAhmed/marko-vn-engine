//! Deterministic string interning and compact `Id` handles.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::error::{Error, LimitKind, Result};

/// A compact, deterministic identifier assigned by an [`Interner`].
///
/// `Id(0)` is reserved as [`Id::INVALID`]; valid interned identifiers start at `1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u32);

impl Id {
    /// Reserved sentinel representing an invalid or unassigned identifier (`0`).
    pub const INVALID: Self = Self(0);

    /// Constructs a valid `Id` from a raw `u32`, returning `None` for `0`.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Option<Self> {
        if raw == 0 {
            None
        } else {
            Some(Self(raw))
        }
    }

    /// Returns the underlying `u32` representation (`0` for [`Id::INVALID`]).
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns `true` if this identifier is non-zero.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.0)
    }
}

/// Deterministic string interner assigning sequential 1-based [`Id`]s.
///
/// Insertion order fully determines assigned IDs; standard `HashMap` randomization
/// is used strictly for lookup and never affects ID assignment or table ordering.
/// Strings are stored via `Arc<str>` so the lookup map and table share one
/// allocation per distinct string while keeping `Interner` `Send + Sync`.
#[derive(Debug, Clone, Default)]
pub struct Interner {
    entries: Vec<Arc<str>>,
    lookup: HashMap<Arc<str>, Id>,
}

impl Interner {
    /// Creates an empty interner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reconstructs an interner from an ordered sequence of strings, reproducing
    /// identical 1-based [`Id`]s (`index + 1`).
    ///
    /// Returns an error if the input contains duplicate strings or exceeds `u32::MAX` entries.
    pub fn from_entries<I, S>(entries: I) -> Result<Self>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut interner = Self::new();
        for entry in entries {
            let s = entry.as_ref();
            if interner.lookup.contains_key(s) {
                return Err(Error::InvalidArgument {
                    message: format!("duplicate interner entry: {s:?}"),
                });
            }
            interner.try_intern(s)?;
        }
        Ok(interner)
    }

    /// Interns `s`, returning its existing [`Id`] if already present or assigning
    /// the next sequential 1-based [`Id`].
    ///
    /// Returns [`Error::LimitExceeded`] if the interner already holds `u32::MAX` entries.
    pub fn try_intern(&mut self, s: &str) -> Result<Id> {
        if let Some(&id) = self.lookup.get(s) {
            return Ok(id);
        }
        let next_raw = u32::try_from(self.entries.len() + 1).map_err(|_| Error::LimitExceeded {
            kind: LimitKind::InternerCapacity,
            limit: u32::MAX as usize,
            span: None,
        })?;
        let id = Id(next_raw);
        let shared: Arc<str> = Arc::from(s);
        self.entries.push(Arc::clone(&shared));
        self.lookup.insert(shared, id);
        Ok(id)
    }

    /// Interns `s`, returning its [`Id`].
    ///
    /// Note: Reaching `u32::MAX` distinct strings is infeasible on target hardware,
    /// but callers that want fallible capacity checking should prefer [`Self::try_intern`].
    pub fn intern(&mut self, s: &str) -> Id {
        match self.try_intern(s) {
            Ok(id) => id,
            Err(_) => Id::INVALID,
        }
    }

    /// Looks up the [`Id`] for `s` without inserting it.
    #[must_use]
    pub fn get(&self, s: &str) -> Option<Id> {
        self.lookup.get(s).copied()
    }

    /// Resolves `id` back to its interned string slice, returning `None` for
    /// [`Id::INVALID`] or out-of-range IDs.
    #[must_use]
    pub fn resolve(&self, id: Id) -> Option<&str> {
        let index = id.0.checked_sub(1)? as usize;
        self.entries.get(index).map(Arc::as_ref)
    }

    /// Returns the number of interned strings.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no strings have been interned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterates over all interned strings in deterministic ID order (`Id(1)`, `Id(2)`, ...).
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Id, &str)> {
        self.entries
            .iter()
            .enumerate()
            .map(|(i, s)| (Id((i + 1) as u32), s.as_ref()))
    }

    /// Returns the ordered list of interned strings suitable for save-file persistence.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &str> {
        self.entries.iter().map(Arc::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_zero_is_invalid_and_interning_starts_at_one() {
        assert!(!Id::INVALID.is_valid());
        assert_eq!(Id::INVALID.raw(), 0);
        assert_eq!(Id::from_raw(0), None);
        assert_eq!(Id::from_raw(1).map(Id::raw), Some(1));

        let mut interner = Interner::new();
        assert!(interner.is_empty());
        assert_eq!(interner.resolve(Id::INVALID), None);

        let a = interner.intern("gold");
        let b = interner.intern("morale");
        let a2 = interner.intern("gold");

        assert_eq!(a.raw(), 1);
        assert_eq!(b.raw(), 2);
        assert_eq!(a, a2);
        assert_eq!(interner.len(), 2);
        assert!(!interner.is_empty());
        assert_eq!(interner.resolve(a), Some("gold"));
        assert_eq!(interner.resolve(b), Some("morale"));
        assert_eq!(interner.resolve(Id::from_raw(3).unwrap()), None);
        assert_eq!(interner.get("morale"), Some(b));
        assert_eq!(interner.get("missing"), None);
    }

    #[test]
    fn rebuild_from_ordered_entries_reproduces_identical_ids() {
        let mut original = Interner::new();
        let names = ["player_gold", "day_count", "affection_sara", "flag_intro"];
        let original_ids: Vec<Id> = names.iter().map(|n| original.intern(n)).collect();

        let saved: Vec<String> = original.entries().map(str::to_string).collect();
        let rebuilt = Interner::from_entries(&saved).unwrap();

        assert_eq!(rebuilt.len(), original.len());
        for (name, orig_id) in names.iter().zip(original_ids.iter()) {
            assert_eq!(rebuilt.get(name), Some(*orig_id));
            assert_eq!(rebuilt.resolve(*orig_id), Some(*name));
        }
    }

    #[test]
    fn rebuild_rejects_duplicate_entries() {
        let err = Interner::from_entries(["a", "b", "a"]).unwrap_err();
        assert!(matches!(err, Error::InvalidArgument { .. }));
    }
}
