//! The files of one api's Node server boundary: the route table, handler interfaces and hook types,
//! the target's framework module and the api index, over the shared runtime, which a target's
//! generated code imports from `@seampact/server-runtime`.

use seampact_diagnostics::InternalError;
use seampact_family_typescript::{IndexedModule, api_index_source};
use seampact_family_validators::ValidatorsOptions;
use seampact_ir::ContractIr;
use seampact_target::{
    ArtefactId, GenerateInput, GenerateWarning, Generated, GeneratedFile, ImportSpecifierStyle,
    Link, LinkLocation, NATIVE_DOCS_ARTEFACT, NativeDocsDocument, Refusal, Refused, TargetFailure,
    ValidatorsDescriptor, without_repeats,
};

use crate::handlers_source::handlers_source;
use crate::hook_types_source::hook_types_source;
use crate::native_docs_reader::read_native_docs_document;
use crate::native_docs_runtime_file::native_docs_runtime_file;
use crate::node_framework::{FrameworkModuleInput, NodeFramework, PlacementEntry};
use crate::options::NodeServerOptions;
use crate::refusal_code;
use crate::route_table::{RouteTableOptions, route_table_source};
use crate::server_runtime_check::{RuntimeGenerator, server_runtime_refusals};
use crate::server_types::HANDLERS_MODULE;

/// The artefact of the boundary: the route table, handler interfaces, hook types and the
/// framework module.
pub const BOUNDARY_ARTEFACT: ArtefactId = ArtefactId::new("boundary");

/// The artefact of the api `index` module, which re-exports the framework module, the handlers and
/// the hooks.
pub const INDEX_ARTEFACT: ArtefactId = ArtefactId::new("index");

/// The artefact of a target that generates its own validators when its entry gives no
/// `validators` link.
pub const OWN_VALIDATORS_ARTEFACT: ArtefactId = ArtefactId::new("validators");

const OWN_VALIDATORS_DIRECTORY: &str = "validators";
const MODULE_EXTENSION: &str = ".ts";
const ROUTES_MODULE: &str = "routes";
const HOOKS_MODULE: &str = "hooks";
const INDEX_MODULE: &str = "index";

/// The validators a target writes itself: files relative to the validators directory, and what
/// they provide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnValidators {
    /// The files.
    pub files: Vec<GeneratedFile>,
    /// What the files provide.
    pub descriptor: ValidatorsDescriptor,
}

/// The validators a target wrote itself, under the validators directory, and the link to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenOwnValidators {
    /// The files, each path under the validators directory.
    pub files: Vec<GeneratedFile>,
    /// The `validators` link the boundary reads them through.
    pub link: Link,
}

/// What writing the target's own validators comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnValidatorsOutcome {
    /// The refusals of the plan or the library, without repeats.
    Refused(Vec<Refusal>),
    /// The files and their link.
    Written(Box<WrittenOwnValidators>),
}

/// The path of the module `module`, relative to the output root.
#[must_use]
pub fn module_file(module: &str) -> String {
    format!("{module}{MODULE_EXTENSION}")
}

/// The warning for a target whose own validators are listed while a validators link is given.
#[must_use]
pub fn ignored_validators_artefact() -> GenerateWarning {
    GenerateWarning {
        code: "validators.artefact.ignored".to_owned(),
        message: format!(
            "The '{OWN_VALIDATORS_ARTEFACT}' artefact is listed and a validators link is given: the linked validators are used and none are written."
        ),
        fix: format!(
            "Drop '{OWN_VALIDATORS_ARTEFACT}' from the artefacts, or drop the validators link to write the target's own validators."
        ),
        operation: None,
        member: None,
    }
}

fn ignored_rules_option() -> GenerateWarning {
    GenerateWarning {
        code: "options.rules.ignored".to_owned(),
        message: "The option 'rules' is set and the target writes no validators of its own: the option shapes nothing.".to_owned(),
        fix: format!(
            "Drop 'rules' from the target's `options`, or drop the validators link and keep the '{OWN_VALIDATORS_ARTEFACT}' artefact."
        ),
        operation: None,
        member: None,
    }
}

fn validators_artefact_needed() -> Refusal {
    Refusal::new(
        refusal_code::ARTEFACT_VALIDATORS_NEEDED,
        "The boundary needs validators, and the entry gives no `validators` link and turns the `validators` artefact off.",
        "Link a validators provider in the target's `link` entry, or add `validators` to its `artefacts`.",
    )
}

/// The files of the boundary of `input`, over the target's own validators when it gives no link.
///
/// # Errors
///
/// The refusals of the entry or of any file, without repeats; [`TargetFailure::Internal`] for a
/// state the link check or the framework's own plan already refused.
pub fn node_server_boundary_files(
    input: &GenerateInput<'_, NodeServerOptions>,
    framework: &NodeFramework,
    generator: &RuntimeGenerator<'_>,
) -> Result<Generated, TargetFailure> {
    let boundary_on = input.artefacts.is_on(BOUNDARY_ARTEFACT);

    if boundary_on {
        let mut entry_refusals = framework
            .entry_refusals
            .map(|entry_refusals| {
                entry_refusals(&PlacementEntry {
                    ir: input.ir,
                    options: &input.options,
                    framework_routes: input.framework_routes,
                    mount: input.mount,
                })
            })
            .unwrap_or_default();

        entry_refusals.extend(server_runtime_refusals(
            input.installed_runtimes,
            generator,
        )?);

        if !entry_refusals.is_empty() {
            return Err(Refused(entry_refusals).into());
        }
    }

    let own_validators_on = input.artefacts.is_on(OWN_VALIDATORS_ARTEFACT);
    let given_link = input.links.validators.as_ref();

    if given_link.is_none() && boundary_on && !own_validators_on {
        return Err(Refused(vec![validators_artefact_needed()]).into());
    }

    let own = if given_link.is_none() && own_validators_on {
        let options = input
            .options
            .rules
            .map_or_else(ValidatorsOptions::default, |rules| ValidatorsOptions {
                rules,
            });

        match write_own_validators(input.ir, framework, options, input.import_specifiers)? {
            OwnValidatorsOutcome::Refused(refusals) => return Err(Refused(refusals).into()),
            OwnValidatorsOutcome::Written(written) => Some(written),
        }
    } else {
        None
    };
    let own_files = own.as_ref().map_or_else(Vec::new, |own| own.files.clone());
    let mut ignored_artefact_warnings = Vec::new();

    if given_link.is_some() && own_validators_on {
        ignored_artefact_warnings.push(ignored_validators_artefact());
    }

    if own.is_none() && input.options.rules.is_some() {
        ignored_artefact_warnings.push(ignored_rules_option());
    }

    if !boundary_on {
        return Ok(Generated {
            files: own_files,
            warnings: ignored_artefact_warnings,
        });
    }

    let validators = match (given_link, &own) {
        (Some(link), _) => link,
        (None, Some(own)) => &own.link,
        (None, None) => {
            return Err(InternalError::new(
                "A node server target without a validators link must write its own validators.",
            )
            .into());
        }
    };
    let boundary = boundary_files(input, framework, validators)?;
    let mut files = own_files;

    files.extend(boundary.files);

    let mut warnings = boundary.warnings;

    warnings.extend(ignored_artefact_warnings);

    Ok(Generated { files, warnings })
}

/// The validators `framework` writes in its own library, under the validators directory, with the
/// link the boundary reads them through.
///
/// # Errors
///
/// [`TargetFailure::Internal`] from the framework's own validators.
pub fn write_own_validators(
    ir: &ContractIr,
    framework: &NodeFramework,
    options: ValidatorsOptions,
    style: ImportSpecifierStyle,
) -> Result<OwnValidatorsOutcome, TargetFailure> {
    let mut refusals: Vec<Refusal> = Vec::new();
    let own = match framework.own_validators {
        Some(own_validators) => own_validators(ir, &mut refusals, options, style)?,
        None => None,
    };

    let Some(own) = own.filter(|_| refusals.is_empty()) else {
        return Ok(OwnValidatorsOutcome::Refused(without_repeats(refusals)));
    };

    Ok(OwnValidatorsOutcome::Written(Box::new(
        WrittenOwnValidators {
            files: own
                .files
                .into_iter()
                .map(|file| GeneratedFile {
                    path: format!("{OWN_VALIDATORS_DIRECTORY}/{}", file.path),
                    contents: file.contents,
                })
                .collect(),
            link: Link {
                descriptor: seampact_target::Descriptor::Validators(own.descriptor),
                location: LinkLocation::Relative {
                    path: OWN_VALIDATORS_DIRECTORY.to_owned(),
                },
            },
        },
    )))
}

fn boundary_files(
    input: &GenerateInput<'_, NodeServerOptions>,
    framework: &NodeFramework,
    validators: &Link,
) -> Result<Generated, TargetFailure> {
    let GenerateInput {
        ir,
        options,
        links,
        import_specifiers,
        ..
    } = input;
    let mut refusals: Vec<Refusal> = Vec::new();
    let mut warnings: Vec<GenerateWarning> = Vec::new();
    let types = links.types.as_ref().ok_or_else(|| {
        InternalError::new(
            "A node server target reads the types link, which the link check requires.",
        )
    })?;
    let routes = route_table_source(
        ir,
        validators,
        &module_file(ROUTES_MODULE),
        &RouteTableOptions {
            generator_version: framework.metadata.version.to_owned(),
            with_item_validators: options.body_validation,
            framework_routes: input.framework_routes.clone(),
            hook_check: input.hook_check,
            mount: input.mount.to_owned(),
            compression: options.compression,
            framework_etag: options.framework_etag,
            catch_all: options.catch_all,
            import_specifiers: *import_specifiers,
        },
        &mut refusals,
        &mut warnings,
    )?;
    let handlers = handlers_source(
        ir,
        types,
        &module_file(HANDLERS_MODULE),
        framework.handler_parameters,
        &mut refusals,
        *import_specifiers,
    )?;
    let hooks = hook_types_source(
        ir,
        types,
        &module_file(HOOKS_MODULE),
        &mut refusals,
        *import_specifiers,
    )?;
    let docs = if input.artefacts.is_on(NATIVE_DOCS_ARTEFACT) {
        native_docs_files(ir, input.native_docs_document, framework, &mut refusals)?
    } else {
        Vec::new()
    };
    let docs_module = if docs.is_empty() {
        None
    } else {
        framework.native_docs.map(|placement| placement.docs_module)
    };
    let framework_module = (framework.framework_source)(
        &FrameworkModuleInput {
            ir,
            options,
            import_specifiers: *import_specifiers,
            docs_module,
        },
        &mut refusals,
    )?;

    if !refusals.is_empty() {
        return Err(Refused(without_repeats(refusals)).into());
    }

    let mut files = vec![
        GeneratedFile {
            path: module_file(ROUTES_MODULE),
            contents: routes,
        },
        GeneratedFile {
            path: module_file(HANDLERS_MODULE),
            contents: handlers,
        },
        GeneratedFile {
            path: module_file(HOOKS_MODULE),
            contents: hooks,
        },
        GeneratedFile {
            path: module_file(framework.framework_module),
            contents: framework_module,
        },
    ];

    files.extend(docs);

    if input.artefacts.is_on(INDEX_ARTEFACT) {
        files.push(index_file(framework, docs_module, *import_specifiers));
    }

    Ok(Generated { files, warnings })
}

fn index_file(
    framework: &NodeFramework,
    docs_module: Option<&str>,
    style: ImportSpecifierStyle,
) -> GeneratedFile {
    let mut indexed = vec![whole_module(framework.framework_module)];

    if let Some(docs_module) = docs_module {
        indexed.push(whole_module(docs_module));
    }

    indexed.push(whole_module(HANDLERS_MODULE));
    indexed.push(whole_module(HOOKS_MODULE));

    GeneratedFile {
        path: module_file(INDEX_MODULE),
        contents: api_index_source(&indexed, style),
    }
}

fn whole_module(module: &str) -> IndexedModule {
    IndexedModule::Whole {
        module: module.to_owned(),
        namespace: None,
    }
}

/// The docs module of the framework and the guards it imports, or nothing with the refusals
/// pushed when the document cannot be followed.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a framework that declares the `nativeDocs` artefact and gives
/// no docs placement, or whose docs source fails.
pub fn native_docs_files(
    ir: &ContractIr,
    native_docs_document: Option<&NativeDocsDocument>,
    framework: &NodeFramework,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<GeneratedFile>, TargetFailure> {
    let Some(placement) = framework.native_docs else {
        return Err(InternalError::new(
            "A target that declares the nativeDocs artefact must give a nativeDocs placement.",
        )
        .into());
    };

    let Some(contract) = read_native_docs_document(native_docs_document, ir, refusals) else {
        return Ok(Vec::new());
    };

    let source = (placement.docs_source)(ir, &contract, refusals)?;

    Ok(vec![
        native_docs_runtime_file(),
        GeneratedFile {
            path: module_file(placement.docs_module),
            contents: source,
        },
    ])
}
