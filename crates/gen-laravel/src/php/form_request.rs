//! The `FormRequest` of each operation (`FormRequests.php`): `authorize()` fails closed unless
//! the access middleware marked the request for this operation, `validationData()` is the
//! boundary's decoded input with every wire name escaped, and `rules()` holds the operation's
//! rules, which `contractRules()` builds over an input tree; `forTest()` builds an admitted
//! request for a unit test that calls the handler directly.

use seampact_code_model::{
    Declaration, Expression, Method, Modifier, OperationNames, PHP_LARAVEL, PhpClassFile,
    Statement, TypeUse, Visibility, call_on, class_constant, class_declaration, class_members,
    doc_lines, dumped, identity_of, instance, member_identifier_of, member_of, method, parameter,
    public_constant, self_constant, static_call, variable,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{Access, ContractIr, Operation};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::RulesMode;
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::plan_operation_rules;
use crate::php::names::LaravelNames;
use crate::php::rule_expressions::{native_names_array, rules_array};

const FORM_REQUEST: &str = "Illuminate\\Foundation\\Http\\FormRequest";
const VALIDATOR: &str = "Illuminate\\Contracts\\Validation\\Validator";
const API_CONSTANT: &str = "API";
const OPERATION_ID_CONSTANT: &str = "OPERATION_ID";
const NATIVE_NAMES_CONSTANT: &str = "NATIVE_RULE_NAMES";
const LOGIC_EXCEPTION: &str = "\\LogicException";
const SELF_TYPE: &str = "self";
const ARRAY_TYPE: &str = "array";

/// What the request of one operation is built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormRequestInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The names of the api's classes.
    pub names: &'run LaravelNames,
    /// Whose value rules the request uses.
    pub mode: RulesMode,
    /// The operation.
    pub operation: &'run Operation,
    /// Where the operation is in the IR.
    pub at: &'run IrLocation,
}

/// The `FormRequest` of the operation, and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation with no names, a runtime class the runtime lacks
/// and a type use no rule exists for.
pub(crate) fn form_request_declaration(
    input: &FormRequestInput<'_>,
    refusals: &mut Refusals,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let operation = input.operation;
    let operation_id = operation.id.as_str();
    let operation_names = input.names.layout.operation(operation_id).ok_or_else(|| {
        InternalError::new(format!("The operation '{operation_id}' has no names."))
    })?;
    let mut file = PhpClassFile::new(&PHP_LARAVEL, input.names.request(operation_id)?);
    let extends = file.type_name(FORM_REQUEST);
    let mut declaration = class_declaration(
        file.short_name(),
        vec![format!(
            "The request of operation '{operation_id}': its access mark and its validation rules."
        )],
        vec![Modifier::Final],
    );

    declaration.extends = vec![TypeUse::named(&extends)];

    let plan = plan_operation_rules(input.ir, input.mode, operation, input.at, refusals)?;
    let rules = rules_array(&plan, &mut file, input.names)?;
    let constants = vec![
        public_constant(
            API_CONSTANT,
            Vec::new(),
            dumped(input.ir.api.id.as_str()),
        ),
        public_constant(OPERATION_ID_CONSTANT, Vec::new(), dumped(operation_id)),
        public_constant(
            NATIVE_NAMES_CONSTANT,
            vec![
                "Laravel's own rules on each attribute, by the name `failed()` gives, and the contract rule each one checks."
                    .to_owned(),
            ],
            native_names_array(&plan),
        ),
    ];
    let writer = RequestWriter {
        input,
        operation_names,
    };
    let mut methods = writer.core_methods(&mut file)?;

    methods.extend(writer.contract_steps(&mut file)?);
    methods.extend(writer.handler_access(&mut file)?);
    methods.push(writer.contract_rules(&mut file, rules)?);
    declaration.members = class_members(constants, methods);

    Ok((file, declaration))
}

struct RequestWriter<'run> {
    input: &'run FormRequestInput<'run>,
    operation_names: &'run OperationNames,
}

impl RequestWriter<'_> {
    fn runtime_class(
        &self,
        file: &mut PhpClassFile,
        simple_name: &str,
    ) -> Result<String, TargetFailure> {
        Ok(file.name(&self.input.names.runtime(simple_name)?))
    }

    // `BoundaryState::required($this, self::API)`: who is calling, read from the boundary state
    // of this api, never from the wire input.
    fn boundary_state(&self, file: &mut PhpClassFile) -> Result<Expression, TargetFailure> {
        let state = self.runtime_class(file, "BoundaryState")?;

        Ok(static_call(
            &state,
            "required",
            vec![Expression::This, self_constant(API_CONSTANT)],
        ))
    }

    fn core_methods(&self, file: &mut PhpClassFile) -> Result<Vec<Method>, TargetFailure> {
        let mark = self.runtime_class(file, "BoundaryMark")?;
        let tree = self.runtime_class(file, "InputTree")?;
        let input_tree = || {
            static_call(
                &tree,
                "of",
                vec![Expression::This, self_constant(API_CONSTANT)],
            )
        };
        let mark_assertion = static_call(
            &mark,
            "assertMarked",
            vec![
                Expression::This,
                self_constant(API_CONSTANT),
                self_constant(OPERATION_ID_CONSTANT),
            ],
        );

        Ok(vec![
            method(
                "authorize",
                Visibility::Public,
                Vec::new(),
                Vec::new(),
                Some(TypeUse::named("bool")),
                Some(vec![
                    Statement::Expression(mark_assertion),
                    Statement::BlankLine,
                    Statement::Return(Some(Expression::Boolean(true))),
                ]),
            ),
            method(
                "validationData",
                Visibility::Public,
                doc_lines("@return array<string, mixed>"),
                Vec::new(),
                Some(TypeUse::named(ARRAY_TYPE)),
                Some(vec![Statement::Return(Some(call_on(
                    input_tree(),
                    "validationData",
                    Vec::new(),
                )))]),
            ),
            method(
                "rules",
                Visibility::Public,
                doc_lines("@return array<string, list<mixed>>"),
                Vec::new(),
                Some(TypeUse::named(ARRAY_TYPE)),
                Some(vec![Statement::Return(Some(static_call(
                    SELF_TYPE,
                    "contractRules",
                    vec![input_tree()],
                )))]),
            ),
        ])
    }

    // Steps 6 to 8: a failed validation is the contract's 400, a passed one runs step 7 and
    // builds the typed input.
    fn contract_steps(&self, file: &mut PhpClassFile) -> Result<Vec<Method>, TargetFailure> {
        let form_steps = self.runtime_class(file, "FormSteps")?;
        let state = self.runtime_class(file, "BoundaryState")?;
        let input_class = file.name(&self.operation_names.input);
        let validator_type = TypeUse::named(&file.type_name(VALIDATOR));
        let input_type = TypeUse::named(&file.type_name(&self.operation_names.input));
        let failed = static_call(
            &form_steps,
            "failed",
            vec![
                Expression::This,
                self_constant(API_CONSTANT),
                variable("validator"),
                self_constant(NATIVE_NAMES_CONSTANT),
            ],
        );
        let passed = static_call(
            &form_steps,
            "passed",
            vec![Expression::This, self_constant(API_CONSTANT)],
        );
        let required = static_call(
            &state,
            "required",
            vec![Expression::This, self_constant(API_CONSTANT)],
        );
        let missing_input = Expression::Throw(Box::new(instance(
            LOGIC_EXCEPTION,
            vec![seampact_code_model::Argument::positional(
                Expression::Concat(vec![
                    dumped("seampact: the input of operation "),
                    self_constant(OPERATION_ID_CONSTANT),
                    dumped(" was not validated."),
                ]),
            )],
        )));

        Ok(vec![
            method(
                "failedValidation",
                Visibility::Protected,
                Vec::new(),
                vec![parameter("validator", Some(validator_type))],
                Some(TypeUse::named("never")),
                Some(vec![Statement::Throw(failed)]),
            ),
            method(
                "passedValidation",
                Visibility::Protected,
                Vec::new(),
                Vec::new(),
                Some(TypeUse::named("void")),
                Some(vec![Statement::Expression(passed)]),
            ),
            method(
                "contractInput",
                Visibility::Public,
                doc_lines("The validated input of the operation, typed."),
                Vec::new(),
                Some(input_type),
                Some(vec![
                    Statement::Assign {
                        target: variable("input"),
                        value: member_of(required, "contractInput"),
                    },
                    Statement::BlankLine,
                    Statement::Return(Some(Expression::Conditional {
                        condition: Box::new(Expression::InstanceOf {
                            value: Box::new(variable("input")),
                            class: input_class,
                        }),
                        then: Box::new(variable("input")),
                        otherwise: Box::new(missing_input),
                    })),
                ]),
            ),
        ])
    }

    // Who is calling: the principal, the scopes, and the request a unit test builds.
    fn handler_access(&self, file: &mut PhpClassFile) -> Result<Vec<Method>, TargetFailure> {
        let operation = self.input.operation;
        let mut methods = Vec::new();
        let principal_class = self.principal_class(operation);

        if let Some(principal_class) = &principal_class {
            methods.push(self.principal_method(file, operation, principal_class)?);
        }

        if let Some(scopes_class) = &self.operation_names.scopes {
            let access = self.runtime_class(file, "HandlerAccess")?;
            let state = self.boundary_state(file)?;
            let scopes = file.name(scopes_class);

            methods.push(method(
                "scopes",
                Visibility::Public,
                doc_lines("The scopes the operation runs in, as their resolvers resolved them."),
                Vec::new(),
                Some(TypeUse::named(&file.type_name(scopes_class))),
                Some(vec![Statement::Return(Some(static_call(
                    &access,
                    "scopes",
                    vec![
                        state,
                        self_constant(OPERATION_ID_CONSTANT),
                        class_constant(&scopes),
                    ],
                )))]),
            ));
        }

        methods.push(self.for_test_method(file, principal_class.as_deref())?);

        Ok(methods)
    }

    fn principal_class(&self, operation: &Operation) -> Option<String> {
        let identity = identity_of(operation)?;

        self.input
            .names
            .layout
            .identity(identity.as_str())
            .map(|classes| classes.principal.clone())
    }

    fn principal_method(
        &self,
        file: &mut PhpClassFile,
        operation: &Operation,
        principal_class: &str,
    ) -> Result<Method, TargetFailure> {
        let anonymous = anonymous_allowed(operation);
        let read = if anonymous {
            "principal"
        } else {
            "authenticatedPrincipal"
        };
        let access = self.runtime_class(file, "HandlerAccess")?;
        let state = self.boundary_state(file)?;
        let principal = file.name(principal_class);
        let returns = TypeUse::named(&file.type_name(principal_class));
        let doc = if anonymous {
            "The caller, null for an anonymous caller."
        } else {
            "The caller."
        };

        Ok(method(
            "principal",
            Visibility::Public,
            doc_lines(doc),
            Vec::new(),
            Some(if anonymous {
                returns.nullable()
            } else {
                returns
            }),
            Some(vec![Statement::Return(Some(static_call(
                &access,
                read,
                vec![
                    state,
                    self_constant(OPERATION_ID_CONSTANT),
                    class_constant(&principal),
                ],
            )))]),
        ))
    }

    // A unit test's direct handler call: the request holds an admitted state with the input,
    // caller and scopes given.
    fn for_test_method(
        &self,
        file: &mut PhpClassFile,
        principal_class: Option<&str>,
    ) -> Result<Method, TargetFailure> {
        let operation = self.input.operation;
        let mut parameters = vec![parameter(
            "input",
            Some(TypeUse::named(&file.type_name(&self.operation_names.input))),
        )];
        let mut principal = Expression::Null;

        if let Some(principal_class) = principal_class {
            let principal_type = TypeUse::named(&file.type_name(principal_class));

            parameters.push(parameter(
                "principal",
                Some(if anonymous_allowed(operation) {
                    principal_type.nullable()
                } else {
                    principal_type
                }),
            ));
            principal = variable("principal");
        }

        let mut scope_accessors = Vec::new();

        if let Some(scopes_class) = &self.operation_names.scopes {
            parameters.push(parameter(
                "scopes",
                Some(TypeUse::named(&file.type_name(scopes_class))),
            ));

            for scope in &operation.scopes {
                // A scope without a name segment is refused where the scopes class is written.
                if let Some(member) =
                    member_identifier_of(&PHP_LARAVEL, scope.scope.as_str(), None)?
                {
                    scope_accessors.push(call_on(variable("scopes"), &member, Vec::new()));
                }
            }
        }

        let test_request = self.runtime_class(file, "HandlerTestRequest")?;
        let contract = file.name(
            self.input
                .names
                .class_of(crate::convention::ClassRole::Contract)?,
        );
        let admitted = static_call(
            &test_request,
            "admitted",
            vec![
                instance(SELF_TYPE, Vec::new()),
                class_constant(&contract),
                self_constant(OPERATION_ID_CONSTANT),
                variable("input"),
                principal,
                Expression::List(scope_accessors),
            ],
        );
        let mut for_test = method(
            "forTest",
            Visibility::Public,
            vec![
                "A request for a unit test that calls the handler directly, never served: the handler reads the input, the caller"
                    .to_owned(),
                "and the scopes given here.".to_owned(),
            ],
            parameters,
            Some(TypeUse::named(SELF_TYPE)),
            Some(vec![Statement::Return(Some(admitted))]),
        );

        for_test.modifiers = vec![Modifier::Static];

        Ok(for_test)
    }

    fn contract_rules(
        &self,
        file: &mut PhpClassFile,
        rules: Expression,
    ) -> Result<Method, TargetFailure> {
        let tree_type = TypeUse::named(&file.type_name(&self.input.names.runtime("InputTree")?));
        let mut contract_rules = method(
            "contractRules",
            Visibility::Public,
            doc_lines("@return array<string, list<mixed>>"),
            vec![parameter("input", Some(tree_type))],
            Some(TypeUse::named(ARRAY_TYPE)),
            Some(vec![Statement::Return(Some(rules))]),
        );

        contract_rules.modifiers = vec![Modifier::Static];

        Ok(contract_rules)
    }
}

// The principal is null for an anonymous caller on an optional-auth route only.
fn anonymous_allowed(operation: &Operation) -> bool {
    matches!(operation.access, Access::Optional(_))
}
