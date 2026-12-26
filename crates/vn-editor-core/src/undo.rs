//! Authoring undo/redo command stack (strictly separate from `vn-runtime` gameplay rollback).

use std::collections::VecDeque;

/// Default maximum authoring undo entries retained per workspace.
pub const DEFAULT_UNDO_CAPACITY: usize = 200;

/// Reversible authoring command editing workspace documents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorCommand {
    /// Edit a single translation cell `(key, locale)` from `before` to `after`.
    EditI18nCell {
        /// Localization key.
        key: String,
        /// Target BCP-47 locale code (e.g. `"ar"`, `"en"`, `"fr"`, `"zh-Hans"`).
        locale: String,
        /// Previous text value (`None` if key was absent in this locale).
        before: Option<String>,
        /// New text value (`None` removes the key from this locale).
        after: Option<String>,
    },
    /// Add a new locale column to the project.
    AddLocale {
        /// Normalized BCP-47 locale code (e.g. `"fr"`, `"zh-Hans"`).
        locale: String,
    },
    /// Add a new empty key across the project's default locale.
    AddI18nKey {
        /// Dotted localization key.
        key: String,
        /// Locale where the initial entry is created.
        locale: String,
        /// Initial text value.
        value: String,
    },
    /// Replace a raw project text/JSON file buffer in memory (e.g. story/graph/catalog edit).
    EditTextBuffer {
        /// Project-relative path (forward slashes).
        rel_path: String,
        /// Previous file content.
        before: String,
        /// Updated file content.
        after: String,
    },
}

impl EditorCommand {
    /// Human-readable short description for undo/redo menu labels.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::EditI18nCell { key, locale, .. } => format!("Edit {key} [{locale}]"),
            Self::AddLocale { locale } => format!("Add locale {locale}"),
            Self::AddI18nKey { key, .. } => format!("Add key {key}"),
            Self::EditTextBuffer { rel_path, .. } => format!("Edit {rel_path}"),
        }
    }

    /// Returns the inverse command that undoes `self`.
    #[must_use]
    pub fn inverse(&self) -> Self {
        match self {
            Self::EditI18nCell {
                key,
                locale,
                before,
                after,
            } => Self::EditI18nCell {
                key: key.clone(),
                locale: locale.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Self::AddLocale { locale } => Self::AddLocale {
                locale: locale.clone(),
            },
            Self::AddI18nKey { key, locale, value } => Self::EditI18nCell {
                key: key.clone(),
                locale: locale.clone(),
                before: Some(value.clone()),
                after: None,
            },
            Self::EditTextBuffer {
                rel_path,
                before,
                after,
            } => Self::EditTextBuffer {
                rel_path: rel_path.clone(),
                before: after.clone(),
                after: before.clone(),
            },
        }
    }
}

/// Bounded authoring undo/redo stack with optional adjacent-edit coalescing.
#[derive(Debug, Clone)]
pub struct UndoStack {
    capacity: usize,
    undo: VecDeque<EditorCommand>,
    redo: Vec<EditorCommand>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_UNDO_CAPACITY)
    }
}

impl UndoStack {
    /// Creates an undo stack holding at most `capacity` entries (clamped to `>= 1`).
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            undo: VecDeque::with_capacity(cap.min(64)),
            redo: Vec::new(),
        }
    }

    /// Pushes a committed command, clearing redo history and coalescing consecutive
    /// edits to the same cell or text buffer.
    pub fn push(&mut self, cmd: EditorCommand) {
        self.redo.clear();
        if let Some(last) = self.undo.back_mut() {
            match (last, &cmd) {
                (
                    EditorCommand::EditI18nCell {
                        key: lk,
                        locale: ll,
                        after: la,
                        ..
                    },
                    EditorCommand::EditI18nCell {
                        key: nk,
                        locale: nl,
                        after: na,
                        ..
                    },
                ) if lk == nk && ll == nl => {
                    *la = na.clone();
                    return;
                }
                (
                    EditorCommand::EditTextBuffer {
                        rel_path: lp,
                        after: la,
                        ..
                    },
                    EditorCommand::EditTextBuffer {
                        rel_path: np,
                        after: na,
                        ..
                    },
                ) if lp == np => {
                    *la = na.clone();
                    return;
                }
                _ => {}
            }
        }
        if self.undo.len() == self.capacity {
            self.undo.pop_front();
        }
        self.undo.push_back(cmd);
    }

    /// Pops the last command to undo, moving it onto the redo stack.
    pub fn pop_undo(&mut self) -> Option<EditorCommand> {
        let cmd = self.undo.pop_back()?;
        self.redo.push(cmd.clone());
        Some(cmd)
    }

    /// Pops the last undone command to redo, moving it back onto the undo stack.
    pub fn pop_redo(&mut self) -> Option<EditorCommand> {
        let cmd = self.redo.pop()?;
        self.undo.push_back(cmd.clone());
        Some(cmd)
    }

    /// Whether at least one command can be undone.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether at least one command can be redone.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Number of undo entries available.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Number of redo entries available.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Clears both undo and redo stacks.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}
