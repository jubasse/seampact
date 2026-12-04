//! The react files per api: the front runtime, the library's modules and an index re-exporting
//! them, or every refusal at once. `TanStack` Query, SWR and plain fetch get `queries.ts` and
//! `hooks.ts` unless the artefact is off, RTK Query one `api.ts`.

use seampact_diagnostics::InternalError;
use seampact_family_fetch_client::{INDEX_MODULE, MODULE_EXTENSION};
use seampact_family_front_queries::{
    FRONT_RUNTIME_SPECIFIER, FRONT_RUNTIME_TYPE_NAMES, FrontImports, FrontModuleSources, ITEMS_OF,
    QUERIES_ARTEFACT, QueriesImports, front_module_files, front_module_imports, front_runtime_file,
    plan_front_queries, refuse_items_of_without_infinite, runtime_indexed_module,
};
use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_plan::queries::QueryPlan;
use seampact_target::{
    ArtefactId, ArtefactSet, ClientDescriptor, GenerateInput, Generated, GeneratedFile,
    ImportSpecifierStyle, Link, Refusal, Refused, TargetFailure, client_descriptor_of,
    import_specifier,
};

use crate::fetch_modules;
use crate::framework::REACT_FRAMEWORK;
use crate::options::{QueryLibrary, ReactQueryOptions};
use crate::rtk_api_module::{RtkHooks, api_module_source, refuse_pages_endpoint_collisions};
use crate::swr_hooks_module;
use crate::swr_queries_module;
use crate::tanstack_modules;

/// The artefact that switches the hooks module on.
pub(crate) const HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("hooks");

/// The artefact that switches the `itemsOf` re-export on.
pub(crate) const ITEMS_OF_ARTEFACT: ArtefactId = ArtefactId::new(ITEMS_OF);

const RTK_API_MODULE: &str = "api";

// RTK Query's error is a plain value whose types the app reads.
const RTK_RUNTIME_TYPE_NAMES: [&str; 4] = [
    FRONT_RUNTIME_TYPE_NAMES[0],
    FRONT_RUNTIME_TYPE_NAMES[1],
    "ContractFailure",
    "PlainRejection",
];

/// What the files of one api read besides the plan: the client's link, the style of the
/// specifiers and the artefacts that switch a part on.
struct LibraryFiles<'run> {
    with_hooks: bool,
    with_items_of: bool,
    client_link: &'run Link,
    client: &'run ClientDescriptor,
    style: ImportSpecifierStyle,
}

/// Per api: the front runtime, the library's modules and an index re-exporting them; or every
/// refusal at once.
///
/// # Errors
///
/// The refusals of the gate, of the plan and of the RTK endpoint names, and
/// [`TargetFailure::Internal`] for a link the link check should have refused.
pub(crate) fn generate_react_queries(
    input: &GenerateInput<'_, ReactQueryOptions>,
) -> Result<Generated, TargetFailure> {
    if !input.artefacts.is_on(QUERIES_ARTEFACT) {
        return Ok(Generated::default());
    }

    let GenerateInput {
        ir,
        links,
        options,
        artefacts,
        ..
    } = input;
    let client_link = links.client.as_ref().ok_or_else(|| {
        InternalError::new("The react target reads the client link, which the link check requires.")
    })?;
    let client = client_descriptor_of(client_link)?;
    let planned = plan_front_queries(
        ir,
        client,
        options.errors,
        options.infinite,
        refuse_unsupported_artefacts(options, artefacts),
    )?;
    let plan = &planned.plan;

    if options.query == QueryLibrary::Rtk {
        let collisions = refuse_pages_endpoint_collisions(plan);

        if !collisions.is_empty() {
            return Err(Refused(collisions).into());
        }
    }

    let library = LibraryFiles {
        with_hooks: artefacts.is_on(HOOKS_ARTEFACT),
        with_items_of: artefacts.is_on(ITEMS_OF_ARTEFACT),
        client_link,
        client,
        style: input.import_specifiers,
    };
    let files = if options.query == QueryLibrary::Rtk {
        rtk_files(plan, options, ir.api.id.as_str(), &library)
    } else {
        let root = options.keys_root().unwrap_or(ir.api.id.as_str());

        queries_and_hooks_files(plan, options, root, &library)
    };
    let mut generated = vec![front_runtime_file()];

    generated.extend(files);

    Ok(Generated {
        files: generated,
        warnings: planned.warnings,
    })
}

fn queries_and_hooks_files(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    root: &str,
    library: &LibraryFiles<'_>,
) -> Vec<GeneratedFile> {
    let FrontImports { queries, units } = front_module_imports(
        &REACT_FRAMEWORK,
        library.client_link,
        library.client,
        library.style,
    );
    let sources = library_sources(plan, options, root, &queries, &units, library.with_hooks);
    let runtime_module = runtime_module(&FRONT_RUNTIME_TYPE_NAMES, library.with_items_of);

    front_module_files(&REACT_FRAMEWORK, &sources, runtime_module, library.style)
}

fn library_sources(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    root: &str,
    queries_imports: &QueriesImports,
    hooks_imports: &seampact_family_front_queries::UnitsImports,
    with_hooks: bool,
) -> FrontModuleSources {
    let (queries, hooks): (String, fn(&QueryPlan, &ReactQueryOptions, &_) -> String) =
        match options.query {
            QueryLibrary::Swr => (
                swr_queries_module::queries_module_source(plan, options, root, queries_imports),
                swr_hooks_module::hooks_module_source,
            ),
            QueryLibrary::Fetch => (
                fetch_modules::queries_module_source(plan, options, queries_imports),
                fetch_modules::hooks_module_source,
            ),
            QueryLibrary::Tanstack | QueryLibrary::Rtk => (
                tanstack_modules::queries_module_source(plan, options, root, queries_imports),
                tanstack_modules::hooks_module_source,
            ),
        };

    FrontModuleSources {
        queries,
        units: with_hooks.then(|| hooks(plan, options, hooks_imports)),
    }
}

fn rtk_files(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    reducer_path: &str,
    library: &LibraryFiles<'_>,
) -> Vec<GeneratedFile> {
    let api_file = format!("{RTK_API_MODULE}{MODULE_EXTENSION}");
    let hooks = if library.with_hooks {
        RtkHooks::Hooks
    } else {
        RtkHooks::NoHooks
    };
    let imports = QueriesImports {
        client: import_specifier(
            library.client_link,
            &library.client.exports.Client,
            &api_file,
            library.style,
        ),
        runtime: FRONT_RUNTIME_SPECIFIER.to_owned(),
    };
    let source = api_module_source(plan, options, reducer_path, hooks, &imports);
    let indexed = [
        IndexedModule::Whole {
            module: RTK_API_MODULE.to_owned(),
            namespace: None,
        },
        runtime_module(&RTK_RUNTIME_TYPE_NAMES, library.with_items_of),
    ];

    vec![
        GeneratedFile {
            path: api_file,
            contents: format!("{source}\n"),
        },
        GeneratedFile {
            path: format!("{INDEX_MODULE}{MODULE_EXTENSION}"),
            contents: api_index_source(&indexed, library.style),
        },
    ]
}

fn runtime_module(type_names: &[&str], with_items_of: bool) -> IndexedModule {
    let value_names: &[&str] = if with_items_of { &[ITEMS_OF] } else { &[] };

    runtime_indexed_module(type_names, value_names)
}

fn refuse_unsupported_artefacts(
    options: &ReactQueryOptions,
    artefacts: &ArtefactSet,
) -> Vec<Refusal> {
    if options.query != QueryLibrary::Fetch || !artefacts.is_on(ITEMS_OF_ARTEFACT) {
        return Vec::new();
    }

    vec![refuse_items_of_without_infinite(
        "Turn 'itemsOf' off, or choose a query library: tanstack, swr, rtk.",
    )]
}
