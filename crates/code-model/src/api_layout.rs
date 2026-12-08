//! The framework-neutral PHP names of one api, computed once (ADR 0023 and 0024 "Placement"):
//! the schema types under `<namespace>\Schemas`, the operation, result, exception and endpoints
//! types under `<namespace>`. A target claims its own placement classes here too, so two
//! classes taking one name are refused by name.

use std::collections::HashMap;
use std::str::FromStr;

use indexmap::IndexMap;
use seampact_ir::{
    Access, ContractIr, EnumId, ErrorCode, IdentityId, Name as IrName, Operation, OperationId,
    Schema, SchemaId,
};
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::class_file::short_name_of;
use crate::identifier_names::{checked_identifier_of, identifier_of, split_wire_name};
use crate::language_rules::LanguageRules;

const SCHEMAS_NAMESPACE_SEGMENT: &str = "Schemas";
const CONTRACT_EXCEPTION_SUFFIX: &str = "ContractException";
const RESULT_SEGMENT: &str = "result";
const PAGE_SEGMENT: &str = "page";
const SCOPES_SEGMENT: &str = "scopes";
const HOOK_SEGMENTS: [&str; 2] = ["authenticate", "hook"];
const CREDENTIALS_SEGMENT: &str = "credentials";
const PRINCIPAL_SEGMENT: &str = "principal";
const MEMBERS_SEGMENT: &str = "members";

/// The framework-neutral PHP names of one operation: its handler method and the classes every PHP
/// target writes for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationNames {
    /// The handler's method name.
    pub method: String,
    /// The class of the whole input.
    pub input: String,
    /// The class of the path parameters.
    pub path: String,
    /// The class of the query parameters.
    pub query: String,
    /// The class of the header parameters.
    pub headers: String,
    /// The interface of the result.
    pub result: String,
    /// The class of the typed errors.
    pub errors: String,
    /// The interface of the endpoints the operation belongs to.
    pub endpoints: String,
    /// Each declared success status and its result class.
    pub responses: IndexMap<i64, String>,
    /// The class of the page a paged list's handler returns, `None` for any other operation.
    pub page: Option<String>,
    /// The class of the scopes the operation runs in, `None` when it runs in none.
    pub scopes: Option<String>,
}

/// The classes of one identity a kept operation reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityClasses {
    /// The authenticate hook interface.
    pub hook: String,
    /// The credentials class its hook receives.
    pub credentials: String,
    /// The principal class its hook returns.
    pub principal: String,
    /// The interface of the principal's member accessors.
    pub principal_members: String,
}

/// The PHP class of each schema, enum, error and operation part of one api, with every class
/// name claimed once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiLayout {
    rules: LanguageRules,
    namespace: String,
    schemas_namespace: String,
    api_type_name: String,
    contract_exception: String,
    schema_classes: IndexMap<SchemaId, String>,
    enum_classes: IndexMap<EnumId, String>,
    error_classes: IndexMap<ErrorCode, String>,
    error_factories: IndexMap<ErrorCode, String>,
    operation_names: IndexMap<OperationId, OperationNames>,
    identities: IndexMap<IdentityId, IdentityClasses>,
    // Each claimed class lowercased, and what claimed it.
    claimed: HashMap<String, String>,
}

impl ApiLayout {
    /// The layout of the kept forms of `ir` under `namespace`; a name two forms take is a
    /// refusal in `refusals`, and the form that took it second keeps its name.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn new(
        ir: &ContractIr,
        rules: &LanguageRules,
        namespace: &str,
        kept: &KeptForms,
        refusals: &mut Refusals,
    ) -> Result<Self, TargetFailure> {
        let separator = rules.file.namespace_separator;
        let schemas_namespace = format!("{namespace}{separator}{SCHEMAS_NAMESPACE_SEGMENT}");
        let api_type_name = identifier_of(rules, &ir.api.name.segments, Role::Schema, None)?;

        let mut layout = Self {
            rules: *rules,
            namespace: namespace.to_owned(),
            schemas_namespace,
            api_type_name,
            contract_exception: String::new(),
            schema_classes: IndexMap::new(),
            enum_classes: IndexMap::new(),
            error_classes: IndexMap::new(),
            error_factories: IndexMap::new(),
            operation_names: IndexMap::new(),
            identities: IndexMap::new(),
            claimed: HashMap::new(),
        };

        layout.claim_api_forms(ir, kept, refusals)?;
        layout.claim_operations(ir, kept, refusals)?;

        Ok(layout)
    }

    /// The language's rules the names follow.
    #[must_use]
    pub const fn rules(&self) -> &LanguageRules {
        &self.rules
    }

    /// The root namespace the api's classes are written under.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// The namespace of the schema and enum classes.
    #[must_use]
    pub fn schemas_namespace(&self) -> &str {
        &self.schemas_namespace
    }

    /// The api's name as a type identifier, the stem of its contract exception.
    #[must_use]
    pub fn api_type_name(&self) -> &str {
        &self.api_type_name
    }

    /// The abstract exception every declared error of the api extends.
    #[must_use]
    pub fn contract_exception(&self) -> &str {
        &self.contract_exception
    }

    /// The class written for the kept object schema `schema_id`, `None` for one not written.
    #[must_use]
    pub fn schema_class(&self, schema_id: &str) -> Option<&str> {
        self.schema_classes.get(schema_id).map(String::as_str)
    }

    /// The class written for the kept enum `enum_id`, `None` for one not written.
    #[must_use]
    pub fn enum_class(&self, enum_id: &str) -> Option<&str> {
        self.enum_classes.get(enum_id).map(String::as_str)
    }

    /// The exception class of the error `code`, `None` for one that yields no name.
    #[must_use]
    pub fn error_class(&self, code: &str) -> Option<&str> {
        self.error_classes.get(code).map(String::as_str)
    }

    /// The factory method `code` has on an operation's errors class.
    #[must_use]
    pub fn error_factory(&self, code: &str) -> Option<&str> {
        self.error_factories.get(code).map(String::as_str)
    }

    /// The names of the kept operation `operation_id`, `None` for one that has no names.
    #[must_use]
    pub fn operation(&self, operation_id: &str) -> Option<&OperationNames> {
        self.operation_names.get(operation_id)
    }

    /// The classes of the identity `identity_id`, once [`ApiLayout::claim_identities`] has
    /// claimed them.
    #[must_use]
    pub fn identity(&self, identity_id: &str) -> Option<&IdentityClasses> {
        self.identities.get(identity_id)
    }

    /// Every claimed identity with its classes, sorted by identity id.
    pub fn identities(&self) -> impl Iterator<Item = (&IdentityId, &IdentityClasses)> {
        self.identities.iter()
    }

    /// Claims `class_name` for `owner`, such as "the `FormRequest` of operation 'getTask'"; a
    /// class already claimed is refused as `name.collision` at `at`, and the name is returned
    /// either way.
    pub fn claim(
        &mut self,
        class_name: &str,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> String {
        let key = class_name.to_ascii_lowercase();

        match self.claimed.get(&key) {
            None => {
                self.claimed.insert(key, owner.to_owned());
            }
            Some(previous) => refusals.add(
                "name.collision",
                format!(
                    "The {} class '{class_name}' would be written for both {previous} and {owner}.",
                    self.rules.language.display_name()
                ),
                "Rename one of them in the contract (a schema name, an operation's `operationId` or a property's `codeName`).",
                at,
            ),
        }

        class_name.to_owned()
    }

    /// Claims the hook interface, credentials class, principal class and principal members
    /// interface of each identity a kept operation reads, under `namespace`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn claim_identities(
        &mut self,
        ir: &ContractIr,
        kept: &KeptForms,
        namespace: &str,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        let mut identities: IndexMap<IdentityId, IdentityClasses> = IndexMap::new();

        for kept_operation in &kept.operations {
            let Some(operation) = ir.operations.get(kept_operation.index) else {
                continue;
            };
            let Some(identity) = identity_of(operation) else {
                continue;
            };

            if identities.contains_key(identity) {
                continue;
            }

            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone())
                .below(&["access", "identity"]);
            let classes = self.claim_identity(identity, namespace, &at, refusals)?;

            identities.insert(identity.clone(), classes);
        }

        identities.sort_by(|left, _, right, _| left.as_str().cmp(right.as_str()));
        self.identities = identities;

        Ok(())
    }

    fn claim_identity(
        &mut self,
        identity: &IdentityId,
        namespace: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<IdentityClasses, TargetFailure> {
        let id = identity.as_str();
        let segments = match split_wire_name(id)? {
            split if split.is_empty() => vec![id.to_owned()],
            split => split,
        };
        let rules = self.rules;
        let class_in = |extra: &[&str]| -> Result<String, TargetFailure> {
            let mut words = segments.clone();

            words.extend(extra.iter().map(|word| (*word).to_owned()));

            Ok(format!(
                "{namespace}{}{}",
                rules.file.namespace_separator,
                identifier_of(&rules, &words, Role::Schema, None)?
            ))
        };

        Ok(IdentityClasses {
            hook: self.claim(
                &class_in(&HOOK_SEGMENTS)?,
                &format!("the authenticate hook of identity '{id}'"),
                at,
                refusals,
            ),
            credentials: self.claim(
                &class_in(&[CREDENTIALS_SEGMENT])?,
                &format!("the credentials of identity '{id}'"),
                at,
                refusals,
            ),
            principal: self.claim(
                &class_in(&[PRINCIPAL_SEGMENT])?,
                &format!("the principal of identity '{id}'"),
                at,
                refusals,
            ),
            principal_members: self.claim(
                &class_in(&[PRINCIPAL_SEGMENT, MEMBERS_SEGMENT])?,
                &format!("the principal members interface of identity '{id}'"),
                at,
                refusals,
            ),
        })
    }

    fn claim_api_forms(
        &mut self,
        ir: &ContractIr,
        kept: &KeptForms,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        let exception = self.in_root(&format!(
            "{}{CONTRACT_EXCEPTION_SUFFIX}",
            self.api_type_name
        ));

        self.contract_exception = self.claim(
            &exception,
            "the api's contract exception base",
            &IrLocation::root().below(&["api", "name"]),
            refusals,
        );

        self.claim_enums(ir, kept, refusals);
        self.claim_objects(ir, kept, refusals);

        self.claim_errors(kept, refusals)
    }

    fn claim_enums(&mut self, ir: &ContractIr, kept: &KeptForms, refusals: &mut Refusals) {
        for enum_id in &kept.enums {
            let Some(enumeration) = ir.enums.get(enum_id.as_str()) else {
                continue;
            };
            let at = IrLocation::enum_location(enum_id.as_str()).below(&["name"]);
            let Some(simple_name) = self.type_identifier(&enumeration.name, &at, refusals) else {
                continue;
            };
            let class = self.in_schemas(&simple_name);
            let claimed = self.claim(&class, &format!("enum '{enum_id}'"), &at, refusals);

            self.enum_classes.insert(enum_id.clone(), claimed);
        }
    }

    fn claim_objects(&mut self, ir: &ContractIr, kept: &KeptForms, refusals: &mut Refusals) {
        for schema_id in &kept.objects {
            let Some(Schema::Object(object)) = ir.schemas.get(schema_id.as_str()) else {
                continue;
            };
            let at = IrLocation::schema_location(schema_id.as_str()).below(&["name"]);
            let Some(simple_name) = self.type_identifier(&object.name, &at, refusals) else {
                continue;
            };
            let class = self.in_schemas(&simple_name);
            let claimed = self.claim(&class, &format!("schema '{schema_id}'"), &at, refusals);

            self.schema_classes.insert(schema_id.clone(), claimed);
        }
    }

    fn claim_errors(
        &mut self,
        kept: &KeptForms,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        for code in &kept.errors {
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

            let class = self.in_root(&identifier_of(&self.rules, &segments, Role::Error, None)?);
            let claimed = self.claim(
                &class,
                &format!("the exception of error '{code}'"),
                &at,
                refusals,
            );

            self.error_classes.insert(code.clone(), claimed);
            self.error_factories.insert(
                code.clone(),
                identifier_of(&self.rules, &segments, Role::Member, None)?,
            );
        }

        Ok(())
    }

    fn claim_operations(
        &mut self,
        ir: &ContractIr,
        kept: &KeptForms,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        let mut endpoints_claimed: Vec<String> = Vec::new();

        for kept_operation in &kept.operations {
            let Some(operation) = ir.operations.get(kept_operation.index) else {
                continue;
            };
            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone());
            let Some(owner) = endpoints_owner(ir, operation)? else {
                refusals.inconsistent(
                    "endpoints.owner.no-segment",
                    &format!(
                        "The operation '{}' has no resource or surface that yields a name segment for its endpoints interface",
                        operation.id
                    ),
                    &at.below(&["surface"]),
                );

                continue;
            };
            let name_at = at.below(&["name"]);
            let names = self.operation_names_of(operation, &owner, &name_at, refusals)?;

            if !endpoints_claimed.contains(&names.endpoints) {
                endpoints_claimed.push(names.endpoints.clone());
                self.claim(
                    &names.endpoints,
                    &format!(
                        "the endpoints interface {}",
                        short_name_of(&self.rules, &names.endpoints)
                    ),
                    &name_at,
                    refusals,
                );
            }

            self.operation_names.insert(operation.id.clone(), names);
        }

        Ok(())
    }

    fn operation_names_of(
        &mut self,
        operation: &Operation,
        owner: &[String],
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<OperationNames, TargetFailure> {
        let segments = &operation.name.segments;
        let id = &operation.id;
        let owner_of_type = format!("a type of operation '{id}'");

        let mut responses = IndexMap::new();

        for response in &operation.responses {
            let class = self.in_root(&identifier_of(
                &self.rules,
                segments,
                Role::Response,
                Some(response.status),
            )?);
            let claimed = self.claim(
                &class,
                &format!("the {} result of operation '{id}'", response.status),
                at,
                refusals,
            );

            responses.insert(response.status, claimed);
        }

        let method = identifier_of(&self.rules, segments, Role::Operation, None)?;
        let input = self.claim_in_root(segments, Role::Input, &owner_of_type, at, refusals)?;
        let path = self.claim_in_root(segments, Role::Path, &owner_of_type, at, refusals)?;
        let query = self.claim_in_root(segments, Role::Query, &owner_of_type, at, refusals)?;
        let headers = self.claim_in_root(segments, Role::Headers, &owner_of_type, at, refusals)?;
        let result = self.claim_suffixed(segments, RESULT_SEGMENT, &owner_of_type, at, refusals)?;
        let errors = self.claim_in_root(segments, Role::Errors, &owner_of_type, at, refusals)?;
        let endpoints = self.in_root(&identifier_of(&self.rules, owner, Role::Endpoints, None)?);

        let page = if operation.paging.is_some() {
            let owner = format!("the page of operation '{id}'");

            Some(self.claim_suffixed(segments, PAGE_SEGMENT, &owner, at, refusals)?)
        } else {
            None
        };
        let scopes = if operation.scopes.is_empty() {
            None
        } else {
            let owner = format!("the scopes of operation '{id}'");

            Some(self.claim_suffixed(segments, SCOPES_SEGMENT, &owner, at, refusals)?)
        };

        Ok(OperationNames {
            method,
            input,
            path,
            query,
            headers,
            result,
            errors,
            endpoints,
            responses,
            page,
            scopes,
        })
    }

    fn claim_in_root(
        &mut self,
        segments: &[String],
        role: Role,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<String, TargetFailure> {
        let class = self.in_root(&identifier_of(&self.rules, segments, role, None)?);

        Ok(self.claim(&class, owner, at, refusals))
    }

    // A schema-role name made of the operation's segments and one more word.
    fn claim_suffixed(
        &mut self,
        segments: &[String],
        word: &str,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<String, TargetFailure> {
        let mut words = segments.to_vec();

        words.push(word.to_owned());

        self.claim_in_root(&words, Role::Schema, owner, at, refusals)
    }

    fn in_root(&self, simple_name: &str) -> String {
        format!(
            "{}{}{simple_name}",
            self.namespace, self.rules.file.namespace_separator
        )
    }

    fn in_schemas(&self, simple_name: &str) -> String {
        format!(
            "{}{}{simple_name}",
            self.schemas_namespace, self.rules.file.namespace_separator
        )
    }

    // The identifier of a type's name, or a refusal when the name is not one ADR 0007 builds an
    // identifier from.
    fn type_identifier(
        &self,
        name: &IrName,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<String> {
        let Ok(role) = Role::from_str(name.role.as_str()) else {
            refusals.unknown_value(&at.below(&["role"]), name.role.as_str());

            return None;
        };

        match checked_identifier_of(&self.rules, &name.segments, role, name.status) {
            Ok(identifier) => identifier,
            Err(error) => {
                refusals.inconsistent(
                    "name.invalid",
                    &format!("The name is not one ADR 0007 builds an identifier from ({error})"),
                    at,
                );

                None
            }
        }
    }
}

/// The identity an operation's access reads, `None` for a public route.
#[must_use]
pub fn identity_of(operation: &Operation) -> Option<&IdentityId> {
    match &operation.access {
        Access::Identity(access) => Some(&access.identity),
        Access::Optional(access) => Some(&access.identity),
        _ => None,
    }
}

// A resource's operations share one interface; one without a resource joins its surface's, as
// on the Spring target.
fn endpoints_owner(
    ir: &ContractIr,
    operation: &Operation,
) -> Result<Option<Vec<String>>, TargetFailure> {
    if let Some(resource) = &operation.resource {
        let segments = split_wire_name(&resource.r#type)?;

        if !segments.is_empty() {
            return Ok(Some(segments));
        }
    }

    if let Some(surface) = ir.api.surfaces.get(operation.surface.as_str()) {
        return Ok(Some(surface.name.segments.clone()));
    }

    let segments = split_wire_name(operation.surface.as_str())?;

    Ok((!segments.is_empty()).then_some(segments))
}
