//! The Rust names of one api: a type per schema and per enum, a field per member of an object, and
//! a variant per value of an enum and per variant of a union.

mod endpoints_names;
mod hook_names;
mod outcome_names;

use std::collections::HashMap;
use std::str::FromStr;

use indexmap::IndexMap;
use seampact_code_model::{enum_case_segments, split_wire_name};
use seampact_diagnostics::InternalError;
use seampact_ir::{
    ContractIr, Enum, KnownSchemaRef, Name as IrName, ObjectSchema, Operation, Param, UnionSchema,
};
use seampact_naming::{IdentifierOptions, Language, Name, NamingError, Role, identifier};
use seampact_plan::server_forms::{Refusals, handler_headers, param_location};
use seampact_target::{IrLocation, TargetFailure};

pub use endpoints_names::EndpointsNames;
pub use hook_names::{HookMethodNames, HookNames, ScopeValueNames};
pub(crate) use outcome_names::{BODY_FIELD, page_response};
pub use outcome_names::{OperationOutcomeNames, ResponseNames};

/// The refusal code of two items of one scope that give one Rust name.
const COLLISION_CODE: &str = "name.collision";
/// The refusal code of a name with no word to write an identifier from.
const NO_SEGMENT_CODE: &str = "name.segment.missing";
/// The refusal code of a name ADR 0007 builds no identifier from.
const INVALID_CODE: &str = "name.invalid";

/// The names of an api's generated modules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RustNames {
    /// The type of each schema, by schema id.
    pub schema_types: IndexMap<String, String>,
    /// The type of each enum, by enum id.
    pub enum_types: IndexMap<String, String>,
    /// The field of each member of each object schema, by schema id then wire name.
    pub fields: IndexMap<String, IndexMap<String, String>>,
    /// The variant of each value of each enum, by enum id then value.
    pub enum_variants: IndexMap<String, IndexMap<String, String>>,
    /// The variant of each tag of each union schema, by schema id then tag.
    pub union_variants: IndexMap<String, IndexMap<String, String>>,
    /// The function of each operation, by operation id.
    pub operation_functions: IndexMap<String, String>,
    /// The input types of each operation, by operation id.
    pub operation_inputs: IndexMap<String, OperationInputNames>,
    /// The types of what each operation answers, by operation id.
    pub operation_outcomes: IndexMap<String, OperationOutcomeNames>,
    /// The constant that describes each error code of the api, by code.
    pub error_constants: IndexMap<String, String>,
    /// The trait of the app's own input rules; none when its name was refused.
    pub input_rules_trait: Option<String>,
    /// The table of the fields of each object schema, by schema id.
    pub schema_tables: IndexMap<String, String>,
    /// The names of the `hooks` module.
    pub hooks: HookNames,
    /// The handler traits, in the order of their first operation.
    pub endpoints: Vec<EndpointsNames>,
}

impl RustNames {
    /// The start of the names of the `contract` tables of `operation_id`: `UPDATE_TASK` for `UPDATE_TASK_REQUEST`.
    ///
    /// None for an operation whose name was refused.
    #[must_use]
    pub fn table_prefix(&self, operation_id: &str) -> Option<String> {
        self.operation_functions
            .get(operation_id)
            .map(|function| function.trim_end_matches('_').to_uppercase())
    }
}

/// The types of the input of one operation. A part without a member has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationInputNames {
    /// The type of the whole input.
    pub input: String,
    /// The table of the parts of the input.
    pub table: String,
    /// The path parameters.
    pub path: Option<InputPartNames>,
    /// The query parameters.
    pub query: Option<InputPartNames>,
    /// The headers the handler reads, those the boundary consumes left out.
    pub headers: Option<InputPartNames>,
}

/// The type of one part of an input, and its members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPartNames {
    /// The type.
    pub type_name: String,
    /// The table of its fields.
    pub table: String,
    /// The field of each parameter, by wire name.
    pub fields: IndexMap<String, String>,
}

impl InputPartNames {
    /// The function of the type that reads the parameter `name` alone, which a hook is asked with.
    #[must_use]
    pub fn reader_of(&self, name: &str) -> Option<String> {
        let field = self.fields.get(name)?;

        Some(format!("read_{}", field.trim_start_matches("r#")))
    }
}

/// The names of `ir`'s schemas, enums and operations.
///
/// Two names of one scope that are equal once written in Rust are refused as `name.collision`, naming both.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn rust_names(ir: &ContractIr, refusals: &mut Refusals) -> Result<RustNames, TargetFailure> {
    let mut names = RustNames::default();
    let mut module = Scope::new("type");

    for (schema_id, schema) in &ir.schemas {
        let at = IrLocation::schema_location(schema_id.as_str());
        // A kind this revision does not know is refused where the schemas are written.
        let Ok(schema) = KnownSchemaRef::try_from(schema) else {
            continue;
        };
        let name = match schema {
            KnownSchemaRef::Object(object) => &object.name,
            KnownSchemaRef::Map(map) => &map.name,
            KnownSchemaRef::Union(union) => &union.name,
        };

        if let Some(type_name) = module.planned_name(name, at.below(&["name"]), refusals) {
            names.schema_types.insert(schema_id.to_string(), type_name);
        }

        match schema {
            KnownSchemaRef::Object(object) => {
                let fields = object_fields(object, &at, refusals)?;

                names.fields.insert(schema_id.to_string(), fields);

                // A type whose name was refused has no table either.
                if names.schema_types.contains_key(schema_id.as_str()) {
                    let table = table_name(&name.segments, "schema")?;

                    names.schema_tables.insert(schema_id.to_string(), table);
                }
            }
            KnownSchemaRef::Union(union) => {
                let variants = union_variants(union, &at, refusals)?;

                names.union_variants.insert(schema_id.to_string(), variants);
            }
            KnownSchemaRef::Map(_) => {}
        }
    }

    for (enum_id, enumeration) in &ir.enums {
        let at = IrLocation::enum_location(enum_id.as_str());

        if let Some(type_name) =
            module.planned_name(&enumeration.name, at.below(&["name"]), refusals)
        {
            names.enum_types.insert(enum_id.to_string(), type_name);
        }

        let variants = enum_variants(enumeration, &at, refusals)?;

        names.enum_variants.insert(enum_id.to_string(), variants);
    }

    let mut functions = Scope::new("operation");
    let mut types = Scope::new("operation");

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());
        let name_at = at.below(&["name"]);

        if let Some(function) = functions.planned_name(&operation.name, name_at, refusals) {
            names
                .operation_functions
                .insert(operation.id.to_string(), function);
        }

        if let Some(input) = operation_input_names(operation, &at, &mut types, refusals)? {
            names
                .operation_inputs
                .insert(operation.id.to_string(), input);
        }

        let outcome = outcome_names::operation_outcome_names(operation, &at, &mut types, refusals)?;

        if let Some(outcome) = outcome {
            names
                .operation_outcomes
                .insert(operation.id.to_string(), outcome);
        }
    }

    names.error_constants = outcome_names::error_constants(ir, refusals)?;
    names.input_rules_trait = Scope::new("api").type_name(
        &with_words(&ir.api.name.segments, &["input", "rules"]),
        Role::Schema,
        IrLocation::root().below(&["api", "name"]),
        refusals,
    );
    names.hooks = hook_names::hook_names(ir, refusals)?;
    names.endpoints = endpoints_names::endpoints_names(ir, refusals)?;

    Ok(names)
}

fn operation_input_names(
    operation: &Operation,
    at: &IrLocation,
    types: &mut Scope,
    refusals: &mut Refusals,
) -> Result<Option<OperationInputNames>, TargetFailure> {
    let segments = &operation.name.segments;
    let name_at = at.below(&["name"]);
    let params = &operation.params;
    let input = types.type_name(segments, Role::Input, name_at.clone(), refusals);
    let mut part = |role, member: &str, declared: &[Param], params: Vec<&Param>| {
        if params.is_empty() {
            return Ok(None);
        }

        let type_name = types.type_name(segments, role, name_at.clone(), refusals);
        let fields = param_fields(declared, &params, &at.below(&["params", member]), refusals)?;
        let Some(type_name) = type_name else {
            return Ok(None);
        };

        Ok::<_, TargetFailure>(Some(InputPartNames {
            type_name,
            table: table_name(&with_words(segments, &[member]), "fields")?,
            fields,
        }))
    };
    let path = part(
        Role::Path,
        "path",
        &params.path,
        params.path.iter().collect(),
    )?;
    let query = part(
        Role::Query,
        "query",
        &params.query,
        params.query.iter().collect(),
    )?;
    let headers = part(
        Role::Headers,
        "header",
        &params.header,
        handler_headers(operation),
    )?;

    let Some(input) = input else {
        return Ok(None);
    };

    Ok(Some(OperationInputNames {
        input,
        table: table_name(segments, "names")?,
        path,
        query,
        headers,
    }))
}

fn with_words(segments: &[String], words: &[&str]) -> Vec<String> {
    let words = words.iter().map(|word| (*word).to_owned());

    segments.iter().cloned().chain(words).collect()
}

/// The `static` that describes what has these `segments`, a name whose type was planned. Its last word, `kind`, keeps
/// apart a schema, an operation and a part with the same words.
fn table_name(segments: &[String], kind: &str) -> Result<String, TargetFailure> {
    let name = rust_identifier(with_words(segments, &[kind]), Role::Member, None)
        .map_err(|error| InternalError::new(error.to_string()))?
        .ok_or_else(|| InternalError::new(format!("the {kind} table has no Rust name")))?;

    Ok(name.to_ascii_uppercase())
}

fn param_fields(
    declared: &[Param],
    params: &[&Param],
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("parameter");
    let mut fields = IndexMap::new();

    for param in params {
        let segments = split_wire_name(&param.name)?;
        let place = param_location(declared, param, at);

        if let Some(field) =
            scope.member_name(&param.name, segments, Role::Member, place, refusals)?
        {
            fields.insert(param.name.clone(), field);
        }
    }

    Ok(fields)
}

fn object_fields(
    object: &ObjectSchema,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("member");
    let mut fields = IndexMap::new();

    for (index, property) in object.properties.iter().enumerate() {
        let segments = match &property.code_name {
            Some(code_name) => code_name.segments.clone(),
            None => split_wire_name(&property.name)?,
        };
        let place = at.below_index("properties", index);

        if let Some(field) =
            scope.member_name(&property.name, segments, Role::Member, place, refusals)?
        {
            fields.insert(property.name.clone(), field);
        }
    }

    Ok(fields)
}

fn enum_variants(
    enumeration: &Enum,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("enum value");
    let mut variants = IndexMap::new();

    for (index, value) in enumeration.values.iter().enumerate() {
        let segments = enum_case_segments(enumeration, value, index)?;
        let place = at.below_index("values", index);

        if let Some(variant) =
            scope.member_name(value, segments, Role::EnumMember, place, refusals)?
        {
            variants.insert(value.clone(), variant);
        }
    }

    Ok(variants)
}

fn union_variants(
    union: &UnionSchema,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = Scope::new("union variant");
    let mut variants = IndexMap::new();

    for (index, variant) in union.variants.iter().enumerate() {
        let segments = split_wire_name(&variant.tag)?;
        let place = at.below_index("variants", index);

        if let Some(name) =
            scope.member_name(&variant.tag, segments, Role::EnumMember, place, refusals)?
        {
            variants.insert(variant.tag.clone(), name);
        }
    }

    Ok(variants)
}

/// The Rust names one module, struct or enum already holds, each with its place in the contract.
struct Scope {
    kind: &'static str,
    taken: HashMap<String, IrLocation>,
}

impl Scope {
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            taken: HashMap::new(),
        }
    }

    fn planned_name(
        &mut self,
        name: &IrName,
        at: IrLocation,
        refusals: &mut Refusals,
    ) -> Option<String> {
        let Ok(role) = Role::from_str(name.role.as_str()) else {
            refusals.unknown_value(&at.below(&["role"]), name.role.as_str());

            return None;
        };

        self.role_name(name.segments.clone(), role, name.status, at, refusals)
    }

    /// The name of a type of the operation whose name has these `segments`.
    fn type_name(
        &mut self,
        segments: &[String],
        role: Role,
        at: IrLocation,
        refusals: &mut Refusals,
    ) -> Option<String> {
        self.role_name(segments.to_vec(), role, None, at, refusals)
    }

    fn role_name(
        &mut self,
        segments: Vec<String>,
        role: Role,
        status: Option<i64>,
        at: IrLocation,
        refusals: &mut Refusals,
    ) -> Option<String> {
        match rust_identifier(segments, role, status) {
            Ok(written) => {
                if let Some(written) = &written {
                    self.take(written, at, refusals);
                }

                written
            }
            Err(error) => {
                refusals.inconsistent(
                    INVALID_CODE,
                    &format!("The name is not one ADR 0007 builds an identifier from ({error})"),
                    &at,
                );

                None
            }
        }
    }

    fn member_name(
        &mut self,
        wire_name: &str,
        segments: Vec<String>,
        role: Role,
        at: IrLocation,
        refusals: &mut Refusals,
    ) -> Result<Option<String>, TargetFailure> {
        if segments.is_empty() {
            refusals.inconsistent(
                NO_SEGMENT_CODE,
                &format!("The {} '{wire_name}' has no name segment", self.kind),
                &at,
            );

            return Ok(None);
        }

        let written = rust_identifier(segments, role, None)
            .map_err(|error| InternalError::new(error.to_string()))?;

        if let Some(written) = &written {
            self.take(written, at, refusals);
        }

        Ok(written)
    }

    fn take(&mut self, written: &str, at: IrLocation, refusals: &mut Refusals) {
        let kind = self.kind;

        if let Some(earlier) = self.taken.get(written) {
            refusals.add(
                COLLISION_CODE,
                format!(
                    "The {kind} at {} and the {kind} at {} both give the Rust name '{written}'.",
                    earlier.member, at.member
                ),
                "Rename one of them in the contract, or give one a `codeName`.",
                &at,
            );

            return;
        }

        self.taken.insert(written.to_owned(), at);
    }
}

fn rust_identifier(
    segments: Vec<String>,
    role: Role,
    status: Option<i64>,
) -> Result<Option<String>, NamingError> {
    let name = Name {
        segments,
        role,
        status,
    };

    identifier(&name, Language::Rust, &IdentifierOptions::default())
}
