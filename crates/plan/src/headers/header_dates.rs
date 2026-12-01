//! The dates of the `Deprecation` (RFC 9745) and `Sunset` (RFC 8594) response headers, computed
//! from the date's fields under any server zone.

use seampact_diagnostics::InternalError;
use seampact_ir::is_ir_calendar_date;
use seampact_target::TargetFailure;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const YEAR_DIGITS: usize = 4;
const DAY_DIGITS: usize = 2;
const SECONDS_PER_DAY: i64 = 86_400;
const DAYS_PER_WEEK: i64 = 7;
// 1970-01-01 is a Thursday, the fifth entry of `WEEKDAYS`.
const EPOCH_WEEKDAY_INDEX: i64 = 4;
const MONTHS_PER_YEAR: i64 = 12;
const DAYS_PER_ERA: i64 = 146_097;
const YEARS_PER_ERA: i64 = 400;
const DAYS_FROM_MARCH_ERA_TO_EPOCH: i64 = 719_468;

/// The midnight UTC that starts a calendar day.
struct UtcMidnight {
    year: i64,
    month_name: &'static str,
    day: i64,
    weekday_name: &'static str,
    days_since_epoch: i64,
}

/// The `Deprecation` header value of the calendar date `date`: its midnight UTC in seconds since
/// the epoch, written `@<seconds>`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `date` is no calendar date; the caller checks it first.
pub(super) fn deprecation_value(date: &str) -> Result<String, TargetFailure> {
    let midnight = utc_midnight(date)?;

    Ok(format!("@{}", midnight.days_since_epoch * SECONDS_PER_DAY))
}

/// The `Sunset` header value of the calendar date `date`: its midnight UTC as an HTTP date.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `date` is no calendar date; the caller checks it first.
pub(super) fn sunset_value(date: &str) -> Result<String, TargetFailure> {
    let midnight = utc_midnight(date)?;

    Ok(format!(
        "{}, {:0day_digits$} {} {:0year_digits$} 00:00:00 GMT",
        midnight.weekday_name,
        midnight.day,
        midnight.month_name,
        midnight.year,
        day_digits = DAY_DIGITS,
        year_digits = YEAR_DIGITS,
    ))
}

fn utc_midnight(date: &str) -> Result<UtcMidnight, TargetFailure> {
    calendar_midnight(date).ok_or_else(|| {
        TargetFailure::Internal(InternalError::new(format!("'{date}' is no calendar date")))
    })
}

fn calendar_midnight(date: &str) -> Option<UtcMidnight> {
    if !is_ir_calendar_date(date) {
        return None;
    }

    let parts: Vec<&str> = date.split('-').collect();
    let [year_text, month_text, day_text] = parts.as_slice() else {
        return None;
    };
    let year: i64 = year_text.parse().ok()?;
    let month: i64 = month_text.parse().ok()?;
    let day: i64 = day_text.parse().ok()?;
    let days_since_epoch = days_from_civil(year, month, day);

    Some(UtcMidnight {
        year,
        month_name: MONTHS.get(usize::try_from(month - 1).ok()?).copied()?,
        day,
        weekday_name: WEEKDAYS
            .get(
                usize::try_from((days_since_epoch + EPOCH_WEEKDAY_INDEX).rem_euclid(DAYS_PER_WEEK))
                    .ok()?,
            )
            .copied()?,
        days_since_epoch,
    })
}

// The days from 1970-01-01 to a day of the proleptic Gregorian calendar, years counted from
// March so the leap day ends its year.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let march_year = if month <= 2 { year - 1 } else { year };
    let era = march_year.div_euclid(YEARS_PER_ERA);
    let year_of_era = march_year.rem_euclid(YEARS_PER_ERA);
    let month_from_march = (month + MONTHS_PER_YEAR - 3) % MONTHS_PER_YEAR;
    let day_of_march_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_march_year;

    era * DAYS_PER_ERA + day_of_era - DAYS_FROM_MARCH_ERA_TO_EPOCH
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const VECTORS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/core/spec/vectors/ir/header-values.json"
    );

    #[test]
    fn writes_the_shared_deprecation_and_sunset_vectors() {
        let document: Value =
            serde_json::from_str(&std::fs::read_to_string(VECTORS).unwrap()).unwrap();
        let mut checked = 0;

        for case in document["cases"].as_array().unwrap() {
            let (Some(header), Some(expected)) =
                (case["header"].as_str(), case["expected"].as_str())
            else {
                continue;
            };
            let deprecated = &case["fragment"]["deprecated"];

            let value = match header {
                "deprecation" => deprecation_value(deprecated["since"].as_str().unwrap()),
                "sunset" => sunset_value(deprecated["sunset"].as_str().unwrap()),
                _ => continue,
            };

            assert_eq!(value.unwrap(), expected, "{}", case["id"]);
            checked += 1;
        }

        assert!(checked > 0);
    }

    #[test]
    fn a_year_below_100_is_written_as_dated_never_as_a_1900s_year() {
        assert_eq!(deprecation_value("0099-03-01").unwrap(), "@-59037897600");
        assert_eq!(
            sunset_value("0099-03-01").unwrap(),
            "Sun, 01 Mar 0099 00:00:00 GMT"
        );
    }

    #[test]
    fn the_first_and_the_last_calendar_days_and_the_epoch() {
        assert_eq!(deprecation_value("0001-01-01").unwrap(), "@-62135596800");
        assert_eq!(
            sunset_value("0001-01-01").unwrap(),
            "Mon, 01 Jan 0001 00:00:00 GMT"
        );
        assert_eq!(deprecation_value("9999-12-31").unwrap(), "@253402214400");
        assert_eq!(
            sunset_value("9999-12-31").unwrap(),
            "Fri, 31 Dec 9999 00:00:00 GMT"
        );
        assert_eq!(deprecation_value("1970-01-01").unwrap(), "@0");
        assert_eq!(
            sunset_value("1970-01-01").unwrap(),
            "Thu, 01 Jan 1970 00:00:00 GMT"
        );
    }

    #[test]
    fn leap_days_exist_in_years_divisible_by_400_not_by_100() {
        assert!(deprecation_value("2000-02-29").is_ok());
        assert_eq!(
            sunset_value("2000-02-29").unwrap(),
            "Tue, 29 Feb 2000 00:00:00 GMT"
        );
        assert!(deprecation_value("1900-02-29").is_err());
    }

    #[test]
    fn a_text_that_is_no_calendar_date_is_an_internal_failure() {
        for text in ["2026-02-30", "2026-1-1", "", "soon", "2026-13-01"] {
            let TargetFailure::Internal(error) = sunset_value(text).unwrap_err() else {
                panic!("expected an internal failure for {text:?}");
            };

            assert_eq!(error.what(), format!("'{text}' is no calendar date"));
        }
    }
}
