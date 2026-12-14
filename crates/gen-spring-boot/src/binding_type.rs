//! What the runtime needs to know of the api's Java types: inputs, annotations, result arms,
//! exceptions, hooks (`SpringRegistration.kt`, `bindingType`).

use seampact_code_model::{
    Argument, DeclarationKind, Expression, JAVA, MatchArm, Member, Method, Modifier, Parameter,
    Statement, TypeUse, Visibility, call_on, doc_lines, function_call, instance, java_classes,
    parameter, short_name_of, static_call, static_member,
};
use seampact_ir::{IdentityId, Operation};
use seampact_target::TargetFailure;

use crate::access_params::AccessParams;
use crate::hook_classes::{
    AUTHENTICATE_RESULT, OPERATION_REF, REQUEST_VIEW, SIGNED_TEMPLATE_REQUEST,
};
use crate::java_declarations::{
    java_method, override_annotation, override_text_method, public_declaration,
};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::operation_types::ETAG_DERIVATION;
use crate::spring_layout::{SpringLayout, runtime_class};
use crate::spring_paging::SpringPaging;

const MAP: &str = "java.util.Map";
const CLASS: &str = "java.lang.Class";
const ANNOTATION: &str = "java.lang.annotation.Annotation";
const THROWABLE: &str = "java.lang.Throwable";
const INTEGER: &str = "java.lang.Integer";
const LISTABLE_BEAN_FACTORY: &str = "org.springframework.beans.factory.ListableBeanFactory";
const JSON_NODE: &str = "tools.jackson.databind.JsonNode";
const JSON_MAPPER: &str = "tools.jackson.databind.json.JsonMapper";
const ILLEGAL_ARGUMENT: &str = "IllegalArgumentException";
const STATUS_ARM_PREFIX: &str = "Status";
const SPRING_DATA_PAGES: &str = "SpringDataPages";
const ANY_TYPE: &str = "?";
const CLASS_LITERAL: &str = "class";
const IDENTITY_PARAMETER: &str = "identity";
const SORT_PROPERTIES_METHOD: &str = "springSortProperties";

/// The binding class of the api: its Java types by operation, error and identity, for the runtime.
///
/// `version` is the generator version the binding states and the runtime compares with its own.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn binding_type(
    layout: &SpringLayout<'_>,
    access_params: &AccessParams,
    version: &str,
) -> Result<GeneratedType, TargetFailure> {
    let class_name = &layout.api_classes().binding;
    let mut builder = BindingBuilder {
        layout,
        names: JavaFileNames::new(layout, class_name),
    };
    let mut binding = public_declaration(DeclarationKind::Class, short_name_of(&JAVA, class_name));
    let runtime_binding = builder.names.name(&runtime_class("ApiBinding"));
    let operations: Vec<&Operation> = layout
        .kept()
        .operations
        .iter()
        .filter_map(|kept| layout.ir().operations.get(kept.index))
        .collect();

    binding.doc = doc_lines(&format!(
        "The Java types of the api '{}' its boundary runtime reads.",
        layout.ir().api.id
    ));
    binding.modifiers = vec![Modifier::Final];
    binding.implements = vec![TypeUse::named(&runtime_binding)];

    let members = vec![
        builder.operation_table("inputTypes", &operations, OperationTable::Inputs),
        builder.operation_table("annotations", &operations, OperationTable::Annotations),
        builder.success_arms(&operations),
        builder.error_arms(&operations),
        builder.authenticate_hooks(),
        builder.params_table("rightParamsTypes", &access_params.rights),
        builder.params_table("ruleParamsTypes", &access_params.rules),
        builder.hook_type_method("deciderType", "Decider", &layout.api_classes().decider),
        builder.hook_type_method(
            "scopeResolverType",
            "ScopeResolver",
            &layout.api_classes().scope_resolver,
        ),
        builder.hook_type_method(
            "unexpectedErrorListenerType",
            "UnexpectedErrorListener",
            &layout.api_classes().unexpected_error_listener,
        ),
        override_text_method("apiId", layout.ir().api.id.as_str()),
        override_text_method("generatorVersion", version),
        builder.contract_code_method(),
        builder.authenticate_method(),
    ];

    binding
        .members
        .extend(members.into_iter().map(Member::Method));

    if layout.input_rules_classes().next().is_some() {
        binding
            .members
            .push(Member::Method(builder.input_rules_types()));
    }

    let paging = SpringPaging::new(layout.ir());

    if paging.uses_spring_pages(layout) {
        binding.members.extend(
            builder
                .spring_page_methods(paging)?
                .into_iter()
                .map(Member::Method),
        );
    }

    Ok(builder.names.finish(binding))
}

#[derive(Debug, Clone, Copy)]
enum OperationTable {
    Inputs,
    Annotations,
}

struct BindingBuilder<'layout, 'run> {
    layout: &'layout SpringLayout<'run>,
    names: JavaFileNames<'layout, 'run>,
}

impl BindingBuilder<'_, '_> {
    // `Map<key, value>`.
    fn map_of(&mut self, key: TypeUse, value: TypeUse) -> TypeUse {
        TypeUse::Named {
            name: self.names.name(MAP),
            arguments: vec![key, value],
        }
    }

    fn string_type() -> TypeUse {
        TypeUse::named(java_classes::STRING)
    }

    // `Class<?>`.
    fn any_class(&mut self) -> TypeUse {
        TypeUse::Named {
            name: self.names.name(CLASS),
            arguments: vec![TypeUse::named(ANY_TYPE)],
        }
    }

    // `Class<? extends bound>`.
    fn class_extending(&mut self, bound: &str) -> TypeUse {
        let bound = self.names.name(bound);

        TypeUse::Named {
            name: self.names.name(CLASS),
            arguments: vec![TypeUse::named(&format!("{ANY_TYPE} extends {bound}"))],
        }
    }

    fn class_literal(&mut self, class: &str) -> Expression {
        let written = self.names.name(class);

        static_member(&written, CLASS_LITERAL)
    }

    fn entry(&mut self, key: Expression, value: Expression) -> Expression {
        let map = self.names.name(MAP);

        static_call(&map, "entry", vec![key, value])
    }

    // `Map.ofEntries(` with one entry per line, `Map.of()` for none.
    fn entries_expression(&mut self, entries: Vec<Expression>) -> Expression {
        let map = self.names.name(MAP);

        if entries.is_empty() {
            return static_call(&map, "of", Vec::new());
        }

        Expression::LinesCall {
            callee: Box::new(static_member(&map, "ofEntries")),
            arguments: entries.into_iter().map(Argument::positional).collect(),
        }
    }

    // `@Override public <returns> <name>() { return <body>; }`.
    fn override_method(name: &str, returns: TypeUse, body: Vec<Statement>) -> Method {
        let mut method = java_method(
            name,
            Visibility::Public,
            Vec::new(),
            Some(returns),
            Some(body),
        );

        method.attributes = vec![override_annotation()];

        method
    }

    fn entries_method(
        &mut self,
        name: &str,
        key: TypeUse,
        value: TypeUse,
        entries: Vec<Expression>,
    ) -> Method {
        let returns = self.map_of(key, value);
        let table = self.entries_expression(entries);

        Self::override_method(name, returns, vec![Statement::Return(Some(table))])
    }

    fn operation_table(
        &mut self,
        name: &str,
        operations: &[&Operation],
        table: OperationTable,
    ) -> Method {
        let mut entries = Vec::new();

        for operation in operations {
            let Some(classes) = self.layout.operation(operation.id.as_str()) else {
                continue;
            };
            let class = match table {
                OperationTable::Inputs => &classes.input,
                OperationTable::Annotations => &classes.annotation,
            };
            let value = self.class_literal(class);

            entries.push(self.entry(Self::text(operation.id.as_str()), value));
        }

        let value_type = match table {
            OperationTable::Inputs => self.any_class(),
            OperationTable::Annotations => self.class_extending(ANNOTATION),
        };

        self.entries_method(name, Self::string_type(), value_type, entries)
    }

    fn text(text: &str) -> Expression {
        Expression::StringLiteral(text.to_owned())
    }

    // The result arm of each declared success, by its status; the 304 of an ETag is the boundary's.
    fn success_arms(&mut self, operations: &[&Operation]) -> Method {
        let mut entries = Vec::new();

        for operation in operations {
            let Some(classes) = self.layout.operation(operation.id.as_str()) else {
                continue;
            };

            for response in operation
                .responses
                .iter()
                .filter(|response| !is_etag_response(response))
            {
                let arm = format!("{}.{STATUS_ARM_PREFIX}{}", classes.result, response.status);
                let arm_class = self.class_literal(&arm);

                entries.push(self.entry(arm_class, Expression::Integer(response.status)));
            }
        }

        let key = self.any_class();
        let value = TypeUse::named(&self.names.name(INTEGER));

        self.entries_method("successArms", key, value, entries)
    }

    // The error arm of each error code an operation declares, once per operation.
    fn error_arms(&mut self, operations: &[&Operation]) -> Method {
        let mut entries = Vec::new();

        for operation in operations {
            let Some(classes) = self.layout.operation(operation.id.as_str()) else {
                continue;
            };
            let mut seen: Vec<&str> = Vec::new();

            for error in &operation.errors {
                let code = error.code.as_str();

                if seen.contains(&code) {
                    continue;
                }

                seen.push(code);

                let Some(arm) = self.layout.error_arm(&error.code) else {
                    continue;
                };
                let arm_class = self.class_literal(&format!("{}.{arm}", classes.errors));

                entries.push(self.entry(arm_class, Self::text(code)));
            }
        }

        let key = self.any_class();

        self.entries_method("errorArms", key, Self::string_type(), entries)
    }

    fn authenticate_hooks(&mut self) -> Method {
        let mut entries = Vec::new();

        for (identity_id, classes) in self.layout.identities() {
            let hook = self.class_literal(&classes.hook);

            entries.push(self.entry(Self::text(identity_id.as_str()), hook));
        }

        let value = self.any_class();

        self.entries_method("authenticateHooks", Self::string_type(), value, entries)
    }

    // The input rules interface of each operation that takes input, by operation id.
    fn input_rules_types(&mut self) -> Method {
        let layout = self.layout;
        let mut entries = Vec::new();

        for (operation_id, rules_class) in layout.input_rules_classes() {
            let literal = self.class_literal(rules_class);

            entries.push(self.entry(Self::text(operation_id), literal));
        }

        let value = self.any_class();

        self.entries_method("inputRulesTypes", Self::string_type(), value, entries)
    }

    // A params schema the layout names no record for was refused while the layout was built.
    fn params_table(&mut self, name: &str, params: &[(String, seampact_ir::SchemaId)]) -> Method {
        let mut entries = Vec::new();

        for (param_name, schema) in params {
            let Some(class) = self.layout.schema_class(schema) else {
                continue;
            };
            let literal = self.class_literal(class);

            entries.push(self.entry(Self::text(param_name), literal));
        }

        let value = self.any_class();

        self.entries_method(name, Self::string_type(), value, entries)
    }

    // `Class<? extends RuntimeType> name() { return ApiType.class; }`.
    fn hook_type_method(&mut self, name: &str, runtime_name: &str, api_class: &str) -> Method {
        let returns = self.class_extending(&runtime_class(runtime_name));
        let literal = self.class_literal(api_class);

        Self::override_method(name, returns, vec![Statement::Return(Some(literal))])
    }

    fn contract_code_method(&mut self) -> Method {
        let optional = self.names.name(java_classes::OPTIONAL);
        let returns = TypeUse::Named {
            name: optional.clone(),
            arguments: vec![Self::string_type()],
        };
        let empty = static_call(&optional, "empty", Vec::new());
        let value = if self.layout.kept().errors.is_empty() {
            empty
        } else {
            let contract = self
                .names
                .name(&self.layout.api_classes().contract_exception);

            Expression::Conditional {
                // The pattern variable is part of the class as written.
                condition: Box::new(Expression::InstanceOf {
                    value: Box::new(Expression::Name("exception".to_owned())),
                    class: format!("{contract} contract"),
                }),
                then: Box::new(static_call(
                    &optional,
                    "of",
                    vec![call_on(
                        Expression::Name("contract".to_owned()),
                        "code",
                        Vec::new(),
                    )],
                )),
                otherwise: Box::new(empty),
            }
        };
        let mut method = Self::override_method(
            "contractCode",
            returns,
            vec![Statement::Return(Some(value))],
        );
        let throwable = self.names.name(THROWABLE);

        method.parameters = vec![parameter("exception", Some(TypeUse::named(&throwable)))];

        method
    }

    fn authenticate_method(&mut self) -> Method {
        let layout = self.layout;
        let result = self.names.name(AUTHENTICATE_RESULT);
        let denial = self.names.name(&runtime_class("Denial"));
        let returns = TypeUse::Named {
            name: result,
            arguments: vec![TypeUse::named(ANY_TYPE), TypeUse::named(&denial)],
        };
        let optional = self.names.name(java_classes::OPTIONAL);
        let optional_of = |argument: TypeUse| TypeUse::Named {
            name: optional.clone(),
            arguments: vec![argument],
        };
        let beans = self.names.name(LISTABLE_BEAN_FACTORY);
        let mapper = self.names.name(JSON_MAPPER);
        let json_node = self.names.name(JSON_NODE);
        let signed_template = self.names.name(SIGNED_TEMPLATE_REQUEST);
        let request_view = self.names.name(REQUEST_VIEW);
        let operation_ref = self.names.name(OPERATION_REF);
        let parameters: Vec<Parameter> = vec![
            parameter(IDENTITY_PARAMETER, Some(Self::string_type())),
            parameter("beans", Some(TypeUse::named(&beans))),
            parameter("mapper", Some(TypeUse::named(&mapper))),
            parameter("credentials", Some(TypeUse::named(&json_node))),
            parameter("csrfToken", Some(optional_of(Self::string_type()))),
            parameter(
                "signature",
                Some(optional_of(TypeUse::named(&signed_template))),
            ),
            parameter("request", Some(TypeUse::named(&request_view))),
            parameter("operation", Some(TypeUse::named(&operation_ref))),
        ];
        let unknown = Expression::Throw(Box::new(instance(
            ILLEGAL_ARGUMENT,
            vec![Argument::positional(Expression::Concat(vec![
                Self::text("seampact: the identity '"),
                Expression::Name(IDENTITY_PARAMETER.to_owned()),
                Self::text(&format!(
                    "' is not one the operations of the api '{}' authenticate with",
                    layout.ir().api.id
                )),
            ]))],
        )));
        let identities: Vec<(&IdentityId, &crate::spring_layout::IdentityRequestClasses)> =
            layout.identities().collect();
        let body = if identities.is_empty() {
            vec![Statement::Throw(unknown)]
        } else {
            let mut arms: Vec<MatchArm> = identities
                .iter()
                .map(|(identity_id, classes)| self.authenticate_arm(identity_id, classes))
                .collect();

            arms.push(MatchArm {
                condition: None,
                value: unknown,
            });

            vec![Statement::Return(Some(Expression::Match {
                subject: Box::new(Expression::Name(IDENTITY_PARAMETER.to_owned())),
                arms,
            }))]
        };
        let mut method = Self::override_method("authenticate", returns, body);

        method.parameters = parameters;

        method
    }

    // `case "<id>" -> beans.getBean(<Hook>.class).authenticate(new <Request>(...));`.
    fn authenticate_arm(
        &mut self,
        identity_id: &IdentityId,
        classes: &crate::spring_layout::IdentityRequestClasses,
    ) -> MatchArm {
        let is_signed = seampact_code_model::is_signed(self.layout.ir(), identity_id);
        let hook = self.class_literal(&classes.hook);
        let credentials = self.class_literal(&classes.credentials);
        let request = self.names.name(&classes.request);
        let map = self.names.name(MAP);
        let name = |text: &str| Expression::Name(text.to_owned());
        let mut arguments = vec![
            call_on(
                name("mapper"),
                "treeToValue",
                vec![name("credentials"), credentials],
            ),
            name("csrfToken"),
        ];

        if is_signed {
            arguments.push(name("signature"));
        }

        arguments.push(name("request"));
        arguments.push(name("operation"));
        arguments.push(static_call(&map, "of", Vec::new()));

        let hook_bean = call_on(name("beans"), "getBean", vec![hook]);

        MatchArm {
            condition: Some(Self::text(identity_id.as_str())),
            value: call_on(
                hook_bean,
                "authenticate",
                vec![instance(
                    &request,
                    arguments.into_iter().map(Argument::positional).collect(),
                )],
            ),
        }
    }

    // The Spring Data bridge of an api with a `springPage` list: only its binding and
    // `SpringDataPages` name Spring Data types, so an app without such a list needs no Spring Data
    // on its classpath.
    fn spring_page_methods(
        &mut self,
        paging: SpringPaging<'_>,
    ) -> Result<Vec<Method>, TargetFailure> {
        let layout = self.layout;
        let spring_data_pages = self.names.name(&runtime_class(SPRING_DATA_PAGES));
        let json_node = self.names.name(JSON_NODE);
        let object = TypeUse::named(java_classes::OBJECT);
        let mut sort_entries = Vec::new();

        for operation in paging.spring_page_lists(layout) {
            let mut members = Vec::new();

            for (key, member) in paging.spring_sort_properties(operation)? {
                if let Some(member) = member {
                    members.push(self.entry(Self::text(&key), Self::text(&member)));
                }
            }

            let table = self.entries_expression(members);

            sort_entries.push(self.entry(Self::text(operation.id.as_str()), table));
        }

        let pageable = {
            let mut method = Self::override_method(
                "pageable",
                object.clone(),
                vec![Statement::Return(Some(static_call(
                    &spring_data_pages,
                    "pageable",
                    vec![
                        Expression::Name("style".to_owned()),
                        Expression::Name("query".to_owned()),
                        call_on(
                            function_call(SORT_PROPERTIES_METHOD, Vec::new()),
                            "get",
                            vec![Expression::Name("operationId".to_owned())],
                        ),
                    ],
                )))],
            );

            method.parameters = vec![
                parameter("operationId", Some(Self::string_type())),
                parameter("style", Some(TypeUse::named(&json_node))),
                parameter("query", Some(TypeUse::named(&json_node))),
            ];

            method
        };
        let sort_properties = {
            let inner = self.map_of(Self::string_type(), Self::string_type());
            let returns = self.map_of(Self::string_type(), inner);
            let table = self.entries_expression(sort_entries);
            let mut method = java_method(
                SORT_PROPERTIES_METHOD,
                Visibility::Private,
                vec![Modifier::Static],
                Some(returns),
                Some(vec![Statement::Return(Some(table))]),
            );

            method.doc = doc_lines(
                "The Java member each sort key of a springPage list names, by operation id.",
            );

            method
        };
        let facts = {
            let mut method = Self::override_method(
                "pageFacts",
                object.clone(),
                vec![Statement::Return(Some(static_call(
                    &spring_data_pages,
                    "facts",
                    vec![Expression::Name("body".to_owned())],
                )))],
            );

            method.parameters = vec![parameter("body", Some(object))];

            method
        };

        Ok(vec![pageable, sort_properties, facts])
    }
}

fn is_etag_response(response: &seampact_ir::Response) -> bool {
    response
        .derived_from
        .as_ref()
        .is_some_and(|derived| derived.derivation.as_str() == ETAG_DERIVATION)
}
