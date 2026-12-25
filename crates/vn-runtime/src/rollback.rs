//! Paired rollback synchronizing [`vn_state::Rollback`] with [`vn_story::StorySnapshot`],
//! resting [`vn_story::Frame`], and cached rendered-menu snapshots.

use std::collections::VecDeque;

use vn_core::Id;
use vn_state::{GameState, Rollback};
use vn_story::{Frame, StoryMachine, StorySnapshot};

use crate::error::{RuntimeError, StepPhase};

type StoryCheckpoint = (StorySnapshot, Option<Frame>, Option<(Id, Vec<usize>)>);

/// Paired undo/redo checkpoint stack keeping `GameState`, `StorySnapshot`, resting
/// `Option<Frame>`, and rendered-menu snapshots in strict lockstep.
#[derive(Debug, Clone)]
pub(crate) struct PairedRollback {
    state_rollback: Rollback,
    story_undo: VecDeque<StoryCheckpoint>,
    story_redo: Vec<StoryCheckpoint>,
}

impl PairedRollback {
    /// Creates a new paired rollback buffer with `capacity` (validated by `vn_state::Rollback`).
    pub(crate) fn with_capacity(capacity: usize) -> Result<Self, vn_core::Error> {
        let state_rollback = Rollback::with_capacity(capacity)?;
        Ok(Self {
            state_rollback,
            story_undo: VecDeque::with_capacity(capacity),
            story_redo: Vec::new(),
        })
    }

    /// Commits a pre-step checkpoint pair, clearing redo history and evicting the oldest
    /// entry if at capacity (matching `vn_state::Rollback::checkpoint` semantics).
    pub(crate) fn commit_checkpoint(
        &mut self,
        state: &GameState,
        story: StorySnapshot,
        frame: Option<Frame>,
        rendered_menu: Option<(Id, Vec<usize>)>,
    ) {
        self.state_rollback.checkpoint(state);
        if self.story_undo.len() == self.state_rollback.capacity() {
            self.story_undo.pop_front();
        }
        self.story_undo.push_back((story, frame, rendered_menu));
        self.story_redo.clear();
    }

    /// Clears pending redo history without recording a new undo checkpoint.
    pub(crate) fn clear_redo(&mut self) {
        self.state_rollback.clear_redo();
        self.story_redo.clear();
    }

    /// Restores the most recent checkpoint pair into `state`, `story`, and `current_frame`,
    /// pushing the current state onto the redo stack.
    pub(crate) fn undo(
        &mut self,
        state: &mut GameState,
        story: &mut StoryMachine,
        current_frame: &mut Option<Frame>,
    ) -> Result<bool, RuntimeError> {
        let Some((prev_story, prev_frame, prev_menu)) = self.story_undo.back().cloned() else {
            return Ok(false);
        };
        let cur_story = story.to_snapshot();
        let cur_menu = story.rendered_menu_snapshot();
        // Validate story restore before mutating GameState so undo is atomic.
        story
            .restore_snapshot(&prev_story)
            .map_err(|source| RuntimeError::Story {
                phase: StepPhase::Rollback,
                source,
            })?;
        story.restore_rendered_menu(prev_menu);
        let restored = self.state_rollback.undo(state);
        debug_assert!(restored, "PairedRollback stacks must stay synchronized");
        let _ = self.story_undo.pop_back();
        let cur_frame = current_frame.take();
        *current_frame = prev_frame;
        self.story_redo.push((cur_story, cur_frame, cur_menu));
        Ok(true)
    }

    /// Re-applies the most recently undone checkpoint pair into `state`, `story`, and `current_frame`.
    pub(crate) fn redo(
        &mut self,
        state: &mut GameState,
        story: &mut StoryMachine,
        current_frame: &mut Option<Frame>,
    ) -> Result<bool, RuntimeError> {
        let Some((next_story, next_frame, next_menu)) = self.story_redo.last().cloned() else {
            return Ok(false);
        };
        let cur_story = story.to_snapshot();
        let cur_menu = story.rendered_menu_snapshot();
        story
            .restore_snapshot(&next_story)
            .map_err(|source| RuntimeError::Story {
                phase: StepPhase::Rollback,
                source,
            })?;
        story.restore_rendered_menu(next_menu);
        let restored = self.state_rollback.redo(state);
        debug_assert!(restored, "PairedRollback stacks must stay synchronized");
        let _ = self.story_redo.pop();
        let cur_frame = current_frame.take();
        *current_frame = next_frame;
        self.story_undo.push_back((cur_story, cur_frame, cur_menu));
        Ok(true)
    }

    /// Clears all undo and redo history.
    pub(crate) fn clear(&mut self) {
        self.state_rollback.clear();
        self.story_undo.clear();
        self.story_redo.clear();
    }

    /// Returns `true` if at least one undo checkpoint is available.
    pub(crate) fn can_undo(&self) -> bool {
        self.state_rollback.can_undo()
    }

    /// Returns `true` if at least one redo state is available.
    pub(crate) fn can_redo(&self) -> bool {
        self.state_rollback.can_redo()
    }

    /// Number of undo checkpoints currently stored.
    pub(crate) fn undo_len(&self) -> usize {
        self.state_rollback.undo_len()
    }

    /// Number of redo checkpoints currently stored.
    pub(crate) fn redo_len(&self) -> usize {
        self.state_rollback.redo_len()
    }
}
