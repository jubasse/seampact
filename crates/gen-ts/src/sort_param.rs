//! The literal types of a list's sort parameters, read from its `paging.sortKeys` and its sort
//! style (grammar section 14), so a request names a declared key only: `signed` takes a key or its
//! `-` form, `pair` a key and a direction, `keyed` a direction per key, `split` a key and a
//! direction parameter. The IR types the same values as patterns; TypeScript gets the union.

use indexmap::IndexMap;
use seampact_ir::{Operation, PagingParamPlacement, PagingParamStyle, PagingRole};
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{IrLocation, refuse_unknown_value_at};

use crate::operation_output::paging_style_of;
use crate::type_expression::TypeContext;

const DESCENDING_PREFIX: &str = "-";
const PAIR_SEPARATOR: &str = ",";
const KEY_PLACEHOLDER: &str = "{key}";
const SORT_DIRECTIONS: &[&str] = &["asc", "desc"];

/// The parameters of the operation's sort role sent in `place`, by wire name, with their literal
/// type.
pub fn sort_param_types(
    operation: &Operation,
    place: &PagingParamPlacement,
    context: &mut TypeContext<'_>,
) -> IndexMap<String, String> {
    let keys: Vec<&str> = operation
        .paging
        .as_ref()
        .map(|paging| {
            paging
                .sort_keys
                .iter()
                .map(|sort_key| sort_key.key.as_str())
                .collect()
        })
        .unwrap_or_default();
    let Some(style) = paging_style_of(operation, context.ir) else {
        return IndexMap::new();
    };
    let Some((role_index, role)) = style
        .request
        .iter()
        .enumerate()
        .find(|(_, role)| role.role == PagingRole::Sort)
    else {
        return IndexMap::new();
    };

    if role.r#in != *place || keys.is_empty() {
        return IndexMap::new();
    }

    let sort_style = role.style.clone().unwrap_or(PagingParamStyle::Signed);
    let directions = union(SORT_DIRECTIONS);
    let mut types: IndexMap<String, String> = IndexMap::new();

    match sort_style {
        PagingParamStyle::Signed => {
            let signed_keys: Vec<String> = keys
                .iter()
                .flat_map(|key| [(*key).to_owned(), format!("{DESCENDING_PREFIX}{key}")])
                .collect();

            types.insert(role.name.clone(), list_of(&signed_keys));
        }
        PagingParamStyle::Pair => {
            let pair_keys: Vec<String> = keys
                .iter()
                .flat_map(|key| {
                    SORT_DIRECTIONS
                        .iter()
                        .map(move |direction| format!("{key}{PAIR_SEPARATOR}{direction}"))
                })
                .collect();

            types.insert(role.name.clone(), list_of(&pair_keys));
        }
        PagingParamStyle::Keyed => {
            for key in &keys {
                types.insert(
                    role.name.replacen(KEY_PLACEHOLDER, key, 1),
                    directions.clone(),
                );
            }
        }
        PagingParamStyle::Split => {
            types.insert(role.name.clone(), union(&keys));

            if let Some(direction) = &role.direction {
                types.insert(direction.clone(), directions);
            }
        }
        PagingParamStyle::Unknown(value) => {
            context.refusals.push(refuse_unknown_value_at(
                &IrLocation::root().below(&[
                    "pagings",
                    style.id.as_str(),
                    "request",
                    &role_index.to_string(),
                    "style",
                ]),
                value.as_str(),
            ));
        }
    }

    types
}

fn union<Value: AsRef<str>>(values: &[Value]) -> String {
    let literals: Vec<String> = values
        .iter()
        .map(|value| stringify_json(&JsonValue::text(value.as_ref())))
        .collect();

    literals.join(" | ")
}

fn list_of<Value: AsRef<str>>(values: &[Value]) -> String {
    format!("({})[]", union(values))
}
