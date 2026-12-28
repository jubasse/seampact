//! The lint cases: the diagnostics of one compiled api, and the IR a bless plans them from.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use seampact_compiler::{PipelineOptions, PipelineResult, compile_workspace};
use seampact_diagnostics::diagnostic_list_json;
use seampact_json::JsonValue;
use seampact_lint::{RunLintInput, run_lint};
use seampact_load::{FsReader, LoadOptions};
use seampact_oracle::{CompiledIrs, Fixture, SubjectAnswer};

/// Compiles `fixture` and lints its api `api`.
pub(crate) fn lint_answer(fixture: &Fixture, api: &str) -> SubjectAnswer<JsonValue> {
    match lint_diagnostics(fixture, api) {
        Ok(diagnostics) => SubjectAnswer::Ported(diagnostics),
        Err(message) => SubjectAnswer::InternalError { message },
    }
}

/// The text of the IR of each api of `fixture` that compiles to one, and what compiling it
/// reported.
pub(crate) fn compiled_irs_answer(fixture: &Fixture) -> SubjectAnswer<CompiledIrs> {
    match compiled_irs(fixture) {
        Ok(irs) => SubjectAnswer::Ported(irs),
        Err(message) => SubjectAnswer::InternalError { message },
    }
}

fn compiled_irs(fixture: &Fixture) -> Result<CompiledIrs, String> {
    let result = compiled_fixture(fixture)?;
    let diagnostics = diagnostic_list_json(&result.diagnostics);
    let mut irs = BTreeMap::new();

    for compiled in result.apis {
        if let Some(ir) = &compiled.ir {
            let text = ir.canonical_text().map_err(|error| error.to_string())?;

            irs.insert(compiled.api, text);
        }
    }

    Ok(CompiledIrs { irs, diagnostics })
}

fn compiled_fixture(fixture: &Fixture) -> Result<PipelineResult, String> {
    let reader = FsReader::new(&fixture.directory).map_err(|error| error.to_string())?;
    let no_imports = IndexMap::new();
    let options = PipelineOptions {
        load: LoadOptions {
            reader: &reader,
            entry: &fixture.entry,
        },
        imports: &no_imports,
    };

    compile_workspace(&options).map_err(|error| error.to_string())
}

fn lint_diagnostics(fixture: &Fixture, api: &str) -> Result<JsonValue, String> {
    let result = compiled_fixture(fixture)?;
    let compiled = result
        .apis
        .iter()
        .find(|compiled| compiled.api == api)
        .ok_or_else(|| format!("the fixture does not compile the api '{api}'"))?;
    let (Some(ir), Some(declared)) = (&compiled.ir, &compiled.declared) else {
        return Err(format!("the api '{api}' has no IR to lint"));
    };
    let input = RunLintInput {
        ir,
        declared,
        locations: &compiled.locations,
        source_files: &result.source_files,
    };
    let diagnostics = run_lint(&input).map_err(|error| error.to_string())?;

    Ok(diagnostic_list_json(&diagnostics))
}
