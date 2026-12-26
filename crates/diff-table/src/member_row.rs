//! The row of an IR definition's member in the classification table.

use crate::diff_kind::DiffKind;
use crate::ir_definition::IrDefinition;
use crate::member_rows_data::MEMBER_ROWS;

/// The row a member's changes land on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberRow {
    /// Any change of the member is a change of this row.
    Kind(DiffKind),
    /// Every change of the member is one case of one row.
    Fixed {
        /// The row.
        kind: DiffKind,
        /// The row's case.
        case_name: &'static str,
    },
}

/// A member whose every change is one case of one row.
pub(crate) const fn fixed(kind: DiffKind, case_name: &'static str) -> MemberRow {
    MemberRow::Fixed { kind, case_name }
}

/// The row of `member` of `definition`; `unclassified` for a member the table does not list.
///
/// Unlike the TypeScript lookup, a member named like an `Object.prototype` property
/// (`constructor`, `toString`) is not listed either, so it is `unclassified`.
#[must_use]
pub fn member_row(definition: IrDefinition, member: &str) -> MemberRow {
    MEMBER_ROWS
        .iter()
        .find(|(name, _)| *name == definition)
        .and_then(|(_, rows)| rows.iter().find(|(name, _)| *name == member))
        .map_or(MemberRow::Kind(DiffKind::Unclassified), |(_, row)| *row)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error;
    use std::fs;
    use std::path::Path;

    use serde_json::{Map, Value};

    use crate::member_rows_data::MEMBER_ROWS;

    /// The source map is no part of the contract the diff compares.
    const SOURCE_MAP_SCHEMA_FILE: &str = "source-map.schema.json";

    /// An IR change fails here until its members have rows, and a removed member until its row goes.
    #[test]
    fn the_table_has_one_row_for_each_member_of_the_ir_schema() -> Result<(), Box<dyn Error>> {
        let members = ir_schema_members()?;
        let rows: BTreeSet<String> = MEMBER_ROWS
            .iter()
            .flat_map(|(definition, rows)| {
                rows.iter()
                    .map(move |(member, _)| format!("{}.{member}", definition.as_str()))
            })
            .collect();

        let members_without_row: Vec<&String> = members.difference(&rows).collect();
        let rows_without_member: Vec<&String> = rows.difference(&members).collect();

        assert_eq!(members_without_row, Vec::<&String>::new());
        assert_eq!(rows_without_member, Vec::<&String>::new());

        Ok(())
    }

    /// `<Definition>.<member>` for every object member of the IR schema files.
    fn ir_schema_members() -> Result<BTreeSet<String>, Box<dyn Error>> {
        let schema_directory =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/core/spec/schemas/ir");
        let mut members = BTreeSet::new();

        for entry in fs::read_dir(schema_directory)? {
            let path = entry?.path();
            let file_name = path.file_name().unwrap_or_default().to_string_lossy();

            if !file_name.ends_with(".schema.json") || file_name == SOURCE_MAP_SCHEMA_FILE {
                continue;
            }

            let document: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;

            for (name, definition) in document
                .get("$defs")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                add_members(&mut members, name, definition);
            }
        }

        Ok(members)
    }

    fn add_members(members: &mut BTreeSet<String>, definition_name: &str, definition: &Value) {
        let properties = definition.get("properties").and_then(Value::as_object);

        members.extend(
            properties
                .into_iter()
                .flat_map(Map::keys)
                .map(|member| format!("{definition_name}.{member}")),
        );
    }
}
