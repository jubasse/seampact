//! The `schemas` module of an api on the DRF target: a `StrEnum` per enum and a frozen, slotted,
//! keyword-only dataclass per object schema, which the handler reads. A member both optional and
//! nullable is a `Field` of `seampact.hooks`, absent by default; an optional member that is not
//! nullable is `None` when absent. Value rules are not part of the types: the serializers check
//! them.

use seampact_code_model::{Declaration, Expression, Member, SourceFile, TypeUse};
use seampact_diagnostics::InternalError;
use seampact_family_python::{
    ABC_ALIAS, ApiNames, HOOKS_ALIAS, class_declaration, constant, field, frozen_keyword_dataclass,
    frozen_keyword_dataclass_with_own_repr, generic, redacted_marker_class, redacted_reprs,
    undocumented_class,
};
use seampact_ir::{ContractIr, KnownSchemaRef, KnownTypeUseRef, ObjectSchema, Property, SchemaId};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::module_parts::ModuleParts;
use crate::python_types::{PythonTypes, use_nullable};

const DATACLASSES_MODULE: &str = "dataclasses";
const DATACLASSES_ALIAS: &str = "_dataclasses";
const ENUM_ALIAS: &str = "_enum";

/// A dataclass the module declares: its docstring (none for a class of members alone), members,
/// and which attributes its `repr` prints `[redacted]`.
#[derive(Debug, Clone, Default)]
pub(crate) struct DataclassBlock {
    pub(crate) doc: Option<String>,
    pub(crate) members: Vec<Member>,
    /// Every attribute in order, and those the `repr` hides; empty when none is hidden.
    pub(crate) attributes: Vec<String>,
    pub(crate) redacted: Vec<String>,
}

/// The frozen dataclasses of one generated module. A class with sensitive members gets the
/// generated `__repr__` and `__rich_repr__` that print them `[redacted]`; the module declares the
/// marker they print once, before its first use.
#[derive(Debug, Default)]
pub(crate) struct FrozenDataclasses {
    marker_declared: bool,
}

impl FrozenDataclasses {
    /// Declares the class `class_name` in `parts`.
    pub(crate) fn declare(
        &mut self,
        parts: &mut ModuleParts<'_>,
        class_name: &str,
        block: DataclassBlock,
    ) {
        parts.imported(DATACLASSES_MODULE, DATACLASSES_ALIAS);

        let DataclassBlock {
            doc,
            mut members,
            attributes,
            redacted,
        } = block;
        let decorator = if redacted.is_empty() {
            frozen_keyword_dataclass()
        } else {
            frozen_keyword_dataclass_with_own_repr()
        };

        if !redacted.is_empty() {
            if !self.marker_declared {
                self.marker_declared = true;
                parts.declare(redacted_marker_class());
            }

            let abc = parts.imported("collections.abc", ABC_ALIAS);
            let all: Vec<&str> = attributes.iter().map(String::as_str).collect();
            let hidden: Vec<&str> = redacted.iter().map(String::as_str).collect();

            members.extend(redacted_reprs(class_name, &all, &hidden, &abc));
        }

        let declaration = match doc {
            Some(doc) => class_declaration(class_name, doc, vec![decorator], Vec::new(), members),
            None => Declaration {
                attributes: vec![decorator],
                ..undocumented_class(class_name, Vec::new(), members)
            },
        };

        parts.declare(declaration);
    }
}

/// A use of a declared scalar marked sensitive.
pub(crate) fn is_sensitive_use(type_use: &seampact_ir::TypeUse) -> bool {
    matches!(
        KnownTypeUseRef::try_from(type_use),
        Ok(KnownTypeUseRef::Scalar(scalar)) if scalar.sensitive == Some(true)
    )
}

/// The `schemas` module of the api `ir` describes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name `names` lacks.
pub(crate) fn dataclass_schemas_module(
    ir: &ContractIr,
    names: &ApiNames,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let mut parts = ModuleParts::new(refusals);
    let mut types = PythonTypes::new(ir, names, "").tracking_defined();
    let mut dataclasses = FrozenDataclasses::default();
    let mut enum_ids: Vec<&str> = ir.enums.keys().map(seampact_ir::EnumId::as_str).collect();

    enum_ids.sort_unstable();

    for enum_id in enum_ids {
        declare_enum(&mut parts, names, enum_id)?;
    }

    let mut schema_ids: Vec<&SchemaId> = ir.schemas.keys().collect();

    schema_ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));

    for schema_id in schema_ids {
        let Some(schema) = ir.schemas.get(schema_id.as_str()) else {
            continue;
        };
        let at = IrLocation::schema_location(schema_id.as_str());

        match KnownSchemaRef::try_from(schema) {
            Ok(KnownSchemaRef::Object(object)) => {
                let block =
                    dataclass_block(&mut parts, &types, names, schema_id.as_str(), object, &at);

                dataclasses.declare(&mut parts, class_name(names, schema_id.as_str())?, block);
                types.mark_defined(schema_id.as_str());
            }
            Ok(KnownSchemaRef::Map(_)) => refuse_schema_form(&mut parts, "map", &at),
            Ok(KnownSchemaRef::Union(_)) => refuse_schema_form(&mut parts, "union", &at),
            Err(_) => parts
                .refusals
                .unknown_value(&at.below(&["kind"]), schema.tag()),
        }
    }

    Ok(parts.into_source_file(format!("The schema types of api '{}'.", ir.api.id)))
}

fn refuse_schema_form(parts: &mut ModuleParts<'_>, kind: &str, at: &IrLocation) {
    parts.refusals.waiting(
        &format!("schema.{kind}"),
        &format!("A {kind} schema"),
        at,
        Delivery::Consumer,
    );
}

fn class_name<'names>(
    names: &'names ApiNames,
    schema_id: &str,
) -> Result<&'names str, InternalError> {
    names
        .schema_classes
        .get(schema_id)
        .map(String::as_str)
        .ok_or_else(|| {
            InternalError::new(format!("the names hold no class for schema '{schema_id}'"))
        })
}

fn declare_enum(
    parts: &mut ModuleParts<'_>,
    names: &ApiNames,
    enum_id: &str,
) -> Result<(), TargetFailure> {
    let class = names.enum_classes.get(enum_id).ok_or_else(|| {
        InternalError::new(format!("the names hold no class for enum '{enum_id}'"))
    })?;
    let values = names.enum_members.get(enum_id).ok_or_else(|| {
        InternalError::new(format!("the names hold no members for enum '{enum_id}'"))
    })?;
    let members: Vec<Member> = values
        .iter()
        .map(|(value, member)| constant(member, None, Expression::StringLiteral(value.clone())))
        .collect();
    let enumeration = parts.imported("enum", ENUM_ALIAS);

    parts.declare(undocumented_class(
        class,
        vec![TypeUse::named(&format!("{enumeration}.StrEnum"))],
        members,
    ));

    Ok(())
}

fn dataclass_block(
    parts: &mut ModuleParts<'_>,
    types: &PythonTypes<'_>,
    names: &ApiNames,
    schema_id: &str,
    schema: &ObjectSchema,
    at: &IrLocation,
) -> DataclassBlock {
    let attributes_by_wire = names.members.get(schema_id);
    let mut block = DataclassBlock::default();

    for (index, property) in schema.properties.iter().enumerate() {
        let Some(attribute) = attributes_by_wire.and_then(|named| named.get(&property.name)) else {
            continue;
        };

        block.members.push(member(
            parts,
            types,
            attribute,
            property,
            &at.below_index("properties", index),
        ));
        block.attributes.push(attribute.clone());

        if property.sensitive || is_sensitive_use(&property.r#type) {
            block.redacted.push(attribute.clone());
        }
    }

    if block.members.is_empty() {
        block.doc = Some(format!("The schema '{schema_id}', which has no member."));
    }

    block
}

fn member(
    parts: &mut ModuleParts<'_>,
    types: &PythonTypes<'_>,
    attribute: &str,
    property: &Property,
    at: &seampact_target::IrLocation,
) -> Member {
    if property.default.is_some() {
        parts.refusals.waiting(
            "member.default",
            "A member with a default",
            &at.below(&["default"]),
            Delivery::Consumer,
        );
    }

    let type_nullable = use_nullable(&property.r#type);
    let suffix = if (property.optional || property.nullable) && !type_nullable {
        " | None"
    } else {
        ""
    };
    let annotation = types.annotation(parts, &property.r#type, suffix, &at.below(&["type"]));

    if property.optional && (property.nullable || type_nullable) {
        let hooks = parts.imported("seampact.hooks", HOOKS_ALIAS);

        return field(
            attribute,
            generic(&format!("{hooks}.Field"), vec![TypeUse::named(&annotation)]),
            Some(Expression::Name(format!("{hooks}.Absent.ABSENT"))),
        );
    }

    field(
        attribute,
        TypeUse::named(&annotation),
        property.optional.then_some(Expression::Null),
    )
}
