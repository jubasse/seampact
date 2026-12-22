//! How a pack that rebinds the `schemaInvalid` role changes what the default cases expect: the
//! bound code and its status, and the issues under the member the params template names them with.

use seampact_ir::ContractIr;
use seampact_json::{JsonObject, JsonValue};

use crate::step_expectation::{BodyExpectation, StepExpectation};

const REFERENCE_CODE: &str = "api.schema_invalid";
const REFERENCE_STATUS: u16 = 400;
const ERRORS_DERIVED_CONVENTION: &str = "errors.derived";
const SCHEMA_INVALID_ROLE: &str = "schemaInvalid";
const ISSUES_SLOT: &str = "$issues";
const ITEM_SLOT_PREFIX: &str = "$item.";

/// The member the issues are written under, and the issue field each key of an item reads.
#[derive(Debug)]
struct IssuesMember {
    name: String,
    item_fields: Vec<(String, String)>,
}

/// A pack's rebinding of `schemaInvalid`.
#[derive(Debug)]
pub(crate) struct SchemaInvalidBinding {
    code: String,
    status: u16,
    issues: Option<IssuesMember>,
}

impl SchemaInvalidBinding {
    /// `None` while the role still answers the reference's code. It reads the first api's IR: a
    /// profile serves apis that apply the pack the same way.
    pub(crate) fn of(api: &ContractIr) -> Option<Self> {
        let bindings = object(&api.conventions.get(ERRORS_DERIVED_CONVENTION)?.value)?;
        let binding = object(bindings.get(SCHEMA_INVALID_ROLE)?)?;
        let code = binding.text_member("code")?;

        if code == REFERENCE_CODE {
            return None;
        }

        let declaration = api.errors.get(code)?;
        let status = u16::try_from(declaration.http.status).ok()?;

        Some(Self {
            code: code.to_owned(),
            status,
            issues: binding.get("params").and_then(IssuesMember::of),
        })
    }

    /// An expectation of the reference's schema issue answer, written as the binding answers it;
    /// others stay as they are.
    pub(crate) fn apply(&self, expectation: &mut StepExpectation) {
        if expectation.status != REFERENCE_STATUS {
            return;
        }

        let Some(BodyExpectation::Subset(JsonValue::Object(body))) = &mut expectation.body else {
            return;
        };

        if body.text_member("code") != Some(REFERENCE_CODE) {
            return;
        }

        let issues = body.remove("issues");

        if let Some(member) = &self.issues
            && let Some(JsonValue::Array(issues)) = issues
        {
            let items = issues.iter().map(|issue| member.item_of(issue)).collect();
            body.insert(member.name.clone(), JsonValue::Array(items));
        }

        body.insert("code".to_owned(), JsonValue::text(&self.code));
        expectation.status = self.status;
    }
}

impl IssuesMember {
    fn of(params: &JsonValue) -> Option<Self> {
        let (name, template) = object(params)?.iter().find(|(_, template)| {
            object(template).and_then(|template| template.text_member("$each")) == Some(ISSUES_SLOT)
        })?;
        let item_template = object(template)?.object_member("$as")?;
        let item_fields = item_template
            .iter()
            .filter_map(|(key, source)| match source {
                JsonValue::String(source) => source
                    .strip_prefix(ITEM_SLOT_PREFIX)
                    .map(|field| (key.clone(), field.to_owned())),
                _ => None,
            })
            .collect();

        Some(Self {
            name: name.clone(),
            item_fields,
        })
    }

    fn item_of(&self, issue: &JsonValue) -> JsonValue {
        let Some(issue) = object(issue) else {
            return issue.clone();
        };
        let item: JsonObject = self
            .item_fields
            .iter()
            .filter_map(|(key, field)| Some((key.clone(), issue.get(field)?.clone())))
            .collect();

        JsonValue::Object(item)
    }
}

fn object(value: &JsonValue) -> Option<&JsonObject> {
    match value {
        JsonValue::Object(members) => Some(members),
        _ => None,
    }
}
