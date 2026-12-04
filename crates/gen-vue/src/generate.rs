//! The vue files: the front runtime, the queries module, the composables module unless its
//! artefact is off, and an index re-exporting them; or every refusal at once.

use seampact_diagnostics::InternalError;
use seampact_family_front_queries::{
    FRONT_RUNTIME_TYPE_NAMES, FrontImports, FrontModuleSources, ITEMS_OF, TanstackQueriesOptions,
    front_module_files, front_module_imports, front_runtime_file, plan_front_queries,
    refuse_items_of_without_infinite, runtime_indexed_module,
};
use seampact_plan::queries::QueryPlan;
use seampact_target::{
    ArtefactId, ArtefactSet, GenerateInput, Generated, GeneratedFile, ImportSpecifierStyle,
    LinkKind, Refusal, TargetFailure, client_descriptor_of,
};

use crate::fetch::composables_module::composables_module_source as fetch_composables_module_source;
use crate::options::{QueryLibrary, VueQueryOptions};
use crate::pinia_colada::composables_module::composables_module_source as pinia_colada_composables_module_source;
use crate::pinia_colada::queries_module::{
    PiniaColadaQueriesOptions, queries_module_source as pinia_colada_queries_module_source,
};
use crate::tanstack::composables_module::composables_module_source as tanstack_composables_module_source;
use crate::tanstack::queries_module::queries_module_source as tanstack_queries_module_source;
use crate::vue_framework::VUE_FRAMEWORK;

pub use seampact_family_front_queries::QUERIES_ARTEFACT;

/// The artefact that switches the composables module on.
pub const COMPOSABLES_ARTEFACT: ArtefactId = ArtefactId::new("composables");

/// The artefact that exports `itemsOf`, which flattens the pages of an infinite query.
pub const ITEMS_OF_ARTEFACT: ArtefactId = ArtefactId::new("itemsOf");

const ITEMS_OF_FIX: &str =
    "Turn 'itemsOf' off, or choose 'query: tanstack' or 'query: pinia-colada'.";

/// Per api: the front runtime, `queries.ts`, `composables.ts` unless the artefact is off, and an
/// index re-exporting them; or every refusal at once.
///
/// # Errors
///
/// The refusals of the client's error style, of the options and artefacts, or of the plan;
/// [`TargetFailure::Internal`] for a broken invariant of the link.
pub fn generate_vue_queries(
    input: &GenerateInput<'_, VueQueryOptions>,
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
        InternalError::new("The vue target reads the client link, which the link check requires.")
    })?;
    let client = client_descriptor_of(client_link)?;
    let planned = plan_front_queries(
        ir,
        client,
        options.errors,
        options.infinite,
        refuse_unsupported_artefacts(options, artefacts),
    )?;
    let imports = front_module_imports(&VUE_FRAMEWORK, client_link, client, *import_specifiers);
    let root = options.keys_root.as_deref().unwrap_or(ir.api.id.as_str());
    let files = queries_and_composables_files(
        &planned.plan,
        options,
        root,
        &imports,
        ArtefactChoices {
            with_composables: artefacts.is_on(COMPOSABLES_ARTEFACT),
            with_items_of: artefacts.is_on(ITEMS_OF_ARTEFACT),
            style: *import_specifiers,
        },
    );
    let mut all_files = vec![front_runtime_file()];

    all_files.extend(files);

    Ok(Generated {
        files: all_files,
        warnings: planned.warnings,
    })
}

/// What the artefacts and the import style ask of the files.
#[derive(Debug, Clone, Copy)]
struct ArtefactChoices {
    with_composables: bool,
    with_items_of: bool,
    style: ImportSpecifierStyle,
}

fn queries_and_composables_files(
    plan: &QueryPlan,
    options: &VueQueryOptions,
    root: &str,
    imports: &FrontImports,
    choices: ArtefactChoices,
) -> Vec<GeneratedFile> {
    let sources = library_sources(plan, options, root, imports, choices.with_composables);
    let items_of: &[&str] = if choices.with_items_of {
        &[ITEMS_OF]
    } else {
        &[]
    };

    front_module_files(
        &VUE_FRAMEWORK,
        &sources,
        runtime_indexed_module(&FRONT_RUNTIME_TYPE_NAMES, items_of),
        choices.style,
    )
}

fn library_sources(
    plan: &QueryPlan,
    options: &VueQueryOptions,
    root: &str,
    imports: &FrontImports,
    with_composables: bool,
) -> FrontModuleSources {
    let tanstack_options = TanstackQueriesOptions {
        errors: options.errors,
        invalidate: options.invalidate,
        stale_time: options.stale_time,
    };
    let pinia_colada_options = PiniaColadaQueriesOptions {
        errors: options.errors,
        invalidate: options.invalidate,
        stale_time: options.stale_time,
    };
    let (queries, composables) = match options.query {
        QueryLibrary::Fetch => (
            seampact_family_front_queries::fetch_queries_module_source(
                plan,
                seampact_family_front_queries::FetchQueriesOptions {
                    errors: options.errors,
                },
                &imports.queries,
            ),
            with_composables
                .then(|| fetch_composables_module_source(plan, options.errors, &imports.units)),
        ),
        QueryLibrary::PiniaColada => (
            pinia_colada_queries_module_source(plan, pinia_colada_options, root, &imports.queries),
            with_composables.then(|| {
                pinia_colada_composables_module_source(plan, options.invalidate, &imports.units)
            }),
        ),
        QueryLibrary::Tanstack => (
            tanstack_queries_module_source(plan, tanstack_options, root, &imports.queries),
            with_composables.then(|| tanstack_composables_module_source(plan, &imports.units)),
        ),
    };

    FrontModuleSources {
        queries,
        units: composables,
    }
}

fn refuse_unsupported_artefacts(
    options: &VueQueryOptions,
    artefacts: &ArtefactSet,
) -> Vec<Refusal> {
    if options.query != QueryLibrary::Fetch || !artefacts.is_on(ITEMS_OF_ARTEFACT) {
        return Vec::new();
    }

    vec![refuse_items_of_without_infinite(ITEMS_OF_FIX)]
}
