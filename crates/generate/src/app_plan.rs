//! The plan of one app: its entries resolved, ordered and checked against each other, its apis
//! compiled and filtered, its documents planned; nothing is generated yet.

use camino::Utf8PathBuf;
use seampact_cli_config::{
    CliIo, CliProblem, ConfiguredTargetEntry, EntryTarget, LoadedAppConfig, Problems,
    TargetEntrySettings, check_app_compatibility, default_document_directory, entry_where,
    located_problem, open_api_api_names, print_warnings, read_runtime_version, select_artefacts,
};
use seampact_ir::ContractIr;
use seampact_target::{
    CompatibilityKey, CompatibilityMatrix, InstalledRuntimes, Registry, TargetMetadata,
    resolve_link_needs,
};

use crate::api_refs::{
    add_qualify_fix, entry_api_refs, resolve_entry_apis, sources_holding_refs,
    unknown_source_problems,
};
use crate::compile_sources::{CompiledApi, compile_sources};
use crate::entry_links::{
    order_entries, pairing_problems, unconsumed_kind_problems, unknown_link_entry_problems,
    unprovided_kind_problems,
};
use crate::filter_operations::{OperationSelection, filter_operations};
use crate::framework_docs::framework_docs_problems;
use crate::framework_route_check::unread_framework_route_key_problems;
use crate::planned_document::{PlannedDocument, plan_documents};
use crate::planned_entry::{PlannedApi, PlannedEntry};
use crate::psr4_namespaces::Psr4Namespaces;
use crate::stop::Stop;
use crate::{GenerateError, PlanInputs};

/// What one app generates, planned and checked in memory.
#[derive(Debug, Clone)]
pub struct AppPlan<'run> {
    /// The app's config.
    pub config: &'run LoadedAppConfig,
    /// The entries, each after the providers it links.
    pub entries: Vec<PlannedEntry>,
    /// The documents the app writes.
    pub documents: Vec<PlannedDocument>,
    /// Where documents go that `openapi` gives no file.
    pub default_document_directory: Utf8PathBuf,
    /// Every api the app read.
    pub compiled: Vec<CompiledApi>,
}

/// Plans one app: its targets, links, artefacts, compatibility, apis, operations and documents,
/// in this order, stopping at the first group of problems.
///
/// # Errors
///
/// [`Stop::Refused`] with the first group of problems, [`Stop::Failed`] when a source cannot be
/// read, a step is not ported yet, or for a bug.
pub fn plan_app<'run>(
    config: &'run LoadedAppConfig,
    io: &mut dyn CliIo,
    inputs: PlanInputs<'_>,
    registry: &Registry,
    matrix: &CompatibilityMatrix,
) -> Result<AppPlan<'run>, Stop> {
    let settings: Vec<&TargetEntrySettings> =
        config.entries.iter().map(|each| &each.settings).collect();

    Problems::refuse_any(unknown_link_entry_problems(&settings))?;

    let link_order: Vec<&str> = order_entries(&settings)?
        .into_iter()
        .map(|entry| entry.id.as_str())
        .collect();
    let targets = resolve_targets(&config.entries, registry)?;
    let (mut planned, mut config_problems) = select_entry_artefacts(&targets, matrix)?;
    let compatibility =
        check_app_compatibility(&targets, config.checks.matrix.unwrap_or_default(), matrix)?;

    print_warnings(io, &compatibility.warnings);
    config_problems.extend(compatibility.problems);

    let psr4 = php_namespaces(config, &planned, io, &mut config_problems)?;

    Problems::refuse_any(config_problems)?;
    Problems::refuse_any(unknown_source_problems(config))?;

    let mut refs = entry_api_refs(config);

    refs.extend(open_api_api_names(config));

    let source_names = sources_holding_refs(config, &refs);
    let compiled = compile_sources(config, &source_names, inputs.local_bundles, io)?;

    if compiled.failed {
        return Err(Problems::new(add_qualify_fix(compiled.problems, &refs)).into());
    }

    plan_each_entry(&mut planned, &compiled.apis, psr4.as_ref())?;

    let mut link_problems = unprovided_kind_problems(&planned);

    link_problems.extend(unconsumed_kind_problems(&planned));
    link_problems.extend(pairing_problems(&planned));
    Problems::refuse_any(link_problems)?;

    let documents = plan_documents(config, &planned, &compiled.apis)?;

    planned.sort_by_key(|entry| link_order.iter().position(|id| *id == entry.settings.id));

    Ok(AppPlan {
        config,
        entries: planned,
        documents,
        default_document_directory: default_document_directory(config),
        compiled: compiled.apis,
    })
}

/// Each entry with the artefacts its switches select, its needs read and its runtime packages
/// looked up, in config order, and the problems of the entries whose switches the target refuses.
fn select_entry_artefacts(
    targets: &[EntryTarget<'_>],
    matrix: &CompatibilityMatrix,
) -> Result<(Vec<PlannedEntry>, Vec<CliProblem>), Stop> {
    let mut planned = Vec::with_capacity(targets.len());
    let mut problems = Vec::new();

    for each in targets {
        match select_artefacts(&each.entry.settings, each.target) {
            Ok(artefacts) => {
                let metadata = each.target.metadata();
                let needs = resolve_link_needs(&metadata.consumes, metadata.compatibility, matrix)
                    .map_err(GenerateError::from)?;
                let installed_runtimes = installed_runtimes_of(each.entry, metadata)?;

                planned.push(PlannedEntry::resolved(
                    each.entry,
                    each.target,
                    artefacts,
                    needs,
                    installed_runtimes,
                ));
            }
            Err(refused) => problems.extend(refused),
        }
    }

    Ok((planned, problems))
}

/// The version of each runtime package of the target installed from the entry's output
/// directory upward, as its `package.json` writes it; `None` for a package that is not installed.
fn installed_runtimes_of(
    entry: &ConfiguredTargetEntry,
    metadata: &TargetMetadata,
) -> Result<InstalledRuntimes, GenerateError> {
    let mut runtimes = InstalledRuntimes::default();

    for package in metadata.runtime_packages {
        let version = read_runtime_version(&entry.root, package)?;

        runtimes.insert((*package).to_owned(), version);
    }

    Ok(runtimes)
}

fn resolve_targets<'config>(
    entries: &'config [ConfiguredTargetEntry],
    registry: &Registry,
) -> Result<Vec<EntryTarget<'config>>, Problems> {
    let mut targets = Vec::with_capacity(entries.len());
    let mut problems = Vec::new();

    for entry in entries {
        let settings = &entry.settings;

        match registry.lookup(&settings.use_name) {
            Ok(target) => targets.push(EntryTarget { entry, target }),
            Err(problem) => problems.push(located_problem(
                problem.code.as_str(),
                problem.message,
                &problem.fix,
                entry_where(&settings.id, None),
            )),
        }
    }

    Problems::refuse_any(problems)?;

    Ok(targets)
}

/// The PSR-4 entries of the app's `composer.json` when an entry is a PHP target, with the problem
/// of an `outDir` they do not hold added to `problems`.
fn php_namespaces(
    config: &LoadedAppConfig,
    planned: &[PlannedEntry],
    io: &dyn CliIo,
    problems: &mut Vec<CliProblem>,
) -> Result<Option<Psr4Namespaces>, GenerateError> {
    if !planned.iter().any(is_php_entry) {
        return Ok(None);
    }

    let psr4 = Psr4Namespaces::read(io)?;

    problems.extend(psr4.out_dir_problem(&config.out_dir, config.file.as_str()));

    Ok(Some(psr4))
}

fn is_php_entry(entry: &PlannedEntry) -> bool {
    matches!(
        entry.target.metadata().compatibility,
        Some(CompatibilityKey::Php(_))
    )
}

fn plan_each_entry(
    planned: &mut [PlannedEntry],
    compiled: &[CompiledApi],
    psr4: Option<&Psr4Namespaces>,
) -> Result<(), Problems> {
    let mut problems = Vec::new();

    for entry in planned {
        problems.extend(unread_framework_route_key_problems(
            &entry.settings,
            entry.target,
        ));
        problems.extend(framework_docs_problems(&entry.settings, entry.target));

        match plan_entry_apis(entry, compiled, psr4) {
            Ok(apis) => entry.apis = apis,
            Err(refused) => problems.extend(refused),
        }
    }

    Problems::refuse_any(problems)
}

fn plan_entry_apis(
    entry: &PlannedEntry,
    compiled: &[CompiledApi],
    psr4: Option<&Psr4Namespaces>,
) -> Result<Vec<PlannedApi>, Problems> {
    let settings = &entry.settings;
    let resolved = resolve_entry_apis(settings, compiled)?;
    let selection = OperationSelection {
        document: settings.document.as_deref(),
        operations: settings.operations.as_ref(),
    };
    let mut apis = Vec::new();
    let mut problems = Vec::new();

    for each in resolved {
        match filter_operations(&each.ir, &selection) {
            Err(refused) => {
                let location = entry_where(&settings.id, Some(&each.api));

                problems.extend(refused.into_iter().map(|problem| CliProblem {
                    location: Some(location.clone()),
                    ..problem
                }));
            }
            Ok(ir) => match planned_api_of(entry, each, ir, psr4) {
                Ok(planned) => apis.push(planned),
                Err(refused) => problems.push(*refused),
            },
        }
    }

    Problems::refuse_any(problems)?;

    Ok(apis)
}

/// The api of `entry` that `resolved` names, writing `ir`; its namespace is read from `psr4` for
/// a PHP entry.
fn planned_api_of(
    entry: &PlannedEntry,
    resolved: &CompiledApi,
    ir: ContractIr,
    psr4: Option<&Psr4Namespaces>,
) -> Result<PlannedApi, Box<CliProblem>> {
    let settings = &entry.settings;
    let root = if settings.apis.is_none() {
        entry.root.clone()
    } else {
        entry.root.join(&resolved.api)
    };
    let psr4_namespace = psr4
        .filter(|_| is_php_entry(entry))
        .map(|namespaces| {
            namespaces.namespace_of(&root, &entry_where(&settings.id, Some(&resolved.api)))
        })
        .transpose()?;

    Ok(PlannedApi {
        api: resolved.api.clone(),
        source: resolved.source.clone(),
        ir,
        root,
        psr4_namespace,
        located: resolved
            .lint_input
            .as_ref()
            .map(|input| input.located.clone()),
    })
}
