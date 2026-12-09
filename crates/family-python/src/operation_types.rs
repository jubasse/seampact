//! The `operations` module of an api's package: the api's contract exception base and one
//! exception per error code; the credentials class of each identity; per operation its scopes,
//! its request, one frozen class per declared success, its page, its typed errors and its result
//! union; and the endpoints protocol of each resource, whose methods a plain `def` or an
//! `async def` satisfies.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, Declaration, DeclarationKind, Expression, Import, ImportKind, InterpolatedPart, Item,
    Member, Method, SourceFile, Statement, TypeUse, python_import_groups, python_local_imports,
};
use seampact_ir::{
    Access, ContractIr, Identity, KnownTypeUseRef, Operation, Principal, ResponseShape,
    TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::class_parts::{
    class_declaration, class_method, constant, field, method, parameter, python_repr,
};
use crate::credentials_classes::credentials_class;
use crate::declaration_idioms::{frozen_dataclass, frozen_keyword_dataclass};
use crate::input_schemas::{INPUT_PARTS, input_schema_id};
use crate::operation_layout::{OperationTypeNames, OperationTypesLayout, RequestAddition};
use crate::python_names::{ApiNames, member_identifier};
use crate::redacted_reprs::{redacted_marker_class, redacted_reprs};

const SCHEMAS_ALIAS: &str = "_schemas";
const TYPING_ALIAS: &str = "_typing";
const PYDANTIC_ALIAS: &str = "_pydantic";
const DATACLASSES_ALIAS: &str = "_dataclasses";
const ABC_ALIAS: &str = "_abc";
const HOOKS_ALIAS: &str = "_hooks";

// The fields of an `<Op>Errors` class: an error factory's name never starts with `_` and a letter.
const ERRORS_CODE_FIELD: &str = "_code";
const ERRORS_PARAMS_FIELD: &str = "_params";

// The members of an `<Op>Request` and the body member of an `<Op>Input`.
const INPUT_MEMBER: &str = "input";
const PRINCIPAL_MEMBER: &str = "principal";
const SCOPES_MEMBER: &str = "scopes";
const BODY_MEMBER: &str = "body";
const PAGE_ITEMS_MEMBER: &str = "items";

/// The attribute of a page class that lists its facts, read by the runtime.
const PAGE_FACTS_ATTRIBUTE: &str = "_FACTS";
const OBJECT_TYPE: &str = "object";
const NOT_AN_OBJECT_BODY: &str = "A response body that is not an object schema";
const NOT_AN_OBJECT_REQUEST_BODY: &str = "A request body that is not an object schema";
const ENDPOINTS_DOC: &str =
    "The handlers of these operations: each returns a declared success or error, or raises one.";

/// The Python type of each page fact a paging style reads from the handler.
const PAGE_FACT_TYPES: [(&str, &str); 5] = [
    ("nextCursor", "str"),
    ("previousCursor", "str"),
    ("nextSince", "str"),
    ("total", "int"),
    ("more", "bool"),
];

/// What the operations module reads.
#[derive(Debug, Clone, Copy)]
pub struct OperationTypesInput<'run> {
    /// The api's IR, with its input schemas.
    pub ir: &'run ContractIr,
    /// The Python names of the IR's schemas.
    pub names: &'run ApiNames,
    /// The names of the operation types.
    pub layout: &'run OperationTypesLayout,
    /// What the target adds to the request class of an operation, by operation id.
    pub request_additions: &'run IndexMap<String, RequestAddition>,
}

/// The `operations` module of the api `input` describes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn operation_types_module(
    input: &OperationTypesInput<'_>,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let mut emission = Emission {
        input,
        refusals,
        imports: vec![
            module_import("dataclasses", DATACLASSES_ALIAS),
            module_import("typing", TYPING_ALIAS),
            module_import("pydantic", PYDANTIC_ALIAS),
        ],
        items: Vec::new(),
        redacted_declared: false,
    };

    emission.errors();
    emission.credentials();

    for (index, operation) in input.ir.operations.iter().enumerate() {
        if let Some(names) = input.layout.operations.get(operation.id.as_str()) {
            let at = IrLocation::operation_location(index, operation.id.clone());

            emission.operation(operation, names, &at)?;
        }
    }

    emission.endpoints();

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!("The operation types of api '{}'.", input.ir.api.id)],
        import_groups: {
            let mut groups = python_import_groups(&emission.imports);

            groups.push(python_local_imports(&["schemas"], &[]));

            groups
        },
        items: emission.items,
    })
}

fn module_import(path: &str, alias: &str) -> Import {
    Import {
        path: path.to_owned(),
        alias: Some(alias.to_owned()),
        kind: ImportKind::Class,
    }
}

struct Emission<'run, 'input> {
    input: &'run OperationTypesInput<'input>,
    refusals: &'run mut Refusals,
    imports: Vec<Import>,
    items: Vec<Item>,
    redacted_declared: bool,
}

impl Emission<'_, '_> {
    fn declare(&mut self, declaration: Declaration) {
        self.items.push(Item::Declaration(declaration));
    }

    fn import(&mut self, path: &str, alias: &str) -> String {
        self.imports.push(module_import(path, alias));

        alias.to_owned()
    }

    fn errors(&mut self) {
        let layout = self.input.layout;
        let base = &layout.contract_error;
        let api = &self.input.ir.api.id;
        let class_var = |inner: &str| TypeUse::Named {
            name: format!("{TYPING_ALIAS}.ClassVar"),
            arguments: vec![TypeUse::named(inner)],
        };
        let init_message = Expression::Interpolated(vec![
            InterpolatedPart::Text("The declared error ".to_owned()),
            InterpolatedPart::Repr(this_member("CODE")),
            InterpolatedPart::Text(format!(" of api {}.", python_repr(api))),
        ]);
        let mut init_parameter = parameter(
            "params",
            Some(TypeUse::named(&format!("{PYDANTIC_ALIAS}.BaseModel")).nullable()),
        );

        init_parameter.default = Some(Expression::Null);

        self.declare(class_declaration(
            base,
            format!(
                "A declared error of api {}, raised by a handler.",
                python_repr(api)
            ),
            Vec::new(),
            vec![TypeUse::named("Exception")],
            vec![
                field("CODE", class_var("str"), None),
                field("STATUS", class_var("int"), None),
                Member::Method(method(
                    "__init__",
                    vec![init_parameter],
                    TypeUse::named("None"),
                    Some(vec![
                        super_init(vec![init_message]),
                        Statement::Assign {
                            target: this_member("params"),
                            value: Expression::Variable("params".to_owned()),
                        },
                    ]),
                )),
            ],
        ));

        for (code, class_name) in &layout.error_classes {
            let Some(error) = self.input.ir.errors.get(code.as_str()) else {
                self.refusals.inconsistent(
                    "error.undeclared",
                    &format!("The error '{code}' is not declared"),
                    &IrLocation::root().below(&["errors"]),
                );

                continue;
            };
            let mut members = vec![
                constant("CODE", None, Expression::StringLiteral(code.clone())),
                constant("STATUS", None, Expression::Integer(error.http.status)),
            ];

            if let Some(params) = self.params_class(code) {
                members.push(Member::Method(method(
                    "__init__",
                    vec![parameter("params", Some(TypeUse::named(&params)))],
                    TypeUse::named("None"),
                    Some(vec![super_init(vec![Expression::Variable(
                        "params".to_owned(),
                    )])]),
                )));
            }

            self.declare(class_declaration(
                class_name,
                format!("The error {}.", python_repr(code)),
                Vec::new(),
                vec![TypeUse::named(base)],
                members,
            ));
        }
    }

    fn params_class(&mut self, code: &str) -> Option<String> {
        let schema = self.input.ir.errors.get(code)?.params.as_ref()?;

        if let Some(name) = self.input.names.schema_classes.get(schema.as_str()) {
            return Some(format!("{SCHEMAS_ALIAS}.{name}"));
        }

        self.refusals.inconsistent(
            "error.params.missing",
            &format!("The params schema '{schema}' of error '{code}' is not an object"),
            &IrLocation::error_location(code).below(&["params"]),
        );

        None
    }

    fn credentials(&mut self) {
        let layout = self.input.layout;

        for (identity, credentials) in &layout.credentials {
            self.declare(credentials_class(
                frozen_keyword_dataclass(),
                identity,
                credentials,
            ));
        }
    }

    fn operation(
        &mut self,
        operation: &Operation,
        names: &OperationTypeNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        if let Some(scopes) = &names.scopes {
            self.scopes(operation, scopes)?;
        }

        self.input_class(operation, names, at);
        self.request(operation, names, at);

        if let Some(page) = &names.page {
            self.page(operation, page, at)?;
        }

        for index in 0..operation.responses.len() {
            self.response(operation, names, index, at);
        }

        self.typed_errors(operation, names);

        let alternatives: Vec<TypeUse> = names
            .responses
            .values()
            .chain([&names.errors])
            .map(|name| TypeUse::named(name))
            .collect();

        self.items.push(Item::Script(vec![Statement::TypeAlias {
            name: names.result.clone(),
            alternatives,
        }]));

        Ok(())
    }

    fn scopes(&mut self, operation: &Operation, class_name: &str) -> Result<(), TargetFailure> {
        let hooks = self.import("seampact.hooks", HOOKS_ALIAS);
        let mut members: Vec<Member> = Vec::new();

        for scope in &operation.scopes {
            let attribute = member_identifier(scope.scope.as_str(), None)?
                .unwrap_or_else(|| scope.scope.to_string());

            members.push(field(
                &attribute,
                TypeUse::named(&format!("{hooks}.ResolvedScope")),
                None,
            ));
        }

        self.declare(class_declaration(
            class_name,
            format!(
                "The scopes operation {} resolved, one per scope.",
                python_repr(operation.id.as_str())
            ),
            vec![frozen_keyword_dataclass()],
            Vec::new(),
            members,
        ));

        Ok(())
    }

    fn input_class(&mut self, operation: &Operation, names: &OperationTypeNames, at: &IrLocation) {
        let id = operation.id.as_str();
        let mut annotations: Vec<(&str, String)> = Vec::new();

        for (part, _) in INPUT_PARTS {
            let schema_id = input_schema_id(id, part);

            if let Some(class) = self.input.names.schema_classes.get(&schema_id) {
                annotations.push((part, format!("{SCHEMAS_ALIAS}.{class}")));
            }
        }

        if let Some(body) = &operation.input {
            let body_at = at.below(&["input", "schema"]);
            let written = self.type_of(&body.schema, &body_at, NOT_AN_OBJECT_REQUEST_BODY);

            annotations.push((BODY_MEMBER, written));
        }

        let mut members: Vec<Member> = annotations
            .iter()
            .map(|(part, annotation)| field(part, TypeUse::named(annotation), None))
            .collect();

        if annotations.iter().any(|(part, _)| *part == BODY_MEMBER) && self.is_signed(operation) {
            let listed: Vec<&str> = annotations.iter().map(|(part, _)| *part).collect();

            members.extend(self.redacted(&names.input, &listed, &[BODY_MEMBER]));
        }

        self.declare(class_declaration(
            &names.input,
            format!(
                "The input of operation {}, as its handler reads it.",
                python_repr(id)
            ),
            vec![frozen_keyword_dataclass()],
            Vec::new(),
            members,
        ));
    }

    fn request(&mut self, operation: &Operation, names: &OperationTypeNames, at: &IrLocation) {
        let mut members = vec![field(INPUT_MEMBER, TypeUse::named(&names.input), None)];
        let mut attributes: Vec<&str> = vec![INPUT_MEMBER];
        let principal = self.principal(operation, at);

        if let Some(principal) = principal {
            members.push(field(PRINCIPAL_MEMBER, principal, None));
            attributes.push(PRINCIPAL_MEMBER);
        }

        if let Some(scopes) = &names.scopes {
            members.push(field(SCOPES_MEMBER, TypeUse::named(scopes), None));
            attributes.push(SCOPES_MEMBER);
        }

        if let Some(addition) = self.input.request_additions.get(operation.id.as_str()) {
            members.extend(addition.methods.iter().cloned().map(Member::Method));
            self.imports.extend(addition.imports.iter().cloned());
        }

        if attributes.len() > 1 {
            members.extend(self.redacted(
                &names.request,
                &attributes,
                &[PRINCIPAL_MEMBER, SCOPES_MEMBER],
            ));
        }

        self.declare(class_declaration(
            &names.request,
            format!(
                "What the handler of operation {} reads: its input and who is calling.",
                python_repr(operation.id.as_str())
            ),
            vec![frozen_keyword_dataclass()],
            Vec::new(),
            members,
        ));
    }

    fn is_signed(&self, operation: &Operation) -> bool {
        match &operation.access {
            Access::Identity(access) => self.is_signed_identity(access.identity.as_str()),
            Access::Optional(access) => self.is_signed_identity(access.identity.as_str()),
            _ => false,
        }
    }

    fn is_signed_identity(&self, identity: &str) -> bool {
        matches!(
            self.input.ir.identities.get(identity),
            Some(Identity::Signed(_))
        )
    }

    // Who is calling and a signed body are printed `[redacted]`.
    fn redacted(
        &mut self,
        class_name: &str,
        attributes: &[&str],
        redacted: &[&str],
    ) -> Vec<Member> {
        if !self.redacted_declared {
            self.redacted_declared = true;
            self.declare(redacted_marker_class());
        }

        let abc = self.import("collections.abc", ABC_ALIAS);

        redacted_reprs(class_name, attributes, redacted, &abc)
    }

    fn principal(&mut self, operation: &Operation, at: &IrLocation) -> Option<TypeUse> {
        let (identity, is_optional) = match &operation.access {
            Access::Identity(access) => (access.identity.as_str(), false),
            Access::Optional(access) => (access.identity.as_str(), true),
            _ => return None,
        };
        let declared = match self.input.ir.identities.get(identity) {
            Some(Identity::Credential(credential)) => Some(&credential.principal),
            Some(Identity::Signed(signed)) => Some(&signed.principal),
            _ => None,
        };
        let Some(Principal::Schema(principal)) = declared else {
            self.refusals.waiting(
                "identity.principal",
                "A principal that is not one schema",
                &at.below(&["access"]),
                Delivery::Consumer,
            );

            return Some(TypeUse::named(OBJECT_TYPE));
        };
        let Some(name) = self
            .input
            .names
            .schema_classes
            .get(principal.schema.as_str())
        else {
            self.refusals.inconsistent(
                "principal.schema.missing",
                &format!("No object schema '{}'", principal.schema),
                at,
            );

            return Some(TypeUse::named(OBJECT_TYPE));
        };
        let written = TypeUse::named(&format!("{SCHEMAS_ALIAS}.{name}"));

        Some(if is_optional {
            written.nullable()
        } else {
            written
        })
    }

    fn response(
        &mut self,
        operation: &Operation,
        names: &OperationTypeNames,
        index: usize,
        at: &IrLocation,
    ) {
        let Some(response) = operation.responses.get(index) else {
            return;
        };
        let Some(class_name) = names.responses.get(&response.status) else {
            return;
        };
        let doc = format!(
            "The {} reply of operation {}.",
            response.status,
            python_repr(operation.id.as_str())
        );
        let Some(body_type) = &response.body else {
            if response.shape != ResponseShape::Empty {
                self.refusals.inconsistent(
                    "response.body.missing",
                    "A response with a shape has no body",
                    at,
                );
            }

            self.declare(class_declaration(
                class_name,
                doc,
                vec![frozen_dataclass()],
                Vec::new(),
                Vec::new(),
            ));

            return;
        };
        let body_at = at.below_index("responses", index).below(&["body"]);
        let written = self.type_of(body_type, &body_at, NOT_AN_OBJECT_BODY);
        let body = match (&response.shape, &names.page) {
            (&ResponseShape::Table, _) => generic(
                "dict",
                vec![TypeUse::named("str"), TypeUse::named(&written)],
            ),
            (&ResponseShape::List, _) => generic("list", vec![TypeUse::named(&written)]),
            (&ResponseShape::Page, Some(page)) => TypeUse::named(page),
            _ => TypeUse::named(&written),
        };

        self.declare(class_declaration(
            class_name,
            doc,
            vec![frozen_dataclass()],
            Vec::new(),
            vec![field(BODY_MEMBER, body, None)],
        ));
    }

    // The class of an object schema body; anything else is refused and written `object`.
    fn type_of(&mut self, type_use: &IrTypeUse, at: &IrLocation, description: &str) -> String {
        let name = match KnownTypeUseRef::try_from(type_use) {
            Ok(KnownTypeUseRef::Ref(reference)) => self
                .input
                .names
                .schema_classes
                .get(reference.schema.as_str()),
            _ => None,
        };

        if let Some(name) = name {
            return format!("{SCHEMAS_ALIAS}.{name}");
        }

        self.refusals
            .waiting("body.kind", description, at, Delivery::Consumer);

        OBJECT_TYPE.to_owned()
    }

    fn page(
        &mut self,
        operation: &Operation,
        class_name: &str,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let page_response = operation
            .responses
            .iter()
            .find(|response| response.shape == ResponseShape::Page);
        let item = match page_response.and_then(|response| response.body.as_ref()) {
            Some(body) => self.type_of(body, &at.below(&["responses"]), NOT_AN_OBJECT_BODY),
            None => OBJECT_TYPE.to_owned(),
        };
        let mut members = vec![field(
            PAGE_ITEMS_MEMBER,
            generic("list", vec![TypeUse::named(&item)]),
            None,
        )];
        let mut facts: Vec<(String, String)> =
            vec![(PAGE_ITEMS_MEMBER.to_owned(), PAGE_ITEMS_MEMBER.to_owned())];
        let style_id = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref());
        let style = style_id.and_then(|id| self.input.ir.pagings.get(id.as_str()));

        match style {
            None => self.refusals.inconsistent(
                "paging.style.undeclared",
                "The paging style is not declared",
                &at.below(&["paging"]),
            ),
            Some(style) => {
                for member in &style.handler_result {
                    let fact_at = at.below(&["paging", "style"]);

                    if let Some(written) = self.page_fact(member.as_str(), &mut facts, &fact_at)? {
                        members.push(written);
                    }
                }
            }
        }

        let table = Expression::Map(
            facts
                .iter()
                .map(|(attribute, fact)| {
                    (
                        Expression::StringLiteral(attribute.clone()),
                        Expression::StringLiteral(fact.clone()),
                    )
                })
                .collect(),
        );

        members.push(constant(
            PAGE_FACTS_ATTRIBUTE,
            Some(TypeUse::Named {
                name: format!("{TYPING_ALIAS}.ClassVar"),
                arguments: vec![generic(
                    "dict",
                    vec![TypeUse::named("str"), TypeUse::named("str")],
                )],
            }),
            table,
        ));

        self.declare(class_declaration(
            class_name,
            format!(
                "The page of operation {}: its items and the facts its paging style reads.",
                python_repr(operation.id.as_str())
            ),
            vec![frozen_keyword_dataclass()],
            Vec::new(),
            members,
        ));

        Ok(())
    }

    // The attribute of one page fact, entered in the page's fact table; a fact without an
    // attribute name of its own is refused by name.
    fn page_fact(
        &mut self,
        member: &str,
        facts: &mut Vec<(String, String)>,
        at: &IrLocation,
    ) -> Result<Option<Member>, TargetFailure> {
        let Some((_, fact_type)) = PAGE_FACT_TYPES.iter().find(|(known, _)| *known == member)
        else {
            self.refusals.waiting(
                "paging.handlerResult",
                &format!("The page fact '{member}'"),
                at,
                Delivery::LaterThanOneZero,
            );

            return Ok(None);
        };
        let attribute = member_identifier(member, None)?;
        let Some(attribute) =
            attribute.filter(|attribute| !facts.iter().any(|(known, _)| known == attribute))
        else {
            self.refusals.inconsistent(
                "paging.handlerResult.attribute",
                &format!(
                    "The page fact '{member}' has no attribute name of its own on the page class"
                ),
                at,
            );

            return Ok(None);
        };

        facts.push((attribute.clone(), member.to_owned()));

        Ok(Some(field(
            &attribute,
            TypeUse::named(fact_type).nullable(),
            Some(Expression::Null),
        )))
    }

    fn typed_errors(&mut self, operation: &Operation, names: &OperationTypeNames) {
        let layout = self.input.layout;
        let mut members = vec![
            field(ERRORS_CODE_FIELD, TypeUse::named("str"), None),
            field(
                ERRORS_PARAMS_FIELD,
                TypeUse::named(&format!("{PYDANTIC_ALIAS}.BaseModel")).nullable(),
                None,
            ),
        ];
        let mut listed: Vec<&str> = Vec::new();

        for error in &operation.errors {
            let code = error.code.as_str();
            let Some(factory) = layout.error_factories.get(code) else {
                continue;
            };

            if listed.contains(&code) {
                continue;
            }

            listed.push(code);

            let params = self.params_class(code);
            let mut parameters = vec![parameter("cls", None)];

            if let Some(params) = &params {
                parameters.push(parameter("params", Some(TypeUse::named(params))));
            }

            let params_value = match params {
                None => Expression::Null,
                Some(_) => Expression::Variable("params".to_owned()),
            };

            members.push(Member::Method(class_method(
                factory,
                parameters,
                TypeUse::named(&format!("{TYPING_ALIAS}.Self")),
                vec![Statement::Return(Some(Expression::New {
                    class: "cls".to_owned(),
                    arguments: vec![
                        Argument {
                            name: Some(ERRORS_CODE_FIELD.to_owned()),
                            value: Expression::StringLiteral(code.to_owned()),
                        },
                        Argument {
                            name: Some(ERRORS_PARAMS_FIELD.to_owned()),
                            value: params_value,
                        },
                    ],
                }))],
            )));
        }

        self.declare(class_declaration(
            &names.errors,
            format!(
                "A declared error of operation {}, returned by its handler instead of raised.",
                python_repr(operation.id.as_str())
            ),
            vec![frozen_keyword_dataclass()],
            Vec::new(),
            members,
        ));
    }

    fn endpoints(&mut self) {
        let layout = self.input.layout;
        let mut protocols: IndexMap<&str, Vec<Member>> = IndexMap::new();

        for operation in &self.input.ir.operations {
            let Some(names) = layout.operations.get(operation.id.as_str()) else {
                continue;
            };
            let abc = self.import("collections.abc", ABC_ALIAS);
            let awaitable = format!("{} | {abc}.Awaitable[{}]", names.result, names.result);

            protocols
                .entry(names.endpoints.as_str())
                .or_default()
                .push(Member::Method(handler_method(
                    &names.method,
                    &names.request,
                    &awaitable,
                )));
        }

        for (endpoints, members) in protocols {
            self.declare(Declaration {
                kind: DeclarationKind::Interface,
                ..class_declaration(
                    endpoints,
                    ENDPOINTS_DOC.to_owned(),
                    Vec::new(),
                    vec![TypeUse::named(&format!("{TYPING_ALIAS}.Protocol"))],
                    members,
                )
            });
        }
    }
}

// `def method(self, request: Request, /) -> Awaitable: ...`
fn handler_method(name: &str, request: &str, returns: &str) -> Method {
    method(
        name,
        vec![
            parameter("request", Some(TypeUse::named(request))),
            parameter("/", None),
        ],
        TypeUse::named(returns),
        None,
    )
}

fn generic(name: &str, arguments: Vec<TypeUse>) -> TypeUse {
    TypeUse::Named {
        name: name.to_owned(),
        arguments,
    }
}

fn this_member(name: &str) -> Expression {
    Expression::Member {
        target: Box::new(Expression::This),
        name: name.to_owned(),
    }
}

// `super().__init__(arguments)`
fn super_init(arguments: Vec<Expression>) -> Statement {
    Statement::Expression(Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(Expression::Call {
                callee: Box::new(Expression::Name("super".to_owned())),
                arguments: Vec::new(),
            }),
            name: "__init__".to_owned(),
        }),
        arguments: arguments.into_iter().map(Argument::positional).collect(),
    })
}
