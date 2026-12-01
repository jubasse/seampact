//! The planned names of a validators target: every export, named once so that `describe` and
//! `generate` cannot disagree, and the descriptor it offers the other targets.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::{ExportNames, declared_type_identifier, type_script_identifier};
use seampact_ir::{ContractIr, Direction, KnownSchemaRef, Operation};
use seampact_js::js_key_order;
use seampact_naming::{Role, derive_name};
use seampact_plan::SchemaDirection;
use seampact_plan::validators::ValidatorsLayout;
use seampact_target::{
    ExportRef, IrLocation, LinkStyle, OperationValidatorExports, Refusal, Refused, SchemaExports,
    TargetFailure, ValidatorsDescriptor, refuse_unknown_value_at, require_name,
};

/// The module path of the input schemas, without extension, relative to the output root.
const SCHEMA_INPUT_MODULE: &str = "schemas/input";

/// The module path of the output schemas.
const SCHEMA_OUTPUT_MODULE: &str = "schemas/output";

/// The module path of the operation input validators.
pub const OPERATION_INPUT_MODULE: &str = "operations/input";

/// The module path of the generated checks.
pub const WIRE_CHECKS_MODULE: &str = "wire-checks";

/// The module path of the api's index.
pub const INDEX_MODULE: &str = "index";

/// The extension of every generated module.
pub const MODULE_EXTENSION: &str = ".ts";

/// The namespace of the input schema module in the index.
const SCHEMA_INPUT_NAMESPACE: &str = "inputSchemas";

/// The namespace of the output schema module in the index.
const SCHEMA_OUTPUT_NAMESPACE: &str = "outputSchemas";

/// The export scope of the schema modules.
const SCHEMA_MODULE_SCOPE: &str = "schemas";

/// The suffix of every validator export, beside the type name of ADR 0007 (`TaskSchema`
/// validates `Task`).
const VALIDATOR_SUFFIX: &str = "Schema";

/// The directions of a schema this target knows, in the order the layout lists them.
const SCHEMA_DIRECTIONS: [SchemaDirection; 2] = [SchemaDirection::Input, SchemaDirection::Output];

/// The module path of the schemas of `direction`.
#[must_use]
pub const fn schema_module(direction: SchemaDirection) -> &'static str {
    match direction {
        SchemaDirection::Input => SCHEMA_INPUT_MODULE,
        SchemaDirection::Output => SCHEMA_OUTPUT_MODULE,
    }
}

/// The namespace the index groups the schemas of `direction` under: the two schema modules
/// export the same `<TypeName>Schema` names, while the operation input validators stay flat.
#[must_use]
pub const fn schema_namespace(direction: SchemaDirection) -> &'static str {
    match direction {
        SchemaDirection::Input => SCHEMA_INPUT_NAMESPACE,
        SchemaDirection::Output => SCHEMA_OUTPUT_NAMESPACE,
    }
}

/// Names each schema and operation validator through ADR 0007, and refuses two exports of one
/// module that would take one name, or a schema kind or direction a validators target does not
/// know.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with the refusals above; [`TargetFailure::Internal`] for a name
/// the naming rules cannot derive.
pub fn plan_validators_layout(ir: &ContractIr) -> Result<ValidatorsLayout, TargetFailure> {
    let mut refusals: Vec<Refusal> = Vec::new();
    let mut schema_export_names: IndexMap<_, String> = IndexMap::new();
    let mut schema_directions: IndexMap<_, Vec<SchemaDirection>> = IndexMap::new();
    let mut operation_export_names: IndexMap<_, String> = IndexMap::new();
    let mut schema_module_names = ExportNames::new(SCHEMA_MODULE_SCOPE);
    let mut operation_module_names = ExportNames::new(OPERATION_INPUT_MODULE);

    for (schema_id, schema) in &ir.schemas {
        let location = IrLocation::schema_location(schema_id.as_str());

        let Ok(known) = KnownSchemaRef::try_from(schema) else {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["kind"]),
                schema.tag(),
            ));

            continue;
        };
        let (name, directions) = match known {
            KnownSchemaRef::Object(object) => (&object.name, &object.directions),
            KnownSchemaRef::Map(map) => (&map.name, &map.directions),
            KnownSchemaRef::Union(union) => (&union.name, &union.directions),
        };
        let name_location = location.below(&["name"]);
        let export_name = validator_name(name, &name_location, &mut refusals)?;

        schema_module_names.claim(&export_name, &name_location, &mut refusals);
        schema_export_names.insert(schema_id.clone(), export_name);
        schema_directions.insert(
            schema_id.clone(),
            known_directions(directions, &location, &mut refusals),
        );
    }

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone()).below(&["name"]);
        let export_name = format!(
            "{}{VALIDATOR_SUFFIX}",
            operation_input_identifier(operation)?
        );

        operation_module_names.claim(&export_name, &location, &mut refusals);
        operation_export_names.insert(operation.id.clone(), export_name);
    }

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    Ok(ValidatorsLayout {
        schema_export_names,
        schema_directions,
        operation_export_names,
    })
}

/// What a validators provider tells its consumers about the layout: the export of each schema
/// direction and of each operation's input validator.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn validators_descriptor(
    ir: &ContractIr,
    layout: &ValidatorsLayout,
    style: LinkStyle,
) -> Result<ValidatorsDescriptor, TargetFailure> {
    let mut schemas: Vec<(String, SchemaExports)> = Vec::new();

    for (schema_id, export_name) in &layout.schema_export_names {
        let mut exports = SchemaExports::default();

        for direction in require_name(&layout.schema_directions, schema_id)? {
            let export_ref = Some(ExportRef {
                module: schema_module(*direction).to_owned(),
                export: export_name.clone(),
            });

            match direction {
                SchemaDirection::Input => exports.input = export_ref,
                SchemaDirection::Output => exports.output = export_ref,
            }
        }

        schemas.push((schema_id.as_str().to_owned(), exports));
    }

    let mut operations: Vec<(String, OperationValidatorExports)> = Vec::new();

    for operation in &ir.operations {
        operations.push((
            operation.id.as_str().to_owned(),
            OperationValidatorExports {
                input: ExportRef {
                    module: OPERATION_INPUT_MODULE.to_owned(),
                    export: require_name(&layout.operation_export_names, &operation.id)?.clone(),
                },
            },
        ));
    }

    Ok(ValidatorsDescriptor {
        style,
        schemas: js_key_order(schemas).collect(),
        operations: js_key_order(operations).collect(),
    })
}

fn known_directions(
    directions: &[Direction],
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<SchemaDirection> {
    for (index, direction) in directions.iter().enumerate() {
        if let Direction::Unknown(value) = direction {
            refusals.push(refuse_unknown_value_at(
                &location.below_index("directions", index),
                value.as_str(),
            ));
        }
    }

    SCHEMA_DIRECTIONS
        .into_iter()
        .filter(|known| {
            directions
                .iter()
                .any(|direction| direction.as_str() == known.as_str())
        })
        .collect()
}

fn validator_name(
    name: &seampact_ir::Name,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let type_name = declared_type_identifier(name, location, refusals)?;

    Ok(format!("{type_name}{VALIDATOR_SUFFIX}"))
}

fn operation_input_identifier(operation: &Operation) -> Result<String, TargetFailure> {
    let derived = derive_name(&operation.name.segments, Role::Input, None).map_err(|error| {
        InternalError::new(format!(
            "the input validator name of operation '{}' cannot be derived: {error}",
            operation.id.as_str()
        ))
    })?;

    type_script_identifier(&derived)
}
