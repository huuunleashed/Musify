//! What the account page says and checks, as plain functions (`apps/web/src/account/model.ts`,
//! the checks in `features/account/*.tsx`, and the `vi-VN` formats the web gets from `Intl`).

use rune::time::LocalTime;

use crate::api::User;

/// Passwords for anything new: 8–128 characters (the server's rule).
pub const MIN_PASSWORD_LENGTH: usize = 8;

/// The name to show: full name, then username, then the part of the e-mail before the @
/// (`displayName`).
pub fn display_name(user: &User) -> String {
    let pick = |v: &Option<String>| v.as_deref().map(str::trim).unwrap_or("").to_owned();
    let email = pick(&user.email);
    [
        pick(&user.full_name),
        pick(&user.user_name),
        email.split('@').next().unwrap_or("").to_owned(),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_else(|| "Người dùng Musify".to_owned())
}

/// Up to two letters for an avatar: first letters of the first and last word (`initials`).
/// A letter keeps the combining marks after it, as the web's grapheme segmenter keeps them.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first_letter = |word: Option<&&str>| -> String {
        let Some(word) = word else {
            return String::new();
        };
        let mut chars = word.chars();
        let mut out: String = chars.next().map(String::from).unwrap_or_default();
        out.extend(chars.take_while(|c| is_combining(*c)));
        out
    };
    let last = if words.len() > 1 {
        first_letter(words.last())
    } else {
        String::new()
    };
    let both = (first_letter(words.first()) + &last).to_uppercase();
    if both.is_empty() {
        "?".to_owned()
    } else {
        both
    }
}

fn is_combining(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// `/^[^\s@]+@[^\s@]+\.[^\s@]+$/`: something, an @, something, a dot, something.
pub fn valid_email(text: &str) -> bool {
    let bad = |part: &str| part.is_empty() || part.chars().any(|c| c.is_whitespace() || c == '@');
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    if bad(local) || domain.contains(char::is_whitespace) || domain.contains('@') {
        return false;
    }
    // Some dot with text on both sides; the regex backtracks to any such dot.
    domain
        .char_indices()
        .filter(|(_, c)| *c == '.')
        .any(|(i, _)| i > 0 && i + 1 < domain.len())
}

/// First problem with a registration form, in the order the fields appear (`registrationProblem`).
pub fn registration_problem(full_name: &str, email: &str, password: &str) -> Option<String> {
    if full_name.trim().chars().count() < 2 {
        return Some("Nhập tên hiển thị của bạn.".into());
    }
    if !valid_email(email.trim()) {
        return Some("Nhập một địa chỉ e-mail hợp lệ.".into());
    }
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Some(format!("Mật khẩu cần ít nhất {MIN_PASSWORD_LENGTH} ký tự."));
    }
    None
}

/// The account page's "Đổi mật khẩu" checks, before asking the server (`PasswordForm`).
pub fn new_password_problem(next: &str, again: &str) -> Option<String> {
    if next.chars().count() < MIN_PASSWORD_LENGTH {
        return Some(format!(
            "Mật khẩu mới cần ít nhất {MIN_PASSWORD_LENGTH} ký tự."
        ));
    }
    if next != again {
        return Some("Hai lần nhập mật khẩu mới không khớp nhau.".into());
    }
    None
}

/// The second step of "Quên mật khẩu?" (`ForgotPassword`'s `confirm`).
pub fn reset_problem(code: &str, password: &str, again: &str) -> Option<String> {
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Some("Mã xác nhận gồm 6 chữ số.".into());
    }
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Some(format!("Mật khẩu cần ít nhất {MIN_PASSWORD_LENGTH} ký tự."));
    }
    if password != again {
        return Some("Hai lần nhập mật khẩu không khớp nhau.".into());
    }
    None
}

/// A display name the server takes: 2 characters or more once trimmed (`Name`'s check).
pub fn name_problem(name: &str) -> Option<&'static str> {
    (name.trim().chars().count() < 2).then_some("Tên hiển thị cần ít nhất 2 ký tự.")
}

/// What a reset-code field keeps of what was typed: digits, six at most.
pub fn code_digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).take(6).collect()
}

/// "Chrome trên Windows" from a browser's user agent (`deviceLabel`). Order matters: Edge says
/// it is Chrome too.
pub fn device_label(ua: &str) -> String {
    let has = |needle: &str| ua.contains(needle);
    let browser = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        Some("Edge")
    } else if has("OPR/") || has("Opera") {
        Some("Opera")
    } else if has("SamsungBrowser/") {
        Some("Samsung Internet")
    } else if has("Firefox/") || has("FxiOS/") {
        Some("Firefox")
    } else if has("CriOS/") || has("Chrome/") {
        Some("Chrome")
    } else if has("Safari/") {
        Some("Safari")
    } else {
        None
    };
    let system = if has("iPhone") || has("iPad") || has("iPod") {
        Some("iOS")
    } else if has("Android") {
        Some("Android")
    } else if has("CrOS") {
        Some("ChromeOS")
    } else if has("Windows") {
        Some("Windows")
    } else if has("Mac OS X") || has("Macintosh") {
        Some("macOS")
    } else if has("Linux") {
        Some("Linux")
    } else {
        None
    };
    match (browser, system) {
        (Some(b), Some(s)) => format!("{b} trên {s}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        (None, None) => "Thiết bị không rõ".to_owned(),
    }
}

/// Milliseconds since the epoch from the server's `2026-12-11T03:04:05.678Z` (and any RFC 3339
/// time in UTC); `None` for anything else.
pub fn parse_iso_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once('T')?;
    let mut d = date.splitn(3, '-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    let time = time
        .strip_suffix('Z')
        .or_else(|| time.strip_suffix("+00:00"))?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut t = clock.splitn(3, ':');
    let hour: i64 = t.next()?.parse().ok()?;
    let minute: i64 = t.next()?.parse().ok()?;
    let second: i64 = t.next()?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let millis: i64 = if fraction.is_empty() {
        0
    } else {
        let digits: String = fraction.chars().take(3).collect();
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        format!("{digits:0<3}").parse().ok()?
    };
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis)
}

/// Days from 1970-01-01 to a proleptic Gregorian date.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "09:07 5/1/2026": `Intl.DateTimeFormat('vi-VN', { day, month, year: 'numeric', hour,
/// minute: '2-digit' })` (`formatWhen`), on a clock `offset` seconds east of UTC. "—" when the
/// server gave no time.
pub fn format_when_at(ms: Option<i64>, offset: i32) -> String {
    let Some(ms) = ms else {
        return "—".to_owned();
    };
    let at = LocalTime::at_offset(ms, offset);
    format!(
        "{:02}:{:02} {}/{}/{}",
        at.hour, at.minute, at.day, at.month, at.year
    )
}

/// [`format_when_at`] on this computer's clock.
pub fn format_when(ms: Option<i64>) -> String {
    format_when_at(ms, ms.map_or(0, |ms| LocalTime::at(ms).offset))
}

/// "5 tháng 1, 2026": `{ day: 'numeric', month: 'long', year: 'numeric' }` in `vi-VN`.
pub fn format_day_at(ms: i64, offset: i32) -> String {
    let at = LocalTime::at_offset(ms, offset);
    format!("{} tháng {}, {}", at.day, at.month, at.year)
}

pub fn format_day(ms: i64) -> String {
    format_day_at(ms, LocalTime::at(ms).offset)
}

/// "09:07": `{ hour: '2-digit', minute: '2-digit' }` in `vi-VN`.
pub fn format_clock_at(ms: i64, offset: i32) -> String {
    let at = LocalTime::at_offset(ms, offset);
    format!("{:02}:{:02}", at.hour, at.minute)
}

pub fn format_clock(ms: i64) -> String {
    format_clock_at(ms, LocalTime::at(ms).offset)
}

/// "1.234.567": `Intl.NumberFormat('vi-VN')`.
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// The address of a picture the server named (`/api/avatars/<id>?v=<version>`), on the
/// server's own origin (`pictureUrl`). Anything else is not a picture it serves.
pub fn picture_url(origin: &str, path: Option<&str>) -> Option<String> {
    path.filter(|p| p.starts_with("/api/avatars/"))
        .map(|p| format!("{origin}{p}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(full: Option<&str>, name: Option<&str>, email: Option<&str>) -> User {
        User {
            id: "u".into(),
            full_name: full.map(Into::into),
            user_name: name.map(Into::into),
            email: email.map(Into::into),
            role: None,
        }
    }

    #[test]
    fn names_fall_back_as_the_web_does() {
        assert_eq!(display_name(&user(Some(" An "), Some("an"), None)), "An");
        assert_eq!(display_name(&user(Some(" "), Some("owner"), None)), "owner");
        assert_eq!(
            display_name(&user(None, None, Some("binh.tran@example.com"))),
            "binh.tran"
        );
        assert_eq!(display_name(&user(None, None, None)), "Người dùng Musify");
    }

    #[test]
    fn initials_take_the_first_and_last_word() {
        assert_eq!(initials("Nguyễn Văn An"), "NA");
        assert_eq!(initials("  đức  "), "Đ");
        assert_eq!(initials(""), "?");
        // A letter written with a combining mark stays one letter.
        assert_eq!(initials("e\u{0301}m"), "E\u{0301}");
    }

    #[test]
    fn email_addresses_are_checked_like_the_web_pattern() {
        assert!(valid_email("a@b.co"));
        assert!(valid_email("an.nguyen@mail.example.vn"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a b@c.d"));
        assert!(!valid_email("@b.c"));
        assert!(!valid_email("a@.c"));
        assert!(!valid_email("a@b."));
        assert!(!valid_email("a@@b.c"));
    }

    #[test]
    fn a_registration_says_its_first_problem() {
        assert_eq!(
            registration_problem("A", "a@b.co", "12345678").as_deref(),
            Some("Nhập tên hiển thị của bạn.")
        );
        assert_eq!(
            registration_problem("An", "ab.co", "12345678").as_deref(),
            Some("Nhập một địa chỉ e-mail hợp lệ.")
        );
        assert_eq!(
            registration_problem("An", " a@b.co ", "1234567").as_deref(),
            Some("Mật khẩu cần ít nhất 8 ký tự.")
        );
        assert_eq!(registration_problem("An", "a@b.co", "12345678"), None);
    }

    #[test]
    fn password_checks_word_their_problems() {
        assert_eq!(
            new_password_problem("short", "short").as_deref(),
            Some("Mật khẩu mới cần ít nhất 8 ký tự.")
        );
        assert_eq!(
            new_password_problem("longenough", "longenougH").as_deref(),
            Some("Hai lần nhập mật khẩu mới không khớp nhau.")
        );
        assert_eq!(new_password_problem("longenough", "longenough"), None);
        assert_eq!(
            reset_problem("12345", "longenough", "longenough").as_deref(),
            Some("Mã xác nhận gồm 6 chữ số.")
        );
        assert_eq!(
            reset_problem(" 123456 ", "short", "short").as_deref(),
            Some("Mật khẩu cần ít nhất 8 ký tự.")
        );
        assert_eq!(
            reset_problem("123456", "longenough", "other one").as_deref(),
            Some("Hai lần nhập mật khẩu không khớp nhau.")
        );
        assert_eq!(reset_problem("123456", "longenough", "longenough"), None);
        assert_eq!(
            name_problem(" a "),
            Some("Tên hiển thị cần ít nhất 2 ký tự.")
        );
        assert_eq!(name_problem("Ân"), None);
        assert_eq!(code_digits("12-34 5a678"), "123456");
    }

    #[test]
    fn devices_are_named_by_browser_and_system() {
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
        assert_eq!(device_label(edge), "Edge trên Windows");
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
        assert_eq!(device_label(iphone), "Safari trên iOS");
        let android = "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
        assert_eq!(device_label(android), "Chrome trên Android");
        assert_eq!(device_label("MusifyDesktop/0.1.0 (Windows)"), "Windows");
        assert_eq!(device_label("curl/8.0"), "Thiết bị không rõ");
    }

    #[test]
    fn server_times_parse_to_milliseconds() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(
            parse_iso_ms("2026-01-05T02:07:03.250Z"),
            Some(1_767_578_823_250)
        );
        assert_eq!(
            parse_iso_ms("2026-01-05T02:07:03Z"),
            Some(1_767_578_823_000)
        );
        assert_eq!(parse_iso_ms("2026-13-05T02:07:03Z"), None);
        assert_eq!(parse_iso_ms("not a time"), None);
        assert_eq!(parse_iso_ms(""), None);
    }

    #[test]
    fn times_read_as_vi_vn_writes_them() {
        // 2026-01-05 02:07 UTC is 09:07 in Hà Nội (UTC+7).
        let ms = 1_767_578_823_250;
        assert_eq!(format_when_at(Some(ms), 7 * 3600), "09:07 5/1/2026");
        assert_eq!(format_when_at(None, 0), "—");
        assert_eq!(format_day_at(ms, 7 * 3600), "5 tháng 1, 2026");
        assert_eq!(format_clock_at(ms, 7 * 3600), "09:07");
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1.000");
        assert_eq!(format_count(1_234_567), "1.234.567");
    }

    #[test]
    fn only_the_servers_picture_paths_become_addresses() {
        assert_eq!(
            picture_url("http://localhost:4000", Some("/api/avatars/u1?v=3")).as_deref(),
            Some("http://localhost:4000/api/avatars/u1?v=3")
        );
        assert_eq!(picture_url("http://x", Some("https://evil/a.png")), None);
        assert_eq!(picture_url("http://x", None), None);
    }
}
