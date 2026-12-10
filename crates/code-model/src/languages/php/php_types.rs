//! The PHP types of the IR's type uses (ADR 0023 "Types and validation"): `DateTimeImmutable`
//! for a `date-time`, `int` for an integer, a backed enum, a readonly class per object, `array`
//! with a `list<T>` `PHPDoc`; `?T` for an optional or a nullable member, and `seampact/hooks`'s
//! `Field` for one both optional and nullable.

use seampact_ir::{Param, Property};
use seampact_target::TargetFailure;

use crate::tree::TypeUse;
use crate::type_mapping::{TypeMapping, TypeNames, map_type_use, or_null, without_null};

/// The class a member both optional and nullable is typed with.
pub(crate) const FIELD_CLASS: &str = "Seampact\\Hooks\\Field";

/// What the `PHPDoc` writes for the PHP type of an array.
const DOC_LIST: &str = "list";

/// The marker of a generic in a `PHPDoc` type.
const GENERIC_OPEN: char = '<';

/// The type of an object property: `?T` when optional or nullable, `Field<T>` when both.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a type use no PHP type exists for.
pub fn php_property_type(
    property: &Property,
    types: &TypeMapping,
    names: &mut dyn TypeNames,
) -> Result<TypeUse, TargetFailure> {
    let plain = map_type_use(&property.r#type, types, names)?;

    if property.optional && property.nullable {
        return Ok(TypeUse::Named {
            name: names.mapped_type(FIELD_CLASS),
            arguments: vec![without_null(plain)],
        });
    }

    if property.optional || property.nullable {
        return Ok(or_null(plain, types));
    }

    Ok(plain)
}

/// The type of a parameter: `?T` when it is optional.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a type use no PHP type exists for.
pub fn php_param_type(
    param: &Param,
    types: &TypeMapping,
    names: &mut dyn TypeNames,
) -> Result<TypeUse, TargetFailure> {
    let plain = map_type_use(&param.r#type, types, names)?;

    if param.required {
        return Ok(plain);
    }

    Ok(or_null(plain, types))
}

/// The `PHPDoc` form of `type_use`: `list<T>` for an array, `?T` or `T|null` for a nullable type.
#[must_use]
pub fn php_doc_type(type_use: &TypeUse, types: &TypeMapping) -> String {
    match type_use {
        TypeUse::Named { name, arguments } if arguments.is_empty() => name.clone(),
        TypeUse::Named { name, arguments } => {
            // A list and a map share the PHP name `array`; only the one-argument form is a list.
            let written_name = if name == types.list && arguments.len() == 1 {
                DOC_LIST
            } else {
                name
            };
            let written_arguments: Vec<String> = arguments
                .iter()
                .map(|argument| php_doc_type(argument, types))
                .collect();

            format!("{written_name}<{}>", written_arguments.join(", "))
        }
        TypeUse::Annotated { inner, .. } => php_doc_type(inner, types),
        TypeUse::WithMetadata { base, .. } => php_doc_type(base, types),
        TypeUse::Nullable(inner) => {
            let doc = php_doc_type(inner, types);

            if doc.contains(GENERIC_OPEN) {
                format!("{doc}|null")
            } else {
                format!("?{doc}")
            }
        }
    }
}

/// The `@param` line of the parameter `parameter_name` when the `PHPDoc` says more than the
/// native type (a generic), so the line is worth writing.
#[must_use]
pub fn php_param_doc_line(
    parameter_name: &str,
    type_use: &TypeUse,
    types: &TypeMapping,
) -> Option<String> {
    let doc = php_doc_type(type_use, types);

    doc.contains(GENERIC_OPEN)
        .then(|| format!("@param {doc} ${parameter_name}"))
}

#[cfg(test)]
mod tests {
    use seampact_ir::{EnumId, SchemaId};
    use serde_json::json;

    use super::*;
    use crate::{PHP, PHP_TYPES, PhpClassFile};

    const TASK_CLASS: &str = "App\\Schemas\\Task";

    /// The names of an app: `Task` and `Status` classes, claimed in one file.
    struct AppNames {
        file: PhpClassFile,
    }

    impl AppNames {
        fn for_class(class_name: &str) -> Self {
            Self {
                file: PhpClassFile::new(&PHP, class_name),
            }
        }
    }

    impl TypeNames for AppNames {
        fn schema_type(&mut self, schema: &SchemaId) -> Option<String> {
            (schema.as_str() == "Task").then(|| self.file.name(TASK_CLASS))
        }

        fn enum_type(&mut self, enumeration: &EnumId) -> Option<String> {
            (enumeration.as_str() == "Status").then(|| self.file.name("App\\Enums\\Status"))
        }

        fn mapped_type(&mut self, mapped: &str) -> String {
            self.file.name(mapped)
        }
    }

    fn property(members: serde_json::Value) -> Property {
        let mut written = json!({
            "name": "added", "optional": false, "nullable": false, "sensitive": false,
            "deprecated": false, "docs": {}, "extensions": {},
            "origin": { "layer": "api", "pointer": "/added" }
        });

        if let (Some(base), serde_json::Value::Object(extra)) = (written.as_object_mut(), members) {
            base.extend(extra);
        }

        serde_json::from_value(written).expect("a property")
    }

    fn string_use() -> serde_json::Value {
        json!({ "kind": "scalar", "type": "string", "refinements": {} })
    }

    fn type_of(property: &Property, names: &mut AppNames) -> (TypeUse, String) {
        let written = php_property_type(property, &PHP_TYPES, names).expect("a PHP type");
        let doc = php_doc_type(&written, &PHP_TYPES);

        (written, doc)
    }

    #[test]
    fn a_property_both_optional_and_nullable_is_a_field() {
        let mut names = AppNames::for_class(TASK_CLASS);
        let both = property(json!({ "optional": true, "nullable": true, "type": string_use() }));
        let (written, doc) = type_of(&both, &mut names);

        assert_eq!(
            written,
            TypeUse::Named {
                name: "Field".to_owned(),
                arguments: vec![TypeUse::named("string")],
            }
        );
        assert_eq!(doc, "Field<string>");
        assert_eq!(
            names
                .file
                .imports()
                .iter()
                .map(|import| import.path.as_str())
                .collect::<Vec<_>>(),
            [FIELD_CLASS]
        );
    }

    #[test]
    fn a_nullable_list_is_an_array_with_a_list_doc_or_null() {
        let mut names = AppNames::for_class(TASK_CLASS);
        let list = property(json!({
            "nullable": true,
            "type": { "kind": "array", "items": { "kind": "scalar", "type": "integer", "refinements": {} } }
        }));
        let (written, doc) = type_of(&list, &mut names);

        assert_eq!(
            written,
            TypeUse::Named {
                name: "array".to_owned(),
                arguments: vec![TypeUse::named("int")],
            }
            .nullable()
        );
        assert_eq!(doc, "list<int>|null");
        assert_eq!(
            php_param_doc_line("tags", &written, &PHP_TYPES).as_deref(),
            Some("@param list<int>|null $tags")
        );
    }

    #[test]
    fn a_map_keeps_the_array_name_in_its_doc_where_a_list_writes_list() {
        let map = TypeUse::Named {
            name: "array".to_owned(),
            arguments: vec![TypeUse::named("string"), TypeUse::named("Task")],
        };

        assert_eq!(php_doc_type(&map, &PHP_TYPES), "array<string, Task>");
    }

    #[test]
    fn an_optional_date_time_is_a_nullable_imported_class() {
        let mut names = AppNames::for_class(TASK_CLASS);
        let date = property(json!({
            "optional": true,
            "type": { "kind": "scalar", "type": "string", "format": "date-time", "refinements": {} }
        }));
        let (written, doc) = type_of(&date, &mut names);

        assert_eq!(written, TypeUse::named("DateTimeImmutable").nullable());
        assert_eq!(doc, "?DateTimeImmutable");
        assert_eq!(php_param_doc_line("at", &written, &PHP_TYPES), None);
        assert_eq!(names.file.imports()[0].path, "DateTimeImmutable");
    }

    #[test]
    fn an_opaque_value_is_mixed_and_never_wrapped() {
        let mut names = AppNames::for_class(TASK_CLASS);
        let opaque = property(json!({
            "optional": true,
            "type": { "kind": "opaque", "reason": "unknown", "origin": { "layer": "api", "pointer": "/x" } }
        }));
        let (written, doc) = type_of(&opaque, &mut names);

        assert_eq!(written, TypeUse::named("mixed"));
        assert_eq!(doc, "mixed");
    }

    #[test]
    fn a_class_the_target_does_not_write_and_a_file_are_internal_failures() {
        let mut names = AppNames::for_class(TASK_CLASS);
        let missing = property(json!({ "type": { "kind": "ref", "schema": "Missing" } }));
        let file = property(json!({ "type": { "kind": "file", "media": ["image/png"] } }));

        for unwritten in [&missing, &file] {
            assert!(matches!(
                php_property_type(unwritten, &PHP_TYPES, &mut names),
                Err(TargetFailure::Internal(_))
            ));
        }
    }

    #[test]
    fn an_optional_parameter_is_nullable_and_a_required_one_is_not() {
        let mut names = AppNames::for_class("App\\Http\\GetTaskPath");
        let required: Param =
            serde_json::from_value(json!({ "name": "id", "type": string_use(), "required": true }))
                .expect("a param");
        let optional = Param {
            required: false,
            ..required.clone()
        };

        let required_type = php_param_type(&required, &PHP_TYPES, &mut names).expect("a type");
        let optional_type = php_param_type(&optional, &PHP_TYPES, &mut names).expect("a type");

        assert_eq!(php_doc_type(&required_type, &PHP_TYPES), "string");
        assert_eq!(php_doc_type(&optional_type, &PHP_TYPES), "?string");
    }

    #[test]
    fn a_ref_and_an_enum_are_written_through_the_file_names() {
        let mut names = AppNames::for_class("App\\Http\\GetTaskResult");
        let task = property(json!({ "type": { "kind": "ref", "schema": "Task" } }));
        let status = property(json!({
            "nullable": true, "type": { "kind": "enum", "enum": "Status" }
        }));

        assert_eq!(type_of(&task, &mut names).1, "Task");
        assert_eq!(type_of(&status, &mut names).1, "?Status");
    }
}
