//! Local days and calendar arithmetic for the history (Swift's `Calendar.current`): which day a
//! capture belongs to, and the cutoffs of the retention settings, in the user's time zone.

use crate::codes::{civil_from_days, days_from_civil};

/// The user's time zone: seconds east of UTC at an instant (seconds since 1970). The app passes
/// the system's (`clicke_mac::library_store::SystemZone`); tests a fixed or Paris-like zone.
pub trait Zone {
    fn offset_at(&self, instant: f64) -> i64;
}

/// A zone that never changes its offset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FixedZone(pub i64);

impl Zone for FixedZone {
    fn offset_at(&self, _instant: f64) -> i64 { self.0 }
}

/// Central European Time with summer time (UTC+1, UTC+2 from the last Sunday of March to the
/// last Sunday of October, at 01:00 UTC): Paris, for tests that need a zone with a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CentralEuropeanZone;

impl Zone for CentralEuropeanZone {
    fn offset_at(&self, instant: f64) -> i64 {
        let (year, _, _) = civil_from_days((instant.floor() as i64).div_euclid(86_400));
        let last_sunday = |month: u32| {
            let last = days_from_civil(year, month, 31);
            last - weekday(last) as i64
        };
        let start = last_sunday(3) * 86_400 + 3_600;
        let end = last_sunday(10) * 86_400 + 3_600;
        if (start as f64..end as f64).contains(&instant) { 7_200 } else { 3_600 }
    }
}

/// A day of the calendar: days since 1970-01-01 in the user's zone.
pub type Day = i64;

/// 0 = Sunday … 6 = Saturday (`Calendar.component(.weekday) - 1`).
pub fn weekday(day: Day) -> u32 { (day + 4).rem_euclid(7) as u32 }

/// A date and time on the wall clock of the user's zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The wall-clock time of `instant` (whole seconds).
pub fn local_time(instant: f64, zone: &dyn Zone) -> LocalTime {
    let local = instant.floor() as i64 + zone.offset_at(instant);
    let (year, month, day) = civil_from_days(local.div_euclid(86_400));
    let seconds = local.rem_euclid(86_400) as u32;
    LocalTime { year, month, day, hour: seconds / 3_600, minute: seconds / 60 % 60, second: seconds % 60 }
}

/// The local day of `instant`.
pub fn day_of(instant: f64, zone: &dyn Zone) -> Day { (instant.floor() as i64 + zone.offset_at(instant)).div_euclid(86_400) }

/// The instant a local day starts (`Calendar.startOfDay`).
pub fn start_of_day(day: Day, zone: &dyn Zone) -> f64 { local_to_instant(day * 86_400, zone) }

/// The instant of a wall-clock time given as seconds since 1970 *in the zone* (twice, to settle
/// near a change of offset).
fn local_to_instant(local: i64, zone: &dyn Zone) -> f64 {
    let guess = local - zone.offset_at(local as f64);
    (local - zone.offset_at(guess as f64)) as f64
}

/// `instant` moved by whole days on the wall clock (`Calendar.date(byAdding: .day, …)`).
pub fn adding_days(instant: f64, days: i64, zone: &dyn Zone) -> f64 {
    let fraction = instant - instant.floor();
    let local = instant.floor() as i64 + zone.offset_at(instant);
    local_to_instant(local + days * 86_400, zone) + fraction
}

/// `instant` moved by whole months on the wall clock, the day clamped to the month's length
/// (`Calendar.date(byAdding: .month, …)`: March 31 minus a month is February 28).
pub fn adding_months(instant: f64, months: i32, zone: &dyn Zone) -> f64 {
    let fraction = instant - instant.floor();
    let local = instant.floor() as i64 + zone.offset_at(instant);
    let (year, month, day) = civil_from_days(local.div_euclid(86_400));
    let seconds = local.rem_euclid(86_400);
    let index = year * 12 + month as i32 - 1 + months;
    let (new_year, new_month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    let new_day = day.min(days_in_month(new_year, new_month));
    local_to_instant(days_from_civil(new_year, new_month, new_day) * 86_400 + seconds, zone) + fraction
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 { days_from_civil(year + 1, 1, 1) } else { days_from_civil(year, month + 1, 1) };
    (next - days_from_civil(year, month, 1)) as u32
}

/// Seconds since 1970 of a wall-clock time in `zone` (tests and sample data).
pub fn instant_of(year: i32, month: u32, day: u32, hour: u32, minute: u32, zone: &dyn Zone) -> f64 {
    local_to_instant(days_from_civil(year, month, day) * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60, zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paris_changes_offset_on_the_last_sundays() {
        let zone = CentralEuropeanZone;
        assert_eq!(zone.offset_at(instant_of(2026, 10, 24, 12, 0, &FixedZone(0))), 7_200);
        assert_eq!(zone.offset_at(instant_of(2026, 10, 26, 12, 0, &FixedZone(0))), 3_600);
        assert_eq!(zone.offset_at(instant_of(2026, 1, 10, 12, 0, &FixedZone(0))), 3_600);
    }

    #[test]
    fn local_days_and_times() {
        let zone = CentralEuropeanZone;
        let now = instant_of(2026, 10, 26, 15, 0, &zone);
        assert_eq!(local_time(now, &zone), LocalTime { year: 2026, month: 10, day: 26, hour: 15, minute: 0, second: 0 });
        assert_eq!(weekday(day_of(now, &zone)), 1, "a Monday");
        let start = start_of_day(day_of(now, &zone), &zone);
        assert_eq!(local_time(start, &zone).hour, 0);
        // Midnight in Paris is still the day before in UTC.
        let midnight = instant_of(2026, 10, 26, 0, 30, &zone);
        assert_eq!(day_of(midnight, &zone), days_from_civil(2026, 10, 26));
    }

    #[test]
    fn calendar_arithmetic_keeps_the_wall_clock() {
        let zone = CentralEuropeanZone;
        let now = instant_of(2026, 10, 26, 15, 0, &zone);
        // Across the change of offset on the 25th: still 15:00.
        assert_eq!(local_time(adding_days(now, -7, &zone), &zone), LocalTime { year: 2026, month: 10, day: 19, hour: 15, minute: 0, second: 0 });
        assert_eq!(local_time(adding_months(now, -1, &zone), &zone).day, 26);
        let march = instant_of(2026, 3, 31, 9, 0, &zone);
        let february = local_time(adding_months(march, -1, &zone), &zone);
        assert_eq!((february.month, february.day, february.hour), (2, 28, 9));
        let january = local_time(adding_months(instant_of(2026, 1, 15, 9, 0, &zone), -1, &zone), &zone);
        assert_eq!((january.year, january.month), (2025, 12));
    }
}
