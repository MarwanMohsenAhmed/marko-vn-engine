//! Presentation-only transition animations, character auto-dimming, and
//! Skip-Read / Auto-Advance playback assist (`Sprints 4 & 5`).
//!
//! Strictly presentation-side: never touches `GameState::state_hash()` or rollback.

use std::collections::BTreeSet;

/// Built-in scene & sprite transition effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    /// Instant cut.
    None,
    /// Fade from/to black.
    Fade,
    /// Cross-dissolve alpha blend.
    Dissolve,
    /// Slide in from the left edge.
    SlideLeft,
    /// Slide in from the right edge.
    SlideRight,
    /// Short horizontal camera shake.
    Shake,
    /// Subtle zoom-in focus punch.
    Zoom,
}

/// Sampled transform values produced by [`TransitionPlayer::sample`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionSample {
    /// Opacity multiplier in `0.0..=1.0`.
    pub alpha: f32,
    /// Horizontal offset in logical pixels.
    pub offset_x: f32,
    /// Vertical offset in logical pixels.
    pub offset_y: f32,
    /// Uniform scale multiplier (`1.0` = neutral).
    pub scale: f32,
}

impl Default for TransitionSample {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
        }
    }
}

/// Deterministic `dt_ms`-driven transition playback state.
#[derive(Debug, Clone)]
pub struct TransitionPlayer {
    kind: TransitionKind,
    elapsed_ms: u32,
    duration_ms: u32,
}

impl Default for TransitionPlayer {
    fn default() -> Self {
        Self {
            kind: TransitionKind::None,
            elapsed_ms: 0,
            duration_ms: 0,
        }
    }
}

impl TransitionPlayer {
    /// Starts a new transition lasting `duration_ms`.
    pub fn trigger(&mut self, kind: TransitionKind, duration_ms: u32) {
        self.kind = kind;
        self.elapsed_ms = 0;
        self.duration_ms = duration_ms.max(1);
    }

    /// Advances playback by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32) {
        if self.kind != TransitionKind::None && self.elapsed_ms < self.duration_ms {
            self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms).min(self.duration_ms);
        }
    }

    /// Normalized progress `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.kind == TransitionKind::None || self.duration_ms == 0 {
            1.0
        } else {
            (self.elapsed_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
        }
    }

    /// Returns `true` when the transition has reached completion.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.kind == TransitionKind::None || self.elapsed_ms >= self.duration_ms
    }

    /// Samples visual transform values at the current progress.
    #[must_use]
    pub fn sample(&self) -> TransitionSample {
        let t = self.progress();
        let ease = t * t * (3.0 - 2.0 * t); // smoothstep
        match self.kind {
            TransitionKind::None => TransitionSample::default(),
            TransitionKind::Fade | TransitionKind::Dissolve => TransitionSample {
                alpha: ease,
                ..TransitionSample::default()
            },
            TransitionKind::SlideLeft => TransitionSample {
                alpha: ease,
                offset_x: -(1.0 - ease) * 160.0,
                ..TransitionSample::default()
            },
            TransitionKind::SlideRight => TransitionSample {
                alpha: ease,
                offset_x: (1.0 - ease) * 160.0,
                ..TransitionSample::default()
            },
            TransitionKind::Shake => {
                let amp = (1.0 - t) * 14.0;
                let wave = (t * std::f32::consts::TAU * 5.0).sin();
                TransitionSample {
                    offset_x: amp * wave,
                    ..TransitionSample::default()
                }
            }
            TransitionKind::Zoom => TransitionSample {
                alpha: ease,
                scale: 1.0 + (1.0 - ease) * 0.08,
                ..TransitionSample::default()
            },
        }
    }
}

/// Computes character portrait opacity for Ren'Py-style active-speaker auto-dimming.
#[must_use]
pub const fn speaker_dim_opacity(is_speaker: bool, visible_actor_count: usize) -> f32 {
    if is_speaker || visible_actor_count <= 1 {
        1.0
    } else {
        0.65
    }
}

/// Deterministic **Skip Read** and **Auto-Advance** helper (presentation-side).
#[derive(Debug, Clone)]
pub struct PlaybackAssist {
    read_nodes: BTreeSet<String>,
    /// Whether `Auto-Advance` is toggled on.
    pub auto_advance: bool,
    /// Whether `Skip Read` mode is toggled on.
    pub skip_read: bool,
    /// Delay before auto-advancing in milliseconds.
    pub auto_delay_ms: u32,
    wait_accum_ms: u32,
}

impl Default for PlaybackAssist {
    fn default() -> Self {
        Self {
            read_nodes: BTreeSet::new(),
            auto_advance: false,
            skip_read: false,
            auto_delay_ms: 2500,
            wait_accum_ms: 0,
        }
    }
}

impl PlaybackAssist {
    /// Marks a resting story node ID as seen by the player.
    pub fn mark_read(&mut self, node_id: impl Into<String>) {
        self.read_nodes.insert(node_id.into());
        self.wait_accum_ms = 0;
    }

    /// Returns `true` if `node_id` has previously been seen.
    #[must_use]
    pub fn is_read(&self, node_id: &str) -> bool {
        self.read_nodes.contains(node_id)
    }

    /// Total unique read nodes tracked.
    #[must_use]
    pub fn read_count(&self) -> usize {
        self.read_nodes.len()
    }

    /// Advances playback timers and returns `true` if the host should trigger `Continue`.
    pub fn should_advance(&mut self, active_node: Option<&str>, dt_ms: u32) -> bool {
        if self.skip_read {
            if let Some(id) = active_node {
                if self.is_read(id) {
                    return true;
                }
            }
        }
        if self.auto_advance {
            self.wait_accum_ms = self.wait_accum_ms.saturating_add(dt_ms);
            if self.wait_accum_ms >= self.auto_delay_ms {
                self.wait_accum_ms = 0;
                return true;
            }
        }
        false
    }
}
