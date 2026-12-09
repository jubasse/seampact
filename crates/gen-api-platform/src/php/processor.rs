//! The processor of one operation (`ProcessorFile.php`): API Platform runs it after the boundary
//! admitted the request, and it hands the typed input the boundary stored to the developer's
//! handler, which the endpoints interface names.

use seampact_code_model::{
    Argument, Expression, InterpolatedPart, Modifier, PHP, Parameter, PhpClassFile, Statement,
    TypeUse, Visibility, call_on, class_declaration, class_members, doc_lines, exported, instance,
    member_of, method, parameter, variable,
};
use seampact_diagnostics::InternalError;
use seampact_gen_symfony::{
    ClassRole, FlavourInput, GeneratedClass, PlacedOperation, exclude_attribute,
    protected_returning, string_type,
};
use seampact_target::TargetFailure;

use crate::php::{ApiPlatformPlacement, runtime_class};

const BYPASSED_EXCEPTION: &str = "ContractBypassedException";
const INPUT_ATTRIBUTE: &str = "INPUT_ATTRIBUTE";
const HANDLER_PARAMETER: &str = "handler";
const INPUT_PARAMETER: &str = "input";
const OBJECT_TYPE: &str = "object";

/// The processor class of each kept operation and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks or an operation with no
/// names.
pub(crate) fn processor_declarations(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
) -> Result<Vec<GeneratedClass>, TargetFailure> {
    input
        .operations
        .iter()
        .map(|placed| processor_declaration(input, placed))
        .collect()
}

fn processor_declaration(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
    placed: &PlacedOperation<'_>,
) -> Result<GeneratedClass, TargetFailure> {
    let operation_id = placed.operation.id.as_str();
    let names = input.names;
    let operation_names = names.layout.operation(operation_id).ok_or_else(|| {
        InternalError::new(format!(
            "The operation '{operation_id}' has no PHP names; it is not a kept operation."
        ))
    })?;
    let mut file = PhpClassFile::new(&PHP, input.claimed.processor_class(operation_id)?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "Runs the handler of operation '{operation_id}' for API Platform, on the input the boundary checked."
        )),
        vec![Modifier::Final],
    );

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.extends = vec![TypeUse::named(
        &file.type_name(&runtime_class("OperationProcessor")?),
    )];

    let endpoints = file.type_name(&operation_names.endpoints);
    let resolver = file.name(names.class_of(ClassRole::InputResolver)?);
    let input_class = file.name(&operation_names.input);
    let bypassed = file.name(&names.runtime(BYPASSED_EXCEPTION)?);
    let mut handler = parameter(HANDLER_PARAMETER, Some(TypeUse::named(&endpoints)));

    handler.visibility = Some(Visibility::Private);
    handler.modifiers = vec![Modifier::Readonly];

    declaration.members = class_members(
        Vec::new(),
        vec![
            constructor(handler),
            protected_returning("operationId", string_type(), exported(operation_id)),
            protected_returning("apiId", string_type(), exported(input.ir.api.id.as_str())),
            protected_returning(
                "inputAttribute",
                string_type(),
                Expression::StaticMember {
                    class: resolver,
                    name: INPUT_ATTRIBUTE.to_owned(),
                },
            ),
            handle_method(
                operation_id,
                &operation_names.method,
                &input_class,
                &bypassed,
            ),
        ],
    );

    Ok((file, declaration))
}

fn constructor(handler: Parameter) -> seampact_code_model::Method {
    method(
        "__construct",
        Visibility::Public,
        Vec::new(),
        vec![handler],
        None,
        Some(Vec::new()),
    )
}

fn handle_method(
    operation_id: &str,
    handler_method: &str,
    input_class: &str,
    bypassed: &str,
) -> seampact_code_model::Method {
    let input = variable(INPUT_PARAMETER);

    method(
        "handle",
        Visibility::Protected,
        Vec::new(),
        vec![parameter(
            INPUT_PARAMETER,
            Some(TypeUse::named(OBJECT_TYPE)),
        )],
        Some(TypeUse::named(OBJECT_TYPE)),
        Some(vec![
            Statement::If {
                condition: Expression::Not(Box::new(Expression::InstanceOf {
                    value: Box::new(input.clone()),
                    class: input_class.to_owned(),
                })),
                then: vec![Statement::Throw(instance(
                    bypassed,
                    vec![Argument::positional(Expression::Interpolated(vec![
                        InterpolatedPart::Text(format!(
                            "The processor of operation '{operation_id}' got no checked input of that operation."
                        )),
                    ]))],
                ))],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            Statement::Return(Some(call_on(
                member_of(Expression::This, HANDLER_PARAMETER),
                handler_method,
                vec![input],
            ))),
        ]),
    )
}
