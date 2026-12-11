//! The api's registration: one `@Configuration` class with the boundary, its filter, its MVC
//! pieces, the reply handler placed first and the boot check (`SpringRegistration.kt`,
//! `configurationType`). It uses no `@Profile` or `@ConditionalOnProperty`, so AOT and native
//! builds behave as the JVM build does.

use seampact_code_model::{
    Argument, Declaration, DeclarationKind, Expression, JAVA, Member, Method, Modifier, Statement,
    TypeUse, Visibility, call_on, doc_lines, instance, parameter, short_name_of, static_member,
};
use seampact_target::TargetFailure;

use crate::boundary_bean::{boundary_bean_name, boundary_parameter, registration_prefix};
use crate::java_declarations::{
    annotation, java_method, member_annotation, public_declaration, value_annotation,
};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::security_types::{SpringSecurityMode, security_configuration_class};
use crate::spring_layout::{SpringLayout, runtime_class};

const CONFIGURATION: &str = "org.springframework.context.annotation.Configuration";
const BEAN: &str = "org.springframework.context.annotation.Bean";
const IMPORT: &str = "org.springframework.context.annotation.Import";
const LISTABLE_BEAN_FACTORY: &str = "org.springframework.beans.factory.ListableBeanFactory";
const OBJECT_PROVIDER: &str = "org.springframework.beans.factory.ObjectProvider";
const BEAN_POST_PROCESSOR: &str = "org.springframework.beans.factory.config.BeanPostProcessor";
const ENVIRONMENT: &str = "org.springframework.core.env.Environment";
const FILTER_REGISTRATION_BEAN: &str =
    "org.springframework.boot.web.servlet.FilterRegistrationBean";
const DISPATCHER_TYPE: &str = "jakarta.servlet.DispatcherType";
const WEB_MVC_CONFIGURER: &str =
    "org.springframework.web.servlet.config.annotation.WebMvcConfigurer";
const BOUNDARY_CLASS: &str = "SeampactBoundary";
const FILTER_CLASS: &str = "BoundaryFilter";
const BOUNDARY_ARGUMENT: &str = "boundary";
const REGISTRATION_VARIABLE: &str = "registration";

/// The registration class of the api; `mode` decides whether it imports the Spring Security
/// configuration.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn configuration_type(
    layout: &SpringLayout<'_>,
    mode: SpringSecurityMode,
) -> Result<GeneratedType, TargetFailure> {
    let class_name = &layout.api_classes().configuration;
    let mut names = JavaFileNames::new(layout, class_name);
    let prefix = registration_prefix(layout)?;
    let boundary = names.name(&runtime_class(BOUNDARY_CLASS));
    let filter = names.name(&runtime_class(FILTER_CLASS));
    let registration = TypeUse::Named {
        name: names.name(FILTER_REGISTRATION_BEAN),
        arguments: vec![TypeUse::named(&filter)],
    };
    let mut declaration = configuration_header(layout, &mut names, class_name, mode);

    let bean_attribute = names.name(BEAN);
    let bean = |name: &str, returns: TypeUse| -> Method {
        let mut method = java_method(name, Visibility::Public, Vec::new(), Some(returns), None);

        method.attributes = vec![annotation(&bean_attribute, Vec::new())];

        method
    };
    let name_of = |text: &str| Expression::Name(text.to_owned());
    let boundary_argument = || vec![Argument::positional(name_of(BOUNDARY_ARGUMENT))];

    // The boundary itself.
    let boundary_bean = boundary_bean_method(
        layout,
        &mut names,
        &boundary,
        bean(&boundary_bean_name(layout)?, TypeUse::named(&boundary)),
    );

    // The filter registration.
    let dispatcher = names.name(DISPATCHER_TYPE);
    let filter_name = format!("{prefix}Filter");
    let mut filter_bean = bean(&filter_name, registration.clone());

    filter_bean.parameters = vec![boundary_parameter(
        layout,
        TypeUse::named(&boundary),
        &mut names,
    )?];
    filter_bean.body = Some(registration_statements(
        &registration,
        &filter,
        &dispatcher,
        &filter_name,
    ));

    // The MVC pieces.
    let mut mvc_bean = bean(
        &format!("{prefix}Mvc"),
        TypeUse::named(&names.name(WEB_MVC_CONFIGURER)),
    );

    mvc_bean.parameters = vec![boundary_parameter(
        layout,
        TypeUse::named(&boundary),
        &mut names,
    )?];
    mvc_bean.body = Some(vec![Statement::Return(Some(instance(
        &names.name(&runtime_class("BoundaryMvcConfigurer")),
        boundary_argument(),
    )))]);

    // The reply handler, placed first.
    let mut reply_bean = bean(
        &format!("{prefix}ReplyHandlerFirst"),
        TypeUse::named(&names.name(BEAN_POST_PROCESSOR)),
    );
    let provider = TypeUse::Named {
        name: names.name(OBJECT_PROVIDER),
        arguments: vec![TypeUse::named(&boundary)],
    };

    reply_bean.modifiers = vec![Modifier::Static];
    reply_bean.parameters = vec![boundary_parameter(layout, provider, &mut names)?];
    reply_bean.body = Some(vec![Statement::Return(Some(instance(
        &names.name(&runtime_class("ReplyHandlerFirst")),
        boundary_argument(),
    )))]);

    // The boot check.
    let boot_check = names.name(&runtime_class("BootCheck"));
    let mut boot_check_bean = bean(&format!("{prefix}BootCheck"), TypeUse::named(&boot_check));

    boot_check_bean.parameters = vec![boundary_parameter(
        layout,
        TypeUse::named(&boundary),
        &mut names,
    )?];
    boot_check_bean.body = Some(vec![Statement::Return(Some(instance(
        &boot_check,
        boundary_argument(),
    )))]);

    declaration.members = [
        boundary_bean,
        filter_bean,
        mvc_bean,
        reply_bean,
        boot_check_bean,
    ]
    .into_iter()
    .map(Member::Method)
    .collect();

    Ok(names.finish(declaration))
}

// The boundary bean: the contract table, the binding and the app's beans and environment.
fn boundary_bean_method(
    layout: &SpringLayout<'_>,
    names: &mut JavaFileNames,
    boundary: &str,
    mut boundary_bean: Method,
) -> Method {
    let name_of = |text: &str| Expression::Name(text.to_owned());

    boundary_bean.parameters = vec![
        parameter(
            "beans",
            Some(TypeUse::named(&names.name(LISTABLE_BEAN_FACTORY))),
        ),
        parameter(
            "environment",
            Some(TypeUse::named(&names.name(ENVIRONMENT))),
        ),
    ];
    boundary_bean.body = Some(vec![Statement::Return(Some(instance(
        boundary,
        vec![
            Argument::positional(call_on(
                name_of(&names.name(&layout.api_classes().contract_table)),
                "json",
                Vec::new(),
            )),
            Argument::positional(instance(
                &names.name(&layout.api_classes().binding),
                Vec::new(),
            )),
            Argument::positional(name_of("beans")),
            Argument::positional(name_of("environment")),
        ],
    )))]);

    boundary_bean
}

// The class itself: its doc, `@Configuration`, and the `@Import` of the Spring Security class.
fn configuration_header(
    layout: &SpringLayout<'_>,
    names: &mut JavaFileNames,
    class_name: &str,
    mode: SpringSecurityMode,
) -> Declaration {
    let mut declaration =
        public_declaration(DeclarationKind::Class, short_name_of(&JAVA, class_name));

    declaration.doc = doc_lines(&format!(
        "Registers the boundary of the api '{}'; import it, or let component scan find it.",
        layout.ir().api.id
    ));
    declaration.attributes = vec![member_annotation(
        &names.name(CONFIGURATION),
        "proxyBeanMethods",
        Expression::Boolean(false),
    )];

    if mode != SpringSecurityMode::Off {
        let security = names.name(&security_configuration_class(layout));

        declaration.attributes.push(value_annotation(
            &names.name(IMPORT),
            static_member(&security, "class"),
        ));
    }

    declaration
}

// `FilterRegistrationBean<BoundaryFilter> registration = new FilterRegistrationBean<>(new
// BoundaryFilter(boundary));` then its order, dispatcher types and name, and `return registration;`.
fn registration_statements(
    registration: &TypeUse,
    filter: &str,
    dispatcher: &str,
    filter_name: &str,
) -> Vec<Statement> {
    let TypeUse::Named {
        name: registration_class,
        ..
    } = registration
    else {
        return Vec::new();
    };
    let variable = Expression::Name(REGISTRATION_VARIABLE.to_owned());
    let setter = |method: &str, arguments: Vec<Expression>| {
        Statement::Expression(call_on(variable.clone(), method, arguments))
    };

    vec![
        Statement::Assign {
            target: Expression::Name(format!(
                "{registration_class}<{filter}> {REGISTRATION_VARIABLE}"
            )),
            value: instance(
                &format!("{registration_class}<>"),
                vec![Argument::positional(instance(
                    filter,
                    vec![Argument::positional(Expression::Name(
                        BOUNDARY_ARGUMENT.to_owned(),
                    ))],
                ))],
            ),
        },
        setter("setOrder", vec![static_member(filter, "ORDER")]),
        setter(
            "setDispatcherTypes",
            vec![
                static_member(dispatcher, "REQUEST"),
                static_member(dispatcher, "ASYNC"),
            ],
        ),
        setter(
            "setName",
            vec![Expression::StringLiteral(filter_name.to_owned())],
        ),
        Statement::Return(Some(variable.clone())),
    ]
}
