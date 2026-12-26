//! What a request got wrong, as the 400 of the contract reports it.

use std::borrow::Cow;

use serde_json::{Value, json};

/// The most issues a reply reports, as on every seampact server.
pub(crate) const MAX_REPORTED_ISSUES: usize = 100;

/// The part of a request an issue is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RequestPart {
    /// A path parameter.
    Path,
    /// A query parameter.
    Query,
    /// A header.
    Headers,
    /// The body.
    Body,
}

impl RequestPart {
    /// The part as an issue names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Headers => "header",
            Self::Body => "body",
        }
    }
}

/// One rule of the contract a request breaks. It never holds the value sent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Issue {
    /// The part of the request.
    pub part: RequestPart,
    /// The JSON Pointer of the value inside that part, empty for the whole of it.
    pub pointer: String,
    /// The rule broken, as the contract names it.
    pub rule: Cow<'static, str>,
}

impl Issue {
    /// An issue about the value at a JSON Pointer.
    #[must_use]
    pub fn new(
        part: RequestPart,
        pointer: impl Into<String>,
        rule: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            part,
            pointer: pointer.into(),
            rule: rule.into(),
        }
    }
}

/// A name as one step of a JSON Pointer.
pub(crate) fn pointer_token(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// The rules of the contract a request breaks, in the order they were found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Issues {
    issues: Vec<Issue>,
}

impl Issues {
    /// No issue.
    #[must_use]
    pub const fn new() -> Self {
        Self { issues: Vec::new() }
    }

    /// Adds an issue after the others. A reply reports the first hundred, so later ones are not kept.
    pub fn push(&mut self, issue: Issue) {
        if self.issues.len() < MAX_REPORTED_ISSUES {
            self.issues.push(issue);
        }
    }

    /// Whether the request breaks no rule.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter()
    }

    /// The issues as the `issues` datum of an invalid request.
    pub(crate) fn to_value(&self) -> Value {
        self.issues
            .iter()
            .map(|issue| {
                json!({
                    "in": issue.part.as_str(),
                    "pointer": issue.pointer,
                    "rule": issue.rule,
                })
            })
            .collect()
    }
}

impl From<Issue> for Issues {
    fn from(issue: Issue) -> Self {
        Self {
            issues: vec![issue],
        }
    }
}
