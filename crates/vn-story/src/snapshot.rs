//! Plain-data [`StorySnapshot`] DTO for downstream persistence (`vn-save`).
//!
//! Uses only primitive Rust types (`u32`, `u64`, `Vec<u32>`) so downstream
//! serialization layers can encode snapshots in any format without `vn-story`
//! depending on `serde` or I/O crates.

use vn_core::Id;

use crate::error::StoryError;
use crate::machine::StoryMachine;
use crate::program::Program;

/// Plain-data export/import DTO for [`StoryMachine`].
///
/// Current execution position (`scene` and `anchor`) already lives in
/// [`vn_state::GameState`]; `StorySnapshot` captures the loaded program identity,
/// its canonical [`Program::content_hash`], and the active subroutine `call_stack`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorySnapshot {
    /// Raw [`Id::raw`] of the [`Program`].
    pub program: u32,
    /// Deterministic 64-bit [`Program::content_hash`] at the time of export.
    pub program_hash: u64,
    /// Raw [`Id::raw`] return node IDs on the call stack (bottom to top).
    pub call_stack: Vec<u32>,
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
            call_stack: machine.call_stack().iter().map(|id| id.raw()).collect(),
            ended: machine.is_ended(),
        }
    }

    /// Validates this snapshot against `program` and `max_call_depth`, returning
    /// the validated return-node call stack.
    ///
    /// Strictly rejects:
    /// - Raw `0` ([`Id::INVALID`]) in `program` or `call_stack`
    /// - Program ID mismatch
    /// - Program content-hash mismatch (modified script under the same program ID)
    /// - Call-stack depth exceeding `max_call_depth`
    /// - Any call-stack node ID not present in `program`
    pub fn validate(
        &self,
        program: &Program,
        max_call_depth: usize,
    ) -> Result<Vec<Id>, StoryError> {
        let program_id =
            Id::from_raw(self.program).ok_or(StoryError::InvalidSnapshotId { field: "program" })?;
        if program_id != program.id() {
            return Err(StoryError::ProgramMismatch {
                expected: program.id(),
                found: Some(program_id),
            });
        }
        if self.program_hash != program.content_hash() {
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
        for &raw in &self.call_stack {
            let node_id = Id::from_raw(raw).ok_or(StoryError::InvalidSnapshotId {
                field: "call_stack",
            })?;
            if !program.contains(node_id) {
                return Err(StoryError::UnknownNode { node: node_id });
            }
            stack.push(node_id);
        }

        Ok(stack)
    }
}
