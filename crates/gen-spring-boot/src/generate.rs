//! The spring-boot target's files for one api (`SpringBootTarget.generate`): its types, the
//! endpoints interfaces, the composed annotations, the results, the exceptions, the per-api hook
//! interfaces, the boundary's registration and contract table and, under `frameworkDocs: off`, the
//! properties file that turns springdoc's document off, sorted by path.

use seampact_code_model::{JAVA, print_source_file};
use seampact_ir::Schema;
use seampact_json::JsonValue;
use seampact_plan::server_forms::{
    KeptForms, KeptFormsRequest, Refusals, handler_form_warnings, plan_kept_forms_with_principals,
    refuse_restricted_sort_keys,
};
use seampact_target::{
    BOOT_CHECK_ARTEFACT, FrameworkRouteAllowance, FrameworkRouteCheck, FrameworkRouteScope,
    GENERATOR_VERSION, GenerateInput, Generated, GeneratedFile, HookBootCheck, IrLocation,
    NATIVE_DOCS_ARTEFACT, Refusal, Refused, TargetFailure,
};

use crate::access_params::AccessParams;
use crate::artefact_switches::refuse_waiting_switches;
use crate::authenticate_requests::authenticate_request_types;
use crate::binding_type::binding_type;
use crate::boundary_bean::boundary_bean_name;
use crate::configuration_type::configuration_type;
use crate::contract_exceptions::{contract_exception, contract_exception_base};
use crate::contract_table::{ContractTableSettings, contract_table_type};
use crate::framework_docs_file::framework_docs_file;
use crate::handler_types::{composed_annotation, endpoints_types};
use crate::hook_types::{api_hook_types, authenticate_hook_types};
use crate::input_rules_types::{InputRulesMode, input_rules_types};
use crate::java_file_names::GeneratedType;
use crate::operation_types::OperationTypes;
use crate::response_headers_json::response_headers_json;
use crate::schema_types::{enum_type, object_record, redaction_type};
use crate::security_types::security_types;
use crate::spring_boot_options::SpringBootOptions;
use crate::spring_kept_forms::spring_kept_forms;
use crate::spring_layout::SpringLayout;
use crate::spring_paging::SpringPaging;
use crate::springdoc::Springdoc;
use crate::springdoc_forms::SpringdocForms;
use crate::target::{PRINCIPALS, RELEASES, SPRING_BOOT_ID};

const JAVA_EXTENSION: &str = ".java";
const PACKAGE_SEPARATOR: char = '.';
const PATH_SEPARATOR: char = '/';
const HOOKS_OFF: &str = "off";
const STRICT_SCOPE: &str = "strict";
const FRAMEWORK_ROUTES_KEY: &str = "frameworkRoutes";
const HOOKS_KEY: &str = "hooks";

/// Writes the files of the entry: one file per public type under its package directory, sorted by
/// path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name the
/// generator cannot write.
pub(crate) fn generate_spring_boot(
    input: &GenerateInput<'_, SpringBootOptions>,
) -> Result<Generated, TargetFailure> {
    let ir = input.ir;
    let options = &input.options;
    let mut found: Vec<Refusal> = Vec::new();
    let mut switch_refusals = Refusals::new(SPRING_BOOT_ID);

    refuse_waiting_switches(input.artefacts, input.hook_check, &mut switch_refusals);
    found.extend(switch_refusals.into_refusals());

    let planned = plan_kept_forms_with_principals(
        ir,
        &KeptFormsRequest {
            target: SPRING_BOOT_ID,
            releases: RELEASES,
        },
        PRINCIPALS,
    )?;

    found.extend(planned.refusals);

    let kept = spring_kept_forms(ir, planned.plan);
    let mut layout_refusals = Refusals::new(SPRING_BOOT_ID);
    let mut layout = SpringLayout::new(ir, &kept, &options.package_name, &mut layout_refusals)?;

    if options.input_rules == InputRulesMode::On {
        layout.claim_input_rules(&mut layout_refusals)?;
    }

    found.extend(layout_refusals.into_refusals());

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    let mut refusals = Refusals::new(SPRING_BOOT_ID);
    let springdoc_forms = Springdoc;
    let springdoc: Option<&dyn SpringdocForms> = if input.artefacts.is_on(NATIVE_DOCS_ARTEFACT) {
        Some(&springdoc_forms)
    } else {
        None
    };
    let mut types = api_types(&layout, input.mount, springdoc, &mut refusals)?;

    types.extend(boundary_types(&layout, input)?);

    if !refusals.is_empty() {
        return Err(Refused(refusals.into_refusals()).into());
    }

    let rules = JAVA.with_indent_width(options.indent_spaces);
    let mut files: Vec<GeneratedFile> = types
        .iter()
        .map(|generated| GeneratedFile {
            path: path_of(&generated.class_name),
            contents: print_source_file(&generated.source_file, &rules),
        })
        .chain(framework_docs_file(
            ir.api.id.as_str(),
            input.framework_docs,
        ))
        .collect();

    files.sort_by(|first, second| first.path.cmp(&second.path));

    Ok(Generated {
        files,
        warnings: handler_form_warnings(ir),
    })
}

// `com.acme.Tasks` is `com/acme/Tasks.java`.
fn path_of(class_name: &str) -> String {
    format!(
        "{}{JAVA_EXTENSION}",
        class_name.replace(PACKAGE_SEPARATOR, &PATH_SEPARATOR.to_string())
    )
}

// The api's types: the redaction constant, the enums, the schema records, the exceptions, the
// authenticate requests, and each operation's input, result and annotation, then the endpoints.
fn api_types(
    layout: &SpringLayout<'_>,
    mount: &str,
    springdoc: Option<&dyn SpringdocForms>,
    refusals: &mut Refusals,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let ir = layout.ir();
    let kept = layout.kept();
    let paging = SpringPaging::new(ir);
    let operation_types = OperationTypes::new(layout, &paging);
    let mut types = vec![redaction_type(layout)];

    types.extend(enum_types(layout, refusals)?);
    types.extend(schema_records(layout, kept, refusals)?);

    if !kept.errors.is_empty() {
        types.push(contract_exception_base(&kept.errors, layout));
    }

    types.extend(
        kept.errors
            .iter()
            .filter_map(|code| contract_exception(code, layout)),
    );

    for (identity_id, _) in layout.identities() {
        types.extend(authenticate_request_types(layout, identity_id, refusals)?);
    }

    for kept_operation in &kept.operations {
        let Some(operation) = ir.operations.get(kept_operation.index) else {
            continue;
        };
        let at = IrLocation::operation_location(kept_operation.index, operation.id.clone());

        refuse_restricted_sort_keys(operation, &at, refusals);
        paging.check_spring_sort_keys(operation, &at, refusals)?;
        types.extend(operation_types.input_types(operation, &at, refusals)?);
        types.extend(operation_types.result_types(operation)?);
        types.extend(composed_annotation(layout, operation, mount, &at, refusals));
    }

    types.extend(endpoints_types(
        layout,
        springdoc,
        &operation_types,
        refusals,
    )?);

    Ok(types)
}

fn enum_types(
    layout: &SpringLayout<'_>,
    refusals: &mut Refusals,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let mut types = Vec::new();

    for enum_id in &layout.kept().enums {
        let (Some(class_name), Some(enumeration)) = (
            layout.enum_class(enum_id),
            layout.ir().enums.get(enum_id.as_str()),
        ) else {
            continue;
        };

        types.push(enum_type(class_name, enumeration, layout, refusals)?);
    }

    Ok(types)
}

fn schema_records(
    layout: &SpringLayout<'_>,
    kept: &KeptForms,
    refusals: &mut Refusals,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let mut types = Vec::new();

    for schema_id in &kept.objects {
        let (Some(class_name), Some(Schema::Object(object))) = (
            layout.schema_class(schema_id),
            layout.ir().schemas.get(schema_id.as_str()),
        ) else {
            continue;
        };

        types.push(object_record(class_name, object, layout, refusals)?);
    }

    Ok(types)
}

// The Spring placement of the api's boundary: its hook interfaces, contract table, binding,
// registration and Spring Security beans.
fn boundary_types(
    layout: &SpringLayout<'_>,
    input: &GenerateInput<'_, SpringBootOptions>,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let options = &input.options;
    let mut types = authenticate_hook_types(layout);

    types.extend(api_hook_types(layout));
    types.extend(input_rules_types(layout));
    types.push(contract_table_type(
        layout,
        &table_settings(input, layout.kept()),
    )?);
    types.push(binding_type(
        layout,
        &AccessParams::of(layout.ir(), layout.kept()),
        GENERATOR_VERSION,
    )?);
    types.push(configuration_type(layout, options.spring_security)?);
    types.extend(security_types(
        layout,
        options.spring_security,
        &boundary_bean_name(layout)?,
    )?);

    Ok(types)
}

// What the entry sets that the boundary reads from the contract table.
fn table_settings(
    input: &GenerateInput<'_, SpringBootOptions>,
    kept: &KeptForms,
) -> ContractTableSettings {
    let options = &input.options;

    ContractTableSettings {
        responses: options.responses.as_str().to_owned(),
        body_validation: options.body_validation,
        framework_etag: options.framework_etag.as_str().to_owned(),
        catch_all: options.catch_all,
        framework_docs: Some(input.framework_docs.as_str().to_owned()),
        framework_routes: framework_routes_json(input.framework_routes),
        mount: input.mount.to_owned(),
        boot_check: Some(boot_check_json(input)),
        response_headers: response_headers_json(kept),
    }
}

// The allowed framework routes, each as the object the boundary reads.
fn framework_routes_json(check: &FrameworkRouteCheck) -> Vec<JsonValue> {
    let FrameworkRouteCheck::On { allowed, .. } = check else {
        return Vec::new();
    };

    allowed.iter().map(route_json).collect()
}

fn route_json(route: &FrameworkRouteAllowance) -> JsonValue {
    let mut members = vec![
        ("path", JsonValue::text(&route.path)),
        ("reason", JsonValue::text(&route.reason)),
    ];

    if let Some(method) = &route.method {
        members.push(("method", JsonValue::text(&method.to_uppercase())));
    }

    JsonValue::object(members)
}

// The `bootCheck` artefact as the entry wrote it: `false`, or the checks it tunes.
fn boot_check_json(input: &GenerateInput<'_, SpringBootOptions>) -> JsonValue {
    if !input.artefacts.is_on(BOOT_CHECK_ARTEFACT) {
        return JsonValue::Bool(false);
    }

    let mut members: Vec<(&str, JsonValue)> = Vec::new();

    if input.hook_check == HookBootCheck::Off {
        members.push((HOOKS_KEY, JsonValue::text(HOOKS_OFF)));
    }

    match input.framework_routes {
        FrameworkRouteCheck::Off => {
            members.push((FRAMEWORK_ROUTES_KEY, JsonValue::Bool(false)));
        }
        FrameworkRouteCheck::On {
            scope: FrameworkRouteScope::Strict,
            ..
        } => members.push((FRAMEWORK_ROUTES_KEY, JsonValue::text(STRICT_SCOPE))),
        FrameworkRouteCheck::On { .. } => {}
    }

    JsonValue::object(members)
}
