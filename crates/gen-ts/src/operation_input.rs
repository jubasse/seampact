//! The request type of an operation: `{ path, query, headers, body }`, each member present when
//! the operation declares it.

use std::collections::HashSet;

use indexmap::IndexMap;
use seampact_family_typescript::{property_key, require_name};
use seampact_ir::{
    InputMediaType, Operation, OperationInput, PagingParamPlacement, Param, TypeUse,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, TargetFailure, refuse_inconsistent_ir, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use crate::refusal_code;
use crate::sort_param::sort_param_types;
use crate::type_expression::{REFUSED_TYPE, TypeContext, type_expression};

/// The media types of a body the target knows and does not generate yet.
const NOT_GENERATED_MEDIA: &[&str] = &["application/x-www-form-urlencoded", "multipart/form-data"];

/// The declaration of the request type of `operation`; path and query keys are wire names, header
/// keys the lowercased wire names Node delivers.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn operation_input_declaration(
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let params_location = location.below(&["params"]);
    let mut members: Vec<String> = Vec::new();

    if !operation.params.path.is_empty() {
        let path = params_type(
            &operation.params.path,
            str::to_owned,
            &params_location.below(&["path"]),
            context,
            &IndexMap::new(),
        )?;

        members.push(format!("path: {path};"));
    }

    if !operation.params.query.is_empty() {
        let sort_types = sort_param_types(operation, &PagingParamPlacement::Query, context);
        let query = params_type(
            &operation.params.query,
            str::to_owned,
            &params_location.below(&["query"]),
            context,
            &sort_types,
        )?;

        members.push(format!("query: {query};"));
    }

    if !operation.params.header.is_empty() {
        let header_location = params_location.below(&["header"]);

        refuse_duplicate_headers(&operation.params.header, &header_location, context);

        let sort_types = sort_param_types(operation, &PagingParamPlacement::Header, context);
        let headers = params_type(
            &operation.params.header,
            str::to_lowercase,
            &header_location,
            context,
            &sort_types,
        )?;

        members.push(format!("headers: {headers};"));
    }

    if let Some(input) = &operation.input {
        let body = body_type(input, &location.below(&["input"]), context)?;

        members.push(format!("body: {body};"));
    }

    let type_name = &require_name(&context.layout.operation_type_names, &operation.id)?.input;

    Ok(format!(
        "export type {type_name} = {{\n{}\n}};",
        members.join("\n")
    ))
}

fn params_type(
    params: &[Param],
    key_of: impl Fn(&str) -> String,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
    sort_types: &IndexMap<String, String>,
) -> Result<String, TargetFailure> {
    let mut members: Vec<String> = Vec::new();

    for (index, param) in params.iter().enumerate() {
        let param_location = location.below(&[&index.to_string()]);

        if param.default.is_some() {
            context.refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::ParamDefault,
                "A parameter default",
                &param_location.below(&["default"]),
            ));
        }

        let type_text = match sort_types.get(&param.name) {
            Some(sort_type) => sort_type.clone(),
            None => type_expression(&param.r#type, &param_location.below(&["type"]), context)?,
        };
        let optional_marker = if param.required { "" } else { "?" };

        members.push(format!(
            "{}{optional_marker}: {type_text};",
            property_key(&key_of(&param.name))
        ));
    }

    Ok(format!("{{\n{}\n}}", members.join("\n")))
}

fn refuse_duplicate_headers(
    headers: &[Param],
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) {
    let mut seen: HashSet<String> = HashSet::new();

    for (index, header) in headers.iter().enumerate() {
        let key = header.name.to_lowercase();

        if seen.contains(&key) {
            context.refusals.push(refuse_inconsistent_ir(
                refusal_code::HEADER_NAME_DUPLICATE,
                &format!(
                    "The header '{}' is declared twice, compared without regard to case",
                    header.name
                ),
                &location.below(&[&index.to_string(), "name"]),
            ));
        }

        seen.insert(key);
    }
}

fn body_type(
    input: &OperationInput,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    if input.media != InputMediaType::ApplicationJson {
        let media_location = location.below(&["media"]);
        let media = input.media.as_str();

        context
            .refusals
            .push(if NOT_GENERATED_MEDIA.contains(&media) {
                refuse_not_generated_yet(
                    NotGeneratedForm::InputMedia,
                    &format!("A '{media}' body"),
                    &media_location,
                )
            } else {
                refuse_unknown_value_at(&media_location, media)
            });

        return Ok(REFUSED_TYPE.to_owned());
    }

    let schema_type = type_expression(&input.schema, &location.below(&["schema"]), context)?;

    let Some(proofs) = input.proofs.as_ref().filter(|proofs| !proofs.is_empty()) else {
        return Ok(schema_type);
    };

    if !matches!(input.schema, TypeUse::Ref(_)) {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::InputProofs,
            "Proof fields beside a body that is not an object schema",
            &location.below(&["proofs"]),
        ));

        return Ok(REFUSED_TYPE.to_owned());
    }

    let mut proof_members: Vec<String> = Vec::new();

    for (index, proof) in proofs.iter().enumerate() {
        let proof_type = type_expression(
            &proof.schema,
            &location.below(&["proofs", &index.to_string(), "schema"]),
            context,
        )?;

        proof_members.push(format!("{}: {proof_type};", property_key(&proof.name)));
    }

    Ok(format!(
        "{schema_type} & {{\n{}\n}}",
        proof_members.join("\n")
    ))
}
