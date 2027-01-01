//! The `contract` module of an api's package, the same on every Python target: the `ApiContract`
//! the runtime reads per operation. It holds the IR of the kept operations whole and the Python
//! attribute of each member's wire name: per object schema, and per operation for its path,
//! query and header parameters and its body's rule proofs.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, Expression, Import, ImportKind, Item, SourceFile, Statement, TypeUse,
    python_import_groups,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation, Param, SchemaId};
use seampact_json::{JsonValue, object_of};
use seampact_plan::mark_guest_field_rights;
use seampact_plan::server_forms::{Refusals, handler_headers};
use seampact_target::{IrLocation, TargetFailure};

use crate::input_schemas::PROOFS_PART;
use crate::python_names::{ApiNames, member_identifier, part_attributes};

/// The IR members the runtime reads beside the operations; the others stay out of the module.
const IR_VIEW_MEMBERS: [&str; 12] = [
    "api",
    "errors",
    "formats",
    "identities",
    "schemes",
    "scopes",
    "rights",
    "rules",
    "buckets",
    "pagings",
    "schemas",
    "enums",
];

/// The name the module binds the contract to.
const CONTRACT_NAME: &str = "CONTRACT";

const PATH_PART: &str = "path";
const QUERY_PART: &str = "query";
const HEADER_PART: &str = "header";

/// The module of the api's generated schemas, imported when a right or rule declares params.
const SCHEMAS_MODULE: &str = ".schemas";
const SCHEMAS_ALIAS: &str = "_schemas";
const TYPING_ALIAS: &str = "_typing";
const CONTRACT_ALIAS: &str = "_contract";

/// What the contract module reads.
#[derive(Debug, Clone, Copy)]
pub struct ContractModuleInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The Python names; it may hold more schemas than the IR, which the module leaves out.
    pub names: &'run ApiNames,
    /// The mount path of the api.
    pub mount: &'run str,
    /// The version the runtime and the generated code are stamped with.
    pub runtime_version: &'run str,
}

/// The `contract` module of `input`'s api.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an IR that cannot be written as JSON or a name it should not
/// hold.
pub fn contract_module(
    input: &ContractModuleInput<'_>,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let ir = input.ir;
    let mut arguments = vec![
        data_argument("api", JsonValue::text(&ir.api.id)),
        data_argument("generated_by", JsonValue::text(input.runtime_version)),
        data_argument("mount", JsonValue::text(input.mount)),
        data_argument("ir_view", ir_view(ir)?),
        data_argument("members", schema_members(input)),
        data_argument("operation_members", operation_members(ir, refusals)?),
    ];
    let params_classes = params_classes(input, refusals);
    let mut imports = vec![
        module_import("typing", TYPING_ALIAS),
        module_import("seampact.codegen.runtime.contract", CONTRACT_ALIAS),
    ];

    if !params_classes.is_empty() {
        imports.push(module_import(SCHEMAS_MODULE, SCHEMAS_ALIAS));
        arguments.push(Argument {
            name: Some("params_models".to_owned()),
            value: Expression::DictionaryOnePerLine(
                params_classes
                    .iter()
                    .map(|(schema_id, class)| {
                        (
                            Expression::StringLiteral(schema_id.clone()),
                            Expression::Name(format!("{SCHEMAS_ALIAS}.{class}")),
                        )
                    })
                    .collect(),
            ),
        });
    }

    let contract = Statement::Declare {
        name: CONTRACT_NAME.to_owned(),
        type_use: TypeUse::named(&format!("{TYPING_ALIAS}.Final")),
        value: Expression::NewOnePerLine {
            class: format!("{CONTRACT_ALIAS}.ApiContract"),
            arguments,
        },
    };

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!(
            "The contract of api '{}' as its boundary reads it.",
            ir.api.id
        )],
        import_groups: python_import_groups(&imports),
        items: vec![Item::Script(vec![contract])],
    })
}

fn module_import(path: &str, alias: &str) -> Import {
    Import {
        path: path.to_owned(),
        alias: Some(alias.to_owned()),
        kind: ImportKind::Class,
    }
}

fn data_argument(name: &str, value: JsonValue) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value: Expression::Data(value),
    }
}

// The IR members the runtime reads, as the IR's JSON writes them.
fn ir_view(ir: &ContractIr) -> Result<JsonValue, TargetFailure> {
    let document = ir
        .to_json_value()
        .map_err(|error| InternalError::new(error.to_string()))?;
    let Some(object) = object_of(Some(&document)) else {
        return Err(InternalError::new("the IR is not a JSON object").into());
    };
    let mut view: Vec<(&str, JsonValue)> = Vec::new();

    for member in IR_VIEW_MEMBERS {
        view.push((
            member,
            object
                .get(member)
                .cloned()
                .unwrap_or_else(|| JsonValue::object([])),
        ));
    }

    let Some(operations) = object.get("operations") else {
        return Err(InternalError::new("the IR has no operations member").into());
    };

    let mut operations = operations.clone();

    if let JsonValue::Array(views) = &mut operations {
        for (operation, view) in ir.operations.iter().zip(views) {
            mark_guest_field_rights(ir, operation, view);
        }
    }

    view.push(("operations", operations));

    Ok(JsonValue::object(view))
}

fn attributes_value(attributes: &IndexMap<String, String>) -> JsonValue {
    JsonValue::object(
        attributes
            .iter()
            .map(|(wire_name, attribute)| (wire_name.as_str(), JsonValue::text(attribute))),
    )
}

// Only the IR's schemas are written, in the IR's order.
fn schema_members(input: &ContractModuleInput<'_>) -> JsonValue {
    JsonValue::object(input.ir.schemas.keys().filter_map(|schema_id| {
        input
            .names
            .members
            .get(schema_id.as_str())
            .map(|attributes| (schema_id.as_str(), attributes_value(attributes)))
    }))
}

// The generated class of each params schema a right or rule declares, by schema id.
fn params_classes(
    input: &ContractModuleInput<'_>,
    refusals: &mut Refusals,
) -> IndexMap<String, String> {
    let ir = input.ir;
    let mut rights: Vec<(&str, Option<&SchemaId>)> = ir
        .rights
        .iter()
        .map(|(name, right)| (name.as_str(), right.params.as_ref()))
        .collect();
    let mut rules: Vec<(&str, Option<&SchemaId>)> = ir
        .rules
        .iter()
        .map(|(name, rule)| (name.as_str(), rule.params.as_ref()))
        .collect();
    let mut classes: IndexMap<String, String> = IndexMap::new();

    rights.sort_by_key(|(name, _)| *name);
    rules.sort_by_key(|(name, _)| *name);

    let declared = rights
        .into_iter()
        .map(|(name, params)| ("rights", name, params))
        .chain(
            rules
                .into_iter()
                .map(|(name, params)| ("rules", name, params)),
        );

    for (kind, name, params) in declared {
        let Some(schema_id) = params else {
            continue;
        };

        let Some(class) = input.names.schema_classes.get(schema_id.as_str()) else {
            refusals.inconsistent(
                "params.class.missing",
                &format!("The params '{schema_id}' have no generated class"),
                &IrLocation::root().below(&[kind, name, "params"]),
            );

            continue;
        };

        classes.insert(schema_id.to_string(), class.clone());
    }

    classes.sort_keys();

    classes
}

fn operation_members(ir: &ContractIr, refusals: &mut Refusals) -> Result<JsonValue, TargetFailure> {
    let mut members: Vec<(&str, JsonValue)> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());
        let path: Vec<&Param> = operation.params.path.iter().collect();
        let query: Vec<&Param> = operation.params.query.iter().collect();
        let parts: [(&str, IndexMap<String, String>); 4] = [
            (
                PATH_PART,
                part(&path, &at.below(&["params", "path"]), refusals)?,
            ),
            (
                QUERY_PART,
                part(&query, &at.below(&["params", "query"]), refusals)?,
            ),
            (
                HEADER_PART,
                part(
                    &handler_headers(operation),
                    &at.below(&["params", "header"]),
                    refusals,
                )?,
            ),
            (
                PROOFS_PART,
                proofs(operation, &at.below(&["input", "proofs"]), refusals)?,
            ),
        ];

        members.push((
            operation.id.as_str(),
            JsonValue::object(
                parts
                    .iter()
                    .filter(|(_, attributes)| !attributes.is_empty())
                    .map(|(part_name, attributes)| (*part_name, attributes_value(attributes))),
            ),
        ));
    }

    Ok(JsonValue::object(members))
}

fn part(
    params: &[&Param],
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    Ok(part_attributes(params, at, refusals)?
        .into_iter()
        .map(|(_, param, attribute)| (param.name.clone(), attribute))
        .collect())
}

fn proofs(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let listed = operation
        .input
        .as_ref()
        .and_then(|input| input.proofs.as_deref())
        .unwrap_or_default();
    let mut attributes: IndexMap<String, String> = IndexMap::new();

    for (index, proof) in listed.iter().enumerate() {
        let Some(attribute) = member_identifier(&proof.name, None)? else {
            refusals.inconsistent(
                "name.segment.missing",
                &format!("The body proof '{}' has no name segment", proof.name),
                at,
            );

            continue;
        };

        if attributes.values().any(|known| *known == attribute) {
            refusals.add(
                "name.collision",
                format!(
                    "Two body proofs of operation '{}' give the Python name '{attribute}'.",
                    operation.id
                ),
                "Rename one of the proofs in the contract.",
                &at.at_index(index),
            );
        }

        attributes.insert(proof.name.clone(), attribute);
    }

    Ok(attributes)
}
