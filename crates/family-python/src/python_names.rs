//! The Python names of one api (ADR 0007 sections 4 and 5): a class per object schema and per
//! enum, an attribute per object member and an upper snake case member per enum value.

use std::str::FromStr;

use indexmap::IndexMap;
use seampact_code_model::{PYTHON, identifier_of, member_identifier_of};
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Enum, EnumId, Name, ObjectSchema, Param, Schema, SchemaId};
use seampact_naming::{NameSource, Role, SegmentsOptions, SegmentsResult, segments_of};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

/// The name an unreadable role leaves behind, after its refusal.
const PLACEHOLDER_CLASS: &str = "_";

/// The refusal code of two names of one kind giving one Python name.
const COLLISION_CODE: &str = "name.collision";

/// The refusal code of a name with no segment to write an identifier from.
const NO_SEGMENT_CODE: &str = "name.segment.missing";

/// The Python names of an api: its classes and the attributes and members they hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApiNames {
    /// The class of each object schema, by schema id.
    pub schema_classes: IndexMap<String, String>,
    /// The class of each enum, by enum id.
    pub enum_classes: IndexMap<String, String>,
    /// The attribute of each member of each object schema, by schema id then wire name.
    pub members: IndexMap<String, IndexMap<String, String>>,
    /// The member of each value of each enum, by enum id then value.
    pub enum_members: IndexMap<String, IndexMap<String, String>>,
}

/// The names of `ir`'s schemas and enums; two classes, two members of one object or two members
/// of one enum that give one name are refused as `name.collision`, naming both.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn api_names(ir: &ContractIr, refusals: &mut Refusals) -> Result<ApiNames, TargetFailure> {
    let mut names = ApiNames::default();
    let mut objects: Vec<(&SchemaId, &ObjectSchema)> = ir
        .schemas
        .iter()
        .filter_map(|(schema_id, schema)| match schema {
            Schema::Object(object) => Some((schema_id, object)),
            _ => None,
        })
        .collect();
    let mut enums: Vec<(&EnumId, &Enum)> = ir.enums.iter().collect();

    objects.sort_by_key(|(schema_id, _)| schema_id.as_str());
    enums.sort_by_key(|(enum_id, _)| enum_id.as_str());

    for (schema_id, object) in &objects {
        let at = IrLocation::schema_location(schema_id.as_str()).below(&["name"]);
        let class = type_identifier(&object.name, &at, refusals)?;

        names.schema_classes.insert(schema_id.to_string(), class);
    }

    for (enum_id, enumeration) in &enums {
        let at = IrLocation::enum_location(enum_id.as_str()).below(&["name"]);
        let class = type_identifier(&enumeration.name, &at, refusals)?;

        names.enum_classes.insert(enum_id.to_string(), class);
    }

    let mut classes: Vec<(String, IrLocation)> = Vec::new();

    for (schema_id, class) in &names.schema_classes {
        classes.push((
            class.clone(),
            IrLocation::schema_location(schema_id).below(&["name"]),
        ));
    }

    for (enum_id, class) in &names.enum_classes {
        classes.push((
            class.clone(),
            IrLocation::enum_location(enum_id).below(&["name"]),
        ));
    }

    refuse_collisions(&classes, "class", refusals);

    for (schema_id, object) in &objects {
        let members = object_members(schema_id, object, refusals)?;

        names.members.insert(schema_id.to_string(), members);
    }

    for (enum_id, enumeration) in &enums {
        let members = enum_members(enum_id, enumeration, refusals)?;

        names.enum_members.insert(enum_id.to_string(), members);
    }

    Ok(names)
}

/// The attribute of a member or parameter written `written`, `None` when the name has no
/// segment.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn member_identifier(
    written: &str,
    code_name: Option<&Name>,
) -> Result<Option<String>, TargetFailure> {
    member_identifier_of(&PYTHON, written, code_name)
}

/// The position, parameter and attribute of each parameter of one part (path, query or headers)
/// placed at `at`; a parameter with no name segment is refused, and so are two that give one
/// attribute.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn part_attributes<'ir>(
    params: &[&'ir Param],
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Vec<(usize, &'ir Param, String)>, TargetFailure> {
    let mut attributes: Vec<(usize, &Param, String)> = Vec::new();

    for (index, param) in params.iter().enumerate() {
        let Some(attribute) = member_identifier(&param.name, None)? else {
            refusals.inconsistent(
                NO_SEGMENT_CODE,
                &format!("The parameter '{}' has no name segment", param.name),
                at,
            );

            continue;
        };

        attributes.push((index, param, attribute));
    }

    let placed: Vec<(String, IrLocation)> = attributes
        .iter()
        .map(|(index, _, attribute)| (attribute.clone(), at.at_index(*index)))
        .collect();

    refuse_collisions(&placed, "parameter", refusals);

    Ok(attributes)
}

fn object_members(
    schema_id: &SchemaId,
    object: &ObjectSchema,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let at = IrLocation::schema_location(schema_id.as_str()).below(&["properties"]);
    let mut attributes: IndexMap<String, String> = IndexMap::new();
    let mut placed: Vec<(String, IrLocation)> = Vec::new();

    for (index, member) in object.properties.iter().enumerate() {
        let Some(attribute) = member_identifier(&member.name, member.code_name.as_ref())? else {
            refusals.inconsistent(
                NO_SEGMENT_CODE,
                &format!("The member '{}' has no name segment", member.name),
                &at,
            );

            continue;
        };

        placed.push((attribute.clone(), at.at_index(index)));
        attributes.insert(member.name.clone(), attribute);
    }

    refuse_collisions(&placed, "member", refusals);

    Ok(attributes)
}

fn enum_members(
    enum_id: &EnumId,
    enumeration: &Enum,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let at = IrLocation::enum_location(enum_id.as_str());
    let mut members: IndexMap<String, String> = IndexMap::new();

    for (index, value) in enumeration.values.iter().enumerate() {
        let value_at = at.below_index("values", index);
        let code_name = enumeration
            .code_names
            .as_ref()
            .and_then(|code_names| code_names.get(value.as_str()));
        let member = enum_member(value, index + 1, code_name, &value_at, refusals)?;

        members.insert(value.clone(), member);
    }

    let placed: Vec<(String, IrLocation)> = members
        .values()
        .enumerate()
        .map(|(index, member)| (member.clone(), at.below_index("values", index)))
        .collect();

    refuse_collisions(&placed, "enum member", refusals);

    Ok(members)
}

fn enum_member(
    value: &str,
    position: usize,
    code_name: Option<&Name>,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let segments = match code_name {
        Some(code_name) => code_name.segments.clone(),
        None => enum_value_segments(value, position)?,
    };

    if segments.is_empty() {
        refusals.inconsistent(
            NO_SEGMENT_CODE,
            &format!("The enum value '{value}' has no name segment"),
            at,
        );

        return Ok(value.to_owned());
    }

    identifier_of(&PYTHON, &segments, Role::EnumMember, None)
}

// The segments of an enum value written without a code name; none when it has no segment.
fn enum_value_segments(value: &str, position: usize) -> Result<Vec<String>, TargetFailure> {
    let options = SegmentsOptions {
        code_name: None,
        position: Some(position),
    };
    let split = segments_of(value, NameSource::EnumValue, &options)
        .map_err(|error| InternalError::new(error.to_string()))?;

    match split {
        SegmentsResult::Segments(segments) => Ok(segments),
        SegmentsResult::NoSegment => Ok(Vec::new()),
    }
}

fn type_identifier(
    name: &Name,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let Ok(role) = Role::from_str(name.role.as_str()) else {
        refusals.unknown_value(&at.below(&["role"]), name.role.as_str());

        return Ok(PLACEHOLDER_CLASS.to_owned());
    };

    identifier_of(&PYTHON, &name.segments, role, name.status)
}

// Two identifiers of one kind that are equal, the first place named by every later one.
fn refuse_collisions(placed: &[(String, IrLocation)], kind: &str, refusals: &mut Refusals) {
    let mut first_place: IndexMap<&str, &IrLocation> = IndexMap::new();

    for (identifier, at) in placed {
        let earlier = *first_place.entry(identifier).or_insert(at);

        if std::ptr::eq(earlier, at) {
            continue;
        }

        refusals.add(
            COLLISION_CODE,
            format!(
                "The {kind} at {} and the {kind} at {} both give the Python name '{identifier}'.",
                earlier.member, at.member
            ),
            "Rename one of them in the contract, or give one a `codeName`.",
            at,
        );
    }
}
