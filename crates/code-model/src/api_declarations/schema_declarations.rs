//! The value types of the kept schemas: a `final readonly` class per object and a backed enum
//! per enum (`SchemaTypes.php`).

use seampact_ir::{Enum, EnumId, ObjectSchema, Property, Schema, SchemaId, TypeUse as IrTypeUse};
use seampact_naming::{NameSource, Role, SegmentsOptions, SegmentsResult, segments_of};
use seampact_plan::server_forms::is_sensitive;
use seampact_target::{IrLocation, TargetFailure};

use crate::api_declarations::declaration_parts::{
    Constructor, bare_declaration, class_members, doc_lines, final_readonly_class, redaction,
};
use crate::api_declarations::file_names::FileNames;
use crate::api_declarations::{Builder, DeclarationRole};
use crate::class_file::ClassFile;
use crate::doc_comment_of;
use crate::identifier_names::{identifier_of, member_identifier_of};
use crate::languages::php_property_type;
use crate::tree::{
    Declaration, DeclarationKind, EnumCase, Expression, Member, TypeUse, Visibility,
};

const ENUM_BACKING_TYPE: &str = "string";

impl Builder<'_> {
    /// The enums, then the objects, each with a class the layout names.
    pub(crate) fn schema_declarations(&mut self) -> Result<(), TargetFailure> {
        let ir = self.input.ir;
        let layout = self.input.layout;

        for enum_id in &self.input.kept.enums {
            let (Some(class), Some(enumeration)) = (
                layout.enum_class(enum_id.as_str()),
                ir.enums.get(enum_id.as_str()),
            ) else {
                continue;
            };

            let file = ClassFile::new(self.input.rules, class);
            let declaration = self.enum_declaration(&file, enum_id, enumeration)?;

            self.push(DeclarationRole::Enum(enum_id.clone()), &file, declaration);
        }

        for schema_id in &self.input.kept.objects {
            let (Some(class), Some(Schema::Object(object))) = (
                layout.schema_class(schema_id.as_str()),
                ir.schemas.get(schema_id.as_str()),
            ) else {
                continue;
            };

            let mut file = ClassFile::new(self.input.rules, class);
            let declaration = self.object_declaration(&mut file, schema_id, object)?;

            self.push(
                DeclarationRole::Schema(schema_id.clone()),
                &file,
                declaration,
            );
        }

        Ok(())
    }

    fn enum_declaration(
        &mut self,
        file: &ClassFile,
        enum_id: &EnumId,
        enumeration: &Enum,
    ) -> Result<Declaration, TargetFailure> {
        let fallback = format!("The values of enum '{enum_id}'.");
        let mut cases: Vec<(String, String)> = Vec::new();
        let mut members = Vec::new();

        for (position, value) in enumeration.values.iter().enumerate() {
            let at = IrLocation::enum_location(enum_id.as_str())
                .below(&["values", &position.to_string()]);
            let segments = enum_value_segments(enumeration, value, position)?;

            if segments.is_empty() {
                self.refusals.inconsistent(
                    "enum.value.no-segment",
                    &format!("The enum value '{value}' yields no name segment"),
                    &at,
                );

                continue;
            }

            let case = identifier_of(self.input.rules, &segments, Role::EnumMember, None)?;

            if let Some((_, taken_by)) = cases
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&case))
            {
                self.refusals.add(
                    "name.collision",
                    format!(
                        "The enum case '{case}' would be written for both '{taken_by}' and '{value}' of enum '{enum_id}'."
                    ),
                    "Give one of the values a `codeName` in the contract.",
                    &at,
                );

                continue;
            }

            cases.push((case.clone(), value.clone()));
            members.push(Member::EnumCase(EnumCase {
                name: case,
                doc: Vec::new(),
                attributes: Vec::new(),
                value: Some(Expression::StringLiteral(value.clone())),
            }));
        }

        Ok(Declaration {
            kind: DeclarationKind::Enum {
                backing: Some(TypeUse::named(ENUM_BACKING_TYPE)),
            },
            doc: doc_lines(&doc_comment_of(Some(&enumeration.docs), &fallback)),
            members,
            ..bare_declaration(file.short_name())
        })
    }

    fn object_declaration(
        &mut self,
        file: &mut ClassFile,
        schema_id: &SchemaId,
        schema: &ObjectSchema,
    ) -> Result<Declaration, TargetFailure> {
        let fallback = format!("The schema '{schema_id}'.");
        let mut declaration = final_readonly_class(
            file.short_name(),
            doc_lines(&doc_comment_of(Some(&schema.docs), &fallback)),
        );
        let mut constructor = Constructor::default();
        let mut members: Vec<(String, String)> = Vec::new();
        let mut sensitive = Vec::new();

        for (index, property) in schema.properties.iter().enumerate() {
            let at = IrLocation::schema_location(schema_id.as_str())
                .below(&["properties", &index.to_string()]);
            let Some(member) = member_identifier_of(
                self.input.rules,
                &property.name,
                property.code_name.as_ref(),
            )?
            else {
                self.refusals.inconsistent(
                    "property.no-segment",
                    &format!("The property '{}' yields no name segment", property.name),
                    &at,
                );

                continue;
            };

            if let Some((_, taken_by)) = members
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&member))
            {
                self.refusals.add(
                    "name.collision",
                    format!(
                        "The property '${member}' would be written for both '{taken_by}' and '{}' of schema '{schema_id}'.",
                        property.name
                    ),
                    "Give one of the properties a `codeName` in the contract.",
                    &at,
                );

                continue;
            }

            members.push((member.clone(), property.name.clone()));

            let type_use = {
                let mut names = FileNames::new(self.input.layout, file);

                php_property_type(property, self.input.types, &mut names)?
            };
            let attributes =
                (self.input.idioms.validation_attributes)(&property_refinements(property));
            constructor.promote_with(&member, type_use, self.input.types, |parameter| {
                parameter.attributes.extend(attributes);
            });

            if property.sensitive || is_sensitive(&property.r#type) {
                sensitive.push(member);
            }
        }

        let redacted = redaction(&mut constructor.parameters, &sensitive);
        let mut constants = Vec::new();
        let mut methods = vec![constructor.into_method(Visibility::Public, Vec::new())];

        if let Some((constant, debug_info)) = redacted {
            constants.push(constant);
            methods.push(debug_info);
        }

        declaration.members = class_members(constants, methods);

        Ok(declaration)
    }
}

// The refinements the member's own scalar type carries; any other type has none.
fn property_refinements(property: &Property) -> seampact_ir::Refinements {
    match &property.r#type {
        IrTypeUse::Scalar(scalar) => scalar.refinements.clone(),
        _ => seampact_ir::Refinements::default(),
    }
}

fn enum_value_segments(
    enumeration: &Enum,
    value: &str,
    position: usize,
) -> Result<Vec<String>, TargetFailure> {
    if let Some(code_name) = enumeration
        .code_names
        .as_ref()
        .and_then(|code_names| code_names.get(value))
    {
        return Ok(code_name.segments.clone());
    }

    let options = SegmentsOptions {
        code_name: None,
        position: Some(position + 1),
    };
    let split = segments_of(value, NameSource::EnumValue, &options)
        .map_err(|error| seampact_diagnostics::InternalError::new(error.to_string()))?;

    Ok(match split {
        SegmentsResult::Segments(segments) => segments,
        SegmentsResult::NoSegment => Vec::new(),
    })
}
