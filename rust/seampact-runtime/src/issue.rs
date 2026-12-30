//! What a request got wrong, as the 400 of the contract reports it.

use std::borrow::Cow;

use serde_json::{Value, json};

use crate::input_value::Invalid;

/// The most issues a reply reports, as on every seampact server.
pub(crate) const MAX_REPORTED_ISSUES: usize = 100;
/// The most text their pointers hold. A pointer repeats the keys the client sent, once per wrong value under them.
const MAX_POINTER_BYTES: usize = 64 * 1024;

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
    is_full: bool,
}

impl Issues {
    /// No issue.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            issues: Vec::new(),
            is_full: false,
        }
    }

    /// Adds an issue after the others.
    ///
    /// The list ends at a hundred issues, or before the one that takes its pointers past 64 KiB. The first issue is
    /// always kept, and nothing is kept after the end.
    pub fn push(&mut self, issue: Issue) {
        self.is_full = self.is_full || !self.has_room_for(&issue);

        if !self.is_full {
            self.issues.push(issue);
        }
    }

    fn has_room_for(&self, issue: &Issue) -> bool {
        if self.issues.is_empty() {
            return true;
        }

        let kept_bytes: usize = self.issues.iter().map(|kept| kept.pointer.len()).sum();

        self.issues.len() < MAX_REPORTED_ISSUES
            && kept_bytes + issue.pointer.len() <= MAX_POINTER_BYTES
    }

    /// Whether the request breaks no rule.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }

    /// Whether nothing more is kept, so the rest of the request needs no check.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.is_full || self.issues.len() >= MAX_REPORTED_ISSUES
    }

    /// The converted request when it breaks no rule, else what it breaks.
    ///
    /// # Errors
    ///
    /// These issues, when there is one.
    pub fn into_result<T>(self, converted: Result<T, Invalid>) -> Result<T, Self> {
        match converted {
            Ok(value) if self.is_empty() => Ok(value),
            Ok(_) | Err(Invalid { .. }) => Err(self),
        }
    }

    /// Where the issues are, for a message that tells no value.
    pub(crate) fn quoted_pointers(&self) -> String {
        let pointers: Vec<String> = self
            .issues
            .iter()
            .map(|issue| format!("'{}'", issue.pointer))
            .collect();

        pointers.join(", ")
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
            is_full: false,
        }
    }
}
