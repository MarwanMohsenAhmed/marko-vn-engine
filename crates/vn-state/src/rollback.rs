//! Atomic [`GameState`] rollback ring buffer with redo stack.

use std::collections::VecDeque;
use std::mem;

use vn_core::{Error, Result};

use crate::state::GameState;

/// Default maximum number of retained rollback snapshots.
pub const DEFAULT_ROLLBACK_CAPACITY: usize = 10;

/// Minimum valid rollback capacity.
pub const MIN_ROLLBACK_CAPACITY: usize = 1;

/// Maximum valid rollback capacity.
pub const MAX_ROLLBACK_CAPACITY: usize = 64;

/// Bounded ring buffer of full [`GameState`] snapshots with a redo stack.
///
/// # Usage Contract
/// Call [`Rollback::checkpoint`] **before** applying a player action or choice
/// mutation. [`Rollback::undo`] restores the most recent checkpoint and moves
/// the current state onto the redo stack (using zero-allocation `mem::replace`),
/// while [`Rollback::redo`] reverses an undo. Recording a new checkpoint clears
/// the redo stack.
///
/// # Profile Isolation
/// [`crate::PersistentProfile`] is intentionally excluded from snapshots; undo
/// and redo only ever swap [`GameState`].
///
/// # Memory Bound
/// At all times `undo_len() + redo_len() <= capacity()`.
#[derive(Debug, Clone)]
pub struct Rollback {
    capacity: usize,
    undo_stack: VecDeque<GameState>,
    redo_stack: Vec<GameState>,
}

impl Default for Rollback {
    fn default() -> Self {
        Self::new()
    }
}

impl Rollback {
    /// Creates a rollback buffer with [`DEFAULT_ROLLBACK_CAPACITY`] (`10`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            capacity: DEFAULT_ROLLBACK_CAPACITY,
            undo_stack: VecDeque::with_capacity(DEFAULT_ROLLBACK_CAPACITY),
            redo_stack: Vec::new(),
        }
    }

    /// Creates a rollback buffer with an explicit `capacity` in `1..=64`.
    ///
    /// Returns [`Error::InvalidArgument`] if `capacity` is outside
    /// `MIN_ROLLBACK_CAPACITY..=MAX_ROLLBACK_CAPACITY`.
    pub fn with_capacity(capacity: usize) -> Result<Self> {
        if !(MIN_ROLLBACK_CAPACITY..=MAX_ROLLBACK_CAPACITY).contains(&capacity) {
            return Err(Error::InvalidArgument {
                message: format!(
                    "rollback capacity must be in {MIN_ROLLBACK_CAPACITY}..={MAX_ROLLBACK_CAPACITY}, got {capacity}"
                ),
            });
        }
        Ok(Self {
            capacity,
            undo_stack: VecDeque::with_capacity(capacity),
            redo_stack: Vec::new(),
        })
    }

    /// Returns the configured maximum snapshot capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Saves a full clone of `state` as the latest undo checkpoint.
    ///
    /// Clears any pending redo history. If the undo buffer is already at
    /// capacity, the oldest retained snapshot is evicted.
    pub fn checkpoint(&mut self, state: &GameState) {
        self.redo_stack.clear();
        if self.undo_stack.len() == self.capacity {
            let _ = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(state.clone());
    }

    /// Restores the most recent checkpoint into `state`, pushing the replaced
    /// state onto the redo stack.
    ///
    /// Returns `true` if a snapshot was restored, or `false` if no undo
    /// checkpoints remain (leaving `state` untouched).
    pub fn undo(&mut self, state: &mut GameState) -> bool {
        let Some(previous) = self.undo_stack.pop_back() else {
            return false;
        };
        let current = mem::replace(state, previous);
        self.redo_stack.push(current);
        true
    }

    /// Re-applies the most recently undone state into `state`, pushing the
    /// replaced state back onto the undo stack.
    ///
    /// Returns `true` if a state was re-applied, or `false` if the redo stack
    /// is empty (leaving `state` untouched).
    pub fn redo(&mut self, state: &mut GameState) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = mem::replace(state, next);
        self.undo_stack.push_back(current);
        true
    }

    /// Returns `true` if at least one undo checkpoint is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` if at least one redo state is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the number of snapshots currently available for undo.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the number of states currently available for redo.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Discards all pending redo history while keeping undo checkpoints intact.
    pub fn clear_redo(&mut self) {
        self.redo_stack.clear();
    }

    /// Discards all undo checkpoints and redo history.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vn_core::{Id, Value};

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn capacity_validation() {
        assert_eq!(Rollback::new().capacity(), DEFAULT_ROLLBACK_CAPACITY);
        assert!(Rollback::with_capacity(1).is_ok());
        assert!(Rollback::with_capacity(64).is_ok());
        assert!(matches!(
            Rollback::with_capacity(0),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            Rollback::with_capacity(65),
            Err(Error::InvalidArgument { .. })
        ));
    }

    #[test]
    fn undo_redo_eviction_and_clear() {
        let mut rb = Rollback::with_capacity(2).unwrap();
        let mut state = GameState::new(10);
        let step = id(1);

        state.set(step, Value::Int(0)).unwrap();
        rb.checkpoint(&state);

        state.set(step, Value::Int(1)).unwrap();
        rb.checkpoint(&state);

        // Evicts step=0 snapshot; retains step=1 and step=2.
        state.set(step, Value::Int(2)).unwrap();
        rb.checkpoint(&state);

        state.set(step, Value::Int(3)).unwrap();
        assert_eq!(rb.undo_len(), 2);
        assert_eq!(rb.redo_len(), 0);

        assert!(rb.undo(&mut state));
        assert_eq!(state.get_int(step), Ok(2));
        assert!(rb.undo(&mut state));
        assert_eq!(state.get_int(step), Ok(1));

        // Oldest retained snapshot reached; further undo returns false without mutating.
        let oldest_hash = state.state_hash();
        assert!(!rb.can_undo());
        assert!(!rb.undo(&mut state));
        assert_eq!(state.state_hash(), oldest_hash);
        assert_eq!(rb.redo_len(), 2);

        // Redo walks back forward.
        assert!(rb.redo(&mut state));
        assert_eq!(state.get_int(step), Ok(2));
        assert!(rb.redo(&mut state));
        assert_eq!(state.get_int(step), Ok(3));
        assert!(!rb.can_redo());
        assert!(!rb.redo(&mut state));

        // New checkpoint after undo clears redo.
        assert!(rb.undo(&mut state));
        assert!(rb.can_redo());
        rb.checkpoint(&state);
        assert!(!rb.can_redo());
        assert_eq!(rb.redo_len(), 0);

        rb.clear();
        assert!(!rb.can_undo());
        assert!(!rb.can_redo());
    }
}
