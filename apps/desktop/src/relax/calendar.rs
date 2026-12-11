//! The month a calendar widget shows (`monthDays` in
//! `apps/web/src/features/relax/TimeWidgets.tsx`): six full weeks around it, Monday first, each
//! day with its lunar date. Pure.

use super::clock::{civil_from_days, days_from_civil};
use super::lunar::{LunarDate, to_lunar};

pub const WEEKDAYS: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub lunar: LunarDate,
}

/// Six weeks of days that hold `month` of `year`, from the Monday on or before its first.
pub fn month_days(year: i32, month: u32) -> Vec<Day> {
    let first = days_from_civil(year, month, 1);
    // 1970-01-01 was a Thursday: Monday first makes Thursday the fourth day of a week.
    let weekday = (first + 3).rem_euclid(7);
    (0..42)
        .map(|index| {
            let (y, m, d) = civil_from_days(first + index - weekday);
            Day {
                year: y,
                month: m,
                day: d,
                lunar: to_lunar(i64::from(d), i64::from(m), i64::from(y)),
            }
        })
        .collect()
}

/// A month `shift` months from the one `year`/`month` is in.
pub fn shifted(year: i32, month: u32, shift: i32) -> (i32, u32) {
    let index = year * 12 + month as i32 - 1 + shift;
    (index.div_euclid(12), index.rem_euclid(12) as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_six_weeks_from_the_monday_before_the_first() {
        // December 2026 begins on a Tuesday: the grid begins on Monday the 30th of November.
        let days = month_days(2026, 12);
        assert_eq!(days.len(), 42);
        assert_eq!((days[0].month, days[0].day), (11, 30));
        assert_eq!((days[1].month, days[1].day), (12, 1));
        assert_eq!((days[41].month, days[41].day, days[41].year), (1, 10, 2027));
    }

    #[test]
    fn a_month_that_starts_on_a_monday_starts_the_grid() {
        // June 2026 begins on a Monday.
        let days = month_days(2026, 6);
        assert_eq!((days[0].month, days[0].day), (6, 1));
        // And one that starts on a Sunday has six days of the month before it.
        let march = month_days(2026, 3);
        assert_eq!((march[0].month, march[0].day), (2, 23));
        assert_eq!((march[6].month, march[6].day), (3, 1));
    }

    #[test]
    fn every_day_carries_its_lunar_date() {
        let days = month_days(2026, 2);
        let tet = days.iter().find(|d| d.month == 2 && d.day == 17).unwrap();
        assert_eq!(
            (tet.lunar.day, tet.lunar.month, tet.lunar.leap),
            (1, 1, false)
        );
        let eve = days.iter().find(|d| d.month == 2 && d.day == 16).unwrap();
        assert_eq!(eve.lunar.month, 12);
    }

    #[test]
    fn moves_by_months_across_the_year() {
        assert_eq!(shifted(2026, 12, 1), (2027, 1));
        assert_eq!(shifted(2026, 1, -1), (2025, 12));
        assert_eq!(shifted(2026, 6, 0), (2026, 6));
        assert_eq!(shifted(2026, 3, -15), (2024, 12));
        assert_eq!(shifted(2026, 3, 22), (2028, 1));
    }
}
