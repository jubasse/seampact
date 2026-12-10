//! The records of the object schemas, the enums and the redaction constant of one api.

use std::collections::HashSet;

use seampact_code_model::{
    Constant, Declaration, DeclarationKind, EnumCase, Expression, JAVA, JavaTypeMapper, Member,
    Modifier, Presence, RecordComponent, TypeUse, Visibility, enum_case_segments, identifier_of,
    is_decimal, java_classes, record_members, redacted_to_string, short_name_of, static_member,
};
use seampact_ir::{Enum, ObjectSchema};
use seampact_naming::Role;
use seampact_plan::server_forms::{Refusals, is_sensitive};
use seampact_target::{IrLocation, TargetFailure};

use crate::java_declarations::{java_method, public_declaration, value_annotation};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::member_names::MemberNames;
use crate::spring_layout::SpringLayout;

const NON_ABSENT: &str = "NON_ABSENT";
const REDACTED_CONSTANT: &str = "REDACTED";
const REDACTED_TEXT: &str = "[redacted]";

/// A final record per object schema, its members in declaration order, sensitive ones redacted.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn object_record(
    class_name: &str,
    schema: &ObjectSchema,
    layout: &SpringLayout<'_>,
    refusals: &mut Refusals,
) -> Result<GeneratedType, TargetFailure> {
    let at = IrLocation::schema_location(schema.id.as_str());
    let mut member_names = MemberNames::new(at.clone());
    let mut names = JavaFileNames::new(layout, class_name);
    let mut components = Vec::new();

    for (index, property) in schema.properties.iter().enumerate() {
        let name_at = at.below_index("properties", index).below(&["name"]);
        let Some(name) = member_names.claim(
            &property.name,
            property.code_name.as_ref(),
            &name_at,
            refusals,
        )?
        else {
            continue;
        };
        let presence = Presence::of(property.optional, property.nullable);
        let type_use = JavaTypeMapper::new(&mut names).member_type(&property.r#type, presence)?;

        components.push(RecordComponent {
            wire_name: Some(property.name.clone()),
            redacted: property.sensitive || is_sensitive(&property.r#type),
            written_as_string: is_decimal(&property.r#type),
            ..RecordComponent::new(&name, type_use)
        });
    }

    let record = generated_record(class_name, &components, &mut names);

    Ok(names.finish(record))
}

/// A public record with the canonical constructor of `components` and its redacted `toString()`.
/// `NON_ABSENT` keeps an absent optional member absent on the wire whatever the app's mapper
/// includes.
pub fn generated_record(
    class_name: &str,
    components: &[RecordComponent],
    names: &mut JavaFileNames<'_, '_>,
) -> Declaration {
    let layout = names.layout();
    // The constant is imported only when a printed component uses it.
    let prints_redaction = components
        .iter()
        .any(|component| component.redacted && !component.withheld);
    let redaction = if prints_redaction {
        names.name(&layout.api_classes().redaction)
    } else {
        String::new()
    };
    let json_include = names.name(java_classes::JSON_INCLUDE);
    let simple_name = short_name_of(&JAVA, class_name);
    let mut record = public_declaration(DeclarationKind::Record, simple_name);

    record.attributes = vec![value_annotation(
        &json_include,
        static_member(&format!("{json_include}.Include"), NON_ABSENT),
    )];
    record.members = record_members(components, names);
    record.members.push(Member::Method(redacted_to_string(
        simple_name,
        components,
        &redaction,
    )));

    record
}

/// An enum per enum declaration, each constant carrying its wire value.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn enum_type(
    class_name: &str,
    enumeration: &Enum,
    layout: &SpringLayout<'_>,
    refusals: &mut Refusals,
) -> Result<GeneratedType, TargetFailure> {
    let at = IrLocation::enum_location(enumeration.id.as_str());
    let mut names = JavaFileNames::new(layout, class_name);
    let json_property = names.name(java_classes::JSON_PROPERTY);
    let mut declaration = public_declaration(
        DeclarationKind::Enum { backing: None },
        short_name_of(&JAVA, class_name),
    );
    let mut seen: HashSet<String> = HashSet::new();

    for (index, value) in enumeration.values.iter().enumerate() {
        let segments = enum_case_segments(enumeration, value, index)?;
        let constant = if segments.is_empty() {
            None
        } else {
            Some(identifier_of(&JAVA, &segments, Role::EnumMember, None)?)
        };
        let Some(constant) = constant.filter(|constant| seen.insert(constant.clone())) else {
            refusals.inconsistent(
                "enum.value.name",
                &format!(
                    "The enum value '{value}' gives no Java constant, or one another value gives"
                ),
                &at.below_index("values", index),
            );

            continue;
        };

        declaration.members.push(Member::EnumCase(EnumCase {
            name: constant,
            doc: Vec::new(),
            attributes: vec![value_annotation(
                &json_property,
                Expression::StringLiteral(value.clone()),
            )],
            value: None,
        }));
    }

    Ok(names.finish(declaration))
}

/// The api's redaction constant: `seampact-hooks`'s own is package-private.
#[must_use]
pub fn redaction_type(layout: &SpringLayout<'_>) -> GeneratedType {
    let class_name = &layout.api_classes().redaction;
    let names = JavaFileNames::new(layout, class_name);
    let simple_name = short_name_of(&JAVA, class_name);
    let mut declaration = public_declaration(DeclarationKind::Class, simple_name);

    declaration.modifiers = vec![Modifier::Final];
    declaration.members = vec![
        Member::Constant(Constant {
            name: REDACTED_CONSTANT.to_owned(),
            doc: Vec::new(),
            visibility: Some(Visibility::Public),
            type_use: Some(TypeUse::named(java_classes::STRING)),
            value: Expression::StringLiteral(REDACTED_TEXT.to_owned()),
        }),
        Member::Method(java_method(
            simple_name,
            Visibility::Private,
            Vec::new(),
            None,
            Some(Vec::new()),
        )),
    ];

    names.finish(declaration)
}
