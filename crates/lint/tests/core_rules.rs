//! The core rules over compiled workspaces, and against the grammar's table of the rules.

use std::error::Error;

use camino::Utf8Path;
use indexmap::IndexMap;
use seampact_compiler::{PipelineOptions, compile_workspace};
use seampact_diagnostics::{Diagnostic, Severity};
use seampact_lint::{CoreRule, RunLintInput, run_lint};
use seampact_load::{FsReader, LoadOptions};

type TestResult = Result<(), Box<dyn Error>>;

const GRAMMAR: &str = include_str!("../../../docs/grammar/12-enums-examples-docs-extensions.md");

/// The table's ids no rule implements yet.
const RESERVED_RULE_IDS: &[&str] = &["seampact/field-right-unresolved"];

fn linted(fixture: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    let directory = Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let reader = FsReader::new(&directory)?;
    let no_imports = IndexMap::new();
    let compiled = compile_workspace(&PipelineOptions {
        load: LoadOptions {
            reader: &reader,
            entry: "workspace.yaml",
        },
        imports: &no_imports,
    })?;
    let api = compiled
        .apis
        .first()
        .ok_or("the workspace compiles no api")?;
    let (Some(ir), Some(declared)) = (&api.ir, &api.declared) else {
        return Err(format!("no IR to lint: {:?}", compiled.diagnostics).into());
    };

    Ok(run_lint(&RunLintInput {
        ir,
        declared,
        locations: &api.locations,
        source_files: &compiled.source_files,
    })?)
}

#[test]
fn an_allow_on_a_catalogue_entry_silences_the_finding_on_it() -> TestResult {
    let diagnostics = linted("catalogue-allow")?;
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();

    assert_eq!(diagnostics.len(), 1, "{messages:?}");
    assert!(messages[0].contains("'Reported'"), "{messages:?}");

    Ok(())
}

#[test]
fn an_allow_a_disabled_rule_and_a_pack_severity_leave_one_error() -> TestResult {
    let diagnostics = linted("slice-allowed")?;
    let found: Vec<(&str, Severity, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.rule.as_str(),
                diagnostic.severity,
                diagnostic.message.as_str(),
            )
        })
        .collect();

    assert_eq!(
        found,
        [(
            "seampact/credential-name",
            Severity::Error,
            "The property 'Task.password' is named like a credential and is not sensitive."
        )]
    );

    Ok(())
}

#[test]
fn the_core_rules_are_the_grammar_table_less_the_reserved_ids() {
    let rows: Vec<Vec<&str>> = GRAMMAR
        .lines()
        .filter(|line| line.starts_with("| `seampact/"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let documented: Vec<&str> = rows
        .iter()
        .map(|row| row[0].trim_matches('`'))
        .filter(|id| !RESERVED_RULE_IDS.contains(id))
        .collect();
    let implemented: Vec<&str> = CoreRule::ALL.iter().map(|rule| rule.as_str()).collect();

    assert_eq!(implemented, documented);
    assert_eq!(rows.len(), implemented.len() + RESERVED_RULE_IDS.len());

    for row in &rows {
        assert_eq!(row[1], "warning", "default severity of {}", row[0]);
        assert!(
            row.get(3).is_some_and(|place| !place.is_empty()),
            "{}",
            row[0]
        );
    }
}
