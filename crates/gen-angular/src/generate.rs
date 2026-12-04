//! The angular files: the front runtime, the queries module, the service with the `HttpClient`
//! fetch it sends through unless its artefact is off, with `state: ngrx` the `NgRx` actions and
//! effects over the service or with `state: ngrx-signals` its Signal Store features, and an index
//! re-exporting them; or every refusal at once.

use seampact_diagnostics::InternalError;
use seampact_family_fetch_client::{INDEX_MODULE, MODULE_EXTENSION};
use seampact_family_front_queries::{
    FRONT_MODULE_SUFFIX, FRONT_RUNTIME_SPECIFIER, FRONT_RUNTIME_TYPE_NAMES, FetchQueriesOptions,
    fetch_queries_module_source, front_module_imports, front_runtime_file,
    refuse_unsupported_client_error_style, runtime_indexed_module,
};
use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_plan::queries::{QueryOperation, QueryPlan, plan_queries};
use seampact_plan::refusal_code::NAMES_COLLISION;
use seampact_target::{
    ArtefactId, GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle, LinkKind, Refusal,
    Refused, TargetFailure, client_descriptor_of,
};

use crate::angular_framework::ANGULAR_FRAMEWORK;
use crate::fetch::http_client_fetch_module::{HTTP_CLIENT_FETCH_MODULE, HTTP_CLIENT_FETCH_SOURCE};
use crate::fetch::service_module::{SERVICE_OWN_MEMBERS, ServiceImports, service_module_source};
use crate::ngrx::call_flows::StateImports;
use crate::ngrx::ngrx_module::{NGRX_MODULE, ngrx_module_source, refuse_action_group_collisions};
use crate::ngrx_signals::signal_store_module::{
    NGRX_SIGNALS_MODULE, refuse_store_member_collisions, signal_store_module_source,
};
use crate::options::{AngularQueryOptions, StateLibrary};
use crate::refusal_code::ARTEFACT_SERVICE_NEEDED;

pub use seampact_family_front_queries::QUERIES_ARTEFACT;

/// The artefact that switches the service on.
pub const SERVICE_ARTEFACT: ArtefactId = ArtefactId::new("service");

const QUERIES_MODULE: &str = ANGULAR_FRAMEWORK.queries_module;
const SERVICE_MODULE: &str = ANGULAR_FRAMEWORK.units_module;

/// Per api: the front runtime, `queries.ts`, unless the artefact is off `service.ts` with the
/// `HttpClient` fetch it sends through, with `state: ngrx` the `NgRx` actions and effects over the
/// service or with `state: ngrx-signals` its Signal Store features, and an index re-exporting
/// them; or every refusal at once.
///
/// # Errors
///
/// The refusals of the client's error style, of the plan, or of the options, artefacts and names;
/// [`TargetFailure::Internal`] for a broken invariant of the link.
pub fn generate_angular_queries(
    input: &GenerateInput<'_, AngularQueryOptions>,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(QUERIES_ARTEFACT) {
        return Ok(Generated::default());
    }

    let GenerateInput {
        ir,
        links,
        options,
        artefacts,
        import_specifiers,
        ..
    } = input;
    let client_link = links.of(LinkKind::Client).ok_or_else(|| {
        InternalError::new(
            "The angular target reads the client link, which the link check requires.",
        )
    })?;
    let client = client_descriptor_of(client_link)?;
    let refusals = refuse_unsupported_client_error_style(options.errors, client.error_style);

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    let planned = plan_queries(ir, client, options.infinite)?;
    let with_service = artefacts.is_on(SERVICE_ARTEFACT);
    let mut target_refusals: Vec<Refusal> = Vec::new();

    if with_service {
        target_refusals.extend(refuse_service_member_collisions(&planned.plan));
    }

    target_refusals.extend(refuse_state_without(*options, with_service));

    match options.state {
        Some(StateLibrary::Ngrx) => {
            target_refusals.extend(refuse_action_group_collisions(&planned.plan)?);
        }
        Some(StateLibrary::NgrxSignals) => {
            target_refusals.extend(refuse_store_member_collisions(&planned.plan)?);
        }
        None => {}
    }

    if !target_refusals.is_empty() {
        return Err(Refused(target_refusals).into());
    }

    let imports = front_module_imports(&ANGULAR_FRAMEWORK, client_link, client, *import_specifiers);
    let files = queries_and_service_files(
        &planned.plan,
        *options,
        &imports,
        with_service,
        *import_specifiers,
    )?;
    let mut all_files = vec![front_runtime_file()];

    all_files.extend(files);

    Ok(Generated {
        files: all_files,
        warnings: planned.warnings,
    })
}

fn queries_and_service_files(
    plan: &QueryPlan,
    options: AngularQueryOptions,
    imports: &seampact_family_front_queries::FrontImports,
    with_service: bool,
    style: ImportSpecifierStyle,
) -> Result<Vec<GeneratedFile>, TargetFailure> {
    let with_ngrx = options.state == Some(StateLibrary::Ngrx);
    let with_signal_store = options.state == Some(StateLibrary::NgrxSignals);
    let state_imports = StateImports {
        service: format!("./{SERVICE_MODULE}{FRONT_MODULE_SUFFIX}"),
        queries: format!("./{QUERIES_MODULE}{FRONT_MODULE_SUFFIX}"),
        runtime: FRONT_RUNTIME_SPECIFIER.to_owned(),
    };
    let queries = fetch_queries_module_source(
        plan,
        FetchQueriesOptions {
            errors: options.errors,
        },
        &imports.queries,
    );
    let mut indexed: Vec<IndexedModule> = Vec::new();
    let mut files = vec![module_file(QUERIES_MODULE, &queries)];

    if with_ngrx {
        indexed.push(whole_module(NGRX_MODULE));
    }

    if with_signal_store {
        indexed.push(whole_module(NGRX_SIGNALS_MODULE));
    }

    if with_service {
        indexed.push(whole_module(SERVICE_MODULE));
        indexed.push(whole_module(HTTP_CLIENT_FETCH_MODULE));
        files.extend(service_files(plan, options, imports));
    }

    indexed.push(whole_module(QUERIES_MODULE));
    indexed.push(runtime_indexed_module(&FRONT_RUNTIME_TYPE_NAMES, &[]));

    if with_ngrx {
        files.push(module_file(
            NGRX_MODULE,
            &ngrx_module_source(plan, &state_imports)?,
        ));
    }

    if with_signal_store {
        files.push(module_file(
            NGRX_SIGNALS_MODULE,
            &signal_store_module_source(plan, &state_imports)?,
        ));
    }

    files.push(GeneratedFile {
        path: format!("{INDEX_MODULE}{MODULE_EXTENSION}"),
        contents: api_index_source(&indexed, style),
    });

    Ok(files)
}

fn service_files(
    plan: &QueryPlan,
    options: AngularQueryOptions,
    imports: &seampact_family_front_queries::FrontImports,
) -> Vec<GeneratedFile> {
    let service = service_module_source(
        plan,
        options.errors,
        &ServiceImports {
            client: imports.units.client.clone(),
            queries: imports.units.queries.clone(),
            runtime: imports.units.runtime.clone(),
            http_client_fetch: format!("./{HTTP_CLIENT_FETCH_MODULE}{FRONT_MODULE_SUFFIX}"),
        },
    );

    vec![
        module_file(HTTP_CLIENT_FETCH_MODULE, HTTP_CLIENT_FETCH_SOURCE),
        module_file(SERVICE_MODULE, &service),
    ]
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

fn refuse_state_without(options: AngularQueryOptions, with_service: bool) -> Vec<Refusal> {
    let Some(state) = options.state.filter(|_| !with_service) else {
        return Vec::new();
    };

    vec![
        Refusal::new(
            ARTEFACT_SERVICE_NEEDED,
            format!(
                "The option 'state: {}' needs the 'service' artefact, which the entry turns off: the code it generates calls the service.",
                state.name()
            ),
            "Add 'service' to the target's `artefacts`, or drop 'state'.",
        )
        .with_member(""),
    ]
}

fn refuse_service_member_collisions(plan: &QueryPlan) -> Vec<Refusal> {
    plan.operations
        .iter()
        .filter(|operation| SERVICE_OWN_MEMBERS.contains(&operation.names.base.as_str()))
        .map(service_member_collision)
        .collect()
}

fn service_member_collision(operation: &QueryOperation) -> Refusal {
    Refusal::new(
        NAMES_COLLISION,
        format!(
            "The operation '{}' would be the service member '{}', which is the service's own.",
            operation.operation_id, operation.names.base
        ),
        "Rename the operation in the contract, or turn the 'service' artefact off.",
    )
    .with_member("")
    .with_operation(Some(operation.operation_id.clone()))
}
