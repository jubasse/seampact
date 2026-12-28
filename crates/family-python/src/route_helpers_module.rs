//! The route helpers of one api, the same on every Python target: `<Api>RouteNames`, one constant
//! per operation holding the route name the placement registers, and `<Api>Urls`, one static
//! method per operation building the contract's path from one typed argument per path
//! parameter, in path order, each value encoded as one segment by the runtime. The artefact
//! switch `routeHelpers: false` leaves both out.

use seampact_code_model::{
    Argument, Attribute, CallSplit, Expression, Import, Item, Member, Method, Modifier, PYTHON,
    Parameter, SourceFile, Statement, TypeUse, identifier_of, python_import_groups,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, KnownTypeUseRef, Operation, ScalarType, TypeUse as IrTypeUse};
use seampact_naming::Role;
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::class_parts::{class_declaration, constant, parameter};
use crate::module_imports::{TYPING_ALIAS, module_import};
use crate::routes::RouteEntry;

/// The docstring of the route names class on a target that registers the names as they are.
pub const NAMES_REGISTERED: &str = "The route name of each operation, as the target registers it.";

/// The docstring of the route names class on a target that registers the names under a
/// namespace, as Ninja's `urls_namespace`.
pub const NAMES_REGISTERED_UNDER_NAMESPACE: &str = "The route name of each operation, under the NinjaAPI's urls_namespace: reverse \"<namespace>:<name>\".";

const WIRE_VALUES_MODULE: &str = "seampact.codegen.runtime.wire_values";
const WIRE_VALUES_ALIAS: &str = "_wire_values";
const FINAL_TYPE: &str = "Final";
const STATIC_DECORATOR: &str = "staticmethod";
const CONTRACT_PATH_FUNCTION: &str = "contract_path";
const PATH_PARAM_FORM: &str = "path.param.type";

/// The module, alias and annotation of a format a path parameter takes beside its scalar type.
const FORMAT_ANNOTATIONS: [(&str, &str, &str, &str); 2] = [
    ("uuid", "uuid", "_uuid", "_uuid.UUID"),
    ("date-time", "datetime", "_datetime", "_datetime.datetime"),
];

/// The route helpers module of `ir`; `names_registered` is the docstring of the route names
/// class, so a target that registers the names under a namespace says so.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold, a route for an operation the
/// IR lacks or a placeholder with no path parameter.
pub fn route_helpers_module(
    ir: &ContractIr,
    routes: &[RouteEntry],
    names_registered: &str,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let api_class = identifier_of(&PYTHON, &ir.api.name.segments, Role::Schema, None)?;
    let mut imports = vec![module_import("typing", TYPING_ALIAS)];
    let mut constants: Vec<Member> = Vec::new();
    let mut url_methods: Vec<Member> = Vec::new();
    let mut ordered: Vec<(usize, &RouteEntry)> = routes
        .iter()
        .map(|entry| operation_index(ir, entry).map(|index| (index, entry)))
        .collect::<Result<_, _>>()?;

    ordered.sort_by_key(|(index, _)| *index);

    for (index, entry) in ordered {
        let operation = operation_at(ir, index)?;
        let at = IrLocation::operation_location(index, operation.id.clone());
        let constant_name =
            identifier_of(&PYTHON, &operation.name.segments, Role::EnumMember, None)?;

        constants.push(constant(
            &constant_name,
            Some(TypeUse::named(&format!("{TYPING_ALIAS}.{FINAL_TYPE}"))),
            Expression::StringLiteral(entry.name.clone()),
        ));
        url_methods.push(Member::Method(url_method(
            &mut imports,
            entry,
            operation,
            &at,
            refusals,
        )?));
    }

    let names = class_declaration(
        &format!("{api_class}RouteNames"),
        names_registered.to_owned(),
        Vec::new(),
        Vec::new(),
        constants,
    );
    let urls = class_declaration(
        &format!("{api_class}Urls"),
        "The path of each operation, each value encoded as one segment.".to_owned(),
        Vec::new(),
        Vec::new(),
        url_methods,
    );

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!(
            "The route names and contract paths of api '{}'.",
            ir.api.id
        )],
        import_groups: python_import_groups(&imports),
        items: vec![Item::Declaration(names), Item::Declaration(urls)],
    })
}

fn operation_index(ir: &ContractIr, entry: &RouteEntry) -> Result<usize, TargetFailure> {
    ir.operations
        .iter()
        .position(|operation| operation.id == entry.operation_id)
        .ok_or_else(|| {
            InternalError::new(format!(
                "the route of operation '{}' has no operation in the IR",
                entry.operation_id
            ))
            .into()
        })
}

fn operation_at(ir: &ContractIr, index: usize) -> Result<&Operation, TargetFailure> {
    ir.operations.get(index).ok_or_else(|| {
        InternalError::new(format!("the IR has no operation at index {index}")).into()
    })
}

// One static method: the contract path of `operation` from one typed argument per placeholder.
fn url_method(
    imports: &mut Vec<Import>,
    entry: &RouteEntry,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Method, TargetFailure> {
    let method_name = identifier_of(&PYTHON, &operation.name.segments, Role::Operation, None)?;
    let placeholders = entry.placeholders();
    let mut parameters: Vec<Parameter> = Vec::new();
    let mut values: Vec<(Expression, Expression)> = Vec::new();

    for segment in &placeholders {
        let attribute = segment.attribute.clone().unwrap_or_default();
        let param = operation
            .params
            .path
            .iter()
            .find(|param| param.name == segment.text)
            .ok_or_else(|| {
                InternalError::new(format!(
                    "operation '{}' has no path parameter '{}'",
                    operation.id, segment.text
                ))
            })?;
        let annotation = annotation_of(
            imports,
            &param.r#type,
            &at.below(&["params", "path"]),
            refusals,
        );

        parameters.push(parameter(&attribute, Some(TypeUse::named(&annotation))));
        values.push((
            Expression::StringLiteral(segment.text.clone()),
            Expression::Name(attribute),
        ));
    }

    let path = Expression::StringLiteral(entry.contract_path.clone());
    let returned = if parameters.is_empty() {
        path
    } else {
        import_once(imports, WIRE_VALUES_MODULE, WIRE_VALUES_ALIAS);

        Expression::SplitCall {
            callee: Box::new(Expression::Name(format!(
                "{WIRE_VALUES_ALIAS}.{CONTRACT_PATH_FUNCTION}"
            ))),
            arguments: vec![
                Argument::positional(path),
                Argument::positional(Expression::Map(values)),
            ],
            split: CallSplit::Explode,
        }
    };

    Ok(Method {
        doc: vec![format!(
            "The path of operation '{}', `{}`.",
            operation.id, entry.contract_path
        )],
        attributes: vec![Attribute {
            name: STATIC_DECORATOR.to_owned(),
            arguments: Vec::new(),
        }],
        modifiers: vec![Modifier::Static],
        parameters,
        returns: Some(TypeUse::named("str")),
        body: Some(vec![Statement::Return(Some(returned))]),
        ..Method::new(method_name)
    })
}

// The annotation of a path parameter; a kind the helpers do not write is refused and read `str`.
fn annotation_of(
    imports: &mut Vec<Import>,
    type_use: &IrTypeUse,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> String {
    match KnownTypeUseRef::try_from(type_use) {
        // An enum member is a `StrEnum` member, so a `str` takes it.
        Ok(KnownTypeUseRef::Enum(_)) => "str".to_owned(),
        Ok(KnownTypeUseRef::Scalar(scalar)) if !matches!(scalar.r#type, ScalarType::Unknown(_)) => {
            scalar_annotation(imports, scalar.format.as_deref(), &scalar.r#type)
        }
        _ => {
            refusals.waiting(
                PATH_PARAM_FORM,
                &format!("A path parameter of kind '{}'", type_use.tag()),
                at,
                Delivery::Consumer,
            );

            "str".to_owned()
        }
    }
}

// Imports `module` as `alias`, unless the helpers already do.
fn import_once(imports: &mut Vec<Import>, module: &str, alias: &str) {
    let import = module_import(module, alias);

    if !imports.contains(&import) {
        imports.push(import);
    }
}

fn scalar_annotation(
    imports: &mut Vec<Import>,
    format: Option<&str>,
    scalar_type: &ScalarType,
) -> String {
    let formatted = FORMAT_ANNOTATIONS
        .iter()
        .find(|(written, ..)| Some(*written) == format);

    if let Some((_, module, alias, annotation)) = formatted {
        import_once(imports, module, alias);

        return (*annotation).to_owned();
    }

    match scalar_type {
        ScalarType::Integer => "int",
        ScalarType::Number => "float",
        ScalarType::Boolean => "bool",
        ScalarType::String | ScalarType::Unknown(_) => "str",
    }
    .to_owned()
}
