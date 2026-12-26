//! Strongly typed validation and execution errors for `vn-story`.

use std::fmt;

use vn_core::Id;

/// Validation error returned when constructing a [`crate::Program`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramError {
    /// The program contains zero instruction nodes.
    EmptyProgram,
    /// An [`Id::INVALID`] (`0`) value was supplied for a required or present identifier.
    InvalidId {
        /// Name of the field containing the invalid identifier.
        field: &'static str,
        /// Optional node context where the invalid identifier appeared.
        node: Option<Id>,
    },
    /// Two or more nodes share the same authored node [`Id`].
    DuplicateNodeId {
        /// The duplicated node identifier.
        node: Id,
    },
    /// Two or more label entries share the same label [`Id`].
    DuplicateLabel {
        /// The duplicated label identifier.
        label: Id,
    },
    /// A [`crate::LabelDef`] lists the same formal parameter [`Id`] more than once.
    DuplicateParam {
        /// The label containing the duplicate parameter.
        label: Id,
        /// The duplicated parameter variable identifier.
        param: Id,
    },
    /// A label definition points to a node [`Id`] that does not exist in the program.
    UnresolvedLabelTarget {
        /// The label being defined.
        label: Id,
        /// The missing target node identifier.
        node: Id,
    },
    /// A jump, call, switch, menu option, or entry point references an undefined label [`Id`].
    UnresolvedLabel {
        /// The missing label identifier.
        label: Id,
        /// Optional node containing the unresolved reference (`None` for entry label).
        node: Option<Id>,
    },
    /// A `Call`, `Jump`, `JumpIf`, `Switch`, `MenuOption`, or entry label did not match
    /// the target [`crate::LabelDef`]'s parameter count.
    ParamMismatch {
        /// Node containing the call or jump (`None` for an entry label with parameters).
        node: Option<Id>,
        /// Target label identifier.
        label: Id,
        /// Number of formal parameters declared on `label`.
        expected: usize,
        /// Number of arguments supplied at the call/jump site.
        provided: usize,
    },
    /// A [`crate::Instruction::Menu`] node has zero authored options.
    EmptyMenu {
        /// The menu node identifier.
        node: Id,
    },
    /// A [`crate::Instruction::Switch`] node has zero authored cases.
    EmptySwitch {
        /// The switch node identifier.
        node: Id,
    },
}

impl fmt::Display for ProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyProgram => f.write_str("program must contain at least one node"),
            Self::InvalidId { field, node } => match node {
                Some(n) => write!(f, "invalid Id(0) in field '{field}' at node {n}"),
                None => write!(f, "invalid Id(0) in field '{field}'"),
            },
            Self::DuplicateNodeId { node } => write!(f, "duplicate node id {node}"),
            Self::DuplicateLabel { label } => write!(f, "duplicate label id {label}"),
            Self::DuplicateParam { label, param } => {
                write!(f, "duplicate parameter {param} on label {label}")
            }
            Self::UnresolvedLabelTarget { label, node } => {
                write!(f, "label {label} targets missing node {node}")
            }
            Self::UnresolvedLabel { label, node } => match node {
                Some(n) => write!(f, "unresolved label {label} referenced at node {n}"),
                None => write!(f, "unresolved entry label {label}"),
            },
            Self::ParamMismatch {
                node,
                label,
                expected,
                provided,
            } => match node {
                Some(n) => write!(
                    f,
                    "parameter count mismatch for label {label} at node {n}: expected {expected}, provided {provided}"
                ),
                None => write!(
                    f,
                    "parameter count mismatch for entry label {label}: expected {expected}, provided {provided}"
                ),
            },
            Self::EmptyMenu { node } => write!(f, "menu at node {node} has zero options"),
            Self::EmptySwitch { node } => write!(f, "switch at node {node} has zero cases"),
        }
    }
}

impl std::error::Error for ProgramError {}

/// Runtime execution and snapshot-import error for [`crate::StoryMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryError {
    /// Configured step limit was zero.
    InvalidStepLimit,
    /// Configured call-stack depth limit was zero.
    InvalidMaxCallDepth,
    /// State or snapshot program ID does not match the machine's loaded [`crate::Program`].
    ProgramMismatch {
        /// Expected program identifier.
        expected: Id,
        /// Actual scene/program identifier found in state or snapshot.
        found: Option<Id>,
    },
    /// Snapshot content hash does not match [`crate::Program::content_hash`].
    ProgramHashMismatch {
        /// Program identifier shared by the snapshot and program.
        program: Id,
        /// Expected hash of the loaded program.
        expected: u64,
        /// Hash recorded in the snapshot.
        found: u64,
    },
    /// State anchor or snapshot call-stack entry refers to a node not present in the program.
    UnknownNode {
        /// The unknown node identifier.
        node: Id,
    },
    /// Snapshot contained raw identifier `0` ([`Id::INVALID`]).
    InvalidSnapshotId {
        /// Which snapshot field contained `0`.
        field: &'static str,
    },
    /// Snapshot call frame contained a duplicate local variable identifier.
    DuplicateSnapshotLocal {
        /// 0-based index of the call frame in `StorySnapshot::call_stack`.
        frame_index: usize,
        /// Duplicated local variable identifier.
        var: Id,
    },
    /// Call-stack depth exceeded the configured cap during execution or snapshot import.
    CallStackOverflow {
        /// Node executing `Call`, or `None` during snapshot validation.
        node: Option<Id>,
        /// Configured maximum call-stack depth.
        max_depth: usize,
    },
    /// `Instruction::Let` executed when no subroutine call frame was active.
    NoActiveCallFrame {
        /// Node executing `Let`.
        node: Id,
    },
    /// A single `advance` step exceeded the configured instruction limit.
    StepLimitExceeded {
        /// Configured step limit.
        limit: usize,
        /// Node being processed when the limit was reached.
        node: Id,
    },
    /// Caller supplied an [`crate::Input`] incompatible with the current resting frame.
    InvalidInput {
        /// Current resting node (`None` if the program has not started).
        node: Option<Id>,
        /// Description of the expected input.
        expected: &'static str,
        /// Description of the received input.
        received: &'static str,
    },
    /// `advance` was called after the program had already ended.
    ProgramEnded {
        /// Terminal node where the program ended (`None` for implicit fall-off termination).
        node: Option<Id>,
    },
    /// All options on a `Menu` evaluated to false, leaving zero visible choices.
    NoVisibleOptions {
        /// Menu node identifier.
        node: Id,
    },
    /// `Input::Choose(index)` was outside the range of currently visible options.
    ChoiceOutOfRange {
        /// Menu node identifier.
        node: Id,
        /// Requested visible option index.
        index: usize,
        /// Number of visible options available.
        visible_count: usize,
    },
    /// Expression evaluation or variable mutation failed at a specific node.
    Eval {
        /// Node where evaluation failed.
        node: Id,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// A state or profile operation returned a `vn-core` error.
    State {
        /// Optional node context.
        node: Option<Id>,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
}

impl fmt::Display for StoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidStepLimit => f.write_str("step limit must be at least 1"),
            Self::InvalidMaxCallDepth => f.write_str("max call depth must be at least 1"),
            Self::ProgramMismatch { expected, found } => match found {
                Some(actual) => write!(f, "program mismatch: expected {expected}, found {actual}"),
                None => write!(f, "program mismatch: expected {expected}, found none"),
            },
            Self::ProgramHashMismatch {
                program,
                expected,
                found,
            } => write!(
                f,
                "program {program} content hash mismatch: expected 0x{expected:016x}, found 0x{found:016x}"
            ),
            Self::UnknownNode { node } => write!(f, "unknown node {node} in program"),
            Self::InvalidSnapshotId { field } => {
                write!(f, "snapshot field '{field}' contains invalid Id(0)")
            }
            Self::DuplicateSnapshotLocal { frame_index, var } => write!(
                f,
                "snapshot call frame {frame_index} contains duplicate local variable {var}"
            ),
            Self::CallStackOverflow { node, max_depth } => match node {
                Some(n) => write!(
                    f,
                    "call stack depth limit ({max_depth}) exceeded at node {n}"
                ),
                None => write!(f, "call stack depth limit ({max_depth}) exceeded"),
            },
            Self::NoActiveCallFrame { node } => write!(
                f,
                "local binding `Let` at node {node} requires an active subroutine call frame"
            ),
            Self::StepLimitExceeded { limit, node } => {
                write!(f, "step limit ({limit}) exceeded at node {node}")
            }
            Self::InvalidInput {
                node,
                expected,
                received,
            } => match node {
                Some(n) => write!(
                    f,
                    "invalid input at node {n}: expected {expected}, received {received}"
                ),
                None => write!(
                    f,
                    "invalid input before program start: expected {expected}, received {received}"
                ),
            },
            Self::ProgramEnded { node } => match node {
                Some(n) => write!(f, "program has already ended at node {n}"),
                None => f.write_str("program has already ended"),
            },
            Self::NoVisibleOptions { node } => {
                write!(f, "menu at node {node} has zero visible options")
            }
            Self::ChoiceOutOfRange {
                node,
                index,
                visible_count,
            } => write!(
                f,
                "choice index {index} out of range at menu node {node} ({visible_count} visible)"
            ),
            Self::Eval { node, source } => {
                write!(f, "evaluation error at node {node}: {source}")
            }
            Self::State { node, source } => match node {
                Some(n) => write!(f, "state error at node {n}: {source}"),
                None => write!(f, "state error: {source}"),
            },
        }
    }
}

impl std::error::Error for StoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Eval { source, .. } | Self::State { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn display_and_source_cover_all_error_variants() {
        let prog_errors = [
            ProgramError::EmptyProgram,
            ProgramError::InvalidId {
                field: "program_id",
                node: None,
            },
            ProgramError::InvalidId {
                field: "text",
                node: Some(id(1)),
            },
            ProgramError::DuplicateNodeId { node: id(2) },
            ProgramError::DuplicateLabel { label: id(3) },
            ProgramError::DuplicateParam {
                label: id(3),
                param: id(9),
            },
            ProgramError::UnresolvedLabelTarget {
                label: id(3),
                node: id(4),
            },
            ProgramError::UnresolvedLabel {
                label: id(5),
                node: Some(id(1)),
            },
            ProgramError::UnresolvedLabel {
                label: id(5),
                node: None,
            },
            ProgramError::ParamMismatch {
                node: Some(id(1)),
                label: id(3),
                expected: 2,
                provided: 1,
            },
            ProgramError::ParamMismatch {
                node: None,
                label: id(3),
                expected: 1,
                provided: 0,
            },
            ProgramError::EmptyMenu { node: id(6) },
            ProgramError::EmptySwitch { node: id(7) },
        ];
        for err in prog_errors {
            assert!(!err.to_string().is_empty());
        }

        let story_errors = [
            StoryError::InvalidStepLimit,
            StoryError::InvalidMaxCallDepth,
            StoryError::ProgramMismatch {
                expected: id(1),
                found: Some(id(2)),
            },
            StoryError::ProgramMismatch {
                expected: id(1),
                found: None,
            },
            StoryError::ProgramHashMismatch {
                program: id(1),
                expected: 0x1111,
                found: 0x2222,
            },
            StoryError::UnknownNode { node: id(9) },
            StoryError::InvalidSnapshotId { field: "program" },
            StoryError::DuplicateSnapshotLocal {
                frame_index: 0,
                var: id(5),
            },
            StoryError::CallStackOverflow {
                node: Some(id(4)),
                max_depth: 256,
            },
            StoryError::CallStackOverflow {
                node: None,
                max_depth: 256,
            },
            StoryError::NoActiveCallFrame { node: id(14) },
            StoryError::StepLimitExceeded {
                limit: 100,
                node: id(7),
            },
            StoryError::InvalidInput {
                node: Some(id(8)),
                expected: "Choose",
                received: "Continue",
            },
            StoryError::InvalidInput {
                node: None,
                expected: "Continue",
                received: "Choose",
            },
            StoryError::ProgramEnded { node: Some(id(10)) },
            StoryError::ProgramEnded { node: None },
            StoryError::NoVisibleOptions { node: id(11) },
            StoryError::ChoiceOutOfRange {
                node: id(11),
                index: 3,
                visible_count: 2,
            },
            StoryError::Eval {
                node: id(12),
                source: vn_core::Error::DivisionByZero,
            },
            StoryError::State {
                node: Some(id(13)),
                source: vn_core::Error::IntegerOverflow,
            },
            StoryError::State {
                node: None,
                source: vn_core::Error::IntegerOverflow,
            },
        ];
        for err in &story_errors {
            assert!(!err.to_string().is_empty());
        }
        assert!(story_errors[18].source().is_some());
        assert!(story_errors[19].source().is_some());
        assert!(story_errors[0].source().is_none());
    }
}
