//! The wire names a validator library cannot hold exactly, refused beside the shared plan.

use seampact_ir::ContractIr;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, Refused, TargetFailure, refuse_not_generated_yet,
    without_repeats,
};

use crate::validators::{
    FieldPlan, ObjectPlan, ValidatorsLayout, ValidatorsPlan, plan_validators_collecting_refusals,
};

/// The wire names a validator library cannot hold exactly, such as one its issue paths cannot
/// tell from a nested path. A library writes it as a `static`.
#[derive(Debug, Clone, Copy)]
pub struct WireNameLimit {
    /// Whether the library cannot hold `wire_name` exactly.
    pub is_unsafe: fn(wire_name: &str) -> bool,
    /// The form each such name is refused as.
    pub form: NotGeneratedForm,
    /// The words of the refusal for one such name.
    pub description: fn(wire_name: &str) -> String,
}

/// The shared plan of `ir` under `layout`, or the shared refusals together with those of the
/// wire names `limit` refuses, without repeats, so that `generate` and `describe` report every
/// refusal at once.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals; [`TargetFailure::Internal`] when `layout` lacks
/// a name of `ir`.
pub fn plan_validators_within_wire_names(
    ir: &ContractIr,
    layout: ValidatorsLayout,
    limit: &WireNameLimit,
) -> Result<ValidatorsPlan, TargetFailure> {
    let collected = plan_validators_collecting_refusals(ir, layout)?;
    let mut refusals = collected.refusals;

    refusals.extend(refuse_unsafe_wire_names(&collected.plan, limit));

    let refusals = without_repeats(refusals);

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    Ok(collected.plan)
}

fn refuse_unsafe_wire_names(plan: &ValidatorsPlan, limit: &WireNameLimit) -> Vec<Refusal> {
    let mut refusals: Vec<Refusal> = Vec::new();

    for schemas in [&plan.schema_modules.input, &plan.schema_modules.output] {
        for schema in schemas {
            refusals.extend(refuse_fields(
                &schema.object.fields,
                &IrLocation::schema_location(schema.schema_id.as_str()),
                limit,
            ));
        }
    }

    for (index, operation) in plan.operation_inputs.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.operation_id.clone());
        let objects: [Option<&ObjectPlan>; 3] = [
            operation.path.as_ref(),
            Some(&operation.query),
            operation.headers.as_ref(),
        ];

        for object in objects.into_iter().flatten() {
            refusals.extend(refuse_fields(&object.fields, &location, limit));
        }

        if let Some(body) = &operation.body {
            refusals.extend(refuse_fields(&body.proof_fields, &location, limit));
        }
    }

    without_repeats(refusals)
}

fn refuse_fields(
    fields: &[FieldPlan],
    location: &IrLocation,
    limit: &WireNameLimit,
) -> Vec<Refusal> {
    fields
        .iter()
        .filter(|field| (limit.is_unsafe)(&field.key))
        .map(|field| {
            refuse_not_generated_yet(limit.form, &(limit.description)(&field.key), location)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use seampact_ir::OperationId;

    use super::*;
    use crate::validators::validators_plan::tests::empty_layout;
    use crate::validators::{OperationInputPlan, SchemaModules, TypePlan, UnknownKeys};

    fn has_a_bracket(wire_name: &str) -> bool {
        wire_name.contains('[')
    }

    fn bracket_description(wire_name: &str) -> String {
        format!("The wire name '{wire_name}'")
    }

    static BRACKET_LIMIT: WireNameLimit = WireNameLimit {
        is_unsafe: has_a_bracket,
        form: NotGeneratedForm::WireNameYupPath,
        description: bracket_description,
    };

    fn field(key: &str) -> FieldPlan {
        FieldPlan {
            key: key.to_owned(),
            r#type: TypePlan::Unknown { nullable: false },
            optional: false,
        }
    }

    #[test]
    fn refuses_each_unsafe_key_at_the_location_in_field_order() {
        let fields = [field("a[0]"), field("fine"), field("b[]")];
        let location = IrLocation::schema_location("Task");

        let refusals = refuse_fields(&fields, &location, &BRACKET_LIMIT);

        assert_eq!(refusals.len(), 2);
        assert_eq!(refusals[0].code, "wire.name.yupPath.unsupported");
        assert!(refusals[0].message.starts_with("The wire name 'a[0]'"));
        assert!(refusals[1].message.starts_with("The wire name 'b[]'"));
        assert_eq!(refusals[0].member.as_deref(), Some("/schemas/Task"));
    }

    fn operation_with(
        operation_id: &'static str,
        path_key: &str,
        query_key: &str,
    ) -> OperationInputPlan {
        let object = |key: &str| ObjectPlan {
            unknown_keys: UnknownKeys::Strip,
            fields: vec![field(key)],
        };

        OperationInputPlan {
            operation_id: OperationId::from_static(operation_id),
            export_name: format!("{operation_id}InputSchema"),
            path: Some(object(path_key)),
            query: object(query_key),
            headers: None,
            body: None,
        }
    }

    #[test]
    fn an_operation_is_refused_once_per_form_with_its_first_unsafe_key() {
        let plan = ValidatorsPlan {
            layout: empty_layout(),
            schema_modules: SchemaModules {
                input: Vec::new(),
                output: Vec::new(),
                unions: Vec::new(),
            },
            operation_inputs: vec![
                operation_with("getTask", "p[0]", "q[0]"),
                operation_with("listTasks", "fine", "r[0]"),
            ],
        };

        let refusals = refuse_unsafe_wire_names(&plan, &BRACKET_LIMIT);
        let messages: Vec<_> = refusals
            .iter()
            .map(|refusal| refusal.message.as_str())
            .collect();

        assert_eq!(refusals.len(), 2);
        assert!(messages[0].contains("'p[0]'"), "{}", messages[0]);
        assert!(messages[1].contains("'r[0]'"), "{}", messages[1]);
        assert_eq!(refusals[1].member.as_deref(), Some("/operations/1"));
    }
}
