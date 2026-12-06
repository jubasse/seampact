//! The query libraries a front framework offers, each word with the value that stands for it.

use seampact_json::JsonObject;

const QUERY_KEY: &str = "query";

/// The query libraries of a framework: the words of the `query` option with their values, and the
/// word with no cache.
#[derive(Debug, Clone, Copy)]
pub struct QueryLibraries<Library: 'static> {
    /// The words of the `query` option with their values, in the order the options list them.
    pub values: &'static [(&'static str, Library)],
    /// The word of the library with no cache: its units have no cache, so the cache switches and
    /// keys are refused.
    pub uncached: &'static str,
}

impl<Library> QueryLibraries<Library> {
    /// The words of the `query` option, in the order the options list them.
    #[must_use]
    pub fn words(&self) -> Vec<&'static str> {
        self.values.iter().map(|(word, _)| *word).collect()
    }

    /// Whether the `query` option of `raw` names the library with no cache.
    #[must_use]
    pub fn is_uncached(&self, raw: &JsonObject) -> bool {
        raw.get(QUERY_KEY)
            .and_then(|written| written.as_text())
            .is_some_and(|word| word == self.uncached)
    }
}
