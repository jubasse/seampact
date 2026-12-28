//! The formats of a contract's texts.

/// The length of each group of a UUID.
const UUID_GROUP_LENGTHS: [usize; 5] = [8, 4, 4, 4, 12];
/// `2026-12-28`.
const DATE_LENGTH: usize = 10;
/// `10:20:30`.
const CLOCK_LENGTH: usize = 8;
const MOST_FRACTION_DIGITS: usize = 9;

/// Whether a text is a UUID: `8-4-4-4-12` hexadecimal digits, in either case.
#[must_use]
pub fn is_uuid(text: &str) -> bool {
    let mut groups = text.split('-');
    let has_every_group = UUID_GROUP_LENGTHS.iter().all(|length| {
        groups.next().is_some_and(|group| {
            group.len() == *length && group.bytes().all(|digit| digit.is_ascii_hexdigit())
        })
    });

    has_every_group && groups.next().is_none()
}

/// Whether a text is an RFC 3339 `date-time`: an offset is required, a fraction has one to nine digits, and a leap
/// second is refused.
#[must_use]
pub fn is_date_time(text: &str) -> bool {
    parse_date_time(text).is_some()
}

fn parse_date_time(text: &str) -> Option<()> {
    let (date, after_date) = text.split_at_checked(DATE_LENGTH)?;
    let (clock, after_clock) = after_date
        .strip_prefix(['T', 't'])?
        .split_at_checked(CLOCK_LENGTH)?;
    let (hour_and_minute, second) = clock.rsplit_once(':')?;
    let offset = strip_fraction(after_clock)?;

    let is_valid = is_calendar_date(date)?
        && is_time_of_day(hour_and_minute)?
        && digits(second, 2)? < 60
        && is_offset(offset)?;

    is_valid.then_some(())
}

fn is_calendar_date(date: &str) -> Option<bool> {
    let (year, month_and_day) = date.split_once('-')?;
    let (month, day) = month_and_day.split_once('-')?;
    let year = digits(year, 4)?;
    let is_leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let day_count = match digits(month, 2)? {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year => 29,
        2 => 28,
        _ => return None,
    };

    Some((1..=day_count).contains(&digits(day, 2)?))
}

fn is_time_of_day(hour_and_minute: &str) -> Option<bool> {
    let (hour, minute) = hour_and_minute.split_once(':')?;

    Some(digits(hour, 2)? < 24 && digits(minute, 2)? < 60)
}

fn is_offset(offset: &str) -> Option<bool> {
    if matches!(offset, "Z" | "z") {
        return Some(true);
    }

    is_time_of_day(offset.strip_prefix(['+', '-'])?)
}

/// What follows an optional fraction; none when the fraction has no digit, or too many.
fn strip_fraction(text: &str) -> Option<&str> {
    let Some(fraction) = text.strip_prefix('.') else {
        return Some(text);
    };
    let rest = fraction.trim_start_matches(|digit: char| digit.is_ascii_digit());
    let digit_count = fraction.len() - rest.len();

    (1..=MOST_FRACTION_DIGITS)
        .contains(&digit_count)
        .then_some(rest)
}

/// The value of a text of exactly `count` digits.
fn digits(text: &str, count: usize) -> Option<u32> {
    let is_written_in_digits =
        text.len() == count && text.bytes().all(|digit| digit.is_ascii_digit());

    is_written_in_digits.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid_is_five_groups_of_hexadecimal_digits() {
        let cases = [
            ("6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e42", true),
            ("6F1C2A4E-8B1D-4C3A-9F2E-1D5B7A9C0E42", true),
            ("00000000-0000-0000-0000-000000000000", true),
            ("6f1c2a4e8b1d4c3a9f2e1d5b7a9c0e42", false),
            ("6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e42-", false),
            ("6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e4", false),
            ("6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e4g", false),
            ("{6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e42}", false),
            ("6f1c2a4e-8b1d-4c3a-9f2e-1d5b7a9c0e\u{e9}", false),
            ("", false),
        ];

        for (text, expected) in cases {
            assert_eq!(is_uuid(text), expected, "text {text:?}");
        }
    }

    #[test]
    fn a_date_time_is_an_instant_with_an_offset() {
        let accepted = [
            "2026-12-28T10:20:30Z",
            "2026-12-28t10:20:30z",
            "2026-12-28T10:20:30.1+04:00",
            "2026-12-28T10:20:30.123456789-23:59",
            "2024-02-29T00:00:00Z",
            "2000-02-29T23:59:59Z",
            "0000-01-01T00:00:00Z",
        ];
        let refused = [
            "2026-12-28",
            "2026-12-28T10:20:30",
            "2026-12-28 10:20:30Z",
            "2026-12-28T10:20Z",
            "2026-12-28T24:00:00Z",
            "2026-12-28T10:60:30Z",
            "2026-12-28T10:20:60Z",
            "2026-12-28T10:20:30.Z",
            "2026-12-28T10:20:30.1234567890Z",
            "2026-12-28T10:20:30,5Z",
            "2026-12-28T10:20:30+4:00",
            "2026-12-28T10:20:30+0400",
            "2026-12-28T10:20:30+24:00",
            "2026-12-28T10:20:30Z ",
            "2026-13-01T00:00:00Z",
            "2026-00-01T00:00:00Z",
            "2026-02-29T00:00:00Z",
            "1900-02-29T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-04-00T00:00:00Z",
            "+026-04-01T00:00:00Z",
            "2026-12-2\u{e9}T10:20:30Z",
            "",
        ];

        for text in accepted {
            assert!(is_date_time(text), "text {text:?}");
        }

        for text in refused {
            assert!(!is_date_time(text), "text {text:?}");
        }
    }
}
