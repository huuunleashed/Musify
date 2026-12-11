//! The time in Vietnamese words, as people say it: "chín giờ rưỡi", "mười giờ kém mười lăm",
//! with the part of the day (`apps/web/src/features/relax/clockWords.ts`). Pure.

const DIGITS: [&str; 10] = [
    "không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín",
];

/// 0 to 59 in words: "mười lăm", "hai mươi mốt", "ba mươi tư".
pub fn number_words(value: u32) -> String {
    if value < 10 {
        return DIGITS[value as usize].to_owned();
    }
    let tens = (value / 10) as usize % 10;
    let ones = (value % 10) as usize;
    let head = if tens == 1 {
        "mười".to_owned()
    } else {
        format!("{} mươi", DIGITS[tens])
    };
    if ones == 0 {
        return head;
    }
    // After "mươi", one is "mốt" and four is often "tư"; after any ten, five is "lăm".
    let tail = match ones {
        5 => "lăm",
        1 if tens > 1 => "mốt",
        4 if tens > 1 => "tư",
        _ => DIGITS[ones],
    };
    format!("{head} {tail}")
}

/// The part of the day an hour (0–23) falls in.
pub fn day_part(hour: u32) -> &'static str {
    match hour {
        0..=3 => "đêm",
        4..=10 => "sáng",
        11..=12 => "trưa",
        13..=17 => "chiều",
        18..=21 => "tối",
        _ => "đêm",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spoken {
    /// "chín giờ rưỡi"
    pub words: String,
    /// "sáng", "chiều"… for the hour named
    pub part: &'static str,
}

/// The time as said aloud, on a twelve-hour clock. From :45 on it counts down to the next hour
/// ("kém"), the way people round it.
pub fn spoken_time(hour: u32, minute: u32) -> Spoken {
    let counting = minute >= 45;
    let named = if counting { (hour + 1) % 24 } else { hour };
    let twelve = if named % 12 == 0 { 12 } else { named % 12 };
    let hours = format!("{} giờ", number_words(twelve));
    let words = if counting {
        format!("{hours} kém {}", number_words(60 - minute))
    } else if minute == 0 {
        format!("{hours} đúng")
    } else if minute == 30 {
        format!("{hours} rưỡi")
    } else {
        format!("{hours} {} phút", number_words(minute))
    };
    Spoken {
        words,
        part: day_part(named),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_numbers_the_vietnamese_way() {
        assert_eq!(number_words(5), "năm");
        assert_eq!(number_words(10), "mười");
        assert_eq!(number_words(11), "mười một");
        assert_eq!(number_words(15), "mười lăm");
        assert_eq!(number_words(20), "hai mươi");
        assert_eq!(number_words(21), "hai mươi mốt");
        assert_eq!(number_words(24), "hai mươi tư");
        assert_eq!(number_words(25), "hai mươi lăm");
        assert_eq!(number_words(14), "mười bốn");
        assert_eq!(number_words(59), "năm mươi chín");
    }

    #[test]
    fn rounds_to_the_hour_the_half_and_the_quarter_to() {
        let say = |h, m| {
            let s = spoken_time(h, m);
            (s.words, s.part)
        };
        assert_eq!(say(9, 0), ("chín giờ đúng".to_owned(), "sáng"));
        assert_eq!(say(9, 30), ("chín giờ rưỡi".to_owned(), "sáng"));
        assert_eq!(say(14, 25).0, "hai giờ hai mươi lăm phút");
        assert_eq!(
            say(10, 45),
            ("mười một giờ kém mười lăm".to_owned(), "trưa")
        );
        assert_eq!(say(23, 50), ("mười hai giờ kém mười".to_owned(), "đêm"));
        assert_eq!(say(0, 5).0, "mười hai giờ năm phút");
    }

    #[test]
    fn names_the_part_of_the_day() {
        assert_eq!(day_part(2), "đêm");
        assert_eq!(day_part(7), "sáng");
        assert_eq!(day_part(12), "trưa");
        assert_eq!(day_part(16), "chiều");
        assert_eq!(day_part(20), "tối");
        assert_eq!(day_part(23), "đêm");
    }

    #[test]
    fn every_minute_of_the_day_has_words() {
        for hour in 0..24 {
            for minute in 0..60 {
                let s = spoken_time(hour, minute);
                assert!(s.words.contains("giờ"), "{hour}:{minute}");
            }
        }
    }
}
