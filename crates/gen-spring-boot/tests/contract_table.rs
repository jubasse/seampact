//! The contract table, compared with the oracle file, and the settings the boundary reads from it.

mod support;

use seampact_code_model::{JAVA, print_source_file};
use seampact_gen_spring_boot::{ContractTableSettings, contract_table_type, fingerprint_headers};
use seampact_json::JsonValue;
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::json;

use support::{assert_prints_as_oracle, layout, reference, reference_of};

// The settings of the reference entry: the defaults of the options.
fn reference_settings() -> ContractTableSettings {
    ContractTableSettings {
        responses: "strict".to_owned(),
        body_validation: false,
        framework_etag: "strip".to_owned(),
        catch_all: true,
        framework_docs: None,
        framework_routes: Vec::new(),
        mount: String::new(),
        boot_check: None,
        response_headers: JsonValue::object([]),
    }
}

#[test]
fn the_contract_table_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let table = contract_table_type(&layout, &reference_settings())?;

    assert_prints_as_oracle(&table)
}

#[test]
fn only_the_declared_and_union_tag_headers_of_an_idempotent_operation_are_fingerprinted()
-> TestResult {
    let operations = JsonValue::try_from(serde_json::json!([
        {
            "id": "createTask",
            "idempotency": { "kind": "key" },
            "params": { "header": [
                { "name": "X-Tenant" },
                { "name": "Idempotency-Key", "derivedFrom": { "derivation": "idempotency.key" } },
                { "name": "X-Kind", "derivedFrom": { "derivation": "union.headerTag" } }
            ] }
        },
        { "id": "purge", "idempotency": { "kind": "exempt" }, "params": { "header": [] } },
        { "id": "getTask", "params": { "header": [] } }
    ]))?;
    let JsonValue::Array(operations) = operations else {
        return Err("the operations are not an array".into());
    };

    assert_eq!(
        fingerprint_headers(&operations),
        JsonValue::object([(
            "createTask",
            JsonValue::Array(vec![JsonValue::text("x-tenant"), JsonValue::text("x-kind")])
        )])
    );

    Ok(())
}

// The JSON text of the contract table as its Java literals spell it, of `tasks` with `getTask`'s first field right in
// `direction`, its right open to guests when `guest` holds a reason.
fn table_with_field_right(guest: Option<&str>, direction: &str) -> TestResult<String> {
    let ir = reference_ir_with("tasks", |document| {
        if let Some(reason) = guest {
            json_at_mut(document, "/rights/tasks.seeEffort")?
                .as_object_mut()
                .ok_or("no right")?
                .insert("guest".to_owned(), json!(reason));
        }

        let index = operation_index(document, "getTask")?;

        *json_at_mut(
            document,
            &format!("/operations/{index}/fieldRights/0/direction"),
        )? = json!(direction);

        Ok(())
    })?;
    let reference = reference_of(ir)?;
    let table = contract_table_type(&layout(&reference)?, &reference_settings())?;
    let printed = print_source_file(&table.source_file, &JAVA);

    // The text is cut into one literal per line, at any character.
    Ok(printed
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix('"'))
        .filter_map(|line| {
            line.strip_suffix("\",")
                .or_else(|| line.strip_suffix("\");"))
        })
        .collect())
}

#[test]
fn only_an_output_field_right_open_to_guests_is_marked_guest() -> TestResult {
    const MARK: &str = r#"\"guest\":true"#;
    let reason = Some("Anyone may read the effort.");
    let output = table_with_field_right(reason, "output")?
        .matches(MARK)
        .count();
    // The other operations keep their output rights: only the one turned to input loses its mark.
    let with_one_input = table_with_field_right(reason, "input")?
        .matches(MARK)
        .count();

    assert_eq!(output, with_one_input + 1);
    assert!(!table_with_field_right(None, "output")?.contains(r#"\"guest\""#));

    Ok(())
}
