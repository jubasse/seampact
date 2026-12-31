//! The `operations` module of an api on the DRF target: per operation the frozen dataclasses its
//! handler reads (the input and its path, query, header and body parts, the scopes, who is
//! calling) and returns (one class per declared success status, the page of a paged list, the
//! typed errors), the result union; per error code one exception under the api's contract base;
//! per resource the handler protocol.

use seampact_code_model::{
    Argument, Attribute, Declaration, Expression, Member, SourceFile, Statement, TypeUse,
    access_identity, identity_of, is_signed, principal_schema, this_member,
};
use seampact_diagnostics::InternalError;
use seampact_family_python::{
    ApiNames, HOOKS_ALIAS, TYPING_ALIAS, class_declaration, class_method, constant,
    credentials_class, deadline_addition, field, frozen_keyword_dataclass, generic,
    member_identifier, method, parameter, part_attributes, python_repr, super_call,
};
use seampact_ir::{
    Access, ContractIr, HandlerResultMember, IdentityId, Operation, Param, ResponseShape,
    TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::{Delivery, Refusals, handler_headers};
use seampact_target::{IrLocation, TargetFailure};

use crate::api_layout::{DrfLayout, OperationNames};
use crate::dataclass_schemas::{DataclassBlock, FrozenDataclasses, is_sensitive_use};
use crate::module_parts::ModuleParts;
use crate::python_types::PythonTypes;

const SCHEMAS_MODULE: &str = ".schemas";
const SCHEMAS_ALIAS: &str = "_schemas";
const PRINCIPAL_MEMBER: &str = "principal";
const SCOPES_MEMBER: &str = "scopes";
const BODY_MEMBER: &str = "body";
const INPUT_MEMBER: &str = "input";
const OBJECT_TYPE: &str = "object";

/// The operations module of the api `ir` describes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub(crate) fn operations_module(
    ir: &ContractIr,
    names: &ApiNames,
    layout: &DrfLayout,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let mut emission = Emission {
        ir,
        names,
        layout,
        parts: ModuleParts::new(refusals),
        types: PythonTypes::new(ir, names, "_schemas."),
        dataclasses: FrozenDataclasses::default(),
    };

    emission.exceptions()?;

    for (index, operation) in ir.operations.iter().enumerate() {
        if let Some(operation_names) = layout.operations.get(operation.id.as_str()) {
            let at = IrLocation::operation_location(index, operation.id.clone());

            emission.operation(operation, operation_names, &at)?;
        }
    }

    emission.credentials();
    emission.protocols();

    Ok(emission.parts.into_source_file(format!(
        "The operation types, exceptions and handler protocols of api '{}'.",
        ir.api.id
    )))
}

struct Emission<'run, 'parts> {
    ir: &'run ContractIr,
    names: &'run ApiNames,
    layout: &'run DrfLayout,
    parts: ModuleParts<'parts>,
    types: PythonTypes<'run>,
    dataclasses: FrozenDataclasses,
}

impl Emission<'_, '_> {
    // A frozen dataclass; its repr prints the `redacted` attributes `[redacted]`.
    fn dataclass(
        &mut self,
        name: &str,
        doc: String,
        members: Vec<Member>,
        hidden: Option<(Vec<String>, Vec<String>)>,
    ) {
        let (attributes, redacted) = hidden.unwrap_or_default();

        self.dataclasses.declare(
            &mut self.parts,
            name,
            DataclassBlock {
                doc: Some(doc),
                members,
                attributes,
                redacted,
            },
        );
    }

    fn schemas(&mut self) -> String {
        self.parts.imported(SCHEMAS_MODULE, SCHEMAS_ALIAS)
    }

    fn exceptions(&mut self) -> Result<(), TargetFailure> {
        let base = format!("{}ContractError", self.layout.api_class);
        let typing = self.parts.imported("typing", TYPING_ALIAS);
        let api = self.ir.api.id.clone();
        let mut init_parameter = parameter("params", Some(TypeUse::named(OBJECT_TYPE).nullable()));

        init_parameter.default = Some(Expression::Null);
        self.parts.declare(class_declaration(
            &base,
            format!(
                "A declared error of api {}, raised by a handler or a hook instead of returned.",
                python_repr(&api)
            ),
            Vec::new(),
            vec![TypeUse::named("Exception")],
            vec![
                field("code", class_var(&typing, "str"), None),
                Member::Method(method(
                    "__init__",
                    vec![init_parameter],
                    TypeUse::named("None"),
                    Some(vec![
                        super_init(vec![this_member("code")]),
                        Statement::Assign {
                            target: this_member("params"),
                            value: Expression::Variable("params".to_owned()),
                        },
                    ]),
                )),
            ],
        ));

        for (code, class_name) in &self.layout.error_classes {
            let params = self.params_class(code)?;
            let mut members = vec![constant(
                "code",
                None,
                Expression::StringLiteral(code.clone()),
            )];

            if let Some(params) = params {
                members.push(Member::Method(method(
                    "__init__",
                    vec![parameter("params", Some(TypeUse::named(&params)))],
                    TypeUse::named("None"),
                    Some(vec![super_init(vec![Expression::Variable(
                        "params".to_owned(),
                    )])]),
                )));
            }

            self.parts.declare(class_declaration(
                class_name,
                format!("The error {}.", python_repr(code)),
                Vec::new(),
                vec![TypeUse::named(&base)],
                members,
            ));
        }

        Ok(())
    }

    fn params_class(&mut self, code: &str) -> Result<Option<String>, TargetFailure> {
        let declared = self
            .ir
            .errors
            .get(code)
            .ok_or_else(|| InternalError::new(format!("the IR holds no error '{code}'")))?;
        let Some(params) = &declared.params else {
            return Ok(None);
        };
        let Some(name) = self.names.schema_classes.get(params.as_str()) else {
            self.parts.refusals.inconsistent(
                "error.params.missing",
                &format!("No object schema '{params}'"),
                &IrLocation::error_location(code),
            );

            return Ok(None);
        };

        Ok(Some(format!("{}.{name}", self.schemas())))
    }

    fn operation(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let params_at = at.below(&["params"]);
        let mut input_members: Vec<Member> = Vec::new();

        input_members.extend(self.part(
            names.path.as_deref(),
            "path",
            &operation.params.path.iter().collect::<Vec<_>>(),
            operation,
            &params_at.below(&["path"]),
        )?);
        input_members.extend(self.part(
            names.query.as_deref(),
            "query",
            &operation.params.query.iter().collect::<Vec<_>>(),
            operation,
            &params_at.below(&["query"]),
        )?);
        input_members.extend(self.part(
            names.headers.as_deref(),
            "headers",
            &handler_headers(operation),
            operation,
            &params_at.below(&["header"]),
        )?);

        if let Some(input) = &operation.input {
            let body = self.types.annotation(
                &mut self.parts,
                &input.schema,
                "",
                &at.below(&["input", "schema"]),
            );

            input_members.push(field(BODY_MEMBER, TypeUse::named(&body), None));
        }

        // A signed body and who is calling are redacted.
        let mut input_hidden = None;

        if operation.input.is_some() && self.is_signed(operation) {
            let mut attributes: Vec<String> = [
                ("path", &names.path),
                ("query", &names.query),
                ("headers", &names.headers),
            ]
            .into_iter()
            .filter(|(_, class)| class.is_some())
            .map(|(part, _)| part.to_owned())
            .collect();

            attributes.push(BODY_MEMBER.to_owned());
            input_hidden = Some((attributes, vec![BODY_MEMBER.to_owned()]));
        }

        self.dataclass(
            &names.input,
            format!(
                "The input of operation '{}', as its handler reads it.",
                operation.id
            ),
            input_members,
            input_hidden,
        );

        let mut request_members = vec![field(INPUT_MEMBER, TypeUse::named(&names.input), None)];

        request_members.extend(self.caller(operation, names, at)?);

        if let Some(addition) = deadline_addition(operation, at, self.parts.refusals)? {
            request_members.extend(addition.methods.into_iter().map(Member::Method));
            self.parts.add_imports(&addition.imports);
        }

        let mut attributes = vec![INPUT_MEMBER.to_owned()];
        let mut redacted: Vec<String> = Vec::new();

        if access_identity(operation).is_some() {
            attributes.push(PRINCIPAL_MEMBER.to_owned());
            redacted.push(PRINCIPAL_MEMBER.to_owned());
        }

        if names.scopes.is_some() {
            attributes.push(SCOPES_MEMBER.to_owned());
            redacted.push(SCOPES_MEMBER.to_owned());
        }

        let request_hidden = (!redacted.is_empty()).then_some((attributes, redacted));

        self.dataclass(
            &names.request,
            format!(
                "What the handler of operation '{}' is called with.",
                operation.id
            ),
            request_members,
            request_hidden,
        );
        self.results(operation, names, at);

        Ok(())
    }

    fn part(
        &mut self,
        name: Option<&str>,
        part: &str,
        params: &[&Param],
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<Vec<Member>, TargetFailure> {
        let Some(name) = name else {
            return Ok(Vec::new());
        };
        let mut members: Vec<Member> = Vec::new();
        let mut attributes: Vec<String> = Vec::new();
        let mut redacted: Vec<String> = Vec::new();

        for (index, param, attribute) in part_attributes(params, at, self.parts.refusals)? {
            if param.default.is_some() {
                self.parts.refusals.waiting(
                    "param.default",
                    &format!("The parameter '{}' with a default", param.name),
                    &at.at_index(index),
                    Delivery::Consumer,
                );
            }

            let suffix = if param.required { "" } else { " | None" };
            let annotation = self.types.annotation(
                &mut self.parts,
                &param.r#type,
                suffix,
                &at.at_index(index).below(&["type"]),
            );

            members.push(field(
                &attribute,
                TypeUse::named(&annotation),
                (!param.required).then_some(Expression::Null),
            ));

            if is_sensitive_use(&param.r#type) {
                redacted.push(attribute.clone());
            }

            attributes.push(attribute);
        }

        let hidden = (!redacted.is_empty()).then_some((attributes, redacted));

        self.dataclass(
            name,
            format!("The {part} parameters of operation '{}'.", operation.id),
            members,
            hidden,
        );

        Ok(vec![field(part, TypeUse::named(name), None)])
    }

    fn is_signed(&self, operation: &Operation) -> bool {
        identity_of(operation).is_some_and(|identity| is_signed(self.ir, identity))
    }

    // Who is calling: the principal on a route with an identity, the scopes on a scoped route.
    fn caller(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        at: &IrLocation,
    ) -> Result<Vec<Member>, TargetFailure> {
        let mut members: Vec<Member> = Vec::new();

        if let Some(access) = access_identity(operation) {
            let principal = self.principal(access.identity, &at.below(&["access"]));
            let written = TypeUse::named(&principal);

            members.push(field(
                PRINCIPAL_MEMBER,
                if access.optional {
                    written.nullable()
                } else {
                    written
                },
                None,
            ));
        } else if let Access::Unknown(unknown) = &operation.access {
            self.parts
                .refusals
                .unknown_value(&at.below(&["access", "kind"]), unknown.tag());
        }

        let Some(scopes_class) = &names.scopes else {
            return Ok(members);
        };
        let hooks = self.parts.imported("seampact.hooks", HOOKS_ALIAS);
        let mut scopes: Vec<Member> = Vec::new();

        for (index, scope) in operation.scopes.iter().enumerate() {
            let Some(attribute) = member_identifier(scope.scope.as_str(), None)? else {
                self.parts.refusals.inconsistent(
                    "scope.no-segment",
                    &format!("The scope '{}' has no name segment", scope.scope),
                    &at.below_index("scopes", index),
                );

                continue;
            };

            scopes.push(field(
                &attribute,
                TypeUse::named(&format!("{hooks}.ResolvedScope")),
                None,
            ));
        }

        self.dataclass(
            scopes_class,
            format!(
                "The scopes operation '{}' runs in, outermost first.",
                operation.id
            ),
            scopes,
            None,
        );
        members.push(field(SCOPES_MEMBER, TypeUse::named(scopes_class), None));

        Ok(members)
    }

    fn principal(&mut self, identity: &IdentityId, at: &IrLocation) -> String {
        let name = principal_schema(self.ir, identity)
            .and_then(|schema| self.names.schema_classes.get(schema.as_str()));

        let Some(name) = name else {
            self.parts.refusals.waiting(
                "principal.variants",
                &format!("The principal of identity '{identity}', not one schema"),
                at,
                Delivery::Consumer,
            );

            return OBJECT_TYPE.to_owned();
        };

        format!("{}.{name}", self.schemas())
    }

    fn results(&mut self, operation: &Operation, names: &OperationNames, at: &IrLocation) {
        let typing = self.parts.imported("typing", TYPING_ALIAS);

        for (index, response) in operation.responses.iter().enumerate() {
            let Some(class_name) = names.responses.get(&response.status) else {
                continue;
            };
            let mut members = vec![field(
                "status",
                class_var(&typing, "int"),
                Some(Expression::Integer(response.status)),
            )];

            members.extend(self.response_body(
                operation,
                names,
                &response.shape,
                response.body.as_ref(),
                &at.below_index("responses", index),
            ));
            self.dataclass(
                class_name,
                format!(
                    "The {} reply of operation '{}'.",
                    response.status, operation.id
                ),
                members,
                None,
            );
        }

        self.errors(operation, names);

        let alternatives: Vec<TypeUse> = names
            .responses
            .values()
            .chain([&names.errors])
            .map(|name| TypeUse::named(name))
            .collect();

        self.parts.script(vec![Statement::TypeAlias {
            name: names.result.clone(),
            alternatives,
        }]);
    }

    fn response_body(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        shape: &ResponseShape,
        body: Option<&IrTypeUse>,
        at: &IrLocation,
    ) -> Vec<Member> {
        if let ResponseShape::Unknown(unknown) = shape {
            self.parts
                .refusals
                .unknown_value(&at.below(&["shape"]), unknown.as_str());

            return Vec::new();
        }

        if *shape == ResponseShape::Empty {
            return Vec::new();
        }

        // Refused before its body is read: a redirect has none.
        if *shape == ResponseShape::Redirect {
            self.refuse_shape(shape, at);

            return Vec::new();
        }

        let Some(body) = body else {
            self.parts.refusals.inconsistent(
                "response.body.missing",
                &format!("A '{}' response has no body", shape.as_str()),
                at,
            );

            return Vec::new();
        };
        let item = self
            .types
            .annotation(&mut self.parts, body, "", &at.below(&["body"]));

        match (shape, &names.page) {
            (ResponseShape::Item, _) => vec![field(BODY_MEMBER, TypeUse::named(&item), None)],
            (ResponseShape::List, _) => vec![field(
                BODY_MEMBER,
                generic("list", vec![TypeUse::named(&item)]),
                None,
            )],
            (ResponseShape::Table, _) => vec![field(
                BODY_MEMBER,
                generic("dict", vec![TypeUse::named("str"), TypeUse::named(&item)]),
                None,
            )],
            (ResponseShape::Page, Some(page)) => {
                self.page(operation, page, &item, at);

                vec![field(BODY_MEMBER, TypeUse::named(page), None)]
            }
            _ => {
                self.refuse_shape(shape, at);

                Vec::new()
            }
        }
    }

    fn refuse_shape(&mut self, shape: &ResponseShape, at: &IrLocation) {
        self.parts.refusals.waiting(
            &format!("response.{}", shape.as_str()),
            &format!("A '{}' response", shape.as_str()),
            at,
            Delivery::Consumer,
        );
    }

    // The page a paged list's handler returns: its items and the facts its paging style reads,
    // each optional.
    fn page(&mut self, operation: &Operation, name: &str, item: &str, at: &IrLocation) {
        let mut members = vec![field(
            "items",
            generic("list", vec![TypeUse::named(item)]),
            None,
        )];
        let style = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .and_then(|style| self.ir.pagings.get(style.as_str()));

        let Some(style) = style else {
            self.parts.refusals.inconsistent(
                "paging.style.undeclared",
                "The paging style is not declared",
                &at.below(&["paging"]),
            );

            return;
        };

        for fact in &style.handler_result {
            let attribute = member_identifier(fact.as_str(), None).ok().flatten();

            let (Some(fact_type), Some(attribute)) = (page_fact_type(fact), attribute) else {
                self.parts.refusals.waiting(
                    "paging.handlerResult",
                    &format!("The page fact '{}'", fact.as_str()),
                    &at.below(&["paging"]),
                    Delivery::LaterThanOneZero,
                );

                continue;
            };

            members.push(field(
                &attribute,
                TypeUse::named(fact_type).nullable(),
                Some(Expression::Null),
            ));
        }

        self.dataclass(
            name,
            format!(
                "The page operation '{}' answers: its items and its paging facts.",
                operation.id
            ),
            members,
            None,
        );
    }

    fn errors(&mut self, operation: &Operation, names: &OperationNames) {
        let typing = self.parts.imported("typing", TYPING_ALIAS);
        let mut members = vec![
            field("code", TypeUse::named("str"), None),
            field(
                "params",
                TypeUse::named(OBJECT_TYPE).nullable(),
                Some(Expression::Null),
            ),
        ];
        let mut listed: Vec<&str> = Vec::new();

        for error in &operation.errors {
            let code = error.code.as_str();
            let Some(factory) = self.layout.error_factories.get(code) else {
                continue;
            };

            if listed.contains(&code) {
                continue;
            }

            listed.push(code);

            let params = self.params_class(code).ok().flatten();
            let mut parameters = vec![parameter("cls", None)];
            let mut arguments = vec![keyword("code", Expression::StringLiteral(code.to_owned()))];

            if let Some(params) = &params {
                parameters.push(parameter("params", Some(TypeUse::named(params))));
                arguments.push(keyword("params", Expression::Variable("params".to_owned())));
            }

            members.push(Member::Method(class_method(
                factory,
                parameters,
                TypeUse::named(&format!("{typing}.Self")),
                vec![Statement::Return(Some(Expression::New {
                    class: "cls".to_owned(),
                    arguments,
                }))],
            )));
        }

        self.dataclass(
            &names.errors,
            format!(
                "A declared error of operation '{}', returned instead of raised.",
                operation.id
            ),
            members,
            None,
        );
    }

    fn credentials(&mut self) {
        self.parts.imported("dataclasses", "_dataclasses");

        for (identity, credentials) in &self.layout.credentials {
            self.parts.declare(credentials_class(
                frozen_keyword_dataclass(),
                identity,
                credentials,
            ));
        }
    }

    fn protocols(&mut self) {
        let typing = self.parts.imported("typing", TYPING_ALIAS);

        for owner in self.layout.owners.values() {
            let mut members: Vec<Member> = Vec::new();

            for operation in &self.ir.operations {
                let Some(names) = self.layout.operations.get(operation.id.as_str()) else {
                    continue;
                };

                if names.owner.protocol != owner.protocol {
                    continue;
                }

                members.push(Member::Method(method(
                    &names.method,
                    vec![parameter("request", Some(TypeUse::named(&names.request)))],
                    TypeUse::named(&names.result),
                    None,
                )));
            }

            self.parts.declare(Declaration {
                attributes: vec![Attribute {
                    name: format!("{typing}.runtime_checkable"),
                    arguments: Vec::new(),
                }],
                ..class_declaration(
                    &owner.protocol,
                    format!(
                        "The handlers of '{}'; a factory builds them per request.",
                        owner.key
                    ),
                    Vec::new(),
                    vec![TypeUse::named(&format!("{typing}.Protocol"))],
                    members,
                )
            });
        }
    }
}

// The page fact types the handler result lists; a fact outside them waits.
fn page_fact_type(fact: &HandlerResultMember) -> Option<&'static str> {
    match fact {
        HandlerResultMember::NextCursor
        | HandlerResultMember::PreviousCursor
        | HandlerResultMember::NextSince => Some("str"),
        HandlerResultMember::Total => Some("int"),
        HandlerResultMember::More => Some("bool"),
        HandlerResultMember::Complete | HandlerResultMember::Unknown(_) => None,
    }
}

fn class_var(typing: &str, inner: &str) -> TypeUse {
    generic(&format!("{typing}.ClassVar"), vec![TypeUse::named(inner)])
}

fn keyword(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

// `super().__init__(arguments)`
fn super_init(arguments: Vec<Expression>) -> Statement {
    Statement::Expression(super_call("__init__", arguments))
}
