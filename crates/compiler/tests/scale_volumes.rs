//! The volumes of the scale contract (`fixtures/scale`), read from its recorded IR and from the
//! declarations of its loaded layers.

use std::collections::BTreeSet;

use camino::Utf8PathBuf;
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_load::{FsReader, LoadOptions, load_workspace};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const APIS: [&str; 3] = ["inventory", "billing", "notify"];

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

/// The recorded IR of each api, in the order of `APIS`.
fn recorded_irs() -> TestResult<Vec<ContractIr>> {
    APIS.iter()
        .map(|api| {
            let path = format!("{FIXTURES}/expected/scale/ir/{api}.json");

            Ok(ContractIr::from_json_text(&std::fs::read_to_string(path)?)?)
        })
        .collect()
}

/// The names the layers of every api declare under `catalogue`, each once. The recorded IR
/// inlines the named scalar aliases, so only the layers hold every name.
fn declared_names(catalogue: &str) -> TestResult<BTreeSet<String>> {
    let reader = FsReader::new(&Utf8PathBuf::from(format!("{FIXTURES}/scale")))?;
    let loaded = load_workspace(&LoadOptions {
        reader: &reader,
        entry: "workspace.yaml",
    })
    .map_err(|problem| format!("the scale contract does not load: {problem:?}"))?;

    Ok(loaded
        .workspace
        .apis
        .iter()
        .flat_map(|api| &api.layers)
        .filter_map(|layer| layer.tree.get(catalogue))
        .filter_map(JsonValue::as_object)
        .flat_map(|declarations| declarations.keys().cloned())
        .collect())
}

#[test]
fn the_scale_apis_hold_93_90_and_13_operations() -> TestResult {
    let operation_counts: Vec<usize> = recorded_irs()?
        .iter()
        .map(|ir| ir.operations.len())
        .collect();

    assert_eq!(operation_counts, [93, 90, 13]);
    assert_eq!(operation_counts.iter().sum::<usize>(), 196);

    Ok(())
}

#[test]
fn the_scale_contract_holds_241_named_schemas_and_119_named_examples() -> TestResult {
    let example_count: usize = recorded_irs()?
        .iter()
        .flat_map(|ir| &ir.operations)
        .map(|operation| operation.examples.len())
        .sum();

    assert_eq!(declared_names("schemas")?.len(), 241);
    assert_eq!(example_count, 119);

    Ok(())
}

#[test]
fn the_scale_contract_holds_112_error_codes_in_11_families() -> TestResult {
    let declared_codes = declared_names("errors")?;
    let irs = recorded_irs()?;
    let mut read_codes = BTreeSet::new();
    let mut families = BTreeSet::new();

    for (code, error) in irs.iter().flat_map(|ir| ir.errors.iter()) {
        if !declared_codes.contains(code.as_str()) {
            continue;
        }

        // A nature is required by the type; the status and the example params are checked here.
        assert!((400..600).contains(&error.http.status), "status of {code}");
        assert_eq!(
            error.params.is_some(),
            error.example.is_some(),
            "example params of {code}"
        );

        read_codes.insert(code.as_str().to_owned());
        families.insert(error.family.clone());
    }

    assert_eq!(read_codes, declared_codes);
    assert_eq!(declared_codes.len(), 112);
    assert_eq!(families.len(), 11);

    Ok(())
}
