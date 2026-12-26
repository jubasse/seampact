//! A generation through the registry, answered as the refusals the binary would report.

use seampact_generators::registry;
use seampact_ir::{ContractIr, OperationId};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, GenerateRequest, InstalledRuntimes, LinkKind, LinkSet, Refusal,
};
use seampact_target_testing::{TestResult, json_at_mut, refusals_of, schema_exports, types_link};

/// What a test compares of a refusal: its code, its operation and where it points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    code: String,
    operation: Option<String>,
    member: Option<String>,
}

impl From<&Refusal> for Answer {
    fn from(refusal: &Refusal) -> Self {
        Self {
            code: refusal.code.clone(),
            operation: refusal.operation.as_ref().map(OperationId::to_string),
            member: refusal.member.clone(),
        }
    }
}

/// What a test compares of each of `refusals`.
pub fn answers_of(refusals: &[Refusal]) -> Vec<Answer> {
    refusals.iter().map(Answer::from).collect()
}

/// The answer refusing `code` for `operation` at `member`; an empty text stands for none.
pub fn answer(code: &str, operation: &str, member: &str) -> Answer {
    let present = |text: &str| (!text.is_empty()).then(|| text.to_owned());

    Answer {
        code: code.to_owned(),
        operation: present(operation),
        member: present(member),
    }
}

/// A types link for every operation and schema of `ir`.
pub fn types_links(ir: &ContractIr) -> TestResult<LinkSet> {
    let mut types = serde_json::to_value(types_link(ir, None)?)?;

    *json_at_mut(&mut types, "/descriptor/schemas")? = schema_exports(ir);

    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, serde_json::from_value(types)?);

    Ok(links)
}

/// The refusals of `target` for `ir` with `links` and the `artefacts` on; none when it writes.
/// Each runtime package of the target is installed at the generator's own version.
pub fn refusals_of_generating(
    target: &str,
    ir: &ContractIr,
    links: &LinkSet,
    artefacts: &[&str],
) -> TestResult<Vec<Refusal>> {
    let generator = registry()
        .lookup(target)
        .map_err(|problem| format!("{target}: {problem:?}"))?;
    let artefacts = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let metadata = generator.metadata();
    let mut installed_runtimes = InstalledRuntimes::default();

    for package in metadata.runtime_packages {
        installed_runtimes.insert((*package).to_owned(), JsonValue::text(metadata.version));
    }

    let request = GenerateRequest::new(ir)
        .with_links(links)
        .with_artefacts(&artefacts)
        .with_installed_runtimes(&installed_runtimes);

    match generator.generate(&request) {
        Ok(_) => Ok(Vec::new()),
        Err(failure) => refusals_of(failure),
    }
}
