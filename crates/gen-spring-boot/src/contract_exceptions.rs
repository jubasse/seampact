//! The api's checked exception base and one final exception per error code the kept operations
//! list: a handler may throw one instead of returning its typed error result.

use seampact_code_model::{
    Constant, DeclarationKind, Expression, Field, JAVA, JavaTypeMapper, Member, Method, Modifier,
    RecordComponent, Statement, TypeNames, TypeUse, Visibility, call_on, doc_lines, function_call,
    java_classes, parameter, redacted_to_string, short_name_of, this_member,
};
use seampact_ir::ErrorCode;

use crate::java_declarations::{java_method, override_annotation, public_declaration};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::spring_layout::SpringLayout;

const SERIAL_VERSION: &str = "serialVersionUID";
const SERIAL_VERSION_VALUE: &str = "1L";
const CODE_MEMBER: &str = "code";
const STATUS_MEMBER: &str = "status";
const PARAMS_MEMBER: &str = "params";
const SUPER_CALL: &str = "super";
const EXCEPTION_CLASS: &str = "java.lang.Exception";
const INT_TYPE: &str = "int";
const LONG_TYPE: &str = "long";

/// The abstract sealed base every contract exception extends, permitting the exception of each
/// of `codes` that has a class.
#[must_use]
pub fn contract_exception_base(codes: &[ErrorCode], layout: &SpringLayout<'_>) -> GeneratedType {
    let class_name = &layout.api_classes().contract_exception;
    let mut names = JavaFileNames::new(layout, class_name);
    let simple_name = short_name_of(&JAVA, class_name);
    let mut base = public_declaration(DeclarationKind::Class, simple_name);
    let mut constructor = java_method(
        simple_name,
        Visibility::Protected,
        Vec::new(),
        None,
        Some(vec![Statement::Expression(function_call(
            SUPER_CALL,
            vec![Expression::Name(CODE_MEMBER.to_owned())],
        ))]),
    );

    constructor.parameters = vec![parameter(
        CODE_MEMBER,
        Some(TypeUse::named(java_classes::STRING)),
    )];
    base.doc = doc_lines(
        "A contract error a handler throws; the boundary renders it in the api's format.",
    );
    base.modifiers = vec![Modifier::Abstract, Modifier::Sealed];
    base.extends = vec![TypeUse::named(&names.name(EXCEPTION_CLASS))];
    base.permits = codes
        .iter()
        .filter_map(|code| layout.error_class(code))
        .map(|class| TypeUse::named(&names.name(class)))
        .collect();
    base.members = vec![
        Member::Constant(serial_version_constant()),
        Member::Method(constructor),
        Member::Method(abstract_accessor(
            CODE_MEMBER,
            TypeUse::named(java_classes::STRING),
            "The error code.",
        )),
        Member::Method(abstract_accessor(
            STATUS_MEMBER,
            TypeUse::named(INT_TYPE),
            "The HTTP status the code answers.",
        )),
    ];

    names.finish(base)
}

/// The final exception of the error `code`; `None` when the layout named no class for it or the
/// contract does not declare it.
#[must_use]
pub fn contract_exception(code: &ErrorCode, layout: &SpringLayout<'_>) -> Option<GeneratedType> {
    let class_name = layout.error_class(code)?;
    let declaration = layout.ir().errors.get(code.as_str())?;
    let mut names = JavaFileNames::new(layout, class_name);
    let simple_name = short_name_of(&JAVA, class_name);
    let params_class = declaration
        .params
        .as_ref()
        .and_then(|schema| names.schema_type(schema));
    // No component of an exception is redacted: the constant is named in the text, never written.
    let redaction = short_name_of(&JAVA, &layout.api_classes().redaction);
    let base = names.name(&layout.api_classes().contract_exception);
    let code_text = Expression::StringLiteral(code.as_str().to_owned());
    let mut exception = public_declaration(DeclarationKind::Class, simple_name);
    let mut components = vec![RecordComponent::new(
        CODE_MEMBER,
        TypeUse::named(java_classes::STRING),
    )];
    let mut constructor = java_method(simple_name, Visibility::Public, Vec::new(), None, None);
    let mut constructor_body = vec![Statement::Expression(function_call(
        SUPER_CALL,
        vec![code_text.clone()],
    ))];

    exception.modifiers = vec![Modifier::Final];
    exception.extends = vec![TypeUse::named(&base)];
    exception.members = vec![
        Member::Constant(serial_version_constant()),
        Member::Method(constant_accessor(
            CODE_MEMBER,
            TypeUse::named(java_classes::STRING),
            code_text,
        )),
        Member::Method(constant_accessor(
            STATUS_MEMBER,
            TypeUse::named(INT_TYPE),
            Expression::Integer(declaration.http.status),
        )),
    ];

    if let Some(params) = &params_class {
        components.push(RecordComponent::new(PARAMS_MEMBER, TypeUse::named(params)));
    }

    exception.members.push(Member::Method(redacted_to_string(
        simple_name,
        &components,
        redaction,
    )));

    if let Some(params) = params_class {
        let params_type = TypeUse::named(&params);
        let objects = names.name(java_classes::OBJECTS);
        let validated = JavaTypeMapper::new(&mut names).schema_reference(&params);

        // Exceptions are serializable and the params record is not: the field is transient.
        exception
            .members
            .push(Member::Field(params_field(params_type.clone())));
        exception.members.push(Member::Method(java_method(
            PARAMS_MEMBER,
            Visibility::Public,
            Vec::new(),
            Some(params_type),
            Some(vec![Statement::Return(Some(Expression::Name(
                PARAMS_MEMBER.to_owned(),
            )))]),
        )));
        constructor.parameters = vec![parameter(PARAMS_MEMBER, Some(validated))];
        constructor_body.push(Statement::Assign {
            target: this_member(PARAMS_MEMBER),
            value: call_on(
                Expression::Name(objects),
                "requireNonNull",
                vec![
                    Expression::Name(PARAMS_MEMBER.to_owned()),
                    Expression::StringLiteral(PARAMS_MEMBER.to_owned()),
                ],
            ),
        });
    }

    constructor.body = Some(constructor_body);
    exception.members.push(Member::Method(constructor));

    Some(names.finish(exception))
}

fn serial_version_constant() -> Constant {
    Constant {
        name: SERIAL_VERSION.to_owned(),
        doc: Vec::new(),
        visibility: Some(Visibility::Private),
        type_use: Some(TypeUse::named(LONG_TYPE)),
        value: Expression::Number(SERIAL_VERSION_VALUE.to_owned()),
    }
}

fn abstract_accessor(name: &str, returns: TypeUse, doc: &str) -> Method {
    let mut accessor = java_method(
        name,
        Visibility::Public,
        vec![Modifier::Abstract],
        Some(returns),
        None,
    );

    accessor.doc = doc_lines(doc);

    accessor
}

// An accessor of the exception that answers one fixed value.
fn constant_accessor(name: &str, returns: TypeUse, value: Expression) -> Method {
    let mut accessor = java_method(
        name,
        Visibility::Public,
        Vec::new(),
        Some(returns),
        Some(vec![Statement::Return(Some(value))]),
    );

    accessor.attributes = vec![override_annotation()];

    accessor
}

fn params_field(params_type: TypeUse) -> Field {
    Field {
        name: PARAMS_MEMBER.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(Visibility::Private),
        modifiers: vec![Modifier::Final, Modifier::Transient],
        type_use: Some(params_type),
        default: None,
    }
}
