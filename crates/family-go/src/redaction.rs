//! What a generated type prints and logs in place of a sensitive value: the types that reach one, and their methods.

use std::collections::HashSet;

use seampact_ir::{ContractIr, KnownSchemaRef, Property, Schema, TypeUse};
use seampact_plan::server_forms::{REDACTED, is_sensitive};

use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_value::one_per_line;
use crate::go_writer::GoWriter;

const FORMAT_PACKAGE: &str = "fmt";
const TEXT_PACKAGE: &str = "io";
const LOG_PACKAGE: &str = "log/slog";

/// The schemas of an api that hold a sensitive value, at any depth.
#[derive(Debug, Clone)]
pub(crate) struct SensitiveSchemas<'run> {
    ids: HashSet<&'run str>,
}

/// How a member shows in the text and in the log of the struct that has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberDisplay {
    /// The member is sensitive: `[redacted]` stands for it.
    Redacted,
    /// The member's own type redacts what it holds, if anything.
    Value,
    /// A list or a pointer that leads to a sensitive value, logged as its text: the JSON handler of `slog` asks no item
    /// of a list for its `LogValue`, and reports a panic for a nil pointer.
    Text,
}

/// A member of a struct, as the struct prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrintedMember {
    /// The name of the Go field.
    pub(crate) field: String,
    /// The key of the member in a log.
    pub(crate) log_key: String,
    pub(crate) display: MemberDisplay,
}

impl<'run> SensitiveSchemas<'run> {
    /// The schemas of `ir` that lead to a sensitive value, by themselves or through others.
    pub(crate) fn of(ir: &'run ContractIr) -> Self {
        let mut found = Self {
            ids: HashSet::new(),
        };

        // A schema may lead back to itself: each round adds those that hold one of the rounds before.
        loop {
            let added: Vec<&str> = ir
                .schemas
                .iter()
                .filter(|(id, schema)| !found.contains(id.as_str()) && found.is_held_by(schema))
                .map(|(id, _)| id.as_str())
                .collect();

            if added.is_empty() {
                return found;
            }

            found.ids.extend(added);
        }
    }

    pub(crate) fn contains(&self, schema_id: &str) -> bool {
        self.ids.contains(schema_id)
    }

    /// How `property`, of the Go type `type_text`, shows.
    pub(crate) fn display_of(&self, property: &Property, type_text: &str) -> MemberDisplay {
        if property.sensitive || is_sensitive(&property.r#type) {
            return MemberDisplay::Redacted;
        }

        let is_list = matches!(property.r#type, TypeUse::Array(_));

        if (is_list || type_text.starts_with('*')) && self.is_reached_by(&property.r#type) {
            return MemberDisplay::Text;
        }

        MemberDisplay::Value
    }

    fn is_held_by(&self, schema: &Schema) -> bool {
        match KnownSchemaRef::try_from(schema) {
            Ok(KnownSchemaRef::Object(object)) => object
                .properties
                .iter()
                .any(|property| property.sensitive || self.is_reached_by(&property.r#type)),
            Ok(KnownSchemaRef::Union(union)) => union
                .variants
                .iter()
                .any(|variant| self.contains(variant.schema.as_str())),
            Ok(KnownSchemaRef::Map(map)) => map
                .keys
                .iter()
                .chain([&map.values])
                .any(|type_use| self.is_reached_by(type_use)),
            // The kind is refused where the schema is written.
            Err(_) => false,
        }
    }

    fn is_reached_by(&self, type_use: &TypeUse) -> bool {
        match type_use {
            TypeUse::Ref(reference) => self.contains(reference.schema.as_str()),
            TypeUse::Array(array) => self.is_reached_by(&array.items),
            _ => is_sensitive(type_use),
        }
    }
}

/// Writes the methods through which `fmt` and `slog` show the struct `type_name` without its sensitive values.
///
/// `Format` is there beside `String`, since a verb such as `%d` does not ask for the latter. In a log, `tag` comes
/// before the members, when there is one.
pub(crate) fn write_redacted_methods(
    writer: &mut GoWriter,
    imports: &mut GoImports,
    type_name: &str,
    tag: Option<(&str, &str)>,
    members: &[PrintedMember],
) {
    imports.standard(FORMAT_PACKAGE);
    imports.standard(TEXT_PACKAGE);
    imports.standard(LOG_PACKAGE);

    let printed = printed_text(type_name, members);
    let tag_attribute = tag.map(|(key, value)| text_attribute(key, &string_literal(value)));
    let attributes: Vec<String> = tag_attribute
        .into_iter()
        .chain(members.iter().map(log_attribute))
        .collect();
    let logged = one_per_line("slog.GroupValue(", &attributes, ")");
    let shows_a_value = members
        .iter()
        .any(|member| member.display != MemberDisplay::Redacted);
    let receiver = if shows_a_value {
        format!("v {type_name}")
    } else {
        type_name.to_owned()
    };

    writer.blank_line();
    writer.line("// String is the text of the value, without what is sensitive in it.");
    writer.block(&format!("func ({receiver}) String() string"), |body| {
        body.line(&format!("return {printed}"));
    });
    writer.blank_line();
    writer.line("// GoString is the text of String.");
    writer.block(&format!("func (v {type_name}) GoString() string"), |body| {
        body.line("return v.String()");
    });
    writer.blank_line();
    writer.line("// Format writes the text of String, whatever the verb.");
    writer.block(
        &format!("func (v {type_name}) Format(state fmt.State, _ rune)"),
        |body| {
            body.line("_, _ = io.WriteString(state, v.String())");
        },
    );
    writer.blank_line();
    writer.line("// LogValue is the value for a log, without what is sensitive in it.");
    writer.block(
        &format!("func ({receiver}) LogValue() slog.Value"),
        |body| {
            body.line(&format!("return {logged}"));
        },
    );
}

/// The expression of the text `Type{Name:value Secret:[redacted]}`.
fn printed_text(type_name: &str, members: &[PrintedMember]) -> String {
    let shown: Vec<String> = members
        .iter()
        .map(|member| match member.display {
            MemberDisplay::Redacted => format!("{}:{REDACTED}", member.field),
            MemberDisplay::Value | MemberDisplay::Text => format!("{}:%+v", member.field),
        })
        .collect();
    let text = string_literal(&format!("{type_name}{{{}}}", shown.join(" ")));
    let values: Vec<String> = members
        .iter()
        .filter(|member| member.display != MemberDisplay::Redacted)
        .map(|member| format!("v.{}", member.field))
        .collect();

    if values.is_empty() {
        return text;
    }

    one_per_line("fmt.Sprintf(", &[vec![text], values].concat(), ")")
}

fn log_attribute(member: &PrintedMember) -> String {
    let key = &member.log_key;
    let value = format!("v.{}", member.field);

    match member.display {
        MemberDisplay::Redacted => text_attribute(key, &string_literal(REDACTED)),
        MemberDisplay::Value => format!("slog.Any({}, {value})", string_literal(key)),
        MemberDisplay::Text => text_attribute(key, &format!("fmt.Sprint({value})")),
    }
}

fn text_attribute(key: &str, value: &str) -> String {
    format!("slog.String({}, {value})", string_literal(key))
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{
        TestResult, add_object, add_schema, json_at_mut, property, reference, reference_ir_with,
        text, with_members,
    };
    use serde_json::json;

    use super::*;

    #[test]
    fn a_map_leads_to_the_sensitive_values_of_its_keys_and_values() -> TestResult {
        let ir = reference_ir_with("tasks", |document| {
            let secret = with_members(text(), &json!({ "sensitive": true }));
            let to_map = |id: &str| property("map", &reference(id), &json!({}));

            *json_at_mut(document, "/schemas")? = json!({});

            for (id, form) in [
                ("Plain", json!({ "kind": "map", "values": text() })),
                (
                    "ByKey",
                    json!({ "kind": "map", "keys": secret, "values": text() }),
                ),
                ("ByValue", json!({ "kind": "map", "values": secret })),
            ] {
                add_schema(document, id, &["map"], &form)?;
            }

            add_object(document, "Holder", &["holder"], &[to_map("ByValue")])?;
            add_object(document, "Other", &["other"], &[to_map("Plain")])
        })?;
        let mut found: Vec<&str> = SensitiveSchemas::of(&ir).ids.into_iter().collect();

        found.sort_unstable();

        assert_eq!(found, ["ByKey", "ByValue", "Holder"]);

        Ok(())
    }
}
