//! The time and date as they are in a time zone (`dateIn` in
//! `apps/web/src/features/relax/TimeWidgets.tsx`, which the web gets from `Intl`), and in
//! Vietnamese words. The eight cities a clock offers have fixed rules (all of them have kept
//! theirs since 2008), so the zones are code, not a database; "Giờ máy" asks Windows.

use std::time::{SystemTime, UNIX_EPOCH};

/// A moment on a wall: date and time as a person there would read them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 is Sunday.
    pub weekday: u32,
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's `days_from_civil`).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day count since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + i64::from(month <= 2)) as i32, month, day)
}

/// The day of the week (0 is Sunday) of a day count since 1970-01-01, a Thursday.
fn weekday_of(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

/// The `n`th (1-based) Sunday of a month, as a day count; `n = 0` is the last one.
fn sunday(year: i32, month: u32, n: u32) -> i64 {
    if n == 0 {
        let next = if month == 12 {
            days_from_civil(year + 1, 1, 1)
        } else {
            days_from_civil(year, month + 1, 1)
        };
        let last = next - 1;
        return last - i64::from(weekday_of(last));
    }
    let first = days_from_civil(year, month, 1);
    let to_sunday = (7 - weekday_of(first)) % 7;
    first + i64::from(to_sunday) + 7 * i64::from(n - 1)
}

/// When a zone is on summer time, as Unix seconds in UTC: `[start, end)`; `None` for a zone
/// that keeps one time all year. For the southern summer (Sydney) the period wraps the new
/// year, so it is `[start, end)` read as "after start or before end".
fn offset_seconds(zone: &str, utc: i64) -> i64 {
    let year = civil_from_days(utc.div_euclid(86_400)).0;
    let at = |day: i64, hour: i64| day * 86_400 + hour * 3600;
    let hour = 3600;
    match zone {
        "Asia/Ho_Chi_Minh" => 7 * hour,
        "Asia/Tokyo" | "Asia/Seoul" => 9 * hour,
        // The European Union's rule: last Sunday in March to the last in October, 01:00 UTC.
        "Europe/London" | "Europe/Paris" => {
            let base = if zone == "Europe/London" { 0 } else { hour };
            let summer = utc >= at(sunday(year, 3, 0), 1) && utc < at(sunday(year, 10, 0), 1);
            base + if summer { hour } else { 0 }
        }
        // The United States': second Sunday in March, 02:00 local, to the first in November.
        "America/New_York" => {
            let (start, end) = (at(sunday(year, 3, 2), 7), at(sunday(year, 11, 1), 6));
            -5 * hour + if (start..end).contains(&utc) { hour } else { 0 }
        }
        "America/Los_Angeles" => {
            let (start, end) = (at(sunday(year, 3, 2), 10), at(sunday(year, 11, 1), 9));
            -8 * hour + if (start..end).contains(&utc) { hour } else { 0 }
        }
        // Australia's south-east: from the first Sunday in October to the first in April, at
        // 02:00 standard time (16:00 UTC the evening before).
        "Australia/Sydney" => {
            let end = at(sunday(year, 4, 1), -8);
            let start = at(sunday(year, 10, 1), -8);
            10 * hour + if utc < end || utc >= start { hour } else { 0 }
        }
        _ => 0,
    }
}

/// The wall in a named zone at `utc` (Unix seconds).
pub fn wall_in(zone: &str, utc: i64) -> Wall {
    let local = utc + offset_seconds(zone, utc);
    let days = local.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let seconds = local.rem_euclid(86_400) as u32;
    Wall {
        year,
        month,
        day,
        hour: seconds / 3600,
        minute: seconds / 60 % 60,
        second: seconds % 60,
        weekday: weekday_of(days),
    }
}

/// Seconds since 1970 now.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Milliseconds since 1970 now.
pub fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// How far this computer's clock is ahead of UTC, in seconds, to the quarter hour.
pub fn local_offset_seconds() -> i64 {
    let wall = wall_here();
    let local = days_from_civil(wall.year, wall.month, wall.day) * 86_400
        + i64::from(wall.hour * 3600 + wall.minute * 60 + wall.second);
    let raw = local - unix_now();
    (raw as f64 / 900.0).round() as i64 * 900
}

/// The wall on this computer, with its own zone and summer time, as Windows has them.
#[cfg(windows)]
pub fn wall_here() -> Wall {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeParts {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTimeParts);
    }
    let mut t = SystemTimeParts::default();
    // SAFETY: GetLocalTime only writes the SYSTEMTIME it is given, which lives on this stack.
    unsafe { GetLocalTime(&mut t) };
    Wall {
        year: i32::from(t.year),
        month: u32::from(t.month),
        day: u32::from(t.day),
        hour: u32::from(t.hour),
        minute: u32::from(t.minute),
        second: u32::from(t.second),
        weekday: u32::from(t.day_of_week),
    }
}

#[cfg(not(windows))]
pub fn wall_here() -> Wall {
    wall_in("Asia/Ho_Chi_Minh", unix_now())
}

/// The wall for a clock's zone choice: "local" is this computer's.
pub fn wall_for(zone: &str, utc: i64) -> Wall {
    if zone == "local" {
        wall_here()
    } else {
        wall_in(zone, utc)
    }
}

const WEEKDAYS: [&str; 7] = [
    "Chủ Nhật",
    "Thứ Hai",
    "Thứ Ba",
    "Thứ Tư",
    "Thứ Năm",
    "Thứ Sáu",
    "Thứ Bảy",
];

/// "Thứ Sáu, 11 tháng 12": `Intl.DateTimeFormat('vi-VN', { weekday, day, month: 'long' })`.
pub fn date_line(wall: &Wall) -> String {
    format!(
        "{}, {} tháng {}",
        WEEKDAYS[wall.weekday as usize % 7],
        wall.day,
        wall.month
    )
}

/// "Tháng 12 năm 2026": the calendar's title, `{ month: 'long', year: 'numeric' }`.
pub fn month_title(month: u32, year: i32) -> String {
    format!("Tháng {month} năm {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unix seconds of a UTC date and time.
    fn utc(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60
    }

    #[test]
    fn counts_days_and_dates_both_ways() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        for days in [-1000, 0, 59, 60, 365, 11_016, 11_017, 20_000, 24_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2026-12-11 is a Friday.
        assert_eq!(weekday_of(days_from_civil(2026, 12, 11)), 5);
        assert_eq!(weekday_of(0), 4);
    }

    #[test]
    fn finds_the_nth_and_the_last_sunday() {
        let (_, m, d) = civil_from_days(sunday(2026, 3, 0));
        assert_eq!((m, d), (3, 29));
        let (_, m, d) = civil_from_days(sunday(2026, 10, 0));
        assert_eq!((m, d), (10, 25));
        let (_, m, d) = civil_from_days(sunday(2026, 3, 2));
        assert_eq!((m, d), (3, 8));
        let (_, m, d) = civil_from_days(sunday(2026, 11, 1));
        assert_eq!((m, d), (11, 1));
        let (_, m, d) = civil_from_days(sunday(2026, 4, 1));
        assert_eq!((m, d), (4, 5));
        // A month whose first day is a Sunday.
        let (_, m, d) = civil_from_days(sunday(2026, 11, 1));
        assert_eq!((m, d), (11, 1));
    }

    #[test]
    fn keeps_the_zones_that_never_change() {
        let now = utc(2026, 12, 11, 5, 30);
        let vn = wall_in("Asia/Ho_Chi_Minh", now);
        assert_eq!((vn.hour, vn.minute, vn.day), (12, 30, 11));
        let tokyo = wall_in("Asia/Tokyo", now);
        assert_eq!((tokyo.hour, tokyo.day), (14, 11));
        // Past midnight there, still the evening before elsewhere.
        let late = utc(2026, 12, 11, 17, 0);
        assert_eq!(wall_in("Asia/Seoul", late).day, 12);
        assert_eq!(wall_in("Asia/Seoul", late).hour, 2);
        assert_eq!(wall_in("Asia/Ho_Chi_Minh", late).day, 12);
        assert_eq!(wall_in("America/New_York", late).day, 11);
    }

    #[test]
    fn follows_europe_into_and_out_of_summer_time() {
        // Winter: London is UTC, Paris an hour on.
        let winter = utc(2026, 1, 15, 12, 0);
        assert_eq!(wall_in("Europe/London", winter).hour, 12);
        assert_eq!(wall_in("Europe/Paris", winter).hour, 13);
        // Summer: an hour more each.
        let summer = utc(2026, 7, 15, 12, 0);
        assert_eq!(wall_in("Europe/London", summer).hour, 13);
        assert_eq!(wall_in("Europe/Paris", summer).hour, 14);
        // The change is at 01:00 UTC on the last Sunday of March (29th in 2026).
        assert_eq!(wall_in("Europe/London", utc(2026, 3, 29, 0, 59)).hour, 0);
        assert_eq!(wall_in("Europe/London", utc(2026, 3, 29, 1, 0)).hour, 2);
        assert_eq!(wall_in("Europe/Paris", utc(2026, 10, 25, 0, 59)).hour, 2);
        assert_eq!(wall_in("Europe/Paris", utc(2026, 10, 25, 1, 0)).hour, 2);
    }

    #[test]
    fn follows_the_united_states_into_and_out_of_summer_time() {
        assert_eq!(
            wall_in("America/New_York", utc(2026, 1, 15, 17, 0)).hour,
            12
        );
        assert_eq!(
            wall_in("America/New_York", utc(2026, 7, 15, 16, 0)).hour,
            12
        );
        assert_eq!(
            wall_in("America/Los_Angeles", utc(2026, 1, 15, 20, 0)).hour,
            12
        );
        assert_eq!(
            wall_in("America/Los_Angeles", utc(2026, 7, 15, 19, 0)).hour,
            12
        );
        // 2 a.m. EST on 8 March 2026 is 07:00 UTC: the minute after is 3 a.m.
        let before = wall_in("America/New_York", utc(2026, 3, 8, 6, 59));
        assert_eq!((before.day, before.hour), (8, 1));
        let after = wall_in("America/New_York", utc(2026, 3, 8, 7, 0));
        assert_eq!((after.day, after.hour), (8, 3));
        // And back on 1 November at 2 a.m. EDT (06:00 UTC), when the clock goes back to 1.
        assert_eq!(wall_in("America/New_York", utc(2026, 11, 1, 5, 59)).hour, 1);
        assert_eq!(wall_in("America/New_York", utc(2026, 11, 1, 6, 0)).hour, 1);
    }

    #[test]
    fn keeps_sydney_on_summer_time_over_new_year() {
        // January: AEDT, eleven hours on.
        assert_eq!(wall_in("Australia/Sydney", utc(2026, 1, 15, 0, 0)).hour, 11);
        // July: AEST, ten hours on.
        assert_eq!(wall_in("Australia/Sydney", utc(2026, 7, 15, 0, 0)).hour, 10);
        // December: summer again.
        let december = wall_in("Australia/Sydney", utc(2026, 12, 11, 5, 0));
        assert_eq!((december.hour, december.day), (16, 11));
        // The change back, at 03:00 AEDT on the first Sunday of April (5 April 2026).
        assert_eq!(wall_in("Australia/Sydney", utc(2026, 4, 4, 15, 59)).hour, 2);
        assert_eq!(wall_in("Australia/Sydney", utc(2026, 4, 4, 16, 0)).hour, 2);
        // And forward on the first Sunday of October (4 October 2026), 02:00 to 03:00.
        assert_eq!(
            wall_in("Australia/Sydney", utc(2026, 10, 3, 15, 59)).hour,
            1
        );
        assert_eq!(wall_in("Australia/Sydney", utc(2026, 10, 3, 16, 0)).hour, 3);
    }

    #[test]
    fn says_the_date_as_vietnamese_formats_it() {
        let wall = wall_in("Asia/Ho_Chi_Minh", utc(2026, 12, 11, 5, 0));
        assert_eq!(date_line(&wall), "Thứ Sáu, 11 tháng 12");
        let sunday = wall_in("Asia/Ho_Chi_Minh", utc(2026, 12, 13, 5, 0));
        assert_eq!(date_line(&sunday), "Chủ Nhật, 13 tháng 12");
        assert_eq!(month_title(1, 2026), "Tháng 1 năm 2026");
    }

    #[test]
    fn this_computers_zone_is_a_whole_number_of_quarter_hours_from_utc() {
        let offset = local_offset_seconds();
        assert_eq!(offset % 900, 0);
        assert!((-14 * 3600..=14 * 3600).contains(&offset), "{offset}");
    }

    #[test]
    fn this_computers_time_is_a_real_time() {
        let wall = wall_here();
        assert!((2020..2100).contains(&wall.year));
        assert!((1..=12).contains(&wall.month) && (1..=31).contains(&wall.day));
        assert!(wall.hour < 24 && wall.minute < 60 && wall.second < 61 && wall.weekday < 7);
    }
}
