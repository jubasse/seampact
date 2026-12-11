//! The `drf` module of an api: one serializer per operation input and per object schema it
//! reads, its fields built in `get_fields()` so none shadows a serializer attribute such as
//! `data`, `errors` or `fields`; the api's base view and exception handler; one function per
//! resource that builds its handlers and checks them against the resource's protocol; one
//! `APIView` per contract path, with one method per operation of the path, which admits the
//! request, builds the typed request and replies with the handler's result.

use std::collections::{BTreeSet, HashMap};

use seampact_code_model::{
    Argument, CallSplit, Expression, Member, Method, NameCase, NameClaims, PYTHON, SourceFile,
    Statement, TypeUse, access_identity, identifier_of, principal_schema,
};
use seampact_diagnostics::InternalError;
use seampact_family_django::ContractPath;
use seampact_family_python::{
    ABC_ALIAS, ApiNames, RulesMode, TYPING_ALIAS, call, class_declaration, constant,
    credentials_dictionary, generic, member_identifier, method, parameter, part_attributes,
};
use seampact_ir::{
    ContractIr, IdentityId, KnownSchemaRef, KnownTypeUseRef, ObjectSchema, Operation, Param,
    TypeUse as IrTypeUse,
};
use seampact_naming::Role;
use seampact_plan::server_forms::{Refusals, handler_headers};
use seampact_target::{CodeLanguage, IrLocation, TargetFailure};

use crate::api_layout::{DrfLayout, OperationNames};
use crate::module_parts::ModuleParts;
use crate::serializer_fields::{Presence, SerializerFields, schema_serializer};

const OPERATIONS_MODULE: &str = ".operations";
const OPERATIONS_ALIAS: &str = "_operations";
const SCHEMAS_MODULE: &str = ".schemas";
const SCHEMAS_ALIAS: &str = "_schemas";
const CONTRACT_MODULE: &str = ".contract";
const CONTRACT_ALIAS: &str = "_contract";
const RUNTIME_MODULE: &str = "seampact.drf.runtime";
const RUNTIME_ALIAS: &str = "_drf_runtime";
const DJANGO_RUNTIME_MODULE: &str = "seampact.django.runtime";
const DJANGO_RUNTIME_ALIAS: &str = "_django_runtime";
const HTTP_MODULE: &str = "django.http";
const HTTP_ALIAS: &str = "_http";
const REQUEST_MODULE: &str = "rest_framework.request";
const REQUEST_ALIAS: &str = "_request";
const SERIALIZER_SUFFIX: &str = "Serializer";
const VIEW_SEGMENT: &str = "view";
const OBJECT_TYPE: &str = "object";

/// The `drf` module of the api `ir` describes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold or a bound that is not a decimal.
pub(crate) fn drf_module(
    input: &DrfModuleInput<'_>,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let ir = input.ir;
    let mut parts = ModuleParts::new(refusals);
    let fields = SerializerFields::new(&mut parts, input.names, input.rules);
    let runtime = parts.imported(RUNTIME_MODULE, RUNTIME_ALIAS);
    let operations = parts.imported(OPERATIONS_MODULE, OPERATIONS_ALIAS);
    let mut emission = Emission {
        input,
        parts,
        fields,
        runtime,
        operations,
        claims: NameClaims::new(NameCase::Sensitive, CodeLanguage::Python),
        request_serializers: BTreeSet::new(),
    };

    for schema_id in read_schemas(ir) {
        emission.schema_serializer_block(&schema_id)?;
    }

    for (index, operation) in ir.operations.iter().enumerate() {
        if let Some(names) = input.layout.operations.get(operation.id.as_str()) {
            let at = IrLocation::operation_location(index, operation.id.clone());

            emission.input_serializers(operation, names, &at)?;
        }
    }

    emission.base_view();

    for owner in input.layout.owners.values() {
        emission.handlers_builder(&owner.key, &owner.protocol);
    }

    for contract_path in input.paths {
        emission.view(contract_path)?;
    }

    Ok(emission.parts.into_source_file(format!(
        "The DRF placement of api '{}': its serializers, views and exception handler.",
        ir.api.id
    )))
}

/// What the `drf` module reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DrfModuleInput<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) names: &'run ApiNames,
    pub(crate) layout: &'run DrfLayout,
    pub(crate) paths: &'run [ContractPath],
    pub(crate) rules: RulesMode,
}

struct Emission<'run, 'parts> {
    input: &'run DrfModuleInput<'run>,
    parts: ModuleParts<'parts>,
    fields: SerializerFields<'run>,
    runtime: String,
    operations: String,
    claims: NameClaims,
    request_serializers: BTreeSet<String>,
}

impl Emission<'_, '_> {
    fn claim(&mut self, name: &str, at: &IrLocation) -> String {
        self.claims
            .claim(name, "a class of the drf module", at, self.parts.refusals);

        name.to_owned()
    }

    fn schema_serializer_block(&mut self, schema_id: &str) -> Result<(), TargetFailure> {
        let ir = self.input.ir;
        let at = IrLocation::schema_location(schema_id);
        let Some(schema) =
            ir.schemas
                .get(schema_id)
                .and_then(|schema| match KnownSchemaRef::try_from(schema) {
                    Ok(KnownSchemaRef::Object(object)) => Some(object),
                    _ => None,
                })
        else {
            return Ok(());
        };
        let members = self.input.names.members.get(schema_id);
        let mut fields: Vec<(Expression, Expression)> = Vec::new();

        for (index, member) in schema.properties.iter().enumerate() {
            let Some(attribute) = members.and_then(|named| named.get(&member.name)) else {
                continue;
            };
            let place = at.below_index("properties", index).below(&["type"]);
            let field = self.fields.field(
                &mut self.parts,
                &member.r#type,
                Presence {
                    required: !member.optional,
                    nullable: member.nullable,
                },
                &place,
            )?;

            fields.push((Expression::StringLiteral(attribute.clone()), field));
        }

        if let Some(serializer) = schema_serializer(self.input.names, schema_id) {
            let name = self.claim(&serializer, &at);

            self.serializer(&name, &format!("schema '{schema_id}'"), fields);
        }

        Ok(())
    }

    fn serializer(&mut self, name: &str, subject: &str, fields: Vec<(Expression, Expression)>) {
        let get_fields = method(
            "get_fields",
            Vec::new(),
            TypeUse::named(&format!("{}.SerializerFields", self.runtime)),
            Some(vec![Statement::Return(Some(
                Expression::DictionaryOnePerLine(fields),
            ))]),
        );

        self.parts.declare(class_declaration(
            name,
            format!("The fields of {subject}, built in get_fields()."),
            Vec::new(),
            vec![TypeUse::named(&format!(
                "{}.ContractSerializer",
                self.runtime
            ))],
            vec![Member::Method(get_fields)],
        ));
    }

    fn input_serializers(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let mut parts: Vec<(Expression, Expression)> = Vec::new();
        let params_at = at.below(&["params"]);
        let headers = handler_headers(operation);
        let path: Vec<&Param> = operation.params.path.iter().collect();
        let query: Vec<&Param> = operation.params.query.iter().collect();

        for (part, part_name, params, ir_part) in [
            ("path", &names.path, &path, "path"),
            ("query", &names.query, &query, "query"),
            ("headers", &names.headers, &headers, "header"),
        ] {
            let Some(part_name) = part_name else {
                continue;
            };
            let serializer = self.claim(&format!("{part_name}{SERIALIZER_SUFFIX}"), at);
            let fields = self.params(params, &params_at.below(&[ir_part]))?;

            self.serializer(
                &serializer,
                &format!("the {part} of operation '{}'", operation.id),
                fields,
            );
            parts.push((
                Expression::StringLiteral(part.to_owned()),
                split_call(&serializer, Vec::new()),
            ));
        }

        if let Some(input) = &operation.input {
            let body = self.fields.field(
                &mut self.parts,
                &input.schema,
                Presence {
                    required: true,
                    nullable: false,
                },
                &at.below(&["input", "schema"]),
            )?;

            parts.push((Expression::StringLiteral("body".to_owned()), body));
        }

        if !parts.is_empty() {
            let serializer = self.claim(&format!("{}{SERIALIZER_SUFFIX}", names.request), at);

            self.serializer(
                &serializer,
                &format!("the input of operation '{}'", operation.id),
                parts,
            );
            self.request_serializers.insert(operation.id.to_string());
        }

        Ok(())
    }

    fn params(
        &mut self,
        params: &[&Param],
        at: &IrLocation,
    ) -> Result<Vec<(Expression, Expression)>, TargetFailure> {
        let mut fields: Vec<(Expression, Expression)> = Vec::new();

        for (index, param, attribute) in part_attributes(params, at, self.parts.refusals)? {
            let field = self.fields.field(
                &mut self.parts,
                &param.r#type,
                Presence {
                    required: param.required,
                    nullable: false,
                },
                &at.at_index(index).below(&["type"]),
            )?;

            fields.push((Expression::StringLiteral(attribute), field));
        }

        Ok(fields)
    }

    fn base_view(&mut self) {
        let http = self.parts.imported(HTTP_MODULE, HTTP_ALIAS);
        let abc = self.parts.imported("collections.abc", ABC_ALIAS);
        let api = self.input.ir.api.id.clone();
        let runtime = self.runtime.clone();
        let mut handler = Method {
            doc: vec![
                "The exception handler of the contract views, never the app's EXCEPTION_HANDLER."
                    .to_owned(),
            ],
            parameters: vec![
                parameter("exception", Some(TypeUse::named("Exception"))),
                parameter(
                    "context",
                    Some(generic(
                        &format!("{abc}.Mapping"),
                        vec![TypeUse::named("str"), TypeUse::named(OBJECT_TYPE)],
                    )),
                ),
            ],
            returns: Some(TypeUse::named(&format!("{http}.HttpResponseBase")).nullable()),
            ..Method::new("contract_exception_handler")
        };

        handler.body = Some(vec![Statement::Return(Some(call(
            &format!("{runtime}.contract_exception_reply"),
            vec![
                Expression::StringLiteral(api.clone()),
                Expression::Variable("exception".to_owned()),
                Expression::Variable("context".to_owned()),
            ],
        )))]);
        self.parts.define(handler);

        let base_view = self.claim(
            &format!("{}View", self.input.layout.api_class),
            &IrLocation::root().below(&["api", "name"]),
        );
        let contract = self.parts.imported(CONTRACT_MODULE, CONTRACT_ALIAS);
        let mut members = vec![
            constant("api", None, Expression::StringLiteral(api.clone())),
            constant(
                "contract",
                None,
                Expression::Name(format!("{contract}.CONTRACT")),
            ),
        ];

        members.extend(self.credentials_types());
        members.push(Member::Method(method(
            "get_exception_handler",
            Vec::new(),
            TypeUse::named(&format!("{runtime}.ExceptionHandler")),
            Some(vec![Statement::Return(Some(Expression::Name(
                "contract_exception_handler".to_owned(),
            )))]),
        )));
        self.parts.declare(class_declaration(
            &base_view,
            format!("The base of the contract views of api '{api}'."),
            Vec::new(),
            vec![TypeUse::named(&format!("{runtime}.ContractView"))],
            members,
        ));
    }

    // The generated credentials class of each identity, by identity, and its attribute per
    // scheme id.
    fn credentials_types(&mut self) -> Option<Member> {
        let credentials = &self.input.layout.credentials;

        if credentials.is_empty() {
            return None;
        }

        let typing = self.parts.imported("typing", TYPING_ALIAS);
        let abc = self.parts.imported("collections.abc", ABC_ALIAS);
        let mapping = generic(
            &format!("{abc}.Mapping"),
            vec![
                TypeUse::named("str"),
                TypeUse::named(&format!("{}.CredentialsType", self.runtime)),
            ],
        );

        Some(constant(
            "credentials",
            Some(generic(&format!("{typing}.ClassVar"), vec![mapping])),
            credentials_dictionary(&self.runtime, &format!("{}.", self.operations), credentials),
        ))
    }

    fn handlers_builder(&mut self, key: &str, protocol: &str) {
        let http = self.parts.imported(HTTP_MODULE, HTTP_ALIAS);
        let django_runtime = self
            .parts
            .imported(DJANGO_RUNTIME_MODULE, DJANGO_RUNTIME_ALIAS);
        let api = Expression::StringLiteral(self.input.ir.api.id.clone());
        let resource = Expression::StringLiteral(key.to_owned());
        let protocol_type = format!("{}.{protocol}", self.operations);
        let built = || Expression::Variable("built".to_owned());
        let mismatch = split_call(
            &format!("{django_runtime}.HandlersMismatchError"),
            vec![
                api.clone(),
                resource.clone(),
                Expression::StringLiteral(protocol.to_owned()),
                built(),
            ],
        );

        self.parts.define(Method {
            parameters: vec![parameter(
                "request",
                Some(TypeUse::named(&format!("{http}.HttpRequest"))),
            )],
            returns: Some(TypeUse::named(&protocol_type)),
            body: Some(vec![
                Statement::Assign {
                    target: built(),
                    value: call(
                        &format!("{django_runtime}.built_handlers"),
                        vec![api, resource, Expression::Variable("request".to_owned())],
                    ),
                },
                Statement::BlankLine,
                Statement::If {
                    condition: call(
                        "isinstance",
                        vec![built(), Expression::Name(protocol_type.clone())],
                    ),
                    then: vec![Statement::Return(Some(built()))],
                    otherwise: Vec::new(),
                },
                Statement::BlankLine,
                Statement::Throw(mismatch),
            ]),
            ..Method::new(format!("_{key}_handlers"))
        });
    }

    fn view(&mut self, contract_path: &ContractPath) -> Result<(), TargetFailure> {
        let first = operation_of(self.input.ir, contract_path.first().operation_id.as_str())?;
        let name = view_class(first)?;
        let mut members: Vec<Member> = Vec::new();

        for entry in contract_path.entries() {
            let operation = operation_of(self.input.ir, entry.operation_id.as_str())?;
            let Some(names) = self.input.layout.operations.get(operation.id.as_str()) else {
                continue;
            };
            let Some(http_method) = entry.methods.first() else {
                return Err(InternalError::new(format!(
                    "the route of operation '{}' serves no method",
                    operation.id
                ))
                .into());
            };

            members.push(Member::Method(self.view_method(
                &http_method.to_lowercase(),
                operation,
                names,
            )?));
        }

        let class_name = self.claim(&name, &IrLocation::root().below(&["operations"]));

        self.parts.declare(class_declaration(
            &class_name,
            format!(
                "The contract path `{}`.",
                contract_path.first().contract_path
            ),
            Vec::new(),
            vec![TypeUse::named(&format!(
                "{}View",
                self.input.layout.api_class
            ))],
            members,
        ));

        Ok(())
    }

    fn view_method(
        &mut self,
        http_method: &str,
        operation: &Operation,
        names: &OperationNames,
    ) -> Result<Method, TargetFailure> {
        let http = self.parts.imported(HTTP_MODULE, HTTP_ALIAS);
        let request = self.parts.imported(REQUEST_MODULE, REQUEST_ALIAS);
        let mut arguments = vec![named("input", self.input_expression(operation, names))];

        if let Some(access) = access_identity(operation) {
            let reader = if access.optional {
                "optional_principal"
            } else {
                "principal"
            };
            let principal = self.principal_class(access.identity);

            arguments.push(named(
                "principal",
                call(
                    &format!("admission.{reader}"),
                    vec![Expression::Name(principal)],
                ),
            ));
        }

        if let Some(scopes) = &names.scopes {
            let mut checks: Vec<Argument> = Vec::new();

            for scope in &operation.scopes {
                if let Some(attribute) = member_identifier(scope.scope.as_str(), None)? {
                    checks.push(named(
                        &attribute,
                        call(
                            "admission.scope",
                            vec![Expression::StringLiteral(scope.scope.to_string())],
                        ),
                    ));
                }
            }

            arguments.push(named(
                "scopes",
                split_call_with(&format!("{}.{scopes}", self.operations), checks),
            ));
        }

        let handler = format!("_{}_handlers(request).{}", names.owner.key, names.method);
        let reply = split_call(
            "admission.reply",
            vec![call(
                &handler,
                vec![Expression::Variable("contract_request".to_owned())],
            )],
        );

        Ok(Method {
            parameters: vec![
                parameter(
                    "request",
                    Some(TypeUse::named(&format!("{request}.Request"))),
                ),
                parameter("**path", Some(TypeUse::named("str"))),
            ],
            returns: Some(TypeUse::named(&format!("{http}.HttpResponseBase"))),
            body: Some(vec![
                Statement::Assign {
                    target: Expression::Variable("admission".to_owned()),
                    value: Expression::Call {
                        callee: Box::new(Expression::Member {
                            target: Box::new(Expression::This),
                            name: "admit".to_owned(),
                        }),
                        arguments: vec![
                            Argument::positional(Expression::Variable("request".to_owned())),
                            Argument::positional(Expression::StringLiteral(
                                operation.id.to_string(),
                            )),
                        ],
                    },
                },
                Statement::Assign {
                    target: Expression::Variable("contract_request".to_owned()),
                    value: split_call_with(
                        &format!("{}.{}", self.operations, names.request),
                        arguments,
                    ),
                },
                Statement::BlankLine,
                Statement::Return(Some(reply)),
            ]),
            ..Method::new(http_method)
        })
    }

    fn input_expression(&self, operation: &Operation, names: &OperationNames) -> Expression {
        let input_type = Expression::Name(format!("{}.{}", self.operations, names.input));

        if !self.request_serializers.contains(operation.id.as_str()) {
            return split_call("admission.empty_input", vec![input_type]);
        }

        split_call(
            "admission.input",
            vec![
                Expression::Name(format!("{}{SERIALIZER_SUFFIX}", names.request)),
                input_type,
            ],
        )
    }

    fn principal_class(&mut self, identity: &IdentityId) -> String {
        let name = principal_schema(self.input.ir, identity)
            .and_then(|schema| self.input.names.schema_classes.get(schema.as_str()));

        match name {
            Some(name) => format!(
                "{}.{name}",
                self.parts.imported(SCHEMAS_MODULE, SCHEMAS_ALIAS)
            ),
            None => OBJECT_TYPE.to_owned(),
        }
    }
}

/// The view class of one operation's contract path.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub(crate) fn view_class(operation: &Operation) -> Result<String, TargetFailure> {
    let mut segments = operation.name.segments.clone();

    segments.push(VIEW_SEGMENT.to_owned());

    identifier_of(&PYTHON, &segments, Role::Schema, None)
}

fn operation_of<'ir>(
    ir: &'ir ContractIr,
    operation_id: &str,
) -> Result<&'ir Operation, TargetFailure> {
    ir.operations
        .iter()
        .find(|operation| operation.id.as_str() == operation_id)
        .ok_or_else(|| {
            InternalError::new(format!("the IR holds no operation '{operation_id}'")).into()
        })
}

// The object schemas an operation input reads, directly or through members, sorted by id.
fn read_schemas(ir: &ContractIr) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<&IrTypeUse> = ir
        .operations
        .iter()
        .filter_map(|operation| operation.input.as_ref().map(|input| &input.schema))
        .collect();
    let objects: HashMap<&str, &ObjectSchema> = ir
        .schemas
        .iter()
        .filter_map(
            |(schema_id, schema)| match KnownSchemaRef::try_from(schema) {
                Ok(KnownSchemaRef::Object(object)) => Some((schema_id.as_str(), object)),
                _ => None,
            },
        )
        .collect();

    while let Some(type_use) = pending.pop() {
        match KnownTypeUseRef::try_from(type_use) {
            Ok(KnownTypeUseRef::Array(array)) => pending.push(&array.items),
            Ok(KnownTypeUseRef::Ref(reference)) => {
                let schema_id = reference.schema.as_str();

                if found.contains(schema_id) {
                    continue;
                }

                if let Some(object) = objects.get(schema_id) {
                    found.insert(schema_id.to_owned());
                    pending.extend(object.properties.iter().map(|member| &member.r#type));
                }
            }
            _ => {}
        }
    }

    found
}

// A call whose arguments one per line when it does not fit, as `ruff format` keeps it.
fn split_call(callee: &str, arguments: Vec<Expression>) -> Expression {
    split_call_with(
        callee,
        arguments.into_iter().map(Argument::positional).collect(),
    )
}

fn split_call_with(callee: &str, arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(Expression::Name(callee.to_owned())),
        arguments,
        split: CallSplit::Explode,
    }
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}
