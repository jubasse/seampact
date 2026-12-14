//! Every Java class name the target writes for one api, each claimed once.

use indexmap::IndexMap;
use seampact_code_model::{
    JAVA, NameCase, NameClaims, endpoints_owner, identifier_of, identity_of, principal_schema,
    short_name_of, split_wire_name, type_identifier,
};
use seampact_ir::{
    ContractIr, EnumId, ErrorCode, IdentityId, Operation, OperationId, Schema, SchemaId,
};
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{CodeLanguage, IrLocation, TargetFailure};

/// The package of the classes of `seampact-spring-runtime`, which the generated code imports.
pub const RUNTIME_PACKAGE: &str = "io.github.jubasse.seampact.springboot.runtime";

const SCHEMAS_PACKAGE_SEGMENT: &str = "schemas";
const SPRING_PACKAGE_SEGMENT: &str = "spring";
const RESULT_SEGMENT: &str = "result";
const PAGE_SEGMENT: &str = "page";
const SCOPES_SEGMENT: &str = "scopes";
const CREDENTIALS_SEGMENT: &str = "credentials";
const AUTHENTICATE_SEGMENT: &str = "authenticate";
const REQUEST_SEGMENT: &str = "request";
const HOOK_SEGMENT: &str = "hook";
const INPUT_SEGMENT: &str = "input";
const RULES_SEGMENT: &str = "rules";

/// The three packages of one api's classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packages {
    /// The operation and hook types: the package the api is generated under.
    pub operations: String,
    /// The schema records and the enums.
    pub schemas: String,
    /// The Spring placement: composed annotations, binding, configuration and contract table.
    pub spring: String,
}

/// The classes named after the api itself, all fully qualified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiClasses {
    /// The checked exception every contract error extends.
    pub contract_exception: String,
    /// The constant a redacted value prints as.
    pub redaction: String,
    /// The decider interface.
    pub decider: String,
    /// The scope resolver interface.
    pub scope_resolver: String,
    /// The listener of an unexpected error.
    pub unexpected_error_listener: String,
    /// The contract table.
    pub contract_table: String,
    /// The binding of the handlers to the boundary.
    pub binding: String,
    /// The configuration that registers the boundary.
    pub configuration: String,
}

/// The classes of one operation, fully qualified; the input parts exist when the operation declares
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationClasses {
    /// The handler's method name.
    pub method: String,
    /// The whole input.
    pub input: String,
    /// The path parameters.
    pub path: String,
    /// The query parameters.
    pub query: String,
    /// The header parameters.
    pub headers: String,
    /// The sealed result.
    pub result: String,
    /// The page record of a paged list.
    pub page: String,
    /// The typed error result, an arm of the result.
    pub errors: String,
    /// The scopes the operation runs in.
    pub scopes: String,
    /// The composed annotation of its controller method.
    pub annotation: String,
    /// The endpoints interface it belongs to.
    pub endpoints: String,
}

/// The classes of one identity's authenticate request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityRequestClasses {
    /// The authenticate request.
    pub request: String,
    /// The credentials the request carries.
    pub credentials: String,
    /// The authenticate hook.
    pub hook: String,
}

/// The Java class of each schema, enum, error, operation part and identity of one api, with every
/// class name claimed once (ADR 0022 "Placement").
///
/// A name two classes take is refused as `name.collision`, and the class that took it second keeps
/// its name. A kept form whose name cannot be built is refused and left out: a lookup of it answers
/// `None`.
#[derive(Debug, Clone)]
pub struct SpringLayout<'run> {
    ir: &'run ContractIr,
    kept: &'run KeptForms,
    packages: Packages,
    api_type_name: String,
    api_classes: ApiClasses,
    schema_classes: IndexMap<SchemaId, String>,
    enum_classes: IndexMap<EnumId, String>,
    error_classes: IndexMap<ErrorCode, String>,
    error_arms: IndexMap<ErrorCode, String>,
    operation_classes: IndexMap<OperationId, OperationClasses>,
    identity_classes: IndexMap<IdentityId, IdentityRequestClasses>,
    input_rules_classes: IndexMap<OperationId, String>,
    claimed: NameClaims,
}

impl<'run> SpringLayout<'run> {
    /// The layout of the kept forms of `ir` under the package `package_name`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn new(
        ir: &'run ContractIr,
        kept: &'run KeptForms,
        package_name: &str,
        refusals: &mut Refusals,
    ) -> Result<Self, TargetFailure> {
        let packages = Packages {
            operations: package_name.to_owned(),
            schemas: format!("{package_name}.{SCHEMAS_PACKAGE_SEGMENT}"),
            spring: format!("{package_name}.{SPRING_PACKAGE_SEGMENT}"),
        };
        let api_type_name = identifier_of(&JAVA, &ir.api.name.segments, Role::Schema, None)?;
        let api_classes = api_classes_of(&packages, &api_type_name);

        let mut layout = Self {
            ir,
            kept,
            packages,
            api_type_name,
            api_classes,
            schema_classes: IndexMap::new(),
            enum_classes: IndexMap::new(),
            error_classes: IndexMap::new(),
            error_arms: IndexMap::new(),
            operation_classes: IndexMap::new(),
            identity_classes: IndexMap::new(),
            input_rules_classes: IndexMap::new(),
            claimed: NameClaims::new(NameCase::Sensitive, CodeLanguage::Java),
        };

        layout.claim_api_classes(refusals);
        layout.claim_enums(refusals);
        layout.claim_objects(refusals);
        layout.claim_errors(refusals)?;
        layout.claim_identities(refusals)?;
        layout.claim_operations(refusals)?;

        Ok(layout)
    }

    /// The contract the layout names.
    #[must_use]
    pub const fn ir(&self) -> &'run ContractIr {
        self.ir
    }

    /// The forms the generation keeps.
    #[must_use]
    pub const fn kept(&self) -> &'run KeptForms {
        self.kept
    }

    /// The packages of the api's classes.
    #[must_use]
    pub const fn packages(&self) -> &Packages {
        &self.packages
    }

    /// The Java identifier of the api's name, the prefix of its own classes.
    #[must_use]
    pub fn api_type_name(&self) -> &str {
        &self.api_type_name
    }

    /// The classes named after the api.
    #[must_use]
    pub const fn api_classes(&self) -> &ApiClasses {
        &self.api_classes
    }

    /// The class of the object schema `schema_id`.
    #[must_use]
    pub fn schema_class(&self, schema_id: &SchemaId) -> Option<&str> {
        self.schema_classes.get(schema_id).map(String::as_str)
    }

    /// The class of the enum `enum_id`.
    #[must_use]
    pub fn enum_class(&self, enum_id: &EnumId) -> Option<&str> {
        self.enum_classes.get(enum_id).map(String::as_str)
    }

    /// The exception class of the error `code`.
    #[must_use]
    pub fn error_class(&self, code: &ErrorCode) -> Option<&str> {
        self.error_classes.get(code).map(String::as_str)
    }

    /// The name of the error `code`'s arm in an operation's typed error result.
    #[must_use]
    pub fn error_arm(&self, code: &ErrorCode) -> Option<&str> {
        self.error_arms.get(code).map(String::as_str)
    }

    /// The classes of the operation `operation_id`, `None` for one whose names were refused.
    #[must_use]
    pub fn operation(&self, operation_id: &str) -> Option<&OperationClasses> {
        self.operation_classes.get(operation_id)
    }

    /// The authenticate request classes of the identity `identity_id`.
    #[must_use]
    pub fn identity(&self, identity_id: &IdentityId) -> Option<&IdentityRequestClasses> {
        self.identity_classes.get(identity_id)
    }

    /// The identities the kept operations read with their classes, in the order the operations
    /// first read them.
    pub fn identities(&self) -> impl Iterator<Item = (&IdentityId, &IdentityRequestClasses)> {
        self.identity_classes.iter()
    }

    /// The input rules interface of each operation with input, once [`Self::claim_input_rules`]
    /// ran, in operation order.
    pub fn input_rules_classes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.input_rules_classes
            .iter()
            .map(|(operation_id, class)| (operation_id.as_str(), class.as_str()))
    }

    /// Claims the input rules interface of each kept operation that takes input: written only
    /// under the `inputRules` option, so a name it takes never refuses an api that leaves it off.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn claim_input_rules(&mut self, refusals: &mut Refusals) -> Result<(), TargetFailure> {
        for kept_operation in &self.kept.operations {
            let Some(operation) = self.ir.operations.get(kept_operation.index) else {
                continue;
            };

            if !takes_input(operation) || !self.operation_classes.contains_key(&operation.id) {
                continue;
            }

            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone())
                .below(&["name"]);
            let class = schema_role_class(
                &self.packages.operations,
                &operation.name.segments,
                &[INPUT_SEGMENT, RULES_SEGMENT],
            )?;
            let claimed = self.claim(
                class,
                &format!("the input rules of operation '{}'", operation.id),
                &at,
                refusals,
            );

            self.input_rules_classes
                .insert(operation.id.clone(), claimed);
        }

        Ok(())
    }

    /// The class of an identity's principal schema; `None` for an identity whose principal is not
    /// one schema.
    #[must_use]
    pub fn principal_class(&self, identity_id: &IdentityId) -> Option<&str> {
        let schema = principal_schema(self.ir, identity_id)?;

        self.schema_class(schema)
    }

    fn claim(
        &mut self,
        class: String,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> String {
        self.claimed.claim(&class, owner, at, refusals);

        class
    }

    fn claim_api_classes(&mut self, refusals: &mut Refusals) {
        let at = IrLocation::root().below(&["api", "name"]);
        let owned = [
            (
                self.api_classes.contract_exception.clone(),
                "the api's contract exception base",
            ),
            (
                self.api_classes.redaction.clone(),
                "the api's redaction constant",
            ),
            (
                self.api_classes.decider.clone(),
                "the api's decider interface",
            ),
            (
                self.api_classes.scope_resolver.clone(),
                "the api's scope resolver interface",
            ),
            (
                self.api_classes.unexpected_error_listener.clone(),
                "the api's unexpected-error listener interface",
            ),
        ];

        for (class, owner) in owned {
            self.claim(class, owner, &at, refusals);
        }
    }

    fn claim_enums(&mut self, refusals: &mut Refusals) {
        for enum_id in &self.kept.enums {
            let Some(enumeration) = self.ir.enums.get(enum_id.as_str()) else {
                continue;
            };
            let at = IrLocation::enum_location(enum_id.as_str()).below(&["name"]);
            let Some(simple_name) = type_identifier(&JAVA, &enumeration.name, &at, refusals) else {
                continue;
            };
            let class = in_package(&self.packages.schemas, &simple_name);
            let claimed = self.claim(class, &format!("enum '{enum_id}'"), &at, refusals);

            self.enum_classes.insert(enum_id.clone(), claimed);
        }
    }

    fn claim_objects(&mut self, refusals: &mut Refusals) {
        for schema_id in &self.kept.objects {
            let Some(Schema::Object(object)) = self.ir.schemas.get(schema_id.as_str()) else {
                continue;
            };
            let at = IrLocation::schema_location(schema_id.as_str()).below(&["name"]);
            let Some(simple_name) = type_identifier(&JAVA, &object.name, &at, refusals) else {
                continue;
            };
            let class = in_package(&self.packages.schemas, &simple_name);
            let claimed = self.claim(class, &format!("schema '{schema_id}'"), &at, refusals);

            self.schema_classes.insert(schema_id.clone(), claimed);
        }
    }

    fn claim_errors(&mut self, refusals: &mut Refusals) -> Result<(), TargetFailure> {
        for code in &self.kept.errors {
            let at = IrLocation::error_location(code.as_str());
            let segments = split_wire_name(code.as_str())?;

            if segments.is_empty() {
                refusals.inconsistent(
                    "error.code.no-segment",
                    &format!("The error code '{code}' yields no name segment"),
                    &at,
                );

                continue;
            }

            let simple_name = identifier_of(&JAVA, &segments, Role::Error, None)?;
            let class = in_package(&self.packages.operations, &simple_name);
            let claimed = self.claim(
                class,
                &format!("the exception of error '{code}'"),
                &at,
                refusals,
            );

            self.error_classes.insert(code.clone(), claimed);
            self.error_arms.insert(
                code.clone(),
                identifier_of(&JAVA, &segments, Role::Schema, None)?,
            );
        }

        Ok(())
    }

    // Each identity a kept operation reads, in the order the operations first read it.
    fn claim_identities(&mut self, refusals: &mut Refusals) -> Result<(), TargetFailure> {
        let mut identities: Vec<&IdentityId> = Vec::new();

        for kept_operation in &self.kept.operations {
            let Some(identity) = self
                .ir
                .operations
                .get(kept_operation.index)
                .and_then(identity_of)
            else {
                continue;
            };

            if !identities.contains(&identity) {
                identities.push(identity);
            }
        }

        for identity_id in identities {
            let at = IrLocation::root().below(&["identities", identity_id.as_str()]);
            let segments = split_wire_name(identity_id.as_str())?;

            if segments.is_empty() {
                refusals.inconsistent(
                    "identity.no-segment",
                    &format!("The identity '{identity_id}' yields no name segment"),
                    &at,
                );

                continue;
            }

            let classes = identity_request_classes(&self.packages.operations, &segments)?;

            self.claim(
                classes.request.clone(),
                &format!("the authenticate request of identity '{identity_id}'"),
                &at,
                refusals,
            );
            self.claim(
                classes.hook.clone(),
                &format!("the authenticate hook of identity '{identity_id}'"),
                &at,
                refusals,
            );
            self.claim(
                classes.credentials.clone(),
                &format!("the credentials of identity '{identity_id}'"),
                &at,
                refusals,
            );
            self.identity_classes.insert(identity_id.clone(), classes);
        }

        Ok(())
    }

    fn claim_operations(&mut self, refusals: &mut Refusals) -> Result<(), TargetFailure> {
        let mut endpoints_claimed: Vec<String> = Vec::new();

        for kept_operation in &self.kept.operations {
            let Some(operation) = self.ir.operations.get(kept_operation.index) else {
                continue;
            };
            let operation_at =
                IrLocation::operation_location(kept_operation.index, operation.id.clone());
            let at = operation_at.below(&["name"]);
            let Some(owner) = endpoints_owner(self.ir, operation)? else {
                refusals.inconsistent(
                    "endpoints.owner.no-segment",
                    &format!(
                        "The operation '{}' has no resource or surface that yields a name segment for its endpoints interface",
                        operation.id
                    ),
                    &operation_at.below(&["surface"]),
                );

                continue;
            };
            let classes = self.operation_classes_of(operation, &owner)?;

            if !endpoints_claimed.contains(&classes.endpoints) {
                endpoints_claimed.push(classes.endpoints.clone());
                self.claim(
                    classes.endpoints.clone(),
                    &format!(
                        "the endpoints interface '{}'",
                        short_name_of(&JAVA, &classes.endpoints)
                    ),
                    &at,
                    refusals,
                );
            }

            let owner_of_type = format!("a type of operation '{}'", operation.id);

            for class in claimed_types_of(operation, &classes) {
                self.claim(class.to_owned(), &owner_of_type, &at, refusals);
            }

            self.operation_classes.insert(operation.id.clone(), classes);
        }

        Ok(())
    }

    fn operation_classes_of(
        &self,
        operation: &Operation,
        endpoints_owner: &[String],
    ) -> Result<OperationClasses, TargetFailure> {
        let segments = &operation.name.segments;
        let packages = &self.packages;
        let in_operations = |role: Role| -> Result<String, TargetFailure> {
            Ok(in_package(
                &packages.operations,
                &identifier_of(&JAVA, segments, role, None)?,
            ))
        };
        let suffixed = |word: &str| schema_role_class(&packages.operations, segments, &[word]);

        Ok(OperationClasses {
            method: identifier_of(&JAVA, segments, Role::Operation, None)?,
            input: in_operations(Role::Input)?,
            path: in_operations(Role::Path)?,
            query: in_operations(Role::Query)?,
            headers: in_operations(Role::Headers)?,
            result: suffixed(RESULT_SEGMENT)?,
            page: suffixed(PAGE_SEGMENT)?,
            errors: in_operations(Role::Errors)?,
            scopes: suffixed(SCOPES_SEGMENT)?,
            annotation: in_package(
                &packages.spring,
                &identifier_of(&JAVA, segments, Role::Schema, None)?,
            ),
            endpoints: in_package(
                &packages.operations,
                &identifier_of(&JAVA, endpoints_owner, Role::Endpoints, None)?,
            ),
        })
    }
}

// An operation with a parameter or a body: the rest has nothing for a rule to read.
fn takes_input(operation: &Operation) -> bool {
    operation.input.is_some()
        || !operation.params.path.is_empty()
        || !operation.params.query.is_empty()
        || !operation.params.header.is_empty()
}

fn identity_request_classes(
    package: &str,
    segments: &[String],
) -> Result<IdentityRequestClasses, TargetFailure> {
    let suffixed = |words: &[&str]| schema_role_class(package, segments, words);

    Ok(IdentityRequestClasses {
        request: suffixed(&[AUTHENTICATE_SEGMENT, REQUEST_SEGMENT])?,
        credentials: suffixed(&[CREDENTIALS_SEGMENT])?,
        hook: suffixed(&[AUTHENTICATE_SEGMENT, HOOK_SEGMENT])?,
    })
}

// A schema-role name made of `segments` and more words, in `package`.
fn schema_role_class(
    package: &str,
    segments: &[String],
    words: &[&str],
) -> Result<String, TargetFailure> {
    let mut named = segments.to_vec();

    named.extend(words.iter().map(|word| (*word).to_owned()));

    Ok(in_package(
        package,
        &identifier_of(&JAVA, &named, Role::Schema, None)?,
    ))
}

// The types of an operation whose names must be its own: the optional page and scopes only when it
// has them.
fn claimed_types_of<'classes>(
    operation: &Operation,
    classes: &'classes OperationClasses,
) -> Vec<&'classes str> {
    let mut types = vec![
        classes.input.as_str(),
        classes.path.as_str(),
        classes.query.as_str(),
        classes.headers.as_str(),
        classes.result.as_str(),
        classes.errors.as_str(),
        classes.annotation.as_str(),
    ];

    if operation
        .paging
        .as_ref()
        .is_some_and(|paging| paging.style.is_some())
    {
        types.push(&classes.page);
    }

    if !operation.scopes.is_empty() {
        types.push(&classes.scopes);
    }

    types
}

fn api_classes_of(packages: &Packages, api_type_name: &str) -> ApiClasses {
    let operations =
        |suffix: &str| in_package(&packages.operations, &format!("{api_type_name}{suffix}"));
    let spring = |suffix: &str| in_package(&packages.spring, &format!("{api_type_name}{suffix}"));

    ApiClasses {
        contract_exception: operations("ContractException"),
        redaction: operations("Redaction"),
        decider: operations("Decider"),
        scope_resolver: operations("ScopeResolver"),
        unexpected_error_listener: operations("UnexpectedErrorListener"),
        contract_table: spring("ContractTable"),
        binding: spring("SeampactBinding"),
        configuration: spring("SeampactConfiguration"),
    }
}

/// A class of `seampact-spring-runtime`, which the generated code imports.
#[must_use]
pub fn runtime_class(simple_name: &str) -> String {
    in_package(RUNTIME_PACKAGE, simple_name)
}

fn in_package(package: &str, simple_name: &str) -> String {
    format!("{package}.{simple_name}")
}
