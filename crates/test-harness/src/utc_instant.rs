//! An instant as `toISOString` writes it.

const MILLISECONDS_PER_SECOND: i128 = 1_000;
const SECONDS_PER_DAY: i128 = 86_400;

/// The RFC 3339 text `YYYY-MM-DDTHH:MM:SS.sssZ` of an instant after (or before) the Unix epoch.
///
/// `None` when the year has no four-digit form. The date follows the civil-from-days algorithm
/// of the proleptic Gregorian calendar.
pub(crate) fn utc_instant(epoch_milliseconds: i128) -> Option<String> {
    let seconds = epoch_milliseconds.div_euclid(MILLISECONDS_PER_SECOND);
    let millisecond = epoch_milliseconds.rem_euclid(MILLISECONDS_PER_SECOND);
    let second_of_day = seconds.rem_euclid(SECONDS_PER_DAY);

    let shifted_days = seconds.div_euclid(SECONDS_PER_DAY).checked_add(719_468)?;
    let era = shifted_days.div_euclid(146_097);
    let day_of_era = shifted_days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = era
        .checked_mul(400)?
        .checked_add(year_of_era + i128::from(month <= 2))?;

    if !(0..=9999).contains(&year) {
        return None;
    }

    let hour = second_of_day / 3_600;
    let minute = second_of_day % 3_600 / 60;
    let second = second_of_day % 60;

    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millisecond:03}Z"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instants_read_as_to_iso_string_writes_them() {
        let cases = [
            (0, Some("1970-01-01T00:00:00.000Z")),
            (-1, Some("1969-12-31T23:59:59.999Z")),
            (951_827_696_007, Some("2000-02-29T12:34:56.007Z")),
            (4_107_542_400_000, Some("2100-03-01T00:00:00.000Z")),
            (253_402_300_800_000, None),
            (i128::MAX, None),
        ];

        for (milliseconds, expected) in cases {
            let written = utc_instant(milliseconds);

            assert_eq!(written.as_deref(), expected, "input {milliseconds}");
        }
    }
}
