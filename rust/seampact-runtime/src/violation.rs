//! What an app's own input rules refuse, and the names those rules have on the wire.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use crate::failure::Failure;
use crate::issue::{Issue, Issues, RequestPart};
use crate::operation::OperationContract;

/// What a rule without a usable name answers.
const UNNAMED_RULE: &str = "app.invalid";
const MAX_NAME_LENGTH: usize = 64;
/// The lengths of a UUID's groups: a library's own code, no name an app gave.
const UUID_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
/// An app that builds its names at run time would otherwise fill the memory and the log.
const MAX_LOGGED_RULES: usize = 100;

/// The rules already logged for their name, each with its api and its operation.
static LOGGED_RULES: Mutex<BTreeSet<(&'static str, &'static str, String)>> =
    Mutex::new(BTreeSet::new());

/// A rule of the app that a request breaks.
///
/// The reply names it `app.<rule>`, so it never reads as a rule of the contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Violation {
    /// The part of the request.
    pub part: RequestPart,
    /// The JSON Pointer of the value inside that part, by its names on the wire; empty for the whole of it.
    pub pointer: String,
    /// The rule's name: a letter, then up to 63 letters, digits, `_`, `.` or `-`.
    pub rule: Cow<'static, str>,
}

impl Violation {
    /// A rule broken by the value at a JSON Pointer.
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

impl OperationContract {
    /// Refuses the request as invalid when the app's input rules found something.
    ///
    /// A rule whose name is not usable answers `app.invalid`, and the log says so once per rule.
    ///
    /// # Errors
    ///
    /// [`RefusalRole::SchemaInvalid`](crate::RefusalRole::SchemaInvalid), with an issue per violation.
    pub fn check_violations(&self, violations: Vec<Violation>) -> Result<(), Failure> {
        if violations.is_empty() {
            return Ok(());
        }

        let mut issues = Issues::new();

        for violation in violations {
            let rule = self.rule_on_the_wire(&violation.rule);

            issues.push(Issue::new(violation.part, violation.pointer, rule));
        }

        Err(Failure::from(issues))
    }

    fn rule_on_the_wire(&self, name: &str) -> Cow<'static, str> {
        if is_usable_name(name) {
            return Cow::Owned(format!("app.{name}"));
        }

        self.log_unusable_name(name);

        Cow::Borrowed(UNNAMED_RULE)
    }

    fn log_unusable_name(&self, name: &str) {
        let shown_name: String = name.chars().take(MAX_NAME_LENGTH).collect();

        if !is_first_log(self.api.id, self.id, &shown_name) {
            return;
        }

        tracing::warn!(
            api = self.api.id,
            operation = self.id,
            rule = ?shown_name,
            "an app input rule has no usable name, so its issue is 'app.invalid'. Name it with a letter, then up to 63 \
             letters, digits, '_', '.' or '-', and not with a UUID."
        );
    }
}

fn is_first_log(api: &'static str, operation: &'static str, name: &str) -> bool {
    let mut logged = LOGGED_RULES.lock().unwrap_or_else(PoisonError::into_inner);

    logged.len() < MAX_LOGGED_RULES && logged.insert((api, operation, name.to_owned()))
}

fn is_usable_name(name: &str) -> bool {
    name.len() <= MAX_NAME_LENGTH
        && name.starts_with(|first: char| first.is_ascii_alphabetic())
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-')
        })
        && !is_uuid_shaped(name)
}

fn is_uuid_shaped(name: &str) -> bool {
    let is_hexadecimal = |group: &str| group.chars().all(|character| character.is_ascii_hexdigit());

    name.split('-').map(str::len).eq(UUID_GROUPS) && name.split('-').all(is_hexadecimal)
}
