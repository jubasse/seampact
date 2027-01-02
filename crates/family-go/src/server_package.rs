//! The files of a server package every Go target writes the same: all but the one its framework shapes.

use indexmap::IndexMap;
use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::{FrameworkRouteCheck, TargetFailure};

use crate::check_functions::CheckFunctions;
use crate::checks_module::ReadFunctions;
use crate::clone_functions::CloneFunctions;
use crate::contract_tables::contract_tables;
use crate::errors_module::errors_module;
use crate::go_file::{GoImports, go_file};
use crate::go_framework::GoFramework;
use crate::go_names::GoNames;
use crate::go_writer::GoWriter;
use crate::handlers_module::handlers_module;
use crate::hooks_module::hooks_module;
use crate::operations_module::{ServerPackage, operations_module};
use crate::rules_module::rules_module;
use crate::schemas_module::schemas_module;
use crate::steps_module::steps_module;

/// What a target and its entry say of the server the family writes.
#[derive(Debug, Clone, Copy)]
pub struct ServerSettings<'run> {
    /// The path the app serves the contract on.
    pub mount: &'run str,
    /// What the framework of the target changes in the generated code.
    pub framework: GoFramework<'run>,
    /// The check of the routes the app adds outside the contract.
    pub framework_routes: &'run FrameworkRouteCheck,
}

/// The files of the server package of `ir`, by their path in the package, but for the one the
/// target writes itself.
///
/// The files are those of a package only while `refusals` stays empty: a contract with a refusal
/// gets no step, and its target writes no file.
///
/// # Errors
///
/// [`TargetFailure`] when `names` lacks what the contract holds, or a plan does not follow its
/// schema.
pub fn server_package<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    package: ServerPackage<'run>,
    settings: ServerSettings<'_>,
    refusals: &mut Refusals,
) -> Result<IndexMap<&'static str, String>, TargetFailure> {
    let ServerSettings {
        mount,
        framework,
        framework_routes,
    } = settings;
    let mut clones = CloneFunctions::new(ir, names, package.schemas_path);
    let mut checks = CheckFunctions::new(ir, names, package.schemas_path);
    let operations = operations_module(
        ir,
        names,
        package,
        mount,
        &mut clones,
        &mut checks,
        refusals,
    )?;
    let mut files = IndexMap::from([
        ("operations.go", operations),
        ("handlers.go", handlers_module(ir, names, package)),
        (
            "hooks.go",
            hooks_module(ir, names, package, framework, refusals),
        ),
        ("rules.go", rules_module(ir, names, package, refusals)),
        ("errors.go", errors_module(ir, names, package, refusals)),
        ("schemas/schemas.go", schemas_module(ir, names, refusals)),
        (
            "contracts.go",
            contract_tables(ir, names, package, mount, framework_routes, refusals)?,
        ),
    ]);

    let mut reads = ReadFunctions::try_new(ir, names, package.schemas_path, refusals)?;
    let steps = steps_module(
        ir,
        names,
        package,
        framework,
        &mut reads,
        &mut clones,
        refusals,
    )?;
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    if refusals.is_empty() {
        reads.write_input_methods(&mut imports, refusals, &mut writer)?;
        reads.write_functions(&mut imports, refusals, &mut writer)?;
    }

    files.insert("reads.go", go_file(package.name, &[], &imports, writer));
    files.insert("steps.go", steps);

    // The steps add copies and checks of their own, so these come last.
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    clones.write_functions(&mut imports, &mut writer);
    checks.write_functions(&mut imports, &mut writer);
    files.insert("checks.go", go_file(package.name, &[], &imports, writer));

    Ok(files)
}
