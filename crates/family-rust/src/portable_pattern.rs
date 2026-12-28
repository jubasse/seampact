//! A normalised pattern of the contract in the syntax of the `regex` crate.

use regex::Regex;

/// The characters that a class of the `regex` crate reads as a nested class or a set operation, unlike ECMAScript.
const CLASS_OPERATORS: [char; 3] = ['[', '&', '~'];

/// `normalized` for the `regex` crate.
///
/// # Errors
///
/// The reason that crate gives for a pattern it cannot compile.
pub(crate) fn portable_pattern(normalized: &str) -> Result<String, regex::Error> {
    let mut pattern = String::with_capacity(normalized.len());
    let mut characters = normalized.chars().peekable();
    let mut is_in_class = false;

    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                pattern.push(character);
                pattern.extend(characters.next());
            }
            '[' if !is_in_class => {
                is_in_class = true;
                pattern.push(character);
                pattern.extend(characters.next_if_eq(&'^'));

                if characters.next_if_eq(&'-').is_some() {
                    pattern.push_str("\\-");
                }
            }
            ']' => {
                is_in_class = false;
                pattern.push(character);
            }
            '-' if is_in_class => {
                pattern.push(character);

                if characters.next_if_eq(&'-').is_some() {
                    pattern.push_str("\\-");
                }
            }
            operator if is_in_class && CLASS_OPERATORS.contains(&operator) => {
                pattern.push('\\');
                pattern.push(operator);
            }
            _ => pattern.push(character),
        }
    }

    Regex::new(&pattern)?;

    Ok(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_keeps_the_characters_ecmascript_reads_in_it() -> Result<(), regex::Error> {
        for (normalized, accepted, refused) in [
            ("^[a[b]$", "[", "c"),
            ("^[a&&b]$", "&", "c"),
            ("^[a~~b]$", "~", "c"),
            ("^[+--]$", ",", "/"),
            ("^[--/]$", ".", "0"),
            ("^[^-a]$", "b", "-"),
            ("^[\\]\\-]$", "]", "\\"),
            ("^\\[[0-9]$", "[1", "11"),
        ] {
            let pattern = Regex::new(&portable_pattern(normalized)?)?;

            assert!(pattern.is_match(accepted), "{normalized} on {accepted}");
            assert!(!pattern.is_match(refused), "{normalized} on {refused}");
        }

        Ok(())
    }

    #[test]
    fn a_pattern_the_crate_cannot_compile_is_an_error() {
        assert!(portable_pattern("^(?=a)").is_err());
        assert!(portable_pattern("^(?:a{1000}){1000}$").is_err());
    }
}
