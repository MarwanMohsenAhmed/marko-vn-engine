//! Game clock (vn-core): day + phase of day.
//!
//! Generic on purpose: the engine knows days advance and phases
//! cycle; what a phase *means* (school hours, night events, weather
//! rolls) is game-pack rules. The WTS calendar (weekday names,
//! 30-day periods, weather) stays in the game layer and reads/writes
//! the same day counter through variables.

use crate::value::{Value, Variables};

/// Phase of day, in cycle order. Games may use a subset (e.g. only
/// Day/Night) by advancing two steps at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    Dawn,
    Day,
    Dusk,
    Night,
}

impl Phase {
    pub const ALL: [Phase; 4] = [Phase::Dawn, Phase::Day, Phase::Dusk, Phase::Night];

    pub fn next(self) -> Phase {
        match self {
            Phase::Dawn => Phase::Day,
            Phase::Day => Phase::Dusk,
            Phase::Dusk => Phase::Night,
            Phase::Night => Phase::Dawn,
        }
    }

    pub fn is_daytime(self) -> bool { matches!(self, Phase::Dawn | Phase::Day) }

    pub fn name(self) -> &'static str {
        match self {
            Phase::Dawn => "dawn",
            Phase::Day => "day",
            Phase::Dusk => "dusk",
            Phase::Night => "night",
        }
    }

    pub fn from_name(name: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|p| p.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub day: i64,
    pub phase: Phase,
}

impl Default for Clock {
    fn default() -> Self { Clock { day: 1, phase: Phase::Day } }
}

impl Clock {
    pub fn new(day: i64, phase: Phase) -> Self { Clock { day, phase } }

    /// Advance one phase; wrapping past Night starts the next day.
    /// Returns true when a new day began.
    pub fn advance_phase(&mut self) -> bool {
        self.phase = self.phase.next();
        if self.phase == Phase::Dawn {
            self.day += 1;
            true
        } else {
            false
        }
    }

    /// Advance `n` phases (negative is a no-op: time does not run
    /// backwards in a story). Returns how many new days began.
    pub fn advance_phases(&mut self, n: i64) -> i64 {
        let mut days = 0;
        for _ in 0..n.max(0) {
            if self.advance_phase() {
                days += 1;
            }
        }
        days
    }

    /// Jump to a phase later today, or tomorrow if it already passed.
    /// Returns true when the day rolled over.
    pub fn advance_to(&mut self, target: Phase) -> bool {
        let mut rolled = false;
        while self.phase != target {
            if self.advance_phase() {
                rolled = true;
            }
        }
        rolled
    }

    pub fn advance_days(&mut self, n: i64) {
        self.day += n.max(0);
    }

    /// Persist into the variable store under `<prefix>.day` /
    /// `<prefix>.phase`, so saves carry the clock with everything
    /// else. The game layer picks the prefix.
    pub fn write_vars(&self, vars: &mut Variables, prefix: &str) {
        vars.set(format!("{prefix}.day"), self.day);
        vars.set(format!("{prefix}.phase"), self.phase.name());
    }

    /// Read back; missing/invalid entries fall back to day 1, Day.
    pub fn read_vars(vars: &Variables, prefix: &str) -> Clock {
        let day = match vars.get(&format!("{prefix}.day")) {
            Some(Value::Int(n)) => *n,
            _ => 1,
        };
        let phase = match vars.get(&format!("{prefix}.phase")) {
            Some(Value::Str(s)) => Phase::from_name(s).unwrap_or(Phase::Day),
            _ => Phase::Day,
        };
        Clock { day, phase }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_cycle_rolls_day() {
        let mut clock = Clock::new(1, Phase::Day);
        assert!(!clock.advance_phase()); // dusk
        assert_eq!(clock.phase, Phase::Dusk);
        assert!(!clock.advance_phase()); // night
        assert!(clock.advance_phase()); // dawn, day 2
        assert_eq!((clock.day, clock.phase), (2, Phase::Dawn));
    }

    #[test]
    fn advance_phases_counts_days() {
        let mut clock = Clock::new(3, Phase::Night);
        assert_eq!(clock.advance_phases(9), 3);
        assert_eq!((clock.day, clock.phase), (6, Phase::Dawn));
        assert_eq!(clock.advance_phases(-5), 0);
        assert_eq!(clock.day, 6);
    }

    #[test]
    fn advance_to_same_or_later() {
        let mut clock = Clock::new(1, Phase::Day);
        assert!(!clock.advance_to(Phase::Day));
        assert!(!clock.advance_to(Phase::Night));
        assert_eq!((clock.day, clock.phase), (1, Phase::Night));
        assert!(clock.advance_to(Phase::Day)); // tomorrow
        assert_eq!((clock.day, clock.phase), (2, Phase::Day));
    }

    #[test]
    fn vars_round_trip() {
        let mut vars = Variables::new();
        Clock::new(14, Phase::Night).write_vars(&mut vars, "clock");
        assert_eq!(Clock::read_vars(&vars, "clock"), Clock::new(14, Phase::Night));
        assert_eq!(Clock::read_vars(&Variables::new(), "clock"), Clock::default());
    }
}
