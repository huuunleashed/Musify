//! The Vietnamese lunisolar calendar (âm lịch), computed from the new moons and the sun's
//! longitude at UTC+7, after Hồ Ngọc Đức's well-known method
//! (`apps/web/src/features/relax/lunar.ts`). Pure.

const TIME_ZONE: f64 = 7.0;
const DEG: f64 = std::f64::consts::PI / 180.0;
/// The mean length of a lunation, in days.
const MONTH: f64 = 29.530_588_853;

/// Julian day number of a Gregorian date.
pub fn julian_day(day: i64, month: i64, year: i64) -> i64 {
    let a = (14 - month) / 12;
    let y = year + 4800 - a;
    let m = month + 12 * a - 3;
    day + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}

/// The day (local) of the k-th new moon after 1900-01-01.
fn new_moon_day(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    // Not `MONTH`: the web's series uses its own, slightly different, mean month here.
    let mut jd = 2_415_020.759_33 + 29.530_588_68 * k + 0.000_117_8 * t2 - 0.000_000_155 * t3;
    jd += 0.000_33 * ((166.56 + 132.87 * t - 0.009_173 * t2) * DEG).sin();
    let sun = 359.2242 + 29.105_356_08 * k - 0.000_033_3 * t2 - 0.000_003_47 * t3;
    let moon = 306.0253 + 385.816_918_06 * k + 0.010_730_6 * t2 + 0.000_012_36 * t3;
    let latitude = 21.2964 + 390.670_506_46 * k - 0.001_652_8 * t2 - 0.000_002_39 * t3;
    let mut c = (0.1734 - 0.000_393 * t) * (sun * DEG).sin() + 0.0021 * (2.0 * DEG * sun).sin()
        - 0.4068 * (moon * DEG).sin()
        + 0.0161 * (DEG * 2.0 * moon).sin()
        - 0.0004 * (DEG * 3.0 * moon).sin()
        + 0.0104 * (DEG * 2.0 * latitude).sin()
        - 0.0051 * (DEG * (sun + moon)).sin()
        - 0.0074 * (DEG * (sun - moon)).sin()
        + 0.0004 * (DEG * (2.0 * latitude + sun)).sin()
        - 0.0004 * (DEG * (2.0 * latitude - sun)).sin()
        - 0.0006 * (DEG * (2.0 * latitude + moon)).sin()
        + 0.001 * (DEG * (2.0 * latitude - moon)).sin()
        + 0.0005 * (DEG * (2.0 * moon + sun)).sin();
    let delta_t = if t < -11.0 {
        0.001 + 0.000_839 * t + 0.000_226_1 * t2 - 0.000_008_45 * t3 - 0.000_000_081 * t * t3
    } else {
        -0.000_278 + 0.000_265 * t + 0.000_262 * t2
    };
    c -= delta_t;
    (jd + c + 0.5 + TIME_ZONE / 24.0).floor() as i64
}

/// Which twelfth of the ecliptic the sun is in at the start of that day (0–11).
fn sun_sector(day_number: i64) -> i64 {
    let t = (day_number as f64 - 2_451_545.5 - TIME_ZONE / 24.0) / 36525.0;
    let t2 = t * t;
    let mean = 357.5291 + 35999.0503 * t - 0.000_155_9 * t2 - 0.000_000_48 * t * t2;
    let longitude0 = 280.46645 + 36000.76983 * t + 0.000_303_2 * t2;
    let correction = (1.9146 - 0.004_817 * t - 0.000_014 * t2) * (DEG * mean).sin()
        + (0.019_993 - 0.000_101 * t) * (DEG * 2.0 * mean).sin()
        + 0.000_29 * (DEG * 3.0 * mean).sin();
    let mut longitude = (longitude0 + correction) * DEG;
    let turn = std::f64::consts::TAU;
    longitude -= turn * (longitude / turn).floor();
    ((longitude / std::f64::consts::PI) * 6.0).floor() as i64
}

/// First day of the eleventh lunar month (the one holding the winter solstice) of a year.
fn month11(year: i64) -> i64 {
    let k = ((julian_day(31, 12, year) as f64 - 2_415_021.0) / MONTH).floor() as i64;
    let start = new_moon_day(k);
    if sun_sector(start) >= 9 {
        new_moon_day(k - 1)
    } else {
        start
    }
}

/// In a year of 13 months, which month after month 11 repeats (the leap month).
fn leap_offset(start11: i64) -> i64 {
    let k = ((start11 as f64 - 2_415_021.076_998_695) / MONTH + 0.5).floor() as i64;
    let mut index = 1;
    let mut sector = sun_sector(new_moon_day(k + index));
    loop {
        let last = sector;
        index += 1;
        sector = sun_sector(new_moon_day(k + index));
        if sector == last || index >= 14 {
            break;
        }
    }
    index - 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LunarDate {
    pub day: i64,
    pub month: i64,
    pub year: i64,
    /// A repeated (nhuận) month.
    pub leap: bool,
}

/// The lunar date of a Gregorian one (`day`, `month` 1 to 12, `year`).
pub fn to_lunar(day: i64, month: i64, year: i64) -> LunarDate {
    let day_number = julian_day(day, month, year);
    let k = ((day_number as f64 - 2_415_021.076_998_695) / MONTH).floor() as i64;
    let mut month_start = new_moon_day(k + 1);
    if month_start > day_number {
        month_start = new_moon_day(k);
    }
    let mut a11 = month11(year);
    let mut b11 = a11;
    let mut lunar_year;
    if a11 >= month_start {
        lunar_year = year;
        a11 = month11(year - 1);
    } else {
        lunar_year = year + 1;
        b11 = month11(year + 1);
    }
    let lunar_day = day_number - month_start + 1;
    let diff = (month_start - a11) / 29;
    let mut leap = false;
    let mut lunar_month = diff + 11;
    if b11 - a11 > 365 {
        let leap_diff = leap_offset(a11);
        if diff >= leap_diff {
            lunar_month = diff + 10;
            leap = diff == leap_diff;
        }
    }
    if lunar_month > 12 {
        lunar_month -= 12;
    }
    if lunar_month >= 11 && diff < 4 {
        lunar_year -= 1;
    }
    LunarDate {
        day: lunar_day,
        month: lunar_month,
        year: lunar_year,
        leap,
    }
}

const STEMS: [&str; 10] = [
    "Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý",
];
const BRANCHES: [&str; 12] = [
    "Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi",
];

/// "Bính Ngọ" for 2026.
pub fn year_name(lunar_year: i64) -> String {
    format!(
        "{} {}",
        STEMS[(lunar_year + 6).rem_euclid(10) as usize],
        BRANCHES[(lunar_year + 8).rem_euclid(12) as usize]
    )
}

/// "9/10" or "1/2 nhuận": short enough for a calendar cell.
pub fn short_lunar(date: LunarDate) -> String {
    format!(
        "{}/{}{}",
        date.day,
        date.month,
        if date.leap { " nhuận" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lunar(day: i64, month: i64, year: i64, leap: bool) -> LunarDate {
        LunarDate {
            day,
            month,
            year,
            leap,
        }
    }

    #[test]
    fn finds_tet() {
        assert_eq!(to_lunar(10, 2, 2024), lunar(1, 1, 2024, false));
        assert_eq!(to_lunar(29, 1, 2025), lunar(1, 1, 2025, false));
        assert_eq!(to_lunar(17, 2, 2026), lunar(1, 1, 2026, false));
        // The day before Tết is still the last month of the year before.
        let eve = to_lunar(16, 2, 2026);
        assert_eq!((eve.month, eve.year), (12, 2025));
    }

    #[test]
    fn knows_the_leap_months_and_the_mid_autumn_festival() {
        assert_eq!(to_lunar(22, 3, 2023), lunar(1, 2, 2023, true));
        assert_eq!(to_lunar(25, 7, 2025), lunar(1, 6, 2025, true));
        assert_eq!(to_lunar(6, 10, 2025), lunar(15, 8, 2025, false));
    }

    /// What the web's own `lunar.ts` gives for dates from 2019 to 2030 (Gregorian day, month and
    /// year; then the lunar day, month, year and whether the month is a leap one).
    #[test]
    fn matches_the_webs_calendar_on_a_spread_of_dates() {
        let golden: [(i64, i64, i64, i64, i64, i64, bool); 46] = [
            (18, 4, 2026, 2, 3, 2026, false),
            (19, 9, 2030, 22, 8, 2030, false),
            (20, 11, 2021, 16, 10, 2021, false),
            (10, 9, 2028, 22, 7, 2028, false),
            (17, 3, 2028, 22, 2, 2028, false),
            (23, 3, 2021, 11, 2, 2021, false),
            (4, 11, 2029, 28, 9, 2029, false),
            (11, 9, 2024, 9, 8, 2024, false),
            (26, 5, 2022, 26, 4, 2022, false),
            (13, 6, 2029, 2, 5, 2029, false),
            (5, 3, 2028, 10, 2, 2028, false),
            (15, 5, 2022, 15, 4, 2022, false),
            (22, 6, 2030, 22, 5, 2030, false),
            (25, 6, 2021, 16, 5, 2021, false),
            (16, 4, 2028, 22, 3, 2028, false),
            (4, 9, 2029, 26, 7, 2029, false),
            (20, 2, 2026, 4, 1, 2026, false),
            (8, 9, 2023, 24, 7, 2023, false),
            (12, 5, 2023, 23, 3, 2023, false),
            (1, 6, 2030, 1, 5, 2030, false),
            (19, 2, 2022, 19, 1, 2022, false),
            (8, 4, 2019, 4, 3, 2019, false),
            (23, 3, 2024, 14, 2, 2024, false),
            (24, 7, 2024, 19, 6, 2024, false),
            (1, 9, 2026, 20, 7, 2026, false),
            (15, 6, 2025, 20, 5, 2025, false),
            (14, 4, 2026, 27, 2, 2026, false),
            (15, 3, 2030, 12, 2, 2030, false),
            (1, 8, 2029, 22, 6, 2029, false),
            (12, 8, 2026, 30, 6, 2026, false),
            (8, 9, 2028, 20, 7, 2028, false),
            (14, 12, 2028, 29, 10, 2028, false),
            (19, 7, 2021, 10, 6, 2021, false),
            (20, 7, 2029, 10, 6, 2029, false),
            (3, 12, 2020, 19, 10, 2020, false),
            (23, 6, 2021, 14, 5, 2021, false),
            (7, 11, 2022, 14, 10, 2022, false),
            (13, 5, 2028, 19, 4, 2028, false),
            (20, 4, 2019, 16, 3, 2019, false),
            (28, 10, 2028, 11, 9, 2028, false),
            (11, 12, 2026, 3, 11, 2026, false),
            (31, 12, 2026, 23, 11, 2026, false),
            (1, 1, 2027, 24, 11, 2026, false),
            (28, 2, 2028, 4, 2, 2028, false),
            (29, 2, 2028, 5, 2, 2028, false),
            (15, 9, 2024, 13, 8, 2024, false),
        ];
        for (d, m, y, day, month, year, leap) in golden {
            assert_eq!(
                to_lunar(d, m, y),
                lunar(day, month, year, leap),
                "{d}/{m}/{y}"
            );
        }
    }

    #[test]
    fn names_the_year() {
        assert_eq!(year_name(2026), "Bính Ngọ");
        assert_eq!(year_name(2025), "Ất Tỵ");
        assert_eq!(year_name(2024), "Giáp Thìn");
    }

    #[test]
    fn writes_a_short_date_for_a_calendar_cell() {
        assert_eq!(short_lunar(lunar(9, 10, 2026, false)), "9/10");
        assert_eq!(short_lunar(lunar(1, 2, 2023, true)), "1/2 nhuận");
    }

    #[test]
    fn the_julian_day_is_the_astronomers() {
        // 2000-01-01 is JD 2451545 at noon, whose day number is 2451545.
        assert_eq!(julian_day(1, 1, 2000), 2_451_545);
        assert_eq!(julian_day(1, 3, 2000) - julian_day(1, 2, 2000), 29);
    }

    #[test]
    fn a_month_runs_twenty_nine_or_thirty_days_and_a_year_twelve_or_thirteen_of_them() {
        // Walk 2026 and watch the lunar day: it counts up by one, and falls back to 1 at each
        // new moon after 29 or 30.
        let mut last = to_lunar(1, 1, 2026);
        let mut starts = 0;
        for offset in 1..365 {
            let jd = julian_day(1, 1, 2026) + offset;
            // Back to a Gregorian date by walking the calendar from January 1.
            let (month, day) = month_day(2026, offset as u32);
            assert_eq!(julian_day(i64::from(day), i64::from(month), 2026), jd);
            let now = to_lunar(i64::from(day), i64::from(month), 2026);
            if now.day == 1 {
                starts += 1;
                assert!(last.day == 29 || last.day == 30, "{last:?} before {now:?}");
            } else {
                assert_eq!(now.day, last.day + 1);
            }
            last = now;
        }
        assert!((12..=14).contains(&starts), "{starts} new moons in a year");
    }

    /// The month and day `offset` days after January 1 of a (non-leap) year.
    fn month_day(year: i64, offset: u32) -> (u32, u32) {
        let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        assert!(year % 4 != 0, "a test for a year of 365 days");
        let mut left = offset;
        for (i, length) in lengths.iter().enumerate() {
            if left < *length {
                return (i as u32 + 1, left + 1);
            }
            left -= length;
        }
        unreachable!()
    }
}
