//! The periods Musify Conclude sums up: a calendar month or a calendar year, in local time
//! (`apps/web/src/library/periods.ts`). The home page's `browse::Period` is the type; this adds
//! what Conclude does with one. A [`Zone`] stands for the clock the days are read on, so the
//! tests hold in any time zone.

use rune::LocalTime;

pub use crate::browse::Period;
use crate::browse::{DAY_MS, days_from_civil};

/// Which clock a moment is read on: the machine's, or a fixed offset east of UTC (tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Local,
    /// A fixed offset east of UTC, in seconds: the tests' clock.
    #[cfg_attr(not(test), allow(dead_code))]
    Fixed(i32),
}

impl Zone {
    pub fn at(self, ms: i64) -> LocalTime {
        match self {
            Zone::Local => LocalTime::at(ms),
            Zone::Fixed(offset) => LocalTime::at_offset(ms, offset),
        }
    }

    /// Seconds east of UTC at `ms`.
    fn offset_at(self, ms: i64) -> i64 {
        i64::from(self.at(ms).offset)
    }

    /// The local calendar day of a moment, as days since 1970-01-01.
    pub fn day_number(self, ms: i64) -> i64 {
        (ms.div_euclid(1000) + self.offset_at(ms)).div_euclid(86_400)
    }
}

/// Month or year, for the switch above the story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Month,
    Year,
}

impl Level {
    pub fn of(period: Period) -> Level {
        match period {
            Period::Year(_) => Level::Year,
            Period::Month { .. } => Level::Month,
        }
    }
}

pub fn year_of(period: Period) -> i32 {
    match period {
        Period::Year(year) | Period::Month { year, .. } => year,
    }
}

/// The span of a period in milliseconds, `from` included and `to` not (`periodRange`).
pub fn range(period: Period, zone: Zone) -> (i64, i64) {
    let (from, to) = match period {
        Period::Year(y) => ((y, 1), (y + 1, 1)),
        Period::Month { year, month } if month >= 12 => ((year, 12), (year + 1, 1)),
        Period::Month { year, month } => ((year, month), (year, month + 1)),
    };
    let start = |(year, month): (i32, u32)| {
        let days = days_from_civil(i64::from(year), month, 1);
        // The offset at midday of the first day; a change inside the period is ignored.
        days * DAY_MS - zone.offset_at(days * DAY_MS + DAY_MS / 2) * 1000
    };
    (start(from), start(to))
}

pub fn in_period(at: i64, period: Period, zone: Zone) -> bool {
    let (from, to) = range(period, zone);
    at >= from && at < to
}

pub fn previous(period: Period) -> Period {
    match period {
        Period::Year(y) => Period::Year(y - 1),
        Period::Month { year, month: 1 } => Period::Month {
            year: year - 1,
            month: 12,
        },
        Period::Month { year, month } => Period::Month {
            year,
            month: month - 1,
        },
    }
}

/// The period of `level` that holds a moment (`periodOf`).
pub fn of(at: i64, level: Level, zone: Zone) -> Period {
    let local = zone.at(at);
    match level {
        Level::Year => Period::Year(local.year),
        Level::Month => Period::Month {
            year: local.year,
            month: local.month,
        },
    }
}

/// "Năm 2026", "Tháng 11, 2026" (`periodLabel`).
pub fn label(period: Period) -> String {
    match period {
        Period::Year(y) => format!("Năm {y}"),
        Period::Month { year, month } => format!("Tháng {month}, {year}"),
    }
}

/// How the period before is called: "tháng trước", "năm trước" (`previousLabel`).
pub fn previous_label(period: Period) -> &'static str {
    match period {
        Period::Year(_) => "năm trước",
        Period::Month { .. } => "tháng trước",
    }
}

/// "năm" or "tháng": what the period is, in a sentence.
pub fn unit(period: Period) -> &'static str {
    match period {
        Period::Year(_) => "năm",
        Period::Month { .. } => "tháng",
    }
}

/// For a list's value or a file's name: "2026" or "2026-11" (`periodKey`).
pub fn key(period: Period) -> String {
    match period {
        Period::Year(y) => y.to_string(),
        Period::Month { year, month } => format!("{year}-{month:02}"),
    }
}

/// The choices of a level's select: the last two years of months, or every year since 2024
/// (`choicesFor`).
pub fn choices(level: Level, now: i64, zone: Zone) -> Vec<Period> {
    if level == Level::Year {
        return (2024..=zone.at(now).year).rev().map(Period::Year).collect();
    }
    let mut month = of(now, Level::Month, zone);
    let mut months = Vec::with_capacity(24);
    for _ in 0..24 {
        months.push(month);
        month = previous(month);
    }
    months
}

/// The month to show for a year: its last finished month, or December (`concludeMonth`).
pub fn month_for_year(year: i32, now: i64, zone: Zone) -> Period {
    let current = of(now, Level::Month, zone);
    if year_of(current) != year {
        return Period::Month { year, month: 12 };
    }
    let last = previous(current);
    if year_of(last) == year { last } else { current }
}

/// What the page opens on with no choice made: the season's Conclude, else the month before
/// this one (`concludeSeason(now) ?? previousPeriod(periodOf(now, 'month'))`).
pub fn default_period(now: i64, zone: Zone) -> Period {
    crate::browse::conclude_season(zone.at(now))
        .unwrap_or_else(|| previous(of(now, Level::Month, zone)))
}

/// The other level's period the last slide points to: from a year, its last month heard so far;
/// from a month, its year.
pub fn other_level(period: Period, now: i64, zone: Zone) -> Period {
    match period {
        Period::Year(year) => {
            // `Math.min(now, 1 December of the year)`, read as a month.
            let december = range(Period::Month { year, month: 12 }, zone).0;
            of(now.min(december), Level::Month, zone)
        }
        Period::Month { year, .. } => Period::Year(year),
    }
}

/// The weekday of a local day number, Monday first (0–6).
pub fn weekday(day: i64) -> usize {
    // 1970-01-01 was a Thursday.
    (day + 3).rem_euclid(7) as usize
}

/// How many days a month has.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    (days_from_civil(i64::from(next_year), next_month, 1)
        - days_from_civil(i64::from(year), month, 1)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTC: Zone = Zone::Fixed(0);
    const VN: Zone = Zone::Fixed(7 * 3600);

    /// A local moment on the zone's clock, as the web's tests build theirs.
    pub fn at(zone: Zone, year: i32, month: u32, day: u32, hour: i64) -> i64 {
        let offset = match zone {
            Zone::Fixed(o) => i64::from(o),
            Zone::Local => 0,
        };
        (days_from_civil(i64::from(year), month, day) * 86_400 + hour * 3600 - offset) * 1000
    }

    #[test]
    fn a_period_spans_its_calendar_months_on_the_zone_clock() {
        let (from, to) = range(Period::Year(2026), UTC);
        assert_eq!(from, at(UTC, 2026, 1, 1, 0));
        assert_eq!(to, at(UTC, 2027, 1, 1, 0));
        let (from, to) = range(
            Period::Month {
                year: 2026,
                month: 12,
            },
            VN,
        );
        assert_eq!(from, at(VN, 2026, 12, 1, 0));
        assert_eq!(to, at(VN, 2027, 1, 1, 0));
        // 23:00 on 31 December in Hà Nội is already 2026-12-31 16:00 UTC, still in December.
        assert!(in_period(at(VN, 2026, 12, 31, 23), Period::Year(2026), VN));
        assert!(!in_period(at(VN, 2027, 1, 1, 0), Period::Year(2026), VN));
    }

    #[test]
    fn the_period_before_wraps_the_year() {
        assert_eq!(
            previous(Period::Month {
                year: 2026,
                month: 1
            }),
            Period::Month {
                year: 2025,
                month: 12
            }
        );
        assert_eq!(previous(Period::Year(2026)), Period::Year(2025));
    }

    #[test]
    fn a_period_is_named_and_keyed_as_the_web_does() {
        assert_eq!(label(Period::Year(2026)), "Năm 2026");
        assert_eq!(
            label(Period::Month {
                year: 2026,
                month: 11
            }),
            "Tháng 11, 2026"
        );
        assert_eq!(
            key(Period::Month {
                year: 2026,
                month: 3
            }),
            "2026-03"
        );
        assert_eq!(key(Period::Year(2026)), "2026");
        assert_eq!(previous_label(Period::Year(1)), "năm trước");
    }

    #[test]
    fn the_choices_are_two_years_of_months_or_every_year_since_2024() {
        let now = at(UTC, 2026, 11, 15, 12);
        let months = choices(Level::Month, now, UTC);
        assert_eq!(months.len(), 24);
        assert_eq!(
            months[0],
            Period::Month {
                year: 2026,
                month: 11
            }
        );
        assert_eq!(
            months[23],
            Period::Month {
                year: 2024,
                month: 12
            }
        );
        assert_eq!(
            choices(Level::Year, now, UTC),
            [Period::Year(2026), Period::Year(2025), Period::Year(2024)]
        );
    }

    #[test]
    fn a_year_opens_on_its_last_finished_month() {
        let now = at(UTC, 2026, 11, 15, 12);
        assert_eq!(
            month_for_year(2026, now, UTC),
            Period::Month {
                year: 2026,
                month: 10
            }
        );
        assert_eq!(
            month_for_year(2025, now, UTC),
            Period::Month {
                year: 2025,
                month: 12
            }
        );
        // In January there is no finished month of this year yet.
        let january = at(UTC, 2026, 1, 10, 12);
        assert_eq!(
            month_for_year(2026, january, UTC),
            Period::Month {
                year: 2026,
                month: 1
            }
        );
    }

    #[test]
    fn the_last_slide_points_to_the_other_level() {
        let now = at(UTC, 2026, 11, 15, 12);
        assert_eq!(
            other_level(Period::Year(2026), now, UTC),
            Period::Month {
                year: 2026,
                month: 11
            }
        );
        assert_eq!(
            other_level(Period::Year(2025), now, UTC),
            Period::Month {
                year: 2025,
                month: 12
            }
        );
        assert_eq!(
            other_level(
                Period::Month {
                    year: 2026,
                    month: 3
                },
                now,
                UTC
            ),
            Period::Year(2026)
        );
    }

    #[test]
    fn days_and_weekdays_are_counted_on_the_zone_clock() {
        // 1 January 2026 was a Thursday; at 02:00 in Hà Nội it is still 31 December in UTC.
        let day = VN.day_number(at(VN, 2026, 1, 1, 2));
        assert_eq!(weekday(day), 3);
        assert_eq!(weekday(UTC.day_number(at(VN, 2026, 1, 1, 2))), 2);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 12), 31);
    }
}
