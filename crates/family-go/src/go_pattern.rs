//! A normalised pattern of the contract in the syntax of Go's `regexp`, with the limits of that package.

use std::iter::Peekable;
use std::mem;
use std::str::Chars;

/// The most times `regexp` repeats a value, repetitions within each other multiplied.
const MAX_REPEAT: u64 = 1000;
/// The most instructions `regexp` compiles a pattern to: 128 MiB of 40 bytes each.
const MAX_SIZE: u64 = (128 << 20) / 40;
/// The groups within each other that `regexp` always reads: it allows 1000 levels, and a group takes at most four.
const MAX_GROUP_DEPTH: usize = 250;

/// A sequence of values, or one of them: what `regexp` counts in it.
#[derive(Debug, Clone, Copy)]
struct Weight {
    /// The instructions it compiles to, at most.
    size: u64,
    /// The most times one of its values is repeated.
    repeat: u64,
}

impl Weight {
    const EMPTY: Self = Self { size: 0, repeat: 1 };
    const ONE: Self = Self { size: 1, repeat: 1 };

    fn beside(self, other: Self) -> Self {
        Self {
            size: self.size.saturating_add(other.size),
            repeat: self.repeat.max(other.repeat),
        }
    }

    fn repeated(self, count: Count) -> Self {
        let size = self.size.saturating_mul(count.least);
        let optional_size = match count.most {
            Some(most) => self
                .size
                .saturating_add(1)
                .saturating_mul(most.saturating_sub(count.least)),
            None => 1,
        };

        Self {
            size: size.saturating_add(optional_size),
            // `regexp` does not look into a value repeated zero times.
            repeat: self.repeat.saturating_mul(count.limited()),
        }
    }
}

/// How many times a value is repeated.
#[derive(Debug, Clone, Copy)]
struct Count {
    least: u64,
    /// None without an end.
    most: Option<u64>,
}

impl Count {
    /// The count `regexp` limits.
    fn limited(self) -> u64 {
        self.most.unwrap_or(self.least)
    }
}

/// `normalized` for `regexp`, or why that package cannot compile it.
///
/// Go is not there when the code is generated, so its limits are checked here. The forms are those the compiler keeps:
/// a normalised pattern has no other.
pub(crate) fn go_pattern(normalized: &str) -> Result<String, String> {
    let mut pattern = String::with_capacity(normalized.len());
    let mut characters = normalized.chars().peekable();
    let mut groups: Vec<(Weight, Weight)> = Vec::new();
    let mut sequence = Weight::EMPTY;
    let mut last = Weight::EMPTY;

    while let Some(character) = characters.next() {
        match character {
            '(' => {
                pattern.push(character);
                let group = copy_group_kind(&mut characters, &mut pattern)?;
                let before = sequence.beside(mem::replace(&mut last, Weight::EMPTY));

                groups.push((before, group));
                sequence = Weight::EMPTY;

                if groups.len() > MAX_GROUP_DEPTH {
                    return Err(format!(
                        "it has more than {MAX_GROUP_DEPTH} groups within each other"
                    ));
                }
            }
            ')' => {
                pattern.push(character);

                let (before, group) = groups.pop().unwrap_or((Weight::EMPTY, Weight::EMPTY));

                last = group.beside(sequence).beside(last);
                sequence = before;
            }
            '{' => {
                let (written, count) = repetition(&mut characters)?;

                pattern.push_str(&written);
                last = last.repeated(count);
            }
            _ => {
                if !matches!(character, '*' | '+' | '?') {
                    sequence = sequence.beside(mem::replace(&mut last, Weight::ONE));
                }

                copy_character(character, &mut characters, &mut pattern)?;
            }
        }

        if last.repeat > MAX_REPEAT {
            return Err(format!(
                "it repeats a value more than {MAX_REPEAT} times, repetitions within each other multiplied"
            ));
        }
    }

    if sequence.beside(last).size > MAX_SIZE {
        return Err("it compiles to more than 128 MiB".to_owned());
    }

    Ok(pattern)
}

/// Copies what follows the parenthesis of a group, nothing or `?:`; gives what the group itself weighs.
fn copy_group_kind(
    characters: &mut Peekable<Chars<'_>>,
    pattern: &mut String,
) -> Result<Weight, String> {
    if characters.next_if_eq(&'?').is_none() {
        // It keeps the start and the end of what it matched.
        return Ok(Weight::ONE.beside(Weight::ONE));
    }

    if characters.next_if_eq(&':').is_none() {
        return Err("it has a group that is not `(...)` or `(?:...)`".to_owned());
    }

    pattern.push_str("?:");

    Ok(Weight::EMPTY)
}

/// Reads a repetition after its brace: its text and its count.
fn repetition(characters: &mut Peekable<Chars<'_>>) -> Result<(String, Count), String> {
    let bounds: String = characters
        .by_ref()
        .take_while(|character| *character != '}')
        .collect();
    let (least, most) = bounds.split_once(',').unwrap_or((&bounds, &bounds));
    let number = |written: &str| {
        written
            .parse::<u64>()
            .map_err(|_| format!("it has the repetition `{{{bounds}}}`"))
    };
    let count = Count {
        least: number(least)?,
        most: if most.is_empty() {
            None
        } else {
            Some(number(most)?)
        },
    };

    // `regexp` reads this limit before it multiplies anything.
    if count.limited() > MAX_REPEAT {
        return Err(format!("it repeats a value more than {MAX_REPEAT} times"));
    }

    Ok((format!("{{{bounds}}}"), count))
}

/// Copies `character` with the escape or the class it starts.
fn copy_character(
    character: char,
    characters: &mut Peekable<Chars<'_>>,
    pattern: &mut String,
) -> Result<(), String> {
    match character {
        '\\' => copy_escape(characters, pattern),
        '[' => copy_class(characters, pattern),
        _ => {
            pattern.push(character);

            Ok(())
        }
    }
}

fn copy_class(characters: &mut Peekable<Chars<'_>>, pattern: &mut String) -> Result<(), String> {
    pattern.push('[');

    while let Some(character) = characters.next() {
        match character {
            '\\' => copy_escape(characters, pattern)?,
            // Before a colon, a bare one starts a named class.
            '[' => pattern.push_str("\\["),
            _ => pattern.push(character),
        }

        if character == ']' {
            return Ok(());
        }
    }

    Err("it has a class without an end".to_owned())
}

/// Copies an escape after its backslash. `\u0085` and `\u{1F600}` are `\x{0085}` and `\x{1F600}` in Go.
fn copy_escape(characters: &mut Peekable<Chars<'_>>, pattern: &mut String) -> Result<(), String> {
    let escaped = characters
        .next()
        .ok_or_else(|| "it ends with a backslash".to_owned())?;

    if escaped != 'u' {
        pattern.push('\\');
        pattern.push(escaped);

        return Ok(());
    }

    let digits: String = if characters.next_if_eq(&'{').is_some() {
        characters
            .by_ref()
            .take_while(|digit| *digit != '}')
            .collect()
    } else {
        characters.by_ref().take(4).collect()
    };

    let is_character = u32::from_str_radix(&digits, 16)
        .ok()
        .and_then(char::from_u32)
        .is_some();

    if !is_character {
        return Err(format!(
            "it has the lone surrogate or unknown escape `\\u{digits}`"
        ));
    }

    pattern.push_str("\\x{");
    pattern.push_str(&digits);
    pattern.push('}');

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_is_written_in_the_syntax_of_go() {
        for (normalized, expected) in [
            (
                "^a[^\\u000A\\u2028-\\u2029]b$",
                "^a[^\\x{000A}\\x{2028}-\\x{2029}]b$",
            ),
            ("^\\u{1F600}$", "^\\x{1F600}$"),
            ("^[[:alpha:]]$", "^[\\[:alpha:]]$"),
            ("^[\\]\\[(]{2}$", "^[\\]\\[(]{2}$"),
            ("^(?:asc|desc),a\\{2\\}$", "^(?:asc|desc),a\\{2\\}$"),
        ] {
            assert_eq!(go_pattern(normalized), Ok(expected.to_owned()));
        }
    }

    // What the `regexp` of Go 1.27.5 answers for the same patterns.
    #[test]
    fn a_pattern_past_a_limit_of_go_is_an_error() {
        let nested_groups =
            |depth: usize| format!("{}a{}", "(".repeat(depth), "|b)*".repeat(depth));
        let long = |count: usize| "(?:[a-z]{10}){100}".repeat(count);

        for accepted in [
            "^a{1000}$",
            "^a{0,1000}$",
            "^(?:a{500}){2}$",
            "^(?:a{31}b{31}){32}$",
            "^(?:(?:a{10}){10}){10}$",
            "^(?:a{1000})*$",
            "^(?:a{1000}){0}$",
            &nested_groups(250),
            &long(3300),
        ] {
            assert!(go_pattern(accepted).is_ok(), "{accepted:.40}");
        }

        for refused in [
            "^a{1001}$",
            "^a{0,1001}$",
            "^a{1001,}$",
            "^(?:a{500}){3}$",
            "^(?:a{0,500}){3}$",
            "^(?:a{32}){32}$",
            "^(?:a{3,}){400}$",
            "^(?:(?:a{10}){10}){11}$",
            "(?=a)",
            "\\uD800",
            &nested_groups(1001),
            &long(3400),
        ] {
            assert!(go_pattern(refused).is_err(), "{refused:.40}");
        }
    }
}
