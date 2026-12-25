//! Logical, deterministic game clock with zero wall-clock access.

use std::fmt;

use crate::error::{Error, Result};

/// Number of logical minutes in a single game day (`24 * 60`).
pub const MINUTES_PER_DAY: u64 = 1_440;

/// Number of logical minutes in an hour.
pub const MINUTES_PER_HOUR: u64 = 60;

/// Logical simulation clock storing total elapsed minutes as `u64`.
///
/// Day `1`, `00:00` corresponds to `0` elapsed minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Clock {
    total_minutes: u64,
}

impl Clock {
    /// Creates a clock starting at Day 1, 00:00 (`0` elapsed minutes).
    #[must_use]
    pub const fn new() -> Self {
        Self { total_minutes: 0 }
    }

    /// Restores a clock from a saved total elapsed minute count.
    #[must_use]
    pub const fn from_total_minutes(total_minutes: u64) -> Self {
        Self { total_minutes }
    }

    /// Constructs a clock from a 1-based `day`, `hour` (`0..=23`), and `minute` (`0..=59`).
    pub fn from_day_time(day: u64, hour: u8, minute: u8) -> Result<Self> {
        if day == 0 {
            return Err(Error::InvalidArgument {
                message: "day is 1-based and must be >= 1".to_string(),
            });
        }
        if hour >= 24 {
            return Err(Error::InvalidArgument {
                message: format!("hour must be in 0..=23, got {hour}"),
            });
        }
        if minute >= 60 {
            return Err(Error::InvalidArgument {
                message: format!("minute must be in 0..=59, got {minute}"),
            });
        }
        let day_offset = (day - 1)
            .checked_mul(MINUTES_PER_DAY)
            .ok_or(Error::IntegerOverflow)?;
        let time_of_day = u64::from(hour) * MINUTES_PER_HOUR + u64::from(minute);
        let total_minutes = day_offset
            .checked_add(time_of_day)
            .ok_or(Error::IntegerOverflow)?;
        Ok(Self { total_minutes })
    }

    /// Returns total elapsed minutes since Day 1, 00:00 (for save files).
    #[must_use]
    pub const fn total_minutes(&self) -> u64 {
        self.total_minutes
    }

    /// Advances the clock by `minutes`, returning [`Error::IntegerOverflow`] on overflow.
    pub fn advance(&mut self, minutes: u64) -> Result<()> {
        self.total_minutes = self
            .total_minutes
            .checked_add(minutes)
            .ok_or(Error::IntegerOverflow)?;
        Ok(())
    }

    /// Returns the 1-based day number (`1` at `0` elapsed minutes).
    #[must_use]
    pub const fn day(&self) -> u64 {
        (self.total_minutes / MINUTES_PER_DAY) + 1
    }

    /// Returns elapsed minutes within the current day (`0..=1439`).
    #[must_use]
    pub const fn minute_of_day(&self) -> u16 {
        (self.total_minutes % MINUTES_PER_DAY) as u16
    }

    /// Returns the hour of the current day (`0..=23`).
    #[must_use]
    pub const fn hour(&self) -> u8 {
        (self.minute_of_day() / 60) as u8
    }

    /// Returns the minute of the current hour (`0..=59`).
    #[must_use]
    pub const fn minute(&self) -> u8 {
        (self.minute_of_day() % 60) as u8
    }
}

impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Day {} {:02}:{:02}",
            self.day(),
            self.hour(),
            self.minute()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_start_advance_and_rollover() {
        let mut clock = Clock::new();
        assert_eq!(clock.total_minutes(), 0);
        assert_eq!(clock.day(), 1);
        assert_eq!(clock.minute_of_day(), 0);
        assert_eq!(clock.hour(), 0);
        assert_eq!(clock.minute(), 0);
        assert_eq!(clock.to_string(), "Day 1 00:00");

        clock.advance(95).unwrap();
        assert_eq!(clock.day(), 1);
        assert_eq!(clock.hour(), 1);
        assert_eq!(clock.minute(), 35);
        assert_eq!(clock.minute_of_day(), 95);

        clock.advance(1_440).unwrap();
        assert_eq!(clock.day(), 2);
        assert_eq!(clock.hour(), 1);
        assert_eq!(clock.minute(), 35);
    }

    #[test]
    fn clock_overflow_is_error_not_panic() {
        let mut clock = Clock::from_total_minutes(u64::MAX - 10);
        assert_eq!(clock.advance(11), Err(Error::IntegerOverflow));
        // Unchanged on error.
        assert_eq!(clock.total_minutes(), u64::MAX - 10);
        clock.advance(10).unwrap();
        assert_eq!(clock.total_minutes(), u64::MAX);
        // day() does not overflow even at u64::MAX.
        assert_eq!(clock.day(), (u64::MAX / MINUTES_PER_DAY) + 1);
    }

    #[test]
    fn clock_from_day_time_and_roundtrip() {
        let clock = Clock::from_day_time(3, 14, 45).unwrap();
        assert_eq!(clock.day(), 3);
        assert_eq!(clock.hour(), 14);
        assert_eq!(clock.minute(), 45);
        assert_eq!(Clock::from_total_minutes(clock.total_minutes()), clock);

        assert!(matches!(
            Clock::from_day_time(0, 0, 0),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            Clock::from_day_time(1, 24, 0),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            Clock::from_day_time(1, 0, 60),
            Err(Error::InvalidArgument { .. })
        ));
        assert_eq!(
            Clock::from_day_time(u64::MAX, 0, 0),
            Err(Error::IntegerOverflow)
        );
    }
}
