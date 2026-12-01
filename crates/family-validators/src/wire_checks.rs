//! The generated checks the validators share: the code point counter, the `date-time` check and
//! the exact integer `multipleOf` check.

use std::fmt;

/// The export of the code point counter.
pub const CODE_POINT_LENGTH: &str = "codePointLength";

/// The export of the `date-time` check.
pub const IS_DATE_TIME: &str = "isDateTime";

/// The export of the exact integer `multipleOf` check.
pub const IS_INTEGER_MULTIPLE: &str = "isIntegerMultiple";

/// One check of the `wire-checks` module that a validators module imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireCheck {
    /// `codePointLength`.
    CodePointLength,
    /// `isDateTime`.
    IsDateTime,
    /// `isIntegerMultiple`.
    IsIntegerMultiple,
}

impl WireCheck {
    /// The name the check is exported and imported by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::CodePointLength => CODE_POINT_LENGTH,
            Self::IsDateTime => IS_DATE_TIME,
            Self::IsIntegerMultiple => IS_INTEGER_MULTIPLE,
        }
    }
}

impl fmt::Display for WireCheck {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// The checks module. A JavaScript string's `length` counts UTF-16 units, JSON Schema's lengths
/// code points. `date-time` follows ADR 0003 section 8: `T` and `Z` in either case, a fraction of
/// 1 to 9 digits, a required offset, a real calendar date, and no leap second. `setUTCFullYear`
/// keeps the years 0 to 99 as written. An integer step is the plan's reduced `integerStep`: the
/// remainder is exact on every integer a JavaScript number holds, where a floating-point division
/// is not; a value that is no integer is the integer check's issue.
pub const WIRE_CHECKS_SOURCE: &str = r#"export function codePointLength(value: string): number {
return Array.from(value).length;
}

export function isIntegerMultiple(value: number, integerStep: string): boolean {
return !Number.isInteger(value) || BigInt(value) % BigInt(integerStep) === 0n;
}

const DATE_TIME =
/^([0-9]{4})-([0-9]{2})-([0-9]{2})[Tt]([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.[0-9]{1,9})?(?:[Zz]|[+-]([0-9]{2}):([0-9]{2}))$/;

export function isDateTime(value: string): boolean {
const match = DATE_TIME.exec(value);

if (match === null) return false;

const [year = 0, month = 0, day = 0, hour = 0, minute = 0, second = 0, offsetHour = 0, offsetMinute = 0] =
match.slice(1).map((part) => Number(part ?? "0"));
const date = new Date(0);

date.setUTCFullYear(year, month - 1, day);

return (
date.getUTCFullYear() === year &&
date.getUTCMonth() === month - 1 &&
date.getUTCDate() === day &&
hour < 24 &&
minute < 60 &&
second < 60 &&
offsetHour < 24 &&
offsetMinute < 60
);
}
"#;

/// The `8-4-4-4-12` hex layout of ADR 0003 section 8, in either case. A library's own uuid check
/// may also test the RFC 9562 version and variant digits, which the contract does not.
pub const UUID_LAYOUT: &str =
    "^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_exports_each_check_under_its_name() {
        for check in [
            WireCheck::CodePointLength,
            WireCheck::IsDateTime,
            WireCheck::IsIntegerMultiple,
        ] {
            let declaration = format!("export function {}(", check.name());

            assert!(WIRE_CHECKS_SOURCE.contains(&declaration), "{declaration}");
        }
    }
}
