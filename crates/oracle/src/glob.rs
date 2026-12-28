//! The fixture glob of the command line, which also matches below a path.

/// One element of a command-line glob, matched against characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlobToken {
    /// `**`: any characters, `/` included.
    AnyPath,
    /// `*`: any characters within one segment.
    AnyInSegment,
    /// `?`: one character other than `/`.
    OneCharacter,
    /// A character matched as itself.
    Literal(char),
}

/// The separator of path segments.
const SEGMENT_SEPARATOR: char = '/';

/// The glob of `cargo xtask oracle [<glob>]`: `**` any path, `*` one segment, `?` one character;
/// a glob also matches every path below what it matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureGlob {
    tokens: Vec<GlobToken>,
}

impl FixtureGlob {
    /// The glob of a command-line pattern.
    #[must_use]
    pub fn new(pattern: &str) -> Self {
        let mut tokens = Vec::new();
        let mut characters = pattern.chars().peekable();

        while let Some(character) = characters.next() {
            let token = match character {
                '*' if characters.next_if_eq(&'*').is_some() => GlobToken::AnyPath,
                '*' => GlobToken::AnyInSegment,
                '?' => GlobToken::OneCharacter,
                literal => GlobToken::Literal(literal),
            };

            tokens.push(token);
        }

        Self { tokens }
    }

    /// Whether `path` matches the glob, or lies below a path that does.
    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        let characters: Vec<char> = path.chars().collect();

        let segment_ends = characters
            .iter()
            .enumerate()
            .filter(|(_, character)| **character == SEGMENT_SEPARATOR)
            .map(|(position, _)| position)
            .chain([characters.len()]);

        segment_ends
            .filter_map(|end| characters.get(..end))
            .any(|prefix| tokens_match(&self.tokens, prefix))
    }
}

fn tokens_match(tokens: &[GlobToken], characters: &[char]) -> bool {
    let Some((first_token, other_tokens)) = tokens.split_first() else {
        return characters.is_empty();
    };

    match first_token {
        GlobToken::AnyPath => (0..=characters.len())
            .filter_map(|skipped| characters.get(skipped..))
            .any(|rest| tokens_match(other_tokens, rest)),
        GlobToken::AnyInSegment => {
            let segment_length = characters
                .iter()
                .position(|character| *character == SEGMENT_SEPARATOR)
                .unwrap_or(characters.len());

            (0..=segment_length)
                .filter_map(|skipped| characters.get(skipped..))
                .any(|rest| tokens_match(other_tokens, rest))
        }
        GlobToken::OneCharacter => match characters.split_first() {
            Some((character, rest)) if *character != SEGMENT_SEPARATOR => {
                tokens_match(other_tokens, rest)
            }
            _ => false,
        },
        GlobToken::Literal(literal) => match characters.split_first() {
            Some((character, rest)) if character == literal => tokens_match(other_tokens, rest),
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_glob_matches_its_paths_and_what_is_below_them() {
        let glob = FixtureGlob::new("golden/*");

        assert!(glob.matches("golden/tasks"));
        assert!(glob.matches("golden/tasks/nested"));
        assert!(!glob.matches("golden"));
        assert!(!glob.matches("goldenrod/tasks"));
        assert!(FixtureGlob::new("big").matches("big/above"));
        assert!(!FixtureGlob::new("big").matches("bigger"));
        assert!(FixtureGlob::new("**/tasks").matches("a/b/tasks"));
        assert!(FixtureGlob::new("t?sks").matches("tasks"));
        assert!(!FixtureGlob::new("a?b").matches("a/b"));
    }
}
