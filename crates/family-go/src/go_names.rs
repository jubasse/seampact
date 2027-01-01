//! The Go names of one api: a type per schema and per enum, a field per member of an object, a constant per value of an
//! enum, and a wrapper per variant of a union.

use indexmap::IndexMap;
use seampact_code_model::{enum_case_segments, split_wire_name};
use seampact_ir::{ContractIr, Enum, KnownSchemaRef, ObjectSchema, UnionSchema};
use seampact_naming::{IdentifierOptions, Role};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::hook_names::{HookNames, hook_names};
use crate::name_scope::{NameScope, planned_identifier, wire_identifier};
use crate::operation_names::{OperationNames, endpoints_interfaces, error_types, operation_names};

const TYPE_KIND: &str = "type";
const MEMBER_KIND: &str = "member";
const ENUM_VALUE_KIND: &str = "enum value";
const VARIANT_KIND: &str = "union variant";
/// The end of a wrapper's name. Without it, the wrapper of an inline variant would have the name of its schema.
const VARIANT_SUFFIX: &str = "Variant";

/// The names of an api's generated packages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GoNames {
    /// The type of each schema, by schema id.
    pub schema_types: IndexMap<String, String>,
    /// The type of each enum, by enum id.
    pub enum_types: IndexMap<String, String>,
    /// The field of each member of each object schema, by schema id then wire name.
    pub fields: IndexMap<String, IndexMap<String, String>>,
    /// The constant of each value of each enum, by enum id then value.
    pub enum_constants: IndexMap<String, IndexMap<String, String>>,
    /// The wrapper of each variant of each union schema, by schema id then tag.
    pub union_variants: IndexMap<String, IndexMap<String, String>>,
    /// The types of each operation, by operation id.
    pub operations: IndexMap<String, OperationNames>,
    /// The operations of each interface of handlers, by the name of the interface.
    pub endpoints: IndexMap<String, Vec<String>>,
    /// The type of each error, by code.
    pub error_types: IndexMap<String, String>,
    /// The hooks the app answers.
    pub hooks: HookNames,
}

impl GoNames {
    /// The interface that holds the handler of the operation `id`.
    pub(crate) fn endpoints_of(&self, id: &str) -> Option<&str> {
        self.endpoints
            .iter()
            .find(|(_, held)| held.iter().any(|held_id| held_id == id))
            .map(|(interface, _)| interface.as_str())
    }
}

/// The names of `ir`'s schemas, enums, operations, errors and hooks.
///
/// Two names of one package or of one struct that are equal once written in Go are refused as `name.collision`, naming
/// both. `options` renames as [`crate::identifier_options`] read it.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn go_names(
    ir: &ContractIr,
    options: &IdentifierOptions,
    refusals: &mut Refusals,
) -> Result<GoNames, TargetFailure> {
    let mut names = GoNames::default();
    let mut package = NameScope::default();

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

        if let KnownSchemaRef::Object(object) = schema {
            let fields = object_fields(options, object, &at, refusals)?;

            names.fields.insert(schema_id.to_string(), fields);
        }

        let name_at = at.below(&["name"]);
        let Some(type_name) = planned_identifier(options, name, &name_at, refusals) else {
            continue;
        };

        package.take(TYPE_KIND, &type_name, name_at, refusals);

        if let KnownSchemaRef::Union(union) = schema {
            let variants = union_variants(options, union, &type_name, &at, &mut package, refusals)?;

            names.union_variants.insert(schema_id.to_string(), variants);
        }

        names.schema_types.insert(schema_id.to_string(), type_name);
    }

    for (enum_id, enumeration) in &ir.enums {
        let at = IrLocation::enum_location(enum_id.as_str());
        let name_at = at.below(&["name"]);
        let Some(type_name) = planned_identifier(options, &enumeration.name, &name_at, refusals)
        else {
            continue;
        };

        package.take(TYPE_KIND, &type_name, name_at, refusals);

        let constants = enum_constants(
            options,
            enumeration,
            &type_name,
            &at,
            &mut package,
            refusals,
        )?;

        names.enum_constants.insert(enum_id.to_string(), constants);
        names.enum_types.insert(enum_id.to_string(), type_name);
    }

    let mut server = NameScope::default();

    names.operations = operation_names(ir, options, &mut server, refusals)?;
    names.endpoints = endpoints_interfaces(ir, options, &mut server, refusals)?;
    names.error_types = error_types(ir, options, &mut server, refusals)?;
    names.hooks = hook_names(ir, options, &mut server, refusals)?;

    Ok(names)
}

fn object_fields(
    options: &IdentifierOptions,
    object: &ObjectSchema,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut scope = NameScope::default();
    let mut fields = IndexMap::new();

    for (index, property) in object.properties.iter().enumerate() {
        let segments = match &property.code_name {
            Some(code_name) => code_name.segments.clone(),
            None => split_wire_name(&property.name)?,
        };
        let place = at.below_index("properties", index);
        let field = wire_identifier(
            options,
            MEMBER_KIND,
            &property.name,
            segments,
            Role::Member,
            &place,
            refusals,
        )?;

        if let Some(field) = field {
            scope.take(MEMBER_KIND, &field, place, refusals);
            fields.insert(property.name.clone(), field);
        }
    }

    Ok(fields)
}

fn enum_constants(
    options: &IdentifierOptions,
    enumeration: &Enum,
    type_name: &str,
    at: &IrLocation,
    package: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut constants = IndexMap::new();

    for (index, value) in enumeration.values.iter().enumerate() {
        let segments = enum_case_segments(enumeration, value, index)?;
        let place = at.below_index("values", index);
        let ending = wire_identifier(
            options,
            ENUM_VALUE_KIND,
            value,
            segments,
            Role::EnumMember,
            &place,
            refusals,
        )?;

        if let Some(ending) = ending {
            let constant = format!("{type_name}{ending}");

            package.take(ENUM_VALUE_KIND, &constant, place, refusals);
            constants.insert(value.clone(), constant);
        }
    }

    Ok(constants)
}

fn union_variants(
    options: &IdentifierOptions,
    union: &UnionSchema,
    type_name: &str,
    at: &IrLocation,
    package: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut variants = IndexMap::new();

    for (index, variant) in union.variants.iter().enumerate() {
        let segments = split_wire_name(&variant.tag)?;
        let place = at.below_index("variants", index);
        let middle = wire_identifier(
            options,
            VARIANT_KIND,
            &variant.tag,
            segments,
            Role::EnumMember,
            &place,
            refusals,
        )?;

        if let Some(middle) = middle {
            let wrapper = format!("{type_name}{middle}{VARIANT_SUFFIX}");

            package.take(VARIANT_KIND, &wrapper, place, refusals);
            variants.insert(variant.tag.clone(), wrapper);
        }
    }

    Ok(variants)
}
