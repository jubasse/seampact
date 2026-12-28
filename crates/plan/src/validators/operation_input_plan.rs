//! The input validator of each operation.

use seampact_ir::{
    ContractIr, InputMediaType, KnownUnknownQueryRef, Operation, OperationId, OperationInput, Param,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_not_generated_yet,
    refuse_unknown_value_at, require_name,
};

use crate::validators::prototype_wire_name::refuse_prototype_wire_name;
use crate::validators::type_plan::{PlanContext, WrittenForms, plan_type_use};
use crate::validators::{FieldPlan, ObjectPlan, TypePlan, UnknownKeys, ValidatorsLayout};
use crate::{SchemaDirection, refuse_duplicate_headers};

/// One validator per operation for the whole request, `{ path, query, headers, body }` after
/// query decoding, each member present when the operation declares it: the one Standard Schema
/// call of ADR 0012 "The check order" step 6. Path and query keys are wire names, header keys
/// the lowercased wire names Node delivers. The query is always present, even without a declared
/// param, so that an unknown query key is refused on every operation; path and headers strip
/// unknown keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationInputPlan {
    /// The operation.
    pub operation_id: OperationId,
    /// Its input validator export in the layout.
    pub export_name: String,
    /// The path parameters, when the operation declares one.
    pub path: Option<ObjectPlan>,
    /// The query parameters.
    pub query: ObjectPlan,
    /// The headers, when the operation declares one.
    pub headers: Option<ObjectPlan>,
    /// The body, when the operation declares one.
    pub body: Option<BodyPlan>,
}

/// The JSON body: the input schema's validator, extended with the body fields of rule proofs
/// (ADR 0004 section 7), which keep the schema's strictness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyPlan {
    /// The body's plan.
    pub r#type: TypePlan,
    /// The proof fields added beside the schema's members.
    pub proof_fields: Vec<FieldPlan>,
}

/// How a parameter's key is written in the validator.
#[derive(Debug, Clone, Copy)]
enum ParamKey {
    /// The wire name as declared.
    AsWritten,
    /// The wire name lowercased: the form Node delivers a header in.
    Lowercased,
}

impl ParamKey {
    fn of(self, wire_name: &str) -> String {
        match self {
            Self::AsWritten => wire_name.to_owned(),
            Self::Lowercased => wire_name.to_lowercase(),
        }
    }
}

/// The input validator of each operation, in IR order.
pub(super) fn plan_operation_inputs(
    ir: &ContractIr,
    layout: &ValidatorsLayout,
    written_forms: WrittenForms,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<OperationInputPlan>, TargetFailure> {
    let mut context = PlanContext {
        ir,
        layout,
        refusals,
        direction: SchemaDirection::Input,
        written_forms,
    };

    ir.operations
        .iter()
        .enumerate()
        .map(|(index, operation)| {
            let location = IrLocation::operation_location(index, operation.id.clone());

            operation_input_plan(operation, &location, &mut context)
        })
        .collect()
}

fn operation_input_plan(
    operation: &Operation,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<OperationInputPlan, TargetFailure> {
    let params_location = location.below(&["params"]);
    let params = &operation.params;

    let path_plan = if params.path.is_empty() {
        None
    } else {
        Some(params_object(
            UnknownKeys::Strip,
            &params.path,
            ParamKey::AsWritten,
            &params_location.below(&["path"]),
            context,
        )?)
    };

    refuse_query_forms(
        operation,
        &location.below(&["unknownQuery"]),
        context.refusals,
    );

    let query_plan = params_object(
        UnknownKeys::Refuse,
        &params.query,
        ParamKey::AsWritten,
        &params_location.below(&["query"]),
        context,
    )?;

    let headers_plan = if params.header.is_empty() {
        None
    } else {
        let header_location = params_location.below(&["header"]);

        context
            .refusals
            .extend(refuse_duplicate_headers(&params.header, &header_location));

        Some(params_object(
            UnknownKeys::Strip,
            &params.header,
            ParamKey::Lowercased,
            &header_location,
            context,
        )?)
    };

    let body = match &operation.input {
        None => None,
        Some(input) => Some(body_plan(input, &location.below(&["input"]), context)?),
    };

    Ok(OperationInputPlan {
        operation_id: operation.id.clone(),
        export_name: require_name(&context.layout.operation_export_names, &operation.id)?.clone(),
        path: path_plan,
        query: query_plan,
        headers: headers_plan,
        body,
    })
}

fn refuse_query_forms(operation: &Operation, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    let policy_location = location.below(&["policy"]);

    match KnownUnknownQueryRef::try_from(&operation.unknown_query) {
        Err(_) => refusals.push(refuse_unknown_value_at(
            &policy_location,
            operation.unknown_query.tag(),
        )),
        Ok(KnownUnknownQueryRef::Ignore(_)) => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::UnknownQueryIgnore,
            "Ignoring unknown query keys",
            &policy_location,
        )),
        Ok(KnownUnknownQueryRef::Refuse(_)) => {}
    }
}

fn params_object(
    unknown_keys: UnknownKeys,
    params: &[Param],
    key_form: ParamKey,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<ObjectPlan, TargetFailure> {
    let mut fields = Vec::with_capacity(params.len());

    for (index, param) in params.iter().enumerate() {
        let param_location = location.at_index(index);

        if param.default.is_some() {
            context.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::ParamDefault,
                "A parameter default",
                &param_location.below(&["default"]),
            ));
        }

        refuse_prototype_wire_name(&param.name, &param_location, context.refusals);

        fields.push(FieldPlan {
            key: key_form.of(&param.name),
            r#type: plan_type_use(&param.r#type, &param_location.below(&["type"]), context)?,
            optional: !param.required,
        });
    }

    Ok(ObjectPlan {
        unknown_keys,
        fields,
    })
}

fn body_plan(
    input: &OperationInput,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<BodyPlan, TargetFailure> {
    let media_location = location.below(&["media"]);

    match &input.media {
        InputMediaType::ApplicationJson => {}
        InputMediaType::ApplicationXWwwFormUrlencoded | InputMediaType::MultipartFormData => {
            context.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::InputMedia,
                &format!("A '{}' body", input.media.as_str()),
                &media_location,
            ));

            return Ok(refused_body());
        }
        InputMediaType::Unknown(value) => {
            context
                .refusals
                .push(refuse_unknown_value_at(&media_location, value.as_str()));

            return Ok(refused_body());
        }
    }

    let r#type = plan_type_use(&input.schema, &location.below(&["schema"]), context)?;
    let proofs = input.proofs.as_deref().unwrap_or_default();

    if proofs.is_empty() {
        return Ok(BodyPlan {
            r#type,
            proof_fields: Vec::new(),
        });
    }

    if input.schema.tag() != "ref" {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::InputProofs,
            "Proof fields beside a body that is not an object schema",
            &location.below(&["proofs"]),
        ));

        return Ok(refused_body());
    }

    let mut proof_fields = Vec::with_capacity(proofs.len());

    for (index, proof) in proofs.iter().enumerate() {
        refuse_prototype_wire_name(
            &proof.name,
            &location.below_index("proofs", index),
            context.refusals,
        );

        proof_fields.push(FieldPlan {
            key: proof.name.clone(),
            r#type: plan_type_use(
                &proof.schema,
                &location.below_index("proofs", index).below(&["schema"]),
                context,
            )?,
            optional: false,
        });
    }

    Ok(BodyPlan {
        r#type,
        proof_fields,
    })
}

fn refused_body() -> BodyPlan {
    BodyPlan {
        r#type: TypePlan::Refused,
        proof_fields: Vec::new(),
    }
}
