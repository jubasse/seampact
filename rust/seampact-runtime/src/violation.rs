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

/// The rules already logged, each with what is wrong, its api, its operation and its name.
static LOGGED_RULES: Mutex<BTreeSet<(Fault, &'static str, &'static str, String)>> =
    Mutex::new(BTreeSet::new());

/// What the app wrote wrong in a violation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    Name,
    Pointer,
}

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
    /// A rule whose name is not usable answers `app.invalid`, and a pointer that is no JSON Pointer is left out: the
    /// issue is then about the whole part. The log says so once per rule.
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
            let pointer = self.usable_pointer(violation.pointer, &violation.rule);

            issues.push(Issue::new(violation.part, pointer, rule));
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

    fn usable_pointer(&self, pointer: String, rule: &str) -> String {
        if is_json_pointer(&pointer) {
            return pointer;
        }

        self.log_malformed_pointer(rule);

        String::new()
    }

    /// Without the pointer: it may repeat a key the client sent.
    fn log_malformed_pointer(&self, rule: &str) {
        let shown_name = shown_name(rule);

        if !is_first_log(Fault::Pointer, self.api.id, self.id, &shown_name) {
            return;
        }

        tracing::warn!(
            api = self.api.id,
            operation = self.id,
            rule = ?shown_name,
            "an app input rule gives a pointer that is no JSON Pointer, so its issue goes out without it. Start it with \
             '/', and write '~0' for '~' and '~1' for '/' in a name."
        );
    }

    fn log_unusable_name(&self, name: &str) {
        let shown_name = shown_name(name);

        if !is_first_log(Fault::Name, self.api.id, self.id, &shown_name) {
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

fn shown_name(name: &str) -> String {
    name.chars().take(MAX_NAME_LENGTH).collect()
}

fn is_first_log(fault: Fault, api: &'static str, operation: &'static str, name: &str) -> bool {
    let mut logged = LOGGED_RULES.lock().unwrap_or_else(PoisonError::into_inner);

    logged.len() < MAX_LOGGED_RULES && logged.insert((fault, api, operation, name.to_owned()))
}

/// RFC 6901: empty, or steps that each start with `/` and hold a `~` in `~0` and `~1` only.
fn is_json_pointer(pointer: &str) -> bool {
    let is_escape = |after_tilde: &str| after_tilde.starts_with(['0', '1']);

    (pointer.is_empty() || pointer.starts_with('/')) && pointer.split('~').skip(1).all(is_escape)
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
