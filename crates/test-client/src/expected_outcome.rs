use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{object_at, status_at, string_at};

use crate::member_fault::member_fault;

/// What a call of the generated client came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutcomeKind {
    /// A declared success.
    Ok,
    /// A declared error.
    Error,
    /// An answer the contract does not declare.
    Unexpected,
    /// The call rejected or threw.
    Failed,
}

const KINDS: [OutcomeKind; 4] = [
    OutcomeKind::Ok,
    OutcomeKind::Error,
    OutcomeKind::Unexpected,
    OutcomeKind::Failed,
];

impl OutcomeKind {
    /// The name the driver posts.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Unexpected => "unexpected",
            Self::Failed => "failed",
        }
    }

    fn members(self) -> &'static [&'static str] {
        match self {
            Self::Ok => &["kind", "status", "body", "replayed"],
            Self::Error => &["kind", "status", "code", "params"],
            Self::Unexpected => &["kind", "status"],
            Self::Failed => &["kind"],
        }
    }
}

/// The outcome a step's call must report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedOutcome {
    /// What the call came to.
    pub kind: OutcomeKind,
    /// The whole outcome, which the posted one must equal; a `failed` one is compared by kind
    /// alone.
    pub value: JsonValue,
}

impl ExpectedOutcome {
    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let outcome = object_at(value, pointer, None)?;
        let kind_pointer = format!("{pointer}/kind");
        let name = string_at(outcome.get("kind"), &kind_pointer)?;
        let Some(kind) = KINDS.into_iter().find(|kind| kind.as_str() == name) else {
            let known = KINDS.map(OutcomeKind::as_str).join(", ");

            return Err(member_fault(
                &kind_pointer,
                format!("unknown kind '{name}'; use one of {known}"),
            ));
        };

        object_at(value, pointer, Some(kind.members()))?;
        check_members(kind, outcome, pointer)?;

        Ok(Self {
            kind,
            value: JsonValue::Object(outcome.clone()),
        })
    }
}

fn check_members(
    kind: OutcomeKind,
    outcome: &JsonObject,
    pointer: &str,
) -> Result<(), JsonReadError> {
    if kind == OutcomeKind::Failed {
        return Ok(());
    }

    status_at(outcome.get("status"), &format!("{pointer}/status"))?;

    if kind == OutcomeKind::Error {
        string_at(outcome.get("code"), &format!("{pointer}/code"))?;
    }

    if let Some(params) = outcome.get("params") {
        object_at(Some(params), &format!("{pointer}/params"), None)?;
    }

    if let Some(replayed) = outcome.get("replayed")
        && !matches!(replayed, JsonValue::Bool(_))
    {
        return Err(member_fault(
            &format!("{pointer}/replayed"),
            "`replayed` is `true` or `false`",
        ));
    }

    Ok(())
}
