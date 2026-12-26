//! Pure logical-clock time helpers and the 7-day [`DayMask`] bitmask.
//!
//! `vn-world` operates strictly on elapsed logical minutes from [`vn_core::Clock`]:
//! - `day_index = total_minutes / 1440` (0-based; `Clock::day() == 1` is `day_index == 0`).
//! - `weekday = (day_index % 7) as u8` (`0..=6`, where day 0 = weekday 0).
//! - No calendar dates, months, seasons, or timezones exist in this layer.

use std::fmt;
use std::ops::{BitAnd, BitOr, BitOrAssign};

use vn_core::{Clock, Error as CoreError, Result as CoreResult, MINUTES_PER_DAY};

/// Number of weekdays in a repeating logical week.
pub const DAYS_PER_WEEK: u8 = 7;

/// Maximum valid minute-of-day (`23:59` = `1439`).
pub const MAX_MINUTE_OF_DAY: u16 = (MINUTES_PER_DAY as u16) - 1;

/// Returns the elapsed minute within the current day (`0..=1439`).
#[must_use]
pub const fn minute_of_day(clock: &Clock) -> u16 {
    clock.minute_of_day()
}

/// Returns the 0-based elapsed day index (`0` during `Clock::day() == 1`).
#[must_use]
pub const fn day_index(clock: &Clock) -> u64 {
    clock.total_minutes() / MINUTES_PER_DAY
}

/// Returns the 0-based weekday index (`0..=6`), where elapsed day `0` is weekday `0`.
#[must_use]
pub const fn weekday(clock: &Clock) -> u8 {
    (day_index(clock) % (DAYS_PER_WEEK as u64)) as u8
}

/// Pure helper that advances `clock` forward to the next occurrence of `target_minute_of_day` (`0..=1439`).
///
/// - If `target_minute_of_day == clock.minute_of_day()`, returns `Ok(*clock)` (0-minute no-op, idempotent).
/// - If `target_minute_of_day > clock.minute_of_day()`, advances within the same day.
/// - If `target_minute_of_day < clock.minute_of_day()`, advances to `target_minute_of_day` on the next day.
/// - Returns [`vn_core::Error::InvalidArgument`] if `target_minute_of_day >= 1440`, or
///   [`vn_core::Error::IntegerOverflow`] if advancing overflows `u64`.
pub fn advance_to_time(clock: &Clock, target_minute_of_day: u16) -> CoreResult<Clock> {
    if target_minute_of_day >= MINUTES_PER_DAY as u16 {
        return Err(CoreError::InvalidArgument {
            message: format!(
                "target_minute_of_day must be in 0..={MAX_MINUTE_OF_DAY}, got {target_minute_of_day}"
            ),
        });
    }
    let now = clock.minute_of_day();
    let delta = if target_minute_of_day >= now {
        u64::from(target_minute_of_day - now)
    } else {
        MINUTES_PER_DAY - u64::from(now) + u64::from(target_minute_of_day)
    };
    let mut next = *clock;
    next.advance(delta)?;
    Ok(next)
}

/// Pure helper that advances `clock` to the next day (`day_index(clock) + 1`) at `target_minute_of_day` (`0..=1439`).
///
/// Always strictly advances to the following day regardless of the current minute-of-day.
/// Returns [`vn_core::Error::InvalidArgument`] if `target_minute_of_day >= 1440`, or
/// [`vn_core::Error::IntegerOverflow`] if the resulting total minutes overflow `u64`.
pub fn advance_day(clock: &Clock, target_minute_of_day: u16) -> CoreResult<Clock> {
    if target_minute_of_day >= MINUTES_PER_DAY as u16 {
        return Err(CoreError::InvalidArgument {
            message: format!(
                "target_minute_of_day must be in 0..={MAX_MINUTE_OF_DAY}, got {target_minute_of_day}"
            ),
        });
    }
    let next_day_index = day_index(clock)
        .checked_add(1)
        .ok_or(CoreError::IntegerOverflow)?;
    let next_day_start = next_day_index
        .checked_mul(MINUTES_PER_DAY)
        .ok_or(CoreError::IntegerOverflow)?;
    let total = next_day_start
        .checked_add(u64::from(target_minute_of_day))
        .ok_or(CoreError::IntegerOverflow)?;
    Ok(Clock::from_total_minutes(total))
}

/// Seven-bit weekday bitmask (`bit 0` = weekday 0, ..., `bit 6` = weekday 6).
///
/// Bit 7 is always `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DayMask(u8);

impl DayMask {
    /// Empty mask matching no weekdays.
    pub const EMPTY: Self = Self(0);

    /// Full mask matching all 7 weekdays (`0b0111_1111`).
    pub const ALL: Self = Self(0b0111_1111);

    /// Mask containing only weekday 0.
    pub const DAY_0: Self = Self(1 << 0);
    /// Mask containing only weekday 1.
    pub const DAY_1: Self = Self(1 << 1);
    /// Mask containing only weekday 2.
    pub const DAY_2: Self = Self(1 << 2);
    /// Mask containing only weekday 3.
    pub const DAY_3: Self = Self(1 << 3);
    /// Mask containing only weekday 4.
    pub const DAY_4: Self = Self(1 << 4);
    /// Mask containing only weekday 5.
    pub const DAY_5: Self = Self(1 << 5);
    /// Mask containing only weekday 6.
    pub const DAY_6: Self = Self(1 << 6);

    /// Constructs a [`DayMask`] from raw bits, returning `None` if bit 7 is set (`bits > 0x7F`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits & 0b1000_0000 != 0 {
            None
        } else {
            Some(Self(bits))
        }
    }

    /// Constructs a single-day mask for `weekday` (`0..=6`), returning `None` if `weekday >= 7`.
    #[must_use]
    pub const fn from_weekday(weekday: u8) -> Option<Self> {
        if weekday >= DAYS_PER_WEEK {
            None
        } else {
            Some(Self(1u8 << weekday))
        }
    }

    /// Returns the underlying 7-bit mask (`0..=127`).
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if no weekdays are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if `weekday` (`0..=6`) is set in this mask (`false` for `weekday >= 7`).
    #[must_use]
    pub const fn contains(self, weekday: u8) -> bool {
        if weekday >= DAYS_PER_WEEK {
            false
        } else {
            (self.0 & (1u8 << weekday)) != 0
        }
    }

    /// Returns a new mask with `self` and `other` combined (bitwise OR).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOr for DayMask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for DayMask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for DayMask {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl fmt::Display for DayMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DayMask(0b{:07b})", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_helpers_match_elapsed_minutes() {
        let c0 = Clock::new();
        assert_eq!(minute_of_day(&c0), 0);
        assert_eq!(day_index(&c0), 0);
        assert_eq!(weekday(&c0), 0);

        let c_end_day0 = Clock::from_total_minutes(1_439);
        assert_eq!(minute_of_day(&c_end_day0), 1_439);
        assert_eq!(day_index(&c_end_day0), 0);
        assert_eq!(weekday(&c_end_day0), 0);

        let c_day7 = Clock::from_total_minutes(7 * MINUTES_PER_DAY + 45);
        assert_eq!(minute_of_day(&c_day7), 45);
        assert_eq!(day_index(&c_day7), 7);
        assert_eq!(weekday(&c_day7), 0);

        let c_max = Clock::from_total_minutes(u64::MAX);
        assert_eq!(day_index(&c_max), u64::MAX / MINUTES_PER_DAY);
        assert!(weekday(&c_max) < DAYS_PER_WEEK);
    }

    #[test]
    fn day_mask_bounds_and_ops() {
        assert!(DayMask::EMPTY.is_empty());
        assert_eq!(DayMask::ALL.bits(), 0b0111_1111);
        assert_eq!(DayMask::from_bits(0b1000_0000), None);
        assert_eq!(DayMask::from_bits(0b0101_0101).unwrap().bits(), 0b0101_0101);
        assert_eq!(DayMask::from_weekday(7), None);
        assert!(!DayMask::ALL.contains(7));

        let mask = DayMask::DAY_0 | DayMask::DAY_6;
        assert!(mask.contains(0));
        assert!(!mask.contains(1));
        assert!(mask.contains(6));
        assert_eq!(mask.to_string(), "DayMask(0b1000001)");
    }

    #[test]
    fn advance_to_time_and_advance_day_behavior() {
        // Same-day forward advance
        let c = Clock::from_day_time(1, 8, 30).unwrap();
        let evening = advance_to_time(&c, 18 * 60 + 15).unwrap();
        assert_eq!(evening.day(), 1);
        assert_eq!(evening.hour(), 18);
        assert_eq!(evening.minute(), 15);

        // Exact match is idempotent (0-minute delta)
        assert_eq!(advance_to_time(&evening, 18 * 60 + 15), Ok(evening));

        // Earlier target wraps to next day
        let next_morning = advance_to_time(&evening, 8 * 60).unwrap();
        assert_eq!(next_morning.day(), 2);
        assert_eq!(next_morning.hour(), 8);
        assert_eq!(next_morning.minute(), 0);

        // advance_day always advances strictly to next day even when target == current
        let day3_same_time = advance_day(&next_morning, 8 * 60).unwrap();
        assert_eq!(day3_same_time.day(), 3);
        assert_eq!(day3_same_time.hour(), 8);
        assert_eq!(day3_same_time.minute(), 0);

        let day4_midnight = advance_day(&day3_same_time, 0).unwrap();
        assert_eq!(day4_midnight.day(), 4);
        assert_eq!(day4_midnight.minute_of_day(), 0);

        // Reject invalid minute_of_day >= 1440
        assert!(matches!(
            advance_to_time(&c, 1440),
            Err(CoreError::InvalidArgument { .. })
        ));
        assert!(matches!(
            advance_day(&c, 1440),
            Err(CoreError::InvalidArgument { .. })
        ));

        // Reject u64 overflow without panic
        let near_max = Clock::from_total_minutes(u64::MAX - 5);
        assert_eq!(
            advance_to_time(&near_max, 0),
            Err(CoreError::IntegerOverflow)
        );
        assert_eq!(advance_day(&near_max, 0), Err(CoreError::IntegerOverflow));
    }
}
