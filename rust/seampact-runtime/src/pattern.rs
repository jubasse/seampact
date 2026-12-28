//! A pattern of the contract, compiled when a value is first checked against it.

use std::sync::OnceLock;

use regex::Regex;

/// A pattern of the contract, in the syntax of the `regex` crate.
///
/// The generator compiles each pattern it writes with the same crate. One that still does not compile matches no text,
/// so that a value is never accepted unchecked.
#[derive(Debug)]
pub struct Pattern {
    source: &'static str,
    compiled: OnceLock<Option<Regex>>,
}

impl Pattern {
    /// The pattern `source`, not compiled yet.
    #[must_use]
    pub const fn new(source: &'static str) -> Self {
        Self {
            source,
            compiled: OnceLock::new(),
        }
    }

    /// Whether the pattern is found in `text`.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.compiled
            .get_or_init(|| Regex::new(self.source).ok())
            .as_ref()
            .is_some_and(|pattern| pattern.is_match(text))
    }
}
