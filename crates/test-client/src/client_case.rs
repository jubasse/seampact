use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{CaseHeader, HarnessError, array_at};

use crate::client_step::ClientStep;
use crate::member_fault::member_fault;
use crate::need::Need;

/// The apis a run generates unless it names others; a case reaching another lists it in `apis`.
pub const DEFAULT_APIS: [&str; 2] = ["tasks", "tasksService"];

/// The members of a case beside its header.
const BODY_MEMBERS: [&str; 2] = ["steps", "needs"];

/// One client case.
#[derive(Debug, Clone)]
pub struct ClientCase {
    /// The id, title, checks, profiles, apis and targets.
    pub header: CaseHeader,
    /// Why a run refuses the case; empty when it runs.
    pub needs: Vec<Need>,
    /// The calls, in the order the driver makes them; never empty.
    pub steps: Vec<ClientStep>,
}

impl ClientCase {
    /// Reads a parsed case file; `case_source` names it in errors.
    ///
    /// # Errors
    ///
    /// The case does not follow the format.
    pub fn read(value: &JsonValue, case_source: &str) -> Result<Self, HarnessError> {
        let (header, object) = CaseHeader::read(value, case_source, &BODY_MEMBERS)?;

        Self::read_body(header, object).map_err(|fault| HarnessError::Case {
            case_source: case_source.to_owned(),
            fault,
        })
    }

    fn read_body(header: CaseHeader, object: &JsonObject) -> Result<Self, JsonReadError> {
        let needs = match object.get("needs") {
            Some(value) => Need::read_list(Some(value), "/needs")?,
            None => Vec::new(),
        };
        let steps = read_steps(object.get("steps"), &header.apis)?;

        Ok(Self {
            header,
            needs,
            steps,
        })
    }
}

fn read_steps(
    value: Option<&JsonValue>,
    case_apis: &[String],
) -> Result<Vec<ClientStep>, JsonReadError> {
    let steps = array_at(value, "/steps")?;

    if steps.is_empty() {
        return Err(member_fault("/steps", "a case has at least one step"));
    }

    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let pointer = format!("/steps/{index}");
            let step = ClientStep::read(step, &pointer)?;

            check_api_is_listed(&step.call.api, case_apis, &pointer)?;

            Ok(step)
        })
        .collect()
}

// A case reaching an api the run may not generate names it in the header, where the run refuses it.
fn check_api_is_listed(
    api: &str,
    case_apis: &[String],
    step_pointer: &str,
) -> Result<(), JsonReadError> {
    if DEFAULT_APIS.contains(&api) || case_apis.iter().any(|listed| listed == api) {
        return Ok(());
    }

    let default_apis = DEFAULT_APIS.join(", ");

    Err(member_fault(
        &format!("{step_pointer}/call/api"),
        format!("'{api}' is not one of {default_apis}; name it in `apis`"),
    ))
}
