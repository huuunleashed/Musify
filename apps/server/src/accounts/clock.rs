//! Times as the database keeps them (milliseconds since the epoch) and as the
//! API sends them (ISO 8601 in UTC, as JavaScript's `toISOString`).
//!
//! Reports that speak of days, months and hours (Conclude) read times in
//! Vietnam's zone, UTC+7 all year: the app is Vietnamese, and a server's own
//! zone (UTC on most hosts) would put a 6 a.m. listen in the "night" bucket.

use time::{
    Month, OffsetDateTime, UtcOffset, format_description::FormatItem, macros::format_description,
};

const ISO: &[FormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

pub const REPORT_OFFSET: UtcOffset = match UtcOffset::from_hms(7, 0, 0) {
    Ok(offset) => offset,
    Err(_) => UtcOffset::UTC,
};

pub fn now_ms() -> i64 {
    let nanos = OffsetDateTime::now_utc().unix_timestamp_nanos();
    i64::try_from(nanos / 1_000_000).unwrap_or(i64::MAX)
}

fn at(ms: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
}

pub fn iso(ms: i64) -> String {
    at(ms)
        .and_then(|moment| moment.format(ISO).ok())
        .unwrap_or_default()
}

pub fn iso_opt(ms: Option<i64>) -> Option<String> {
    ms.map(iso)
}

/// Reads an ISO 8601 time (as Express wrote them) into milliseconds.
pub fn parse_iso(text: &str) -> Option<i64> {
    let moment =
        OffsetDateTime::parse(text.trim(), &time::format_description::well_known::Rfc3339).ok()?;
    i64::try_from(moment.unix_timestamp_nanos() / 1_000_000).ok()
}

/// A moment as a report reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: i32,
    /// 1–12.
    pub month: u8,
    pub day: u8,
    /// 0–23.
    pub hour: u8,
}

impl Local {
    /// `YYYY-MM-DD`, which sorts in time order.
    pub fn day_key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub fn local(ms: i64) -> Option<Local> {
    let moment = at(ms)?.to_offset(REPORT_OFFSET);
    Some(Local {
        year: moment.year(),
        month: u8::from(moment.month()),
        day: moment.day(),
        hour: moment.hour(),
    })
}

pub fn current_year() -> i32 {
    OffsetDateTime::now_utc().to_offset(REPORT_OFFSET).year()
}

/// Days between two day keys, if both are real dates.
pub fn days_between(earlier: &str, later: &str) -> Option<i64> {
    let parse = |key: &str| {
        let mut parts = key.split('-');
        let year: i32 = parts.next()?.parse().ok()?;
        let month: u8 = parts.next()?.parse().ok()?;
        let day: u8 = parts.next()?.parse().ok()?;
        time::Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
    };
    Some((parse(later)? - parse(earlier)?).whole_days())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_matches_javascript() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_764_400_000_123), "2025-11-29T07:06:40.123Z");
        assert_eq!(
            parse_iso("2025-11-29T07:06:40.123Z"),
            Some(1_764_400_000_123)
        );
        assert_eq!(parse_iso("not a date"), None);
    }

    #[test]
    fn report_times_are_read_in_vietnam() {
        // 23:30 UTC on 31 December is already New Year in Hà Nội.
        let new_year = parse_iso("2025-12-31T23:30:00.000Z").unwrap();
        assert_eq!(
            local(new_year),
            Some(Local {
                year: 2026,
                month: 1,
                day: 1,
                hour: 6
            })
        );
        assert_eq!(local(new_year).unwrap().day_key(), "2026-01-01");
    }

    #[test]
    fn days_between_counts_calendar_days() {
        assert_eq!(days_between("2026-02-28", "2026-03-01"), Some(1));
        assert_eq!(days_between("2024-02-28", "2024-03-01"), Some(2));
        assert_eq!(days_between("2026-13-01", "2026-03-01"), None);
    }
}
