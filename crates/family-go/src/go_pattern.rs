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

    fn repeated(self, times: u64) -> Self {
        Self {
            // An optional copy takes one instruction more.
            size: self.size.saturating_add(1).saturating_mul(times.max(1)),
            // `regexp` does not look into a value repeated zero times.
            repeat: self.repeat.saturating_mul(times),
        }
    }
}

/// `normalized` for `regexp`, or why that package cannot compile it.
///
/// Go is not there when the code is generated, so its limits are checked here. The forms are those the compiler keeps:
/// a normalised pattern has no other.
pub(crate) fn go_pattern(normalized: &str) -> Result<String, String> {
    let mut pattern = String::with_capacity(normalized.len());
    let mut characters = normalized.chars().peekable();
    let mut groups: Vec<Weight> = Vec::new();
    let mut sequence = Weight::EMPTY;
    let mut last = Weight::EMPTY;

    while let Some(character) = characters.next() {
        match character {
            '(' => {
                pattern.push(character);
                copy_group_kind(&mut characters, &mut pattern)?;
                groups.push(sequence.beside(mem::replace(&mut last, Weight::EMPTY)));
                sequence = Weight::EMPTY;

                if groups.len() > MAX_GROUP_DEPTH {
                    return Err(format!(
                        "it has more than {MAX_GROUP_DEPTH} groups within each other"
                    ));
                }
            }
            ')' => {
                pattern.push(character);

                // The start and the end of a group take two instructions.
                let group = sequence.beside(last).beside(Weight {
                    size: 2,
                    ..Weight::EMPTY
                });

                last = group;
                sequence = groups.pop().unwrap_or(Weight::EMPTY);
            }
            '{' => {
                let (written, times) = repetition(&mut characters)?;

                pattern.push_str(&written);
                last = last.repeated(times);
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

/// Copies what follows the parenthesis of a group: nothing, or `?:`.
fn copy_group_kind(
    characters: &mut Peekable<Chars<'_>>,
    pattern: &mut String,
) -> Result<(), String> {
    if characters.next_if_eq(&'?').is_none() {
        return Ok(());
    }

    if characters.next_if_eq(&':').is_none() {
        return Err("it has a group that is not `(...)` or `(?:...)`".to_owned());
    }

    pattern.push_str("?:");

    Ok(())
}

/// Reads a repetition after its brace: its text, and the count `regexp` limits.
fn repetition(characters: &mut Peekable<Chars<'_>>) -> Result<(String, u64), String> {
    let bounds: String = characters
        .by_ref()
        .take_while(|character| *character != '}')
        .collect();
    let (least, most) = bounds.split_once(',').unwrap_or((&bounds, &bounds));
    let counted = if most.is_empty() { least } else { most };
    let times = counted
        .parse::<u64>()
        .map_err(|_| format!("it has the repetition `{{{bounds}}}`"))?;

    // `regexp` reads this limit before it multiplies anything.
    if times > MAX_REPEAT {
        return Err(format!("it repeats a value more than {MAX_REPEAT} times"));
    }

    Ok((format!("{{{bounds}}}"), times))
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

    pattern.push_str(&format!("\\x{{{digits}}}"));

    Ok(())
}
