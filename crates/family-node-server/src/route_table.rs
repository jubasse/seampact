//! The route table module of one api: every operation as the node-server runtime reads it
//! (`ContractApi`), with the validators link's input validator per operation. A form the runtime
//! does not serve is refused by name.

use std::collections::HashMap;

use seampact_family_typescript::{ImportClause, import_statement};
use seampact_ir::{ContractIr, UrlForm};
use seampact_plan::headers::identity_response_header_refusals;
use seampact_plan::mounted_base_paths;
use seampact_plan::routes::{compare_route_specificity, encoded_segment_refusals};
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode};
use seampact_target::{
    ExportRef, FrameworkRouteCheck, GenerateWarning, HookBootCheck, ImportSpecifierStyle,
    IrLocation, Link, LinkStyle, NotGeneratedForm, Refusal, TargetFailure, import_specifier,
    refuse_not_generated_yet, refuse_unknown_value_at, validators_descriptor_of,
};

use crate::access_entries::ValidatorLink;
use crate::error_entries::error_format;
use crate::framework_routes_value::framework_routes_value;
use crate::handler_forms::handler_forms;
use crate::input_rules_type::input_rules_type_source;
use crate::module_imports::ModuleImports;
use crate::operation_forms::access_extension_refusals;
use crate::output_shapes::output_shapes;
use crate::route_entry::route_entry;
use crate::route_table_source::{SourceExpression, SourceValue, source_of};
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;

const CLASS_VALIDATOR_OPTIONS_MODULE: &str = "validation-options";
const CLASS_VALIDATOR_CALLS: &str =
    "{ plainToInstance, validate, getMetadataStorage, options: STRICT_VALIDATION_OPTIONS }";
const COMPRESSION_OFF: &str = "off";

/// What the route table module takes beyond the api and its validators link.
#[derive(Debug, Clone)]
pub struct RouteTableOptions {
    /// The full version of the target package that generates the table.
    pub generator_version: String,
    /// Adds each JSON response's item validator, for the target option `bodyValidation`.
    pub with_item_validators: bool,
    /// The entry's framework-route check, read by the boot check of the app's routes outside the
    /// contract.
    pub framework_routes: FrameworkRouteCheck,
    /// The entry's hook boot check level, read by the boot check of the hooks.
    pub hook_check: HookBootCheck,
    /// The entry's `mount`, written before every route path and base path; empty for none.
    pub mount: String,
    /// The entry's `compression` option, read by the outgoing reply.
    pub compression: CompressionOption,
    /// The entry's `frameworkEtag` option, read by the outgoing reply.
    pub framework_etag: FrameworkEtagMode,
    /// The entry's `catchAll` option: false leaves a request the contract does not serve to the app.
    pub catch_all: bool,
    /// How the module's relative imports name their modules.
    pub import_specifiers: ImportSpecifierStyle,
}

/// The route table module source, or the refusals of every form it cannot serve; `warnings` gets
/// each form the boundary leaves to the handler.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive, a
/// deprecation date that passed the calendar check but has no year, month and day, or a
/// `validators` link that holds another kind of descriptor.
pub fn route_table_source(
    ir: &ContractIr,
    validators: &Link,
    from_file: &str,
    options: &RouteTableOptions,
    refusals: &mut Vec<Refusal>,
    warnings: &mut Vec<GenerateWarning>,
) -> Result<String, TargetFailure> {
    let descriptor = validators_descriptor_of(validators)?;
    let mut link = ValidatorLink {
        validators: descriptor,
        imports: ModuleImports::new(validators, from_file, options.import_specifiers),
    };
    let format = error_format(ir, refusals);

    refusals.extend(encoded_segment_refusals(ir));
    refusals.extend(access_extension_refusals(ir));

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());

        warnings.extend(handler_forms(ir, operation, &location));
        refusals.extend(identity_response_header_refusals(ir, operation));
    }

    let mut by_specificity: Vec<(usize, &seampact_ir::Operation)> =
        ir.operations.iter().enumerate().collect();

    by_specificity
        .sort_by(|(_, left), (_, right)| compare_route_specificity(&left.path, &right.path));

    let mut routes = Vec::new();

    for (index, operation) in by_specificity {
        let location = IrLocation::operation_location(index, operation.id.clone());

        routes.push(route_entry(
            ir, operation, &location, &mut link, options, refusals,
        )?);
    }

    let shapes = output_shapes(ir, refusals);

    refuse_urls_not_relative(ir, refusals);

    let base_paths = mounted_base_paths(ir, &options.mount);
    let framework_routes = framework_routes_value(&options.framework_routes, &base_paths);
    let is_class_validator = descriptor.style == LinkStyle::ClassValidator;
    let mut table = vec![
        ("id", SourceValue::text(ir.api.id.as_str())),
        (
            "generatorVersion",
            SourceValue::text(&options.generator_version),
        ),
        (
            "basePaths",
            SourceValue::List(base_paths.iter().map(SourceValue::text).collect()),
        ),
        ("format", format),
        ("routes", SourceValue::List(routes)),
        ("shapes", shapes),
        ("frameworkRoutes", framework_routes),
        ("hookCheck", SourceValue::text(options.hook_check.as_str())),
        ("compression", compression_value(options.compression)),
        (
            "frameworkEtag",
            SourceValue::text(options.framework_etag.as_str()),
        ),
        ("catchAll", SourceValue::Boolean(options.catch_all)),
    ];

    if is_class_validator {
        table.push((
            "classValidator",
            SourceValue::Expression(SourceExpression::new(CLASS_VALIDATOR_CALLS)),
        ));
    }

    let input_validators = input_validator_texts(ir, &mut link);
    let input_rules = input_rules_type_source(
        ir,
        SERVER_RUNTIME_PACKAGE,
        descriptor.style,
        from_file,
        options.import_specifiers,
        |operation| input_validators.get(operation.id.as_str()).cloned(),
    )?;
    let mut lines = vec![format!(
        "import type {{ ContractApi }} from \"{SERVER_RUNTIME_PACKAGE}\";"
    )];

    lines.extend(input_rules.imports);

    if is_class_validator {
        lines.extend(class_validator_imports(
            validators,
            from_file,
            options.import_specifiers,
        ));
    }

    lines.extend(link.imports.lines());
    lines.push(String::new());
    lines.push("/** Every operation of the api as the boundary checks it. */".to_owned());
    lines.push(format!(
        "export const CONTRACT_API: ContractApi = {};",
        source_of(&SourceValue::object(table))
    ));
    lines.push(String::new());
    lines.extend(input_rules.declaration);
    lines.push(String::new());

    Ok(lines.join("\n"))
}

// The expression of each operation's input validator, by operation id; the routes already gave
// each its alias, so no import is added.
fn input_validator_texts(ir: &ContractIr, link: &mut ValidatorLink<'_>) -> HashMap<String, String> {
    let mut texts = HashMap::new();

    for operation in &ir.operations {
        let Some(exports) = link.validators.operations.get(operation.id.as_str()) else {
            continue;
        };
        let expression = link
            .imports
            .expression(&exports.input.module, &exports.input.export);

        texts.insert(operation.id.as_str().to_owned(), expression.text);
    }

    texts
}

fn refuse_urls_not_relative(ir: &ContractIr, refusals: &mut Vec<Refusal>) {
    let location = IrLocation::root().below(&["api", "wire", "urls"]);

    match &ir.api.wire.urls {
        UrlForm::Relative => {}
        UrlForm::Absolute => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::WireUrlsAbsolute,
            "Absolute URLs",
            &location,
        )),
        unknown @ UrlForm::Unknown(_) => {
            refusals.push(refuse_unknown_value_at(&location, unknown.as_str()));
        }
    }
}

fn compression_value(compression: CompressionOption) -> SourceValue {
    match compression {
        CompressionOption::Off => SourceValue::text(COMPRESSION_OFF),
        CompressionOption::Threshold { threshold_bytes } => SourceValue::object([(
            "thresholdBytes",
            SourceValue::Expression(SourceExpression::new(threshold_bytes.to_string())),
        )]),
    }
}

/// The imports the class-validator calls of the table need: the app's own `class-transformer` and
/// `class-validator` (ADR 0028), and the strict options of the class-validator target's copied
/// runtime module.
fn class_validator_imports(
    validators: &Link,
    from_file: &str,
    style: ImportSpecifierStyle,
) -> Vec<String> {
    let options_module = import_specifier(
        validators,
        &ExportRef {
            module: CLASS_VALIDATOR_OPTIONS_MODULE.to_owned(),
            export: String::new(),
        },
        from_file,
        style,
    );

    vec![
        "import { plainToInstance } from \"class-transformer\";".to_owned(),
        "import { getMetadataStorage, validate } from \"class-validator\";".to_owned(),
        import_statement(
            ImportClause::Named("STRICT_VALIDATION_OPTIONS"),
            &options_module,
        ),
    ]
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod values_tests;
