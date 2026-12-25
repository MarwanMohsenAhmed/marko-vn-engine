//! Versioned, pure, step-by-step payload migration framework.
//!
//! Migrations transform a parsed [`JsonValue`] one version at a time
//! (`v(n) -> v(n+1) -> ... -> CURRENT_FORMAT_VERSION`). Each step is a pure
//! function, total over its input domain, and separately testable.

use std::collections::BTreeMap;

use crate::envelope::{SaveKind, CURRENT_FORMAT_VERSION};
use crate::error::{Result, SaveError, SchemaErrorKind};
use crate::json::JsonValue;

/// A pure migration step transforming a parsed payload from `v(n)` to `v(n+1)`.
pub type MigrationFn = fn(JsonValue) -> Result<JsonValue>;

/// Registry of sequential payload migration steps (`v(n) -> v(n+1)`).
///
/// Production code uses [`MigrationChain::standard`], which currently contains
/// no steps because `v1` is the initial production save format. Tests and future
/// engine versions register explicit `v(n) -> v(n+1)` steps.
#[derive(Debug, Clone, Default)]
pub struct MigrationChain {
    steps: BTreeMap<(SaveKind, u32), MigrationFn>,
}

impl MigrationChain {
    /// Returns the standard production migration chain for [`CURRENT_FORMAT_VERSION`].
    #[must_use]
    pub fn standard() -> Self {
        Self::default()
    }

    /// Registers a migration step from `from_version` to `from_version + 1` for `kind`.
    ///
    /// Returns an error if `from_version >= CURRENT_FORMAT_VERSION`.
    pub fn register(
        &mut self,
        kind: SaveKind,
        from_version: u32,
        migrate: MigrationFn,
    ) -> Result<()> {
        if from_version >= CURRENT_FORMAT_VERSION {
            return Err(SaveError::UnsupportedVersion {
                version: from_version,
                current: CURRENT_FORMAT_VERSION,
            });
        }
        self.steps.insert((kind, from_version), migrate);
        Ok(())
    }

    /// Returns `true` if `version` is [`CURRENT_FORMAT_VERSION`] or has a complete
    /// step-by-step migration chain to [`CURRENT_FORMAT_VERSION`].
    #[must_use]
    pub fn can_migrate(&self, kind: SaveKind, version: u32) -> bool {
        if version == CURRENT_FORMAT_VERSION {
            return true;
        }
        if version > CURRENT_FORMAT_VERSION {
            return false;
        }
        (version..CURRENT_FORMAT_VERSION).all(|v| self.steps.contains_key(&(kind, v)))
    }

    /// Runs registered migration steps sequentially from `start_version` up to
    /// [`CURRENT_FORMAT_VERSION`].
    ///
    /// Rejects future versions (`start_version > CURRENT_FORMAT_VERSION`) and
    /// any version without a complete chain with [`SaveError::UnsupportedVersion`].
    pub fn migrate_to_current(
        &self,
        kind: SaveKind,
        start_version: u32,
        mut payload: JsonValue,
    ) -> Result<JsonValue> {
        if start_version == CURRENT_FORMAT_VERSION {
            return Ok(payload);
        }
        if !self.can_migrate(kind, start_version) {
            return Err(SaveError::UnsupportedVersion {
                version: start_version,
                current: CURRENT_FORMAT_VERSION,
            });
        }

        for from_version in start_version..CURRENT_FORMAT_VERSION {
            let to_version = from_version + 1;
            let step =
                *self
                    .steps
                    .get(&(kind, from_version))
                    .ok_or(SaveError::UnsupportedVersion {
                        version: from_version,
                        current: CURRENT_FORMAT_VERSION,
                    })?;

            payload = step(payload).map_err(|err| SaveError::MigrationFailed {
                from_version,
                to_version,
                source: Box::new(err),
            })?;

            // Verify the step actually updated the payload's version field.
            let actual_version = match &payload {
                JsonValue::Object(map) => match map.get("version") {
                    Some(JsonValue::Int(v)) => u32::try_from(*v).ok(),
                    _ => None,
                },
                _ => None,
            };
            if actual_version != Some(to_version) {
                return Err(SaveError::MigrationFailed {
                    from_version,
                    to_version,
                    source: Box::new(SaveError::Schema(SchemaErrorKind::InvalidValue {
                        field: "version",
                        reason: "migration step did not advance payload version",
                    })),
                });
            }
        }

        Ok(payload)
    }
}
