//! The request DTO of each planned operation, `{ path, query, headers, body }` as the operation
//! declares them, and its input adapter.

use indexmap::IndexSet;
use seampact_diagnostics::InternalError;
use seampact_family_validators::{ModuleSource, RulesMode};
use seampact_plan::validators::{
    BodyPlan, FieldPlan, ObjectPlan, OperationInputPlan, TypePlan, UnknownKeys,
};
use seampact_target::TargetFailure;

use crate::dto_field::{
    DtoReference, DtoRenderContext, field_declaration, json_text_list, nested_dto_declaration,
};
use crate::dto_module::{DtoModuleSource, class_declaration};
use crate::layout::{ADAPTER_IMPORT, CONSTRAINTS_IMPORT, input_dtos_import, request_class_name};

/// A part of the request that has its own DTO class.
#[derive(Debug, Clone, Copy)]
enum RequestPart {
    Path,
    Query,
    Headers,
}

impl RequestPart {
    /// The member of the request class and of the adapter options.
    const fn key(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Headers => "headers",
        }
    }

    /// The part's word in the class name.
    const fn class_part(self) -> &'static str {
        match self {
            Self::Path => "Path",
            Self::Query => "Query",
            Self::Headers => "Headers",
        }
    }

    /// The adapter drops undeclared path and header members before validating, and the query
    /// refuses them, as the plan's policies say.
    const fn policy(self) -> UnknownKeys {
        match self {
            Self::Path | Self::Headers => UnknownKeys::Strip,
            Self::Query => UnknownKeys::Refuse,
        }
    }
}

/// The module source of the request DTOs and input adapters.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a plan has a policy the adapter cannot apply, or a refused
/// plan reaches the renderer.
pub fn operation_input_module_source(
    plans: &[OperationInputPlan],
    rules: RulesMode,
) -> Result<DtoModuleSource, TargetFailure> {
    let mut context = DtoRenderContext::new(rules, DtoReference::InputNamespace);
    let mut declarations: Vec<String> = Vec::new();

    for plan in plans {
        declarations.extend(operation_declarations(plan, &mut context)?);
    }

    let mut namespaces = vec![ADAPTER_IMPORT.namespace(), CONSTRAINTS_IMPORT.namespace()];

    if context.uses_input_dtos() {
        namespaces.push(input_dtos_import().namespace());
    }

    Ok(DtoModuleSource {
        source: ModuleSource {
            declarations,
            wire_checks: IndexSet::new(),
            namespaces,
        },
        library_imports: context.import_lines(),
    })
}

/// The request classes and adapter of one operation.
struct OperationDeclarations {
    declarations: Vec<String>,
    request_members: Vec<String>,
}

fn operation_declarations(
    plan: &OperationInputPlan,
    context: &mut DtoRenderContext,
) -> Result<Vec<String>, TargetFailure> {
    let mut written = OperationDeclarations {
        declarations: Vec::new(),
        request_members: Vec::new(),
    };

    if let Some(path) = &plan.path {
        add_part(plan, RequestPart::Path, path, context, &mut written)?;
    }

    add_part(plan, RequestPart::Query, &plan.query, context, &mut written)?;

    if let Some(headers) = &plan.headers {
        add_part(plan, RequestPart::Headers, headers, context, &mut written)?;
    }

    if let Some(body) = &plan.body {
        let (declarations, member) = body_member(plan, body, context)?;

        written.declarations.extend(declarations);
        written.request_members.push(member);
    }

    let request_class = request_class_name(&plan.export_name, "")?;
    let mut parts: Vec<String> = Vec::new();

    if let Some(path) = &plan.path {
        parts.push(format!("path: {}", declared_names(path)));
    }

    if let Some(headers) = &plan.headers {
        parts.push(format!("headers: {}", declared_names(headers)));
    }

    parts.push(format!("body: {}", plan.body.is_some()));

    let mut declarations = written.declarations;

    declarations.push(class_declaration(
        &request_class,
        &written.request_members,
        None,
    ));
    declarations.push(format!(
        "export const {} = {}.requestSchema({request_class}, {{ {} }});",
        plan.export_name,
        ADAPTER_IMPORT.name,
        parts.join(", ")
    ));

    Ok(declarations)
}

fn add_part(
    plan: &OperationInputPlan,
    part: RequestPart,
    object: &ObjectPlan,
    context: &mut DtoRenderContext,
    written: &mut OperationDeclarations,
) -> Result<(), TargetFailure> {
    require_unknown_keys(plan, part.key(), object, part.policy())?;

    let class_name = request_class_name(&plan.export_name, part.class_part())?;

    written.declarations.push(class_declaration(
        &class_name,
        &object_members(&object.fields, context)?,
        None,
    ));
    written
        .request_members
        .push(nested_dto_declaration(part.key(), &class_name, context));

    Ok(())
}

fn body_member(
    plan: &OperationInputPlan,
    body: &BodyPlan,
    context: &mut DtoRenderContext,
) -> Result<(Vec<String>, String), TargetFailure> {
    if body.proof_fields.is_empty() {
        let field = FieldPlan {
            key: "body".to_owned(),
            r#type: body.r#type.clone(),
            optional: false,
        };

        return Ok((Vec::new(), field_declaration(&field, context)?));
    }

    let TypePlan::Schema { export_name, .. } = &body.r#type else {
        return Err(InternalError::new(
            "codegen-class-validator: proof fields beside a body that is not an object schema reached the renderer; the plan refuses them.",
        )
        .into());
    };

    let class_name = request_class_name(&plan.export_name, "Body")?;
    let schema_class = context.refer_to_dto(export_name)?;
    let members = object_members(&body.proof_fields, context)?;

    Ok((
        vec![class_declaration(
            &class_name,
            &members,
            Some(&schema_class),
        )],
        nested_dto_declaration("body", &class_name, context),
    ))
}

fn object_members(
    fields: &[FieldPlan],
    context: &mut DtoRenderContext,
) -> Result<Vec<String>, TargetFailure> {
    fields
        .iter()
        .map(|field| field_declaration(field, context))
        .collect()
}

fn declared_names(object: &ObjectPlan) -> String {
    let keys: Vec<String> = object
        .fields
        .iter()
        .map(|field| field.key.clone())
        .collect();

    json_text_list(&keys)
}

fn require_unknown_keys(
    plan: &OperationInputPlan,
    part: &str,
    object: &ObjectPlan,
    expected: UnknownKeys,
) -> Result<(), TargetFailure> {
    if object.unknown_keys == expected {
        return Ok(());
    }

    Err(InternalError::new(format!(
        "codegen-class-validator: the {part} of '{}' is planned to {} unknown keys; the request adapter can only {} them.",
        plan.operation_id.as_str(),
        object.unknown_keys.as_str(),
        expected.as_str()
    ))
    .into())
}
