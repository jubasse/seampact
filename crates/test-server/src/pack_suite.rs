//! The run of a convention pack's profile: the `default` cases adapted to the pack's request names
//! and media types, then the pack's own cases.

use std::collections::{BTreeMap, BTreeSet};

use seampact_ir::{ContractIr, HandlerResultMember};
use seampact_json::{JsonNumber, JsonObject, JsonValue};
use seampact_test_harness::{
    CaseRequest, HarnessError, HeaderCheck, PackProfile, REFERENCE_LIMIT, SuiteProfile,
};

use crate::case_step::{CaseStep, RequestStep};
use crate::contract_path_reader::ContractPathReader;
use crate::pack_schema_invalid::SchemaInvalidBinding;
use crate::sample_app_script::SampleAppScript;
use crate::server_case::{CaseBody, HttpCase, ServerCase};
use crate::step_expectation::{BodyExpectation, StepExpectation};

const PROBLEM_MEDIA: &str = "application/problem+json";
const JSON_MEDIA: &str = "application/json";
const ERROR_STATUS_FLOOR: u16 = 400;
const CONTENT_TYPE: &str = "content-type";

/// What a run of a pack's profile takes.
#[derive(Debug)]
pub struct PackSuite<'ir> {
    /// The `pack:<name>` profile.
    pub profile: SuiteProfile,
    /// The reader of the pack's responses, which the `default` cases read theirs through.
    pub reader: ContractPathReader<'ir>,
    /// The `default` cases adapted to the pack, then the pack's own.
    pub cases: Vec<ServerCase>,
    /// The `default` cases the pack's request names cannot express, by case id, with the reason.
    pub refusals: BTreeMap<String, String>,
}

/// What the adaptation of the `default` cases to one pack reads.
struct Adaptation<'run, 'ir> {
    pack: &'run PackProfile<'ir>,
    reader: &'run ContractPathReader<'ir>,
    schema_invalid: Option<SchemaInvalidBinding>,
    /// The paged operations, as `<api>.<operationId>`, whose style asks the handler for the total.
    operations_asking_total: BTreeSet<String>,
}

impl<'ir> PackSuite<'ir> {
    /// The suite of the pack `package_name` over `cases`, from the IRs of the contracts the
    /// target serves: `api`, which applies the pack, then the `services`.
    ///
    /// # Errors
    ///
    /// The pack has no profile in `api`, or a format of it cannot be read.
    pub fn try_new(
        api: &'ir ContractIr,
        services: &[&'ir ContractIr],
        package_name: &str,
        cases: &[ServerCase],
    ) -> Result<Self, HarnessError> {
        let pack = PackProfile::try_new(api, services, package_name)?;
        let reader = ContractPathReader::new(pack.reader()?, pack.contracts());
        let adaptation = Adaptation {
            pack: &pack,
            reader: &reader,
            schema_invalid: SchemaInvalidBinding::of(api),
            operations_asking_total: operations_asking_total(pack.contracts()),
        };
        let mut refusals = BTreeMap::new();
        let mut run_cases = Vec::new();

        for case in cases
            .iter()
            .filter(|case| case.header.profiles.contains(&SuiteProfile::Default))
        {
            let mut case = case.clone();

            if let CaseBody::Http(http_case) = &mut case.body {
                if let Some(reason) = pack.refusal_of(&case.header, &requests_of(http_case)) {
                    refusals.insert(case.header.id.clone(), reason);
                }

                adaptation.adapt_case(http_case);
            }

            run_cases.push(case);
        }

        run_cases.extend(
            cases
                .iter()
                .filter(|case| case.header.profiles.contains(pack.profile()))
                .cloned(),
        );

        Ok(Self {
            profile: pack.profile().clone(),
            reader,
            cases: run_cases,
            refusals,
        })
    }
}

fn requests_of(case: &HttpCase) -> Vec<CaseRequest<'_>> {
    case.steps
        .iter()
        .filter_map(|step| match step {
            CaseStep::Request(step) => Some(CaseRequest {
                path: &step.request.path,
                query: step.request.query.as_ref(),
            }),
            CaseStep::Script(_) => None,
        })
        .collect()
}

impl Adaptation<'_, '_> {
    fn adapt_case(&self, case: &mut HttpCase) {
        self.add_page_totals(&mut case.script);

        for step in &mut case.steps {
            match step {
                CaseStep::Script(load) => self.add_page_totals(&mut load.script),
                CaseStep::Request(step) => self.adapt_step(step),
            }
        }
    }

    // A default case scripts a page in the reference's handler shape, its items without a total;
    // under a style that asks the handler for the total, the page answers its items' count, as a
    // handler of that style would.
    fn add_page_totals(&self, script: &mut SampleAppScript) {
        let Some(answers) = script.answers_mut() else {
            return;
        };

        for operation in &self.operations_asking_total {
            if let Some(JsonValue::Object(answer)) = answers.get_mut(operation) {
                add_page_total(answer);
            }
        }
    }

    fn adapt_step(&self, step: &mut RequestStep) {
        let renamed = self.pack.rename_request(CaseRequest {
            path: &step.request.path,
            query: step.request.query.as_ref(),
        });
        step.request.path = renamed.path;
        step.request.query = renamed.query;

        let expect = &mut step.expect;

        if expect.status < ERROR_STATUS_FLOOR {
            replace_media(expect, JSON_MEDIA, self.reader.media());

            return;
        }

        replace_media(expect, PROBLEM_MEDIA, self.reader.error_media());
        rename_limit_pointer(expect, self.pack.limit_parameter());

        if let Some(binding) = &self.schema_invalid {
            binding.apply(expect);
        }
    }
}

fn operations_asking_total(contracts: &[&ContractIr]) -> BTreeSet<String> {
    let mut asking = BTreeSet::new();

    for contract in contracts {
        for operation in &contract.operations {
            let style = operation
                .paging
                .as_ref()
                .and_then(|paging| paging.style.as_ref())
                .and_then(|style| contract.pagings.get(style));

            if style.is_some_and(|style| style.handler_result.contains(&HandlerResultMember::Total))
            {
                asking.insert(format!("{}.{}", contract.api.id, operation.id));
            }
        }
    }

    asking
}

fn add_page_total(answer: &mut JsonObject) {
    if !answer.contains_key("status") {
        return;
    }

    let Some(JsonValue::Object(body)) = answer.get_mut("body") else {
        return;
    };

    if body.contains_key("total") {
        return;
    }

    let Some(JsonValue::Array(items)) = body.get("items") else {
        return;
    };
    let total = JsonNumber::from_i64(i64::try_from(items.len()).unwrap_or(i64::MAX));

    body.insert("total".to_owned(), JsonValue::Number(total));
}

// An issue the case expects on the reference's limit parameter sits on the pack's name for it.
fn rename_limit_pointer(expectation: &mut StepExpectation, limit_parameter: &str) {
    let Some(BodyExpectation::Subset(JsonValue::Object(body))) = &mut expectation.body else {
        return;
    };
    let Some(JsonValue::Array(issues)) = body.get_mut("issues") else {
        return;
    };
    let reference_pointer = format!("/{REFERENCE_LIMIT}");

    for issue in issues {
        if let JsonValue::Object(issue) = issue
            && issue.text_member("pointer") == Some(reference_pointer.as_str())
        {
            let pointer = JsonValue::String(format!("/{limit_parameter}"));
            issue.insert("pointer".to_owned(), pointer);
        }
    }
}

// The default cases expect the bare format's media types; a pack's format writes its own.
fn replace_media(expectation: &mut StepExpectation, bare_media: &str, pack_media: &str) {
    let replaced = |text: &str| text.replacen(bare_media, pack_media, 1);

    for (name, check) in &mut expectation.headers {
        if name != CONTENT_TYPE {
            continue;
        }

        match check {
            HeaderCheck::Equals(text) | HeaderCheck::Excludes(text) => *text = replaced(text),
            HeaderCheck::Contains(parts) => {
                for part in parts {
                    *part = replaced(part);
                }
            }
            HeaderCheck::Absent | HeaderCheck::Pattern(_) => {}
        }
    }
}
