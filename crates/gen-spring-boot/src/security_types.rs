//! The api's Spring Security beans, in classes of their own so an app without Spring Security never
//! compiles against them.

use seampact_code_model::{
    Argument, Closure, ClosureBody, DeclarationKind, Expression, Field, JAVA, Member, Method,
    Modifier, Parameter, Statement, TypeUse, Visibility, call_on, doc_lines, function_call,
    identifier_of, instance, is_signed, java_classes, parameter, short_name_of, static_call,
    static_member, this_member,
};
use seampact_ir::{Access, Operation, RefusedCredential};
use seampact_naming::Role;
use seampact_target::TargetFailure;

use crate::java_declarations::{
    annotation, java_method, member_annotation, public_declaration, value_annotation,
};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::spring_layout::{SpringLayout, runtime_class};

/// The runtime class answering Spring Security's refusals, named only by the Spring Security beans.
pub const SECURITY_REFUSALS: &str = "SecurityRefusals";

const CONFIGURATION: &str = "org.springframework.context.annotation.Configuration";
const BEAN: &str = "org.springframework.context.annotation.Bean";
const ORDER: &str = "org.springframework.core.annotation.Order";
const ORDERED: &str = "org.springframework.core.Ordered";
const QUALIFIER: &str = "org.springframework.beans.factory.annotation.Qualifier";
const REQUEST_MATCHER: &str = "org.springframework.security.web.util.matcher.RequestMatcher";
const CUSTOMIZER: &str = "org.springframework.security.config.Customizer";
const HTTP_SECURITY: &str =
    "org.springframework.security.config.annotation.web.builders.HttpSecurity";
const BOUNDARY_CLASS: &str = "SeampactBoundary";
const BOUNDARY_PARAMETER: &str = "boundary";
const OPERATIONS_METHOD: &str = "operations";
const OPERATION_IDS_PARAMETER: &str = "operationIds";

/// How much of Spring Security the target generates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpringSecurityMode {
    /// No Spring Security class.
    Off,
    /// The matchers and the refusals beans.
    On,
    /// The matchers, the refusals and the customizer that permits the routes the boundary guards.
    OnWithMatchers,
}

/// The access kinds a matcher groups, in the order the matchers class declares them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatcherKind {
    Public,
    Optional,
    AnonymousOnRefusal,
    Identity,
    Signed,
}

impl MatcherKind {
    const ALL: [Self; 5] = [
        Self::Public,
        Self::Optional,
        Self::AnonymousOnRefusal,
        Self::Identity,
        Self::Signed,
    ];

    const fn member(self) -> &'static str {
        match self {
            Self::Public => "publicRoutes",
            Self::Optional => "optionalRoutes",
            Self::AnonymousOnRefusal => "anonymousOnRefusalRoutes",
            Self::Identity => "identityRoutes",
            Self::Signed => "signedRoutes",
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Public => "the public operations",
            Self::Optional => "the optional-auth operations",
            Self::AnonymousOnRefusal => {
                "the optional-auth operations whose refused credentials call anonymously"
            }
            Self::Identity => "the operations that need a credential identity",
            Self::Signed => "the operations a signed identity calls",
        }
    }
}

/// The class of the request matchers of the api.
#[must_use]
pub fn security_matchers_class(layout: &SpringLayout<'_>) -> String {
    format!(
        "{}.{}SecurityMatchers",
        layout.packages().spring,
        layout.api_type_name()
    )
}

/// The Spring Security configuration class of the api, imported by its boundary configuration.
#[must_use]
pub fn security_configuration_class(layout: &SpringLayout<'_>) -> String {
    format!(
        "{}.{}SecurityConfiguration",
        layout.packages().spring,
        layout.api_type_name()
    )
}

/// The api's Spring Security beans: the request matchers per access kind, the refusals in the
/// api's format, and with `OnWithMatchers` the customizer that permits the public, optional-auth
/// and signed routes. `boundary_bean_name` is the name the api's boundary bean is registered by.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn security_types(
    layout: &SpringLayout<'_>,
    mode: SpringSecurityMode,
    boundary_bean_name: &str,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    if mode == SpringSecurityMode::Off {
        return Ok(Vec::new());
    }

    Ok(vec![
        matchers_type(layout),
        security_configuration_type(layout, mode, boundary_bean_name)?,
    ])
}

// Each kind matches by the operation the boundary filter matched, its most specific route, so a
// template of one kind never covers a literal sibling of another.
fn matchers_type(layout: &SpringLayout<'_>) -> GeneratedType {
    let class_name = security_matchers_class(layout);
    let mut names = JavaFileNames::new(layout, &class_name);
    let simple_name = short_name_of(&JAVA, &class_name);
    let boundary = TypeUse::named(&names.name(&runtime_class(BOUNDARY_CLASS)));
    let matcher = TypeUse::named(&names.name(REQUEST_MATCHER));
    let set = names.name(java_classes::SET);
    let mut matchers = public_declaration(DeclarationKind::Class, simple_name);
    let mut constructor = java_method(simple_name, Visibility::Public, Vec::new(), None, None);
    let mut constructor_body = Vec::new();

    matchers.doc = doc_lines(&format!(
        "The routes of the api '{}' by access kind, for the app's own Spring Security rules: each matches the operation the\nboundary filter matched, so it needs that filter before Spring Security's chain, as the boot check makes sure.",
        layout.ir().api.id
    ));
    matchers.modifiers = vec![Modifier::Final];

    for kind in MatcherKind::ALL {
        let ids = operation_ids_of(layout, kind);

        matchers.members.push(Member::Field(Field {
            name: kind.member().to_owned(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: Some(Visibility::Private),
            modifiers: vec![Modifier::Final],
            type_use: Some(matcher.clone()),
            default: None,
        }));
        constructor_body.push(Statement::Assign {
            target: this_member(kind.member()),
            value: function_call(
                OPERATIONS_METHOD,
                vec![
                    Expression::Name(BOUNDARY_PARAMETER.to_owned()),
                    static_call(&set, "of", ids),
                ],
            ),
        });

        let mut accessor = java_method(
            kind.member(),
            Visibility::Public,
            Vec::new(),
            Some(matcher.clone()),
            Some(vec![Statement::Return(Some(Expression::Name(
                kind.member().to_owned(),
            )))]),
        );

        accessor.doc = doc_lines(&format!("Matches {}.", kind.description()));
        matchers.members.push(Member::Method(accessor));
    }

    constructor.parameters = vec![parameter(BOUNDARY_PARAMETER, Some(boundary.clone()))];
    constructor.body = Some(constructor_body);
    matchers.members.push(Member::Method(constructor));
    matchers
        .members
        .push(Member::Method(operations_method(&boundary, &matcher, &set)));

    names.finish(matchers)
}

// The ids of the kept operations whose access is of `kind`, in operation order.
fn operation_ids_of(layout: &SpringLayout<'_>, kind: MatcherKind) -> Vec<Expression> {
    layout
        .kept()
        .operations
        .iter()
        .filter_map(|kept| layout.ir().operations.get(kept.index))
        .filter(|operation| matcher_kinds_of(layout, operation).contains(&kind))
        .map(|operation| Expression::StringLiteral(operation.id.as_str().to_owned()))
        .collect()
}

fn matcher_kinds_of(layout: &SpringLayout<'_>, operation: &Operation) -> Vec<MatcherKind> {
    match &operation.access {
        Access::Public(_) => vec![MatcherKind::Public],
        Access::Optional(access) => {
            if access.on_refused == RefusedCredential::Anonymous {
                vec![MatcherKind::Optional, MatcherKind::AnonymousOnRefusal]
            } else {
                vec![MatcherKind::Optional]
            }
        }
        Access::Identity(access) => {
            if is_signed(layout.ir(), &access.identity) {
                vec![MatcherKind::Signed]
            } else {
                vec![MatcherKind::Identity]
            }
        }
        // An unknown access kind is refused when the operations are read.
        Access::Unknown(_) => Vec::new(),
    }
}

// `request -> boundary.operationIdOf(request).filter(operationIds::contains).isPresent()`.
fn operations_method(boundary: &TypeUse, matcher: &TypeUse, set: &str) -> Method {
    let request = Expression::Name("request".to_owned());
    let operation_id = call_on(
        Expression::Name(BOUNDARY_PARAMETER.to_owned()),
        "operationIdOf",
        vec![request],
    );
    let filtered = call_on(
        operation_id,
        "filter",
        vec![Expression::MethodReference {
            target: Box::new(Expression::Name(OPERATION_IDS_PARAMETER.to_owned())),
            name: "contains".to_owned(),
        }],
    );
    let operation_matcher = Expression::Closure(Box::new(Closure {
        modifiers: Vec::new(),
        parameters: vec![parameter("request", None)],
        returns: None,
        body: ClosureBody::Value(call_on(filtered, "isPresent", Vec::new())),
    }));
    let mut method = java_method(
        OPERATIONS_METHOD,
        Visibility::Private,
        vec![Modifier::Static],
        Some(matcher.clone()),
        Some(vec![Statement::Return(Some(operation_matcher))]),
    );

    method.parameters = vec![
        parameter(BOUNDARY_PARAMETER, Some(boundary.clone())),
        parameter(
            OPERATION_IDS_PARAMETER,
            Some(TypeUse::Named {
                name: set.to_owned(),
                arguments: vec![TypeUse::named(java_classes::STRING)],
            }),
        ),
    ];

    method
}

fn security_configuration_type(
    layout: &SpringLayout<'_>,
    mode: SpringSecurityMode,
    boundary_bean_name: &str,
) -> Result<GeneratedType, TargetFailure> {
    let class_name = security_configuration_class(layout);
    let mut names = JavaFileNames::new(layout, &class_name);
    let mut api_segments = layout.ir().api.name.segments.clone();

    api_segments.push("security".to_owned());

    let prefix = identifier_of(&JAVA, &api_segments, Role::Member, None)?;
    let matchers_class = security_matchers_class(layout);
    let matchers = names.name(&matchers_class);
    let refusals = names.name(&runtime_class(SECURITY_REFUSALS));
    let boundary = names.name(&runtime_class(BOUNDARY_CLASS));
    let qualifier = names.name(QUALIFIER);
    let bean = names.name(BEAN);
    let mut declaration =
        public_declaration(DeclarationKind::Class, short_name_of(&JAVA, &class_name));
    let boundary_parameter = || Parameter {
        attributes: vec![value_annotation(
            &qualifier,
            Expression::StringLiteral(boundary_bean_name.to_owned()),
        )],
        ..parameter(BOUNDARY_PARAMETER, Some(TypeUse::named(&boundary)))
    };
    let built_from_boundary = |class: &str| {
        vec![Statement::Return(Some(instance(
            class,
            vec![Argument::positional(Expression::Name(
                BOUNDARY_PARAMETER.to_owned(),
            ))],
        )))]
    };
    let mut matchers_bean = bean_method(&format!("{prefix}Matchers"), &matchers, &bean);
    let mut refusals_bean = bean_method(&format!("{prefix}Refusals"), &refusals, &bean);

    matchers_bean.parameters = vec![boundary_parameter()];
    matchers_bean.body = Some(built_from_boundary(&matchers));
    refusals_bean.parameters = vec![boundary_parameter()];
    refusals_bean.body = Some(built_from_boundary(&refusals));

    declaration.doc = doc_lines(&format!(
        "The Spring Security beans of the api '{}'; the app wires the refusals in its own chain.",
        layout.ir().api.id
    ));
    declaration.attributes = vec![member_annotation(
        &names.name(CONFIGURATION),
        "proxyBeanMethods",
        Expression::Boolean(false),
    )];
    declaration.members = vec![Member::Method(matchers_bean), Member::Method(refusals_bean)];

    if mode == SpringSecurityMode::OnWithMatchers {
        let customizer = customizer_bean(&prefix, &matchers, &bean, &mut names);

        declaration.members.push(Member::Method(customizer));
    }

    Ok(names.finish(declaration))
}

// A public bean method named `name` that returns `returns`.
fn bean_method(name: &str, returns: &str, bean: &str) -> Method {
    let mut method = java_method(
        name,
        Visibility::Public,
        Vec::new(),
        Some(TypeUse::named(returns)),
        None,
    );

    method.attributes = vec![annotation(bean, Vec::new())];

    method
}

// Permits the public, optional-auth and signed routes in every chain, before the app's own rules.
fn customizer_bean(
    prefix: &str,
    matchers: &str,
    bean: &str,
    names: &mut JavaFileNames<'_, '_>,
) -> Method {
    let customizer = names.name(CUSTOMIZER);
    let http_security = names.name(HTTP_SECURITY);
    let ordered = names.name(ORDERED);
    let order = names.name(ORDER);
    let returns = TypeUse::Named {
        name: customizer,
        arguments: vec![TypeUse::named(&http_security)],
    };
    let route = |kind: MatcherKind| {
        call_on(
            Expression::Name("matchers".to_owned()),
            kind.member(),
            Vec::new(),
        )
    };
    let permitted = call_on(
        call_on(
            Expression::Name("authorize".to_owned()),
            "requestMatchers",
            vec![
                route(MatcherKind::Public),
                route(MatcherKind::Optional),
                route(MatcherKind::Signed),
            ],
        ),
        "permitAll",
        Vec::new(),
    );
    let authorize = Expression::Closure(Box::new(Closure {
        modifiers: Vec::new(),
        parameters: vec![parameter("authorize", None)],
        returns: None,
        body: ClosureBody::Value(permitted),
    }));
    let chain = Expression::Closure(Box::new(Closure {
        modifiers: Vec::new(),
        parameters: vec![parameter("http", None)],
        returns: None,
        body: ClosureBody::Value(call_on(
            Expression::Name("http".to_owned()),
            "authorizeHttpRequests",
            vec![authorize],
        )),
    }));
    let mut method = bean_method(&format!("{prefix}Customizer"), "", bean);

    method.returns = Some(returns);
    method.doc = doc_lines(
        "Permits the public, optional-auth and signed routes in every chain, before the app's own rules and, being\nordered first, before the app's own customizers; the boundary checks the signature of a signed route.",
    );
    method.attributes.push(value_annotation(
        &order,
        static_member(&ordered, "HIGHEST_PRECEDENCE"),
    ));
    method.parameters = vec![parameter("matchers", Some(TypeUse::named(matchers)))];
    method.body = Some(vec![Statement::Return(Some(chain))]);

    method
}
