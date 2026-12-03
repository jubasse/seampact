//! What every front framework's `generate` does the same way: the refusal gate and the plan, the
//! import specifiers of its modules, and its queries module, units module and api index.

use seampact_family_fetch_client::{INDEX_MODULE, MODULE_EXTENSION};
use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_ir::ContractIr;
use seampact_plan::queries::{PlannedQueries, plan_queries};
use seampact_plan::target_options::{FrontErrors, InfiniteMode};
use seampact_target::{
    ClientDescriptor, GeneratedFile, ImportSpecifierStyle, Link, Refusal, Refused, TargetFailure,
    import_specifier,
};

use crate::client_error_style::refuse_unsupported_client_error_style;
use crate::front_framework::FrontFramework;
use crate::front_runtime_file::{
    FRONT_MODULE_SUFFIX, FRONT_RUNTIME_MODULE, FRONT_RUNTIME_SPECIFIER,
};
use crate::operation_sources::QueriesImports;
use crate::refusal_code;

/// The specifiers the units module (hooks, composables) imports the client, the queries and the
/// runtime from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitsImports {
    /// The client module.
    pub client: String,
    /// The queries module.
    pub queries: String,
    /// The front runtime.
    pub runtime: String,
}

/// The specifiers of the queries module and of the units module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontImports {
    /// What the queries module imports.
    pub queries: QueriesImports,
    /// What the units module imports.
    pub units: UnitsImports,
}

/// The source of each module a framework writes beside the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontModuleSources {
    /// The queries module.
    pub queries: String,
    /// The units module; `None` when its artefact is off.
    pub units: Option<String>,
}

/// The refusals of the front targets' shared gate, then the plan of `ir` over `client`: the
/// refusals of `errors` over the client's error style, then the target's own, are all returned
/// before the plan is made.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the gate's refusals, or the plan's; [`TargetFailure::Internal`]
/// as [`plan_queries`] answers it.
pub fn plan_front_queries(
    ir: &ContractIr,
    client: &ClientDescriptor,
    errors: FrontErrors,
    infinite: InfiniteMode,
    own_refusals: Vec<Refusal>,
) -> Result<PlannedQueries, TargetFailure> {
    let mut refusals = refuse_unsupported_client_error_style(errors, client.error_style);

    refusals.extend(own_refusals);

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    plan_queries(ir, client, infinite)
}

/// The refusal of the `itemsOf` artefact with a library that has no infinite query; `fix` names
/// the libraries to choose.
#[must_use]
pub fn refuse_items_of_without_infinite(fix: &str) -> Refusal {
    Refusal::new(
        refusal_code::ARTEFACTS_ITEMS_OF_UNSUPPORTED,
        "The artefact 'itemsOf' flattens the pages of an infinite query, and 'query: fetch' has no infinite query.",
        fix,
    )
    .with_member("")
}

/// The specifiers of the queries module and of the units module of `framework`, the client's
/// from where `client_link` puts it.
#[must_use]
pub fn front_module_imports(
    framework: &FrontFramework,
    client_link: &Link,
    client: &ClientDescriptor,
    style: ImportSpecifierStyle,
) -> FrontImports {
    let client_specifier =
        |from_file: &str| import_specifier(client_link, &client.exports.Client, from_file, style);
    let queries_file = format!("{}{MODULE_EXTENSION}", framework.queries_module);
    let units_file = format!("{}{MODULE_EXTENSION}", framework.units_module);

    FrontImports {
        queries: QueriesImports {
            client: client_specifier(&queries_file),
            runtime: FRONT_RUNTIME_SPECIFIER.to_owned(),
        },
        units: UnitsImports {
            client: client_specifier(&units_file),
            queries: format!("./{}{FRONT_MODULE_SUFFIX}", framework.queries_module),
            runtime: FRONT_RUNTIME_SPECIFIER.to_owned(),
        },
    }
}

/// The index entry of the front runtime: its types, and the values `value_names` re-export.
#[must_use]
pub fn runtime_indexed_module(type_names: &[&str], value_names: &[&str]) -> IndexedModule {
    IndexedModule::Listed {
        module: FRONT_RUNTIME_MODULE.to_owned(),
        type_names: type_names.iter().map(|name| (*name).to_owned()).collect(),
        value_names: value_names.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// The queries module, the units module when it has a source, and the api index re-exporting
/// them and the runtime.
#[must_use]
pub fn front_module_files(
    framework: &FrontFramework,
    sources: &FrontModuleSources,
    runtime_module: IndexedModule,
    style: ImportSpecifierStyle,
) -> Vec<GeneratedFile> {
    let mut indexed: Vec<IndexedModule> = Vec::new();
    let mut files = vec![module_file(framework.queries_module, &sources.queries)];

    if let Some(units) = &sources.units {
        indexed.push(whole_module(framework.units_module));
        files.push(module_file(framework.units_module, units));
    }

    indexed.push(whole_module(framework.queries_module));
    indexed.push(runtime_module);
    files.push(GeneratedFile {
        path: format!("{INDEX_MODULE}{MODULE_EXTENSION}"),
        contents: api_index_source(&indexed, style),
    });

    files
}

fn module_file(module: &str, source: &str) -> GeneratedFile {
    GeneratedFile {
        path: format!("{module}{MODULE_EXTENSION}"),
        contents: format!("{source}\n"),
    }
}

fn whole_module(module: &str) -> IndexedModule {
    IndexedModule::Whole {
        module: module.to_owned(),
        namespace: None,
    }
}
