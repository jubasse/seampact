//! The api's `Status` and `ErrorCode` const objects, so a handler writes `Status.NotFound` and
//! `ErrorCode.ApiNotFound` as literal types without `as const`. A key is the ADR 0007 type
//! identifier of the reason phrase's or the code's words; a status without a reason phrase and two
//! codes of one key are refused.

use std::collections::HashMap;

use indexmap::IndexMap;
use seampact_family_typescript::type_script_identifier;
use seampact_ir::{ContractIr, derivation_ids::CACHE_ETAG};
use seampact_json::{JsonValue, stringify_json};
use seampact_naming::{Name, Role, split_name};
use seampact_target::{IrLocation, Refusal, TargetFailure, refuse_inconsistent_ir};

use crate::http_reason_phrases::reason_phrase;
use crate::refusal_code;

const STATUS_CONSTANT: &str = "Status";
const ERROR_CODE_CONSTANT: &str = "ErrorCode";

/// The value of a constant: a status or an error code.
#[derive(Debug)]
enum ConstantValue {
    Status(i64),
    ErrorCode(String),
}

#[derive(Debug)]
struct ConstantEntry {
    key: String,
    value: ConstantValue,
}

/// The source of the constants module.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for words the naming rules cannot turn into an identifier.
pub fn api_constants_source(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let status_entries = status_constant_entries(ir, refusals)?;
    let error_code_entries = error_code_constant_entries(ir, refusals)?;

    Ok([
        constant_declaration(
            "The HTTP statuses this api's operations answer, by reason phrase.",
            STATUS_CONSTANT,
            &status_entries,
        ),
        constant_declaration(
            "Every error code of this api, by its words.",
            ERROR_CODE_CONSTANT,
            &error_code_entries,
        ),
    ]
    .join("\n\n"))
}

fn constant_declaration(
    documentation: &str,
    constant_name: &str,
    entries: &[ConstantEntry],
) -> String {
    let members: Vec<String> = entries
        .iter()
        .map(|entry| {
            let value = match &entry.value {
                ConstantValue::Status(status) => status.to_string(),
                ConstantValue::ErrorCode(code) => stringify_json(&JsonValue::text(code)),
            };

            format!("{}: {value},", entry.key)
        })
        .collect();

    format!(
        "/** {documentation} */\nexport const {constant_name} = {{ {} }} as const;",
        members.join(" ")
    )
}

fn words_identifier(words: &[String]) -> Result<String, TargetFailure> {
    type_script_identifier(&Name {
        segments: words.to_vec(),
        role: Role::Schema,
        status: None,
    })
}

fn status_constant_entries(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ConstantEntry>, TargetFailure> {
    let mut status_locations: IndexMap<i64, IrLocation> = IndexMap::new();

    for (operation_index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(operation_index, operation.id.clone());

        for (response_index, response) in operation.responses.iter().enumerate() {
            if response
                .derived_from
                .as_ref()
                .is_some_and(|derived| derived.derivation == CACHE_ETAG)
            {
                continue;
            }

            if !status_locations.contains_key(&response.status) {
                status_locations.insert(
                    response.status,
                    location
                        .below_index("responses", response_index)
                        .below(&["status"]),
                );
            }
        }

        // An undeclared code is refused by the errors module.
        for error in &operation.errors {
            let status = ir
                .errors
                .get(error.code.as_str())
                .map(|declaration| declaration.http.status);

            let Some(status) = status else {
                continue;
            };

            if !status_locations.contains_key(&status) {
                status_locations.insert(
                    status,
                    IrLocation::error_location(error.code.as_str()).below(&["http", "status"]),
                );
            }
        }
    }

    let mut statuses: Vec<i64> = status_locations.keys().copied().collect();

    statuses.sort_unstable();

    let mut entries: Vec<ConstantEntry> = Vec::new();

    for status in statuses {
        let Some(phrase) = reason_phrase(status) else {
            refusals.push(status_without_reason_phrase(
                status,
                status_locations.get(&status),
            ));

            continue;
        };

        entries.push(ConstantEntry {
            key: words_identifier(&split_name(phrase))?,
            value: ConstantValue::Status(status),
        });
    }

    Ok(entries)
}

fn status_without_reason_phrase(status: i64, location: Option<&IrLocation>) -> Refusal {
    let member = location.map(|location| location.member.as_str());

    Refusal::new(
        refusal_code::STATUS_REASON_PHRASE_UNKNOWN,
        format!(
            "The status {status} of {} has no reason phrase in the IANA HTTP status code registry, so the Status constant cannot name it.",
            member.unwrap_or("the api")
        ),
        "Ask the user first: answer with a registered HTTP status.",
    )
    .with_member(member.unwrap_or_default())
    .with_operation(location.and_then(|location| location.operation.clone()))
}

fn error_code_constant_entries(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ConstantEntry>, TargetFailure> {
    let mut code_by_key: HashMap<String, String> = HashMap::new();
    let mut entries: Vec<ConstantEntry> = Vec::new();

    for code in ir.errors.keys() {
        let code = code.as_str();
        let location = IrLocation::error_location(code);
        let words = split_name(code);

        if words.is_empty() {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::ERROR_CODE_WORDS,
                &format!("The error code '{code}' has no word"),
                &location,
            ));

            continue;
        }

        let key = words_identifier(&words)?;

        if let Some(clashing_code) = code_by_key.get(&key) {
            refusals.push(error_code_key_clash(code, clashing_code, &key, &location));

            continue;
        }

        code_by_key.insert(key.clone(), code.to_owned());
        entries.push(ConstantEntry {
            key,
            value: ConstantValue::ErrorCode(code.to_owned()),
        });
    }

    Ok(entries)
}

fn error_code_key_clash(
    code: &str,
    clashing_code: &str,
    key: &str,
    location: &IrLocation,
) -> Refusal {
    Refusal::new(
        refusal_code::ERROR_CODE_KEY_DUPLICATE,
        format!(
            "The error codes '{clashing_code}' and '{code}' both give the key '{key}' of the ErrorCode constant."
        ),
        "Ask the user first: rename one of the two codes so that their words differ.",
    )
    .with_member(&location.member)
}
