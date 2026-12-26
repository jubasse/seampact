//! The emitters over the reference contracts, compared with the `django.py`, `settings.py` and
//! `urls.py` the 1.x DRF and Ninja targets wrote for them.

use std::fs;

use indexmap::IndexMap;
use seampact_code_model::{Expression, PYTHON, SourceFile, print_source_file};
use seampact_family_django::{
    BoundaryBase, BoundaryInput, DJANGO_BOUNDARY_BASE, DjangoTargetOptions, ModelFramework,
    SettingsKey, boundary_module, contract_paths, settings_module, urls_module,
};
use seampact_family_python::{module_import, route_table};
use seampact_plan::server_forms::Refusals;
use seampact_target::{CompatibilityMatrix, TargetId};
use seampact_target_testing::{TestResult, reference_ir};

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native"
);
const DRF_BOUNDARY: BoundaryBase = BoundaryBase {
    module: "seampact.drf.runtime",
    alias: "_drf_runtime",
    name: "DrfContractBoundary",
};
const NINJA_BOUNDARY: BoundaryBase = BoundaryBase {
    module: "seampact.ninja.runtime",
    alias: "_ninja_runtime",
    name: "NinjaContractBoundary",
};
const ACCESS_ANNOTATION: &str = "_abc.Mapping[str, _abc.Mapping[str, _abc.Sequence[str]]]";
/// What the expected trees write in place of the version of the build.
const VERSION_TOKEN: &str = "<version>";

// The 1.x file without the header comment the writer adds.
fn oracle_file(target: &str, case: &str, file: &str) -> TestResult<String> {
    let text = fs::read_to_string(format!("{ORACLE}/{target}/{case}/generated/api/{file}"))?;
    let (_, body) = text
        .split_once('\n')
        .ok_or("the oracle file has no header")?;

    Ok(body.to_owned())
}

fn printed(file: &SourceFile) -> String {
    print_source_file(file, &PYTHON)
}

fn first_letter_upper(text: &str) -> String {
    let mut characters = text.chars();

    characters
        .next()
        .map(|first| first.to_uppercase().chain(characters).collect())
        .unwrap_or_default()
}

#[test]
fn the_settings_of_a_drf_api_are_the_one_x_settings() -> TestResult {
    let file = settings_module(
        "tasksOptionalAuth",
        "TasksOptionalAuth",
        &["welcome".to_owned()],
        &[SettingsKey::new("access", ACCESS_ANNOTATION)],
    );

    assert_eq!(
        printed(&file),
        oracle_file("drf", "tasks-optional-auth", "settings.py")?
    );

    Ok(())
}

#[test]
fn the_boundary_of_a_drf_api_is_the_one_x_boundary() -> TestResult {
    let matrix = CompatibilityMatrix::parse()?;
    let row = matrix
        .python_targets
        .iter()
        .find(|row| row.package == "pypi:seampact-drf")
        .ok_or("no drf row")?;
    let resources = IndexMap::from([(
        "welcome".to_owned(),
        vec!["greeting".to_owned(), "strictGreeting".to_owned()],
    )]);
    let run_time_options = DjangoTargetOptions::default().run_time_options();
    let file = boundary_module(&BoundaryInput {
        api: "tasksOptionalAuth",
        api_class: "TasksOptionalAuth",
        generated_by: VERSION_TOKEN,
        handler_resources: &resources,
        run_time_options: &run_time_options,
        matrix: Some(row),
        allow_untested: &[],
        framework_routes: &[],
        base: DRF_BOUNDARY,
        settings_module: Some(".settings"),
        model_framework: None,
    });

    assert_eq!(
        printed(&file),
        oracle_file("drf", "tasks-optional-auth", "django.py")?
    );

    Ok(())
}

#[test]
fn the_boundary_of_a_ninja_api_is_the_one_x_boundary() -> TestResult {
    let matrix = CompatibilityMatrix::parse()?;
    let row = matrix
        .python_targets
        .iter()
        .find(|row| row.package == "pypi:seampact-ninja")
        .ok_or("no ninja row")?;
    let run_time_options = DjangoTargetOptions::default().run_time_options();
    let file = boundary_module(&BoundaryInput {
        api: "tasksDevices",
        api_class: "TasksDevices",
        generated_by: VERSION_TOKEN,
        handler_resources: &IndexMap::new(),
        run_time_options: &run_time_options,
        matrix: Some(row),
        allow_untested: &[],
        framework_routes: &[],
        base: NINJA_BOUNDARY,
        settings_module: None,
        model_framework: Some(ModelFramework {
            package: "pydantic",
            major: "2",
        }),
    });

    assert_eq!(
        printed(&file),
        oracle_file("ninja", "tasks-devices", "django.py")?
    );

    Ok(())
}

#[test]
fn a_boundary_with_no_frameworks_writes_empty_tuples_and_keeps_the_django_base() {
    let file = boundary_module(&BoundaryInput {
        api: "tasks",
        api_class: "Tasks",
        generated_by: "1.1.0",
        handler_resources: &IndexMap::new(),
        run_time_options: &[],
        matrix: None,
        allow_untested: &[],
        framework_routes: &[],
        base: DJANGO_BOUNDARY_BASE,
        settings_module: None,
        model_framework: None,
    });
    let text = printed(&file);

    assert!(text.contains("    frameworks = ()\n"), "{text}");
    assert!(text.contains("    framework_routes = ()\n"), "{text}");
    assert!(
        text.contains("class TasksBoundary(_django_runtime.ContractBoundary):"),
        "{text}"
    );
}

#[test]
fn the_urls_of_a_drf_api_are_the_one_x_urls() -> TestResult {
    let ir = reference_ir("tasksOptionalAuth")?;
    let mut refusals = Refusals::new(TargetId::new("drf"));
    let table = route_table(&ir, "", &mut refusals)?;
    let order: Vec<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.id.as_str())
        .collect();
    let paths = contract_paths(&table, &order)?;
    let file = urls_module("tasksOptionalAuth", &paths, |contract_path, imports| {
        imports.push(module_import(".drf", "_drf"));

        Expression::Name(format!(
            "_drf.{}View.as_view()",
            first_letter_upper(contract_path.first().operation_id.as_str())
        ))
    });

    assert!(refusals.is_empty(), "{:?}", refusals.into_refusals());
    assert_eq!(
        printed(&file),
        oracle_file("drf", "tasks-optional-auth", "urls.py")?
    );

    Ok(())
}
