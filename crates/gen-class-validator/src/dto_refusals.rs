//! The forms a DTO class cannot hold, beyond those every validators target refuses: a member
//! named after a member of `Object.prototype` (class-transformer skips or misplaces it, and
//! `constructor` is no field name), and a list of lists, whose inner items no decorator reaches.

use seampact_ir::{ContractIr, KnownSchemaRef, KnownTypeUseRef, Param, TypeUse};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

/// The names `Object.prototype` carries as own properties.
const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

/// The refusals of every member name and list of lists the DTO classes of `ir` would write.
#[must_use]
pub fn refuse_dto_forms(ir: &ContractIr) -> Vec<Refusal> {
    let mut refusals: Vec<Refusal> = Vec::new();

    for (schema_id, schema) in &ir.schemas {
        let Ok(KnownSchemaRef::Object(object)) = KnownSchemaRef::try_from(schema) else {
            continue;
        };

        for (index, property) in object.properties.iter().enumerate() {
            let location =
                IrLocation::schema_location(schema_id.as_str()).below_index("properties", index);

            refuse_member_name(&property.name, &location.below(&["name"]), &mut refusals);
            refuse_lists_of_lists(&property.r#type, &location.below(&["type"]), &mut refusals);
        }
    }

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());
        let params = &operation.params;

        refuse_params(
            &params.path,
            &location.below(&["params", "path"]),
            str::to_owned,
            &mut refusals,
        );
        refuse_params(
            &params.query,
            &location.below(&["params", "query"]),
            str::to_owned,
            &mut refusals,
        );
        refuse_params(
            &params.header,
            &location.below(&["params", "header"]),
            str::to_lowercase,
            &mut refusals,
        );

        let Some(input) = &operation.input else {
            continue;
        };

        let input_location = location.below(&["input"]);

        refuse_lists_of_lists(
            &input.schema,
            &input_location.below(&["schema"]),
            &mut refusals,
        );

        for (proof_index, proof) in input.proofs.iter().flatten().enumerate() {
            let proof_location = input_location.below_index("proofs", proof_index);

            refuse_member_name(&proof.name, &proof_location.below(&["name"]), &mut refusals);
            refuse_lists_of_lists(
                &proof.schema,
                &proof_location.below(&["schema"]),
                &mut refusals,
            );
        }
    }

    refusals
}

fn refuse_params(
    params: &[Param],
    location: &IrLocation,
    key_of: fn(&str) -> String,
    refusals: &mut Vec<Refusal>,
) {
    for (index, param) in params.iter().enumerate() {
        let param_location = location.at_index(index);

        refuse_member_name(
            &key_of(&param.name),
            &param_location.below(&["name"]),
            refusals,
        );
        refuse_lists_of_lists(&param.r#type, &param_location.below(&["type"]), refusals);
    }
}

fn refuse_member_name(name: &str, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    if !OBJECT_PROTOTYPE_NAMES.contains(&name) {
        return;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::DtoMemberName,
        &format!("A member named '{name}' in a DTO class"),
        location,
    ));
}

fn refuse_lists_of_lists(type_use: &TypeUse, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    let Ok(KnownTypeUseRef::Array(array)) = KnownTypeUseRef::try_from(type_use) else {
        return;
    };

    let items_location = location.below(&["items"]);

    if matches!(
        KnownTypeUseRef::try_from(array.items.as_ref()),
        Ok(KnownTypeUseRef::Array(_))
    ) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::DtoListOfLists,
            "A list of lists",
            &items_location,
        ));
    }

    refuse_lists_of_lists(&array.items, &items_location, refusals);
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
    use serde_json::json;

    use super::*;

    const TASKS_API: &str = "tasks";

    fn first_object_schema_with_properties(document: &serde_json::Value) -> TestResult<String> {
        document["schemas"]
            .as_object()
            .and_then(|schemas| {
                schemas.iter().find_map(|(id, schema)| {
                    let has_property = schema["kind"] == "object"
                        && schema["properties"]
                            .as_array()
                            .is_some_and(|list| !list.is_empty());

                    has_property.then(|| id.clone())
                })
            })
            .ok_or_else(|| "the reference has no object schema with a property".into())
    }

    #[test]
    fn the_reference_contract_has_no_dto_refusal() -> TestResult {
        let ir = reference_ir_with(TASKS_API, |_| Ok(()))?;

        assert_eq!(refuse_dto_forms(&ir), []);

        Ok(())
    }

    #[test]
    fn a_property_named_after_an_object_prototype_member_is_refused_where_it_sits() -> TestResult {
        let mut schema_id = String::new();
        let ir = reference_ir_with(TASKS_API, |document| {
            schema_id = first_object_schema_with_properties(document)?;

            json_at_mut(document, &format!("/schemas/{schema_id}/properties/0"))?["name"] =
                json!("__proto__");

            Ok(())
        })?;

        let refusals = refuse_dto_forms(&ir);

        assert_eq!(refusals.len(), 1, "{refusals:?}");
        assert_eq!(refusals[0].code, "dto.memberName.unsupported");
        assert_eq!(
            refusals[0].message,
            "A member named '__proto__' in a DTO class is not generated yet."
        );
        assert_eq!(
            refusals[0].member.as_deref(),
            Some(format!("/schemas/{schema_id}/properties/0/name").as_str())
        );

        Ok(())
    }

    #[test]
    fn a_list_of_lists_is_refused_at_the_inner_list() -> TestResult {
        let mut schema_id = String::new();
        let ir = reference_ir_with(TASKS_API, |document| {
            schema_id = first_object_schema_with_properties(document)?;

            json_at_mut(document, &format!("/schemas/{schema_id}/properties/0"))?["type"] = json!({
                "kind": "array",
                "items": {
                    "kind": "array",
                    "items": { "kind": "scalar", "type": "string", "refinements": {} }
                }
            });

            Ok(())
        })?;

        let refusals = refuse_dto_forms(&ir);

        assert_eq!(refusals.len(), 1, "{refusals:?}");
        assert_eq!(refusals[0].code, "dto.listOfLists.unsupported");
        assert_eq!(
            refusals[0].member.as_deref(),
            Some(format!("/schemas/{schema_id}/properties/0/type/items").as_str())
        );

        Ok(())
    }
}
