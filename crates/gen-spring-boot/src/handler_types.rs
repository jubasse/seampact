//! The endpoints interface of each resource, and the composed annotation of each operation.

use indexmap::IndexMap;
use seampact_code_model::{
    DeclarationKind, Expression, JAVA, Member, Method, Modifier, TypeUse, Visibility, doc_lines,
    java_classes, named_argument, parameter, short_name_of, static_member,
};
use seampact_ir::{Access, HttpMethod, Operation};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::java_declarations::{annotation, java_method, public_declaration, value_annotation};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::operation_types::OperationTypes;
use crate::spring_layout::SpringLayout;
use crate::spring_pattern::spring_pattern;
use crate::springdoc_forms::SpringdocForms;

const REQUEST_MAPPING: &str = "org.springframework.web.bind.annotation.RequestMapping";
const REQUEST_METHOD: &str = "org.springframework.web.bind.annotation.RequestMethod";
const TARGET: &str = "java.lang.annotation.Target";
const ELEMENT_TYPE: &str = "java.lang.annotation.ElementType";
const RETENTION: &str = "java.lang.annotation.Retention";
const RETENTION_POLICY: &str = "java.lang.annotation.RetentionPolicy";
const DOCUMENTED: &str = "java.lang.annotation.Documented";
const INPUT_PARAMETER: &str = "input";
const ENDPOINTS_DOC: &str = "The handlers a controller implements; each returns a declared success or error, or throws a declared error.";

/// The endpoints interface of each resource: one synchronous method per operation, taking its
/// input record, returning its result and declaring the exception of every code it lists.
///
/// `springdoc` adds the native documentation annotations when the entry asks for them. An
/// operation whose names the layout refused has no method.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn endpoints_types(
    layout: &SpringLayout<'_>,
    springdoc: Option<&dyn SpringdocForms>,
    operation_types: &OperationTypes<'_, '_>,
    refusals: &mut Refusals,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let mut interfaces: IndexMap<String, (JavaFileNames<'_, '_>, Vec<Method>)> = IndexMap::new();

    for kept_operation in &layout.kept().operations {
        let Some(operation) = layout.ir().operations.get(kept_operation.index) else {
            continue;
        };
        let Some(classes) = layout.operation(operation.id.as_str()) else {
            continue;
        };
        let (names, methods) = interfaces
            .entry(classes.endpoints.clone())
            .or_insert_with(|| (JavaFileNames::new(layout, &classes.endpoints), Vec::new()));
        let mut input = parameter(
            INPUT_PARAMETER,
            Some(TypeUse::named(&names.name(&classes.input))),
        );
        let mut method = java_method(
            &classes.method,
            Visibility::Public,
            vec![Modifier::Abstract],
            Some(TypeUse::named(&names.name(&classes.result))),
            None,
        );

        method.throws = thrown_errors(operation, layout, names);

        if let Some(springdoc) = springdoc {
            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone());

            method.attributes.push(springdoc.operation_annotation(
                operation,
                &at,
                operation_types,
                names,
                refusals,
            )?);
            input
                .attributes
                .push(springdoc.hidden_input_annotation(names));
        }

        method.parameters = vec![input];
        methods.push(method);
    }

    Ok(interfaces
        .into_iter()
        .map(|(class_name, (names, methods))| {
            let mut interface = public_declaration(
                DeclarationKind::Interface,
                short_name_of(&JAVA, &class_name),
            );

            interface.doc = doc_lines(ENDPOINTS_DOC);
            interface.members = methods.into_iter().map(Member::Method).collect();

            names.finish(interface)
        })
        .collect())
}

// The exception class of each distinct error code the operation lists.
fn thrown_errors(
    operation: &Operation,
    layout: &SpringLayout<'_>,
    names: &mut JavaFileNames<'_, '_>,
) -> Vec<TypeUse> {
    let mut thrown: Vec<TypeUse> = Vec::new();

    for error in &operation.errors {
        let Some(class) = layout.error_class(&error.code) else {
            continue;
        };
        let written = TypeUse::named(&names.name(class));

        if !thrown.contains(&written) {
            thrown.push(written);
        }
    }

    thrown
}

/// The composed annotation of an operation: `@RequestMapping` with the method and the full
/// contract path under `mount`, its variables positional, and the operation id and access kind as
/// attributes the boundary reads. It carries no `@ResponseStatus`, and no `@AliasFor` exposes
/// anything that changes the route.
///
/// `None` when the path is refused (with a refusal), the HTTP method or the access kind is one
/// this release does not know (refused where the operations are read), or the layout named no
/// class for the operation.
#[must_use]
pub fn composed_annotation(
    layout: &SpringLayout<'_>,
    operation: &Operation,
    mount: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<GeneratedType> {
    let classes = layout.operation(operation.id.as_str())?;
    let pattern = spring_pattern(
        &format!("{mount}{}", operation.path),
        &at.below(&["path"]),
        refusals,
    )?;
    let method = request_method(&operation.method)?;
    let access = access_kind(&operation.access)?;
    let mut names = JavaFileNames::new(layout, &classes.annotation);
    let mut declaration = public_declaration(
        DeclarationKind::AnnotationType,
        short_name_of(&JAVA, &classes.annotation),
    );
    let element_type = names.name(ELEMENT_TYPE);
    let retention_policy = names.name(RETENTION_POLICY);
    let request_method_class = names.name(REQUEST_METHOD);

    declaration.doc = doc_lines(&format!(
        "Maps a controller method to the contract operation '{}'.",
        operation.id
    ));
    declaration.attributes = vec![
        value_annotation(&names.name(TARGET), static_member(&element_type, "METHOD")),
        value_annotation(
            &names.name(RETENTION),
            static_member(&retention_policy, "RUNTIME"),
        ),
        annotation(&names.name(DOCUMENTED), Vec::new()),
        annotation(
            &names.name(REQUEST_MAPPING),
            vec![
                named_argument("method", static_member(&request_method_class, &method)),
                named_argument("path", Expression::StringLiteral(pattern)),
            ],
        ),
    ];
    declaration.members = vec![
        Member::Method(attribute_method("operationId", operation.id.as_str())),
        Member::Method(attribute_method("access", access)),
    ];

    Some(names.finish(declaration))
}

// An annotation attribute of type `String` with its default.
fn attribute_method(name: &str, default: &str) -> Method {
    let mut attribute = java_method(
        name,
        Visibility::Public,
        vec![Modifier::Abstract],
        Some(TypeUse::named(java_classes::STRING)),
        None,
    );

    attribute.default_value = Some(Expression::StringLiteral(default.to_owned()));

    attribute
}

fn request_method(method: &HttpMethod) -> Option<String> {
    match method {
        HttpMethod::Get
        | HttpMethod::Post
        | HttpMethod::Put
        | HttpMethod::Patch
        | HttpMethod::Delete => Some(method.as_str().to_ascii_uppercase()),
        HttpMethod::Unknown(_) => None,
    }
}

// The access kind the boundary reads: a signed route is an identity route.
fn access_kind(access: &Access) -> Option<&'static str> {
    match access {
        Access::Public(_) => Some("public"),
        Access::Identity(_) => Some("identity"),
        Access::Optional(_) => Some("optional"),
        Access::Unknown(_) => None,
    }
}
