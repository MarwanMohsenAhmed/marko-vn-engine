//! Plain-data [`StorySnapshot`] and [`CallFrame`] DTOs for downstream persistence (`vn-save`).
//!
//! Uses only primitive Rust types, [`vn_core::Value`], and [`vn_state::StageStateSnapshot`]
//! so downstream serialization layers can encode snapshots in any format without `vn-story`
//! depending on `serde` or I/O crates.

use std::collections::BTreeMap;

use vn_core::{Id, Value};
use vn_state::{StageState, StageStateSnapshot};

use crate::error::StoryError;
use crate::machine::StoryMachine;
use crate::program::Program;

/// Validated internal representation of an active subroutine call frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveCallFrame {
    pub(crate) return_node: Option<Id>,
    pub(crate) locals: BTreeMap<Id, Value>,
    pub(crate) saved_stage: Option<StageState>,
}

impl ActiveCallFrame {
    pub(crate) fn to_dto(&self) -> CallFrame {
        let locals = self
            .locals
            .iter()
            .map(|(&id, val)| (id.raw(), val.clone()))
            .collect();
        let saved_stage = self
            .saved_stage
            .as_ref()
            .map(StageStateSnapshot::from_stage);
        CallFrame {
            return_node: self.return_node.map(Id::raw),
            locals,
            saved_stage,
        }
    }
}

/// Plain-data export/import DTO for a single active subroutine call frame.
///
/// - `return_node`: raw [`Id::raw`] of the return node to resume on `Return`, or `None`
///   for a tail call (final node in the program) that owns locals or a saved stage.
/// - `locals`: frame-scoped local variables as `(var_raw_id, value)` pairs (sorted
///   ascending by variable ID on export).
/// - `saved_stage`: optional presentation stage snapshot captured when
///   `Call { preserve_stage: true }` executed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFrame {
    /// Raw [`Id::raw`] of the return node (`Some(0)` is strictly rejected).
    pub return_node: Option<u32>,
    /// Frame-scoped local variables `(var_raw_id, value)` (sorted ascending on export).
    pub locals: Vec<(u32, Value)>,
    /// Optional saved presentation stage captured by `Call { preserve_stage: true }`.
    pub saved_stage: Option<StageStateSnapshot>,
}

impl CallFrame {
    /// Creates a plain-data [`CallFrame`] with only a return node ID, empty locals,
    /// and no saved stage.
    #[must_use]
    pub const fn return_only(return_node: u32) -> Self {
        Self {
            return_node: Some(return_node),
            locals: Vec::new(),
            saved_stage: None,
        }
    }

    /// Creates a plain-data [`CallFrame`] with explicit return node, locals, and saved stage.
    #[must_use]
    pub const fn new(
        return_node: Option<u32>,
        locals: Vec<(u32, Value)>,
        saved_stage: Option<StageStateSnapshot>,
    ) -> Self {
        Self {
            return_node,
            locals,
            saved_stage,
        }
    }
}

/// Plain-data export/import DTO for [`StoryMachine`].
///
/// Current execution position (`scene` and `anchor`) already lives in
/// [`vn_state::GameState`]; `StorySnapshot` captures the loaded program identity,
/// its canonical [`Program::content_hash`], the active subroutine `call_stack`
/// (with scoped locals and preserved stages), and the `ended` flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorySnapshot {
    /// Raw [`Id::raw`] of the [`Program`].
    pub program: u32,
    /// Deterministic 64-bit [`Program::content_hash`] at the time of export.
    pub program_hash: u64,
    /// Active subroutine [`CallFrame`]s on the call stack (bottom to top).
    pub call_stack: Vec<CallFrame>,
    /// Whether the program has terminated (explicitly or via implicit fall-off).
    pub ended: bool,
}

impl StorySnapshot {
    /// Exports a [`StoryMachine`] into a plain-data [`StorySnapshot`].
    #[must_use]
    pub fn from_machine(machine: &StoryMachine) -> Self {
        Self {
            program: machine.program().id().raw(),
            program_hash: machine.program().content_hash(),
            call_stack: machine.call_stack(),
            ended: machine.is_ended(),
        }
    }

    /// Strictly validates this snapshot against `program` and `max_call_depth`,
    /// returning the canonically normalized [`CallFrame`] list.
    ///
    /// Strictly rejects:
    /// - Raw `0` ([`Id::INVALID`]) in `program`, any `return_node`, any local variable key,
    ///   any `Value::Id(Id::INVALID)`, or any `saved_stage` ID
    /// - Program ID mismatch
    /// - Program content-hash mismatch (modified script under the same program ID)
    /// - Call-stack depth exceeding `max_call_depth`
    /// - Duplicate local variable IDs within a single frame
    /// - Any `return_node` not present in `program`
    pub fn validate(
        &self,
        program: &Program,
        max_call_depth: usize,
    ) -> Result<Vec<CallFrame>, StoryError> {
        let frames = self.validate_internal(program, max_call_depth, true)?;
        Ok(frames.iter().map(ActiveCallFrame::to_dto).collect())
    }

    /// Patch-tolerant validation against a potentially updated `program`.
    ///
    /// Unlike [`StorySnapshot::validate`], this method tolerates a different
    /// [`Program::content_hash`] (e.g., after a content patch inserts or edits nodes),
    /// while **still strictly rejecting**:
    /// - Program ID mismatch or invalid `0` IDs
    /// - Call-stack depth exceeding `max_call_depth`
    /// - Duplicate local variable IDs or invalid `Value::Id(Id::INVALID)` values
    /// - Corrupt `saved_stage` snapshots
    /// - Any `CallFrame::return_node` that was deleted from the patched `program`
    ///   ([`StoryError::UnknownNode`])
    pub fn validate_compatible(
        &self,
        program: &Program,
        max_call_depth: usize,
    ) -> Result<Vec<CallFrame>, StoryError> {
        let frames = self.validate_internal(program, max_call_depth, false)?;
        Ok(frames.iter().map(ActiveCallFrame::to_dto).collect())
    }

    pub(crate) fn validate_internal(
        &self,
        program: &Program,
        max_call_depth: usize,
        require_hash_match: bool,
    ) -> Result<Vec<ActiveCallFrame>, StoryError> {
        let program_id =
            Id::from_raw(self.program).ok_or(StoryError::InvalidSnapshotId { field: "program" })?;
        if program_id != program.id() {
            return Err(StoryError::ProgramMismatch {
                expected: program.id(),
                found: Some(program_id),
            });
        }
        if require_hash_match && self.program_hash != program.content_hash() {
            return Err(StoryError::ProgramHashMismatch {
                program: program.id(),
                expected: program.content_hash(),
                found: self.program_hash,
            });
        }
        if self.call_stack.len() > max_call_depth {
            return Err(StoryError::CallStackOverflow {
                node: None,
                max_depth: max_call_depth,
            });
        }

        let mut stack = Vec::with_capacity(self.call_stack.len());
        for (frame_index, frame) in self.call_stack.iter().enumerate() {
            let return_node = match frame.return_node {
                Some(raw) => {
                    let node_id = Id::from_raw(raw).ok_or(StoryError::InvalidSnapshotId {
                        field: "call_stack",
                    })?;
                    if !program.contains(node_id) {
                        return Err(StoryError::UnknownNode { node: node_id });
                    }
                    Some(node_id)
                }
                None => None,
            };

            let mut locals = BTreeMap::new();
            for (raw_var, value) in &frame.locals {
                let var_id = Id::from_raw(*raw_var).ok_or(StoryError::InvalidSnapshotId {
                    field: "call_stack.locals",
                })?;
                if matches!(value, Value::Id(id) if !id.is_valid()) {
                    return Err(StoryError::InvalidSnapshotId {
                        field: "call_stack.locals.value",
                    });
                }
                if locals.insert(var_id, value.clone()).is_some() {
                    return Err(StoryError::DuplicateSnapshotLocal {
                        frame_index,
                        var: var_id,
                    });
                }
            }

            let saved_stage = match &frame.saved_stage {
                Some(stage_snap) => Some(
                    stage_snap
                        .to_stage()
                        .map_err(|source| StoryError::State { node: None, source })?,
                ),
                None => None,
            };

            stack.push(ActiveCallFrame {
                return_node,
                locals,
                saved_stage,
            });
        }

        Ok(stack)
    }
}
