//! The contract table, compared with the oracle file, and the settings the boundary reads from it.

mod support;

use seampact_gen_spring_boot::{ContractTableSettings, contract_table_type, fingerprint_headers};
use seampact_json::JsonValue;
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle, layout, reference};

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
