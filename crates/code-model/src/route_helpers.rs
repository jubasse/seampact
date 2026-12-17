//! The route helpers of one api on the PHP targets (`RouteHelpers.php`), beside the contract
//! class: `<Api>RouteNames`, one constant per operation holding the route name the target
//! registers, and `<Api>Urls`, one static method per operation building the contract's path
//! from one typed argument per path parameter, each value encoded as one segment by the
//! runtime's `WireValues::pathSegment`.

use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation, TypeUse as IrTypeUse};
use seampact_naming::{Language, Role};
use seampact_plan::server_forms::{KeptForms, Refusals, UrlPart, plan_url_parts, route_name};
use seampact_target::{IrLocation, TargetFailure};

use crate::api_declarations::declaration_parts::{
    class_declaration, doc_lines, method, parameter, public_constant,
};
use crate::api_declarations::file_names::FileNames;
use crate::api_layout::ApiLayout;
use crate::class_file::{PhpClassFile, namespace_of};
use crate::identifier_names::member_identifier_of;
use crate::language_rules::LanguageRules;
use crate::tree::{
    Argument, Constant, Declaration, Expression, Member, Method, Modifier, Parameter, Statement,
    TypeUse, Visibility,
};
use crate::type_mapping::{TypeMapping, map_type_use};

const STRING_TYPE: &str = "string";
const PATH_SEGMENT_METHOD: &str = "pathSegment";
const RESERVED_ESCAPE: &str = "_";
const ROUTE_NAMES_SUFFIX: &str = "RouteNames";
const URLS_SUFFIX: &str = "Urls";

/// The classes the route helpers write, claimed in the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteHelperClasses {
    /// The class of the route names.
    pub route_names: String,
    /// The class of the URL builders.
    pub urls: String,
}

/// What the route helpers are built from.
#[derive(Debug, Clone, Copy)]
pub struct RouteHelpersInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The forms the entry keeps.
    pub kept: &'run KeptForms,
    /// The names of the api's classes.
    pub layout: &'run ApiLayout,
    /// The language's type mapping.
    pub types: &'run TypeMapping,
    /// The entry's `mount`, written before every contract path; empty for none.
    pub mount: &'run str,
    /// The runtime class `WireValues`, fully qualified.
    pub wire_values_class: &'run str,
}

/// Claims the two classes of the route helpers in the namespace of `contract_class`.
pub fn claim_route_helper_classes(
    layout: &mut ApiLayout,
    contract_class: &str,
    refusals: &mut Refusals,
) -> RouteHelperClasses {
    let namespace = namespace_of(layout.rules(), contract_class).to_owned();
    let separator = layout.rules().file.namespace_separator;
    let api_type_name = layout.api_type_name().to_owned();
    let at = IrLocation::root().below(&["api", "name"]);
    let route_names = layout.claim(
        &format!("{namespace}{separator}{api_type_name}{ROUTE_NAMES_SUFFIX}"),
        "the api's route names",
        &at,
        refusals,
    );
    let urls = layout.claim(
        &format!("{namespace}{separator}{api_type_name}{URLS_SUFFIX}"),
        "the api's URL builders",
        &at,
        refusals,
    );

    RouteHelperClasses { route_names, urls }
}

/// The route names class and the URL builders class, each with the file that claimed its names;
/// a path no URL can be built for is refused in `refusals`, and its method left out.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a path parameter of a type no segment is written from, which
/// the target refuses before the route helpers run, and for a name the IR should not hold.
pub fn route_helper_declarations(
    classes: &RouteHelperClasses,
    input: &RouteHelpersInput<'_>,
    refusals: &mut Refusals,
) -> Result<Vec<(PhpClassFile, Declaration)>, TargetFailure> {
    let api_id = input.ir.api.id.as_str();
    let route_names_file = PhpClassFile::new(input.layout.rules(), &classes.route_names);
    let mut route_names = class_declaration(
        route_names_file.short_name(),
        vec![format!(
            "The route name of each operation of api '{api_id}', as the target registers it."
        )],
        vec![Modifier::Final],
    );
    let mut urls_file = PhpClassFile::new(input.layout.rules(), &classes.urls);
    let mut urls = class_declaration(
        urls_file.short_name(),
        urls_doc(api_id),
        vec![Modifier::Final],
    );

    for kept in &input.kept.operations {
        let (Some(names), Some(operation)) = (
            input.layout.operation(kept.operation_id.as_str()),
            input.ir.operations.get(kept.index),
        ) else {
            continue;
        };
        let at = IrLocation::operation_location(kept.index, operation.id.clone());

        route_names.members.push(Member::Constant(route_constant(
            api_id,
            operation,
            input.mount,
        )?));

        if let Some(url_method) = url_method(
            &mut urls_file,
            &names.method,
            operation,
            input,
            &at,
            refusals,
        )? {
            urls.members.push(Member::Method(url_method));
        }
    }

    Ok(vec![(route_names_file, route_names), (urls_file, urls)])
}

fn urls_doc(api_id: &str) -> Vec<String> {
    let mut doc = vec![format!(
        "The path of each operation of api '{api_id}', as the contract defines it."
    )];

    doc.extend(doc_lines(
        "\nEach path value is encoded as one segment. The path is the contract's, which the boot check keeps equal to the\nrouted path, and stays a path when the api writes absolute URLs: the router builds a full URL from the route name.",
    ));

    doc
}

fn route_constant(
    api_id: &str,
    operation: &Operation,
    mount: &str,
) -> Result<Constant, TargetFailure> {
    let method = operation.method.as_str().to_uppercase();

    Ok(public_constant(
        &constant_name(operation)?,
        vec![format!(
            "The route of operation '{}', `{method} {mount}{}`.",
            operation.id, operation.path
        )],
        Expression::StringLiteral(route_name(api_id, operation.id.as_str())),
    ))
}

// `GET_TASK` for operation `getTask`: its name's segments, upper-cased and joined by `_`, with
// the trailing `_` an enum member gets when the result is a word PHP refuses as a class constant.
fn constant_name(operation: &Operation) -> Result<String, TargetFailure> {
    let constant = operation.name.segments.join("_").to_uppercase();
    let is_reserved = seampact_naming::is_reserved(&constant, Language::Php, Role::EnumMember)
        .map_err(|error| InternalError::new(error.to_string()))?;

    if is_reserved {
        return Ok(format!("{constant}{RESERVED_ESCAPE}"));
    }

    Ok(constant)
}

// The static method building the operation's path, or `None` when the path is refused.
fn url_method(
    file: &mut PhpClassFile,
    method_name: &str,
    operation: &Operation,
    input: &RouteHelpersInput<'_>,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<Method>, TargetFailure> {
    let doc = vec![format!(
        "The path of operation '{}', `{}{}`.",
        operation.id, input.mount, operation.path
    )];
    // Under the Pint style an import nothing uses is a violation: claim the class where a path
    // segment needs it.
    let mut wire_values =
        (!input.layout.rules().follows_pint()).then(|| file.name(input.wire_values_class));
    let variables = path_variables(input.layout.rules(), operation)?;
    let variable_of = |wire_name: &str| {
        variables
            .iter()
            .rev()
            .find(|(name, _)| name == wire_name)
            .and_then(|(_, variable)| variable.clone())
    };
    let Some(parts) = plan_url_parts(operation, input.mount, at, refusals, variable_of) else {
        return Ok(None);
    };

    let mut parameters = Vec::new();
    let mut written = Vec::new();

    for part in parts {
        match part {
            UrlPart::Literal(literal) => written.push(Expression::ExportedString(literal)),
            UrlPart::PathParam {
                wire_name,
                position,
                variable,
            } => {
                let param = operation.params.path.get(position).ok_or_else(|| {
                    InternalError::new(format!(
                        "the path parameter {position} of operation '{}' is missing",
                        operation.id
                    ))
                })?;

                parameters.push(path_parameter(file, &variable, &param.r#type, input)?);

                let wire_values = wire_values
                    .get_or_insert_with(|| file.name(input.wire_values_class))
                    .clone();

                written.push(path_segment_call(&wire_values, &wire_name, &variable));
            }
        }
    }

    let value = match written.len() {
        0 => Expression::ExportedString(String::new()),
        1 => written.remove(0),
        _ => Expression::Concat(written),
    };
    let mut url_method = method(
        method_name,
        Visibility::Public,
        doc,
        parameters,
        Some(TypeUse::named(STRING_TYPE)),
        Some(vec![Statement::Return(Some(value))]),
    );

    url_method.modifiers = vec![Modifier::Static];

    Ok(Some(url_method))
}

// Each path parameter's wire name with its argument name, `None` when the name yields none.
fn path_variables(
    rules: &LanguageRules,
    operation: &Operation,
) -> Result<Vec<(String, Option<String>)>, TargetFailure> {
    operation
        .params
        .path
        .iter()
        .map(|param| {
            Ok((
                param.name.clone(),
                member_identifier_of(rules, &param.name, None)?,
            ))
        })
        .collect()
}

fn path_parameter(
    file: &mut PhpClassFile,
    variable: &str,
    ir_type: &IrTypeUse,
    input: &RouteHelpersInput<'_>,
) -> Result<Parameter, TargetFailure> {
    if matches!(
        ir_type,
        IrTypeUse::Array(_) | IrTypeUse::Ref(_) | IrTypeUse::Opaque(_)
    ) {
        return Err(InternalError::new(format!(
            "the path parameter '{variable}' is a list, an object or an opaque value, which the target refuses before the route helpers run"
        ))
        .into());
    }

    let mut names = FileNames::new(input.layout, file);
    let type_use = map_type_use(ir_type, input.types, &mut names)?;

    Ok(parameter(variable, Some(type_use)))
}

fn path_segment_call(wire_values: &str, wire_name: &str, variable: &str) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::StaticMember {
            class: wire_values.to_owned(),
            name: PATH_SEGMENT_METHOD.to_owned(),
        }),
        arguments: vec![
            Argument::positional(Expression::ExportedString(wire_name.to_owned())),
            Argument::positional(Expression::Variable(variable.to_owned())),
        ],
    }
}
