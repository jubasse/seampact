//! The layout of the generated types: every export name, planned once so that `describe` and
//! `generate` cannot disagree.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::{
    ExportNames, declared_type_identifier, require_name, type_script_identifier,
};
use seampact_ir::{
    ContractIr, Direction, EnumId, KnownSchemaRef, Name, Operation, OperationId, SchemaId,
};
use seampact_naming::{Role, derive_name};
use seampact_target::{
    ExportRef, IrLocation, LinkStyle, OperationTypeExports, Refusal, Refused, SchemaExports,
    TargetFailure, TypesDescriptor, refuse_unknown_value_at,
};

/// The module path of the schemas, without extension, relative to the output root.
pub const SCHEMAS_MODULE: &str = "schemas";

/// The module path of the operation requests.
pub const OPERATION_INPUT_MODULE: &str = "operations/input";

/// The module path of the operation answers.
pub const OPERATION_OUTPUT_MODULE: &str = "operations/output";

/// The module path of the operation errors.
pub const OPERATION_ERRORS_MODULE: &str = "operations/errors";

/// The module path of the `Status` and `ErrorCode` constants.
pub const API_CONSTANTS_MODULE: &str = "constants";

/// The module path of the api's index.
pub const INDEX_MODULE: &str = "index";

/// The namespace of the schemas module in the index and in the operation modules: a schema can
/// share a name with an operation type (a named inline input such as `AssignTaskInput`), so the
/// schemas are grouped and the operation modules stay flat.
pub const SCHEMAS_NAMESPACE: &str = "schemas";

/// The extension of every generated module.
pub const MODULE_EXTENSION: &str = ".ts";

/// The export scope of the operation modules: their declarations share one namespace, since the
/// index re-exports every module flat.
const OPERATION_MODULES_SCOPE: &str = "operations";

/// The directions of a schema this target knows.
const KNOWN_DIRECTIONS: &[&str] = &["input", "output"];

/// The type names of one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationTypeNames {
    /// The request type.
    pub input: String,
    /// The answer type.
    pub output: String,
    /// The errors type.
    pub errors: String,
}

/// Every export name the target writes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are the TypeScript's schemaTypeNames, enumTypeNames and operationTypeNames"
)]
pub struct TypesLayout {
    /// The type name of each schema.
    pub schema_type_names: IndexMap<SchemaId, String>,
    /// The type name of each enum.
    pub enum_type_names: IndexMap<EnumId, String>,
    /// The type names of each operation.
    pub operation_type_names: IndexMap<OperationId, OperationTypeNames>,
}

/// Names each schema, enum and operation type through ADR 0007, and refuses two exports of one
/// module, or of the flat operation modules, that would take one name, or a schema direction
/// this target does not know.
///
/// # Errors
///
/// The refusals above, or [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn plan_types_layout(ir: &ContractIr) -> Result<TypesLayout, TargetFailure> {
    let mut refusals: Vec<Refusal> = Vec::new();
    let mut schema_type_names: IndexMap<SchemaId, String> = IndexMap::new();
    let mut enum_type_names: IndexMap<EnumId, String> = IndexMap::new();
    let mut operation_type_names: IndexMap<OperationId, OperationTypeNames> = IndexMap::new();
    let mut schemas_module_names = ExportNames::new(SCHEMAS_MODULE);
    let mut operation_module_names = ExportNames::new(OPERATION_MODULES_SCOPE);

    for (enum_id, declaration) in &ir.enums {
        let location = IrLocation::enum_location(enum_id.as_str()).below(&["name"]);
        let type_name = declared_type_identifier(&declaration.name, &location, &mut refusals)?;

        enum_type_names.insert(enum_id.clone(), type_name.clone());
        schemas_module_names.claim(&type_name, &location, &mut refusals);
    }

    for (schema_id, schema) in &ir.schemas {
        let location = IrLocation::schema_location(schema_id.as_str());

        let Ok(known) = KnownSchemaRef::try_from(schema) else {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["kind"]),
                schema.tag(),
            ));

            continue;
        };
        let (name, directions) = name_and_directions(&known);

        let name_location = location.below(&["name"]);
        let type_name = declared_type_identifier(name, &name_location, &mut refusals)?;

        schema_type_names.insert(schema_id.clone(), type_name.clone());
        schemas_module_names.claim(&type_name, &name_location, &mut refusals);

        for (index, direction) in directions.iter().enumerate() {
            if !KNOWN_DIRECTIONS.contains(&direction.as_str()) {
                refusals.push(refuse_unknown_value_at(
                    &location.below_index("directions", index),
                    direction.as_str(),
                ));
            }
        }
    }

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone()).below(&["name"]);
        let segments = &operation.name.segments;
        let names = OperationTypeNames {
            input: operation_type_identifier(operation, segments, Role::Input)?,
            output: operation_type_identifier(operation, segments, Role::Output)?,
            errors: operation_type_identifier(operation, segments, Role::Errors)?,
        };

        operation_module_names.claim(&names.input, &location, &mut refusals);
        operation_module_names.claim(&names.output, &location, &mut refusals);
        operation_module_names.claim(&names.errors, &location, &mut refusals);
        operation_type_names.insert(operation.id.clone(), names);
    }

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    Ok(TypesLayout {
        schema_type_names,
        enum_type_names,
        operation_type_names,
    })
}

/// What a provider tells its consumers about the layout: the export of each schema direction and
/// each operation type.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn types_descriptor(
    ir: &ContractIr,
    layout: &TypesLayout,
) -> Result<TypesDescriptor, TargetFailure> {
    let mut schemas: IndexMap<String, SchemaExports> = IndexMap::new();

    for (schema_id, schema) in &ir.schemas {
        // The layout refused an unknown schema kind, so `describe` never returns this descriptor
        // with one.
        let Ok(known) = KnownSchemaRef::try_from(schema) else {
            continue;
        };
        let (_, directions) = name_and_directions(&known);

        let export_ref = ExportRef {
            module: SCHEMAS_MODULE.to_owned(),
            export: require_name(&layout.schema_type_names, schema_id)?.clone(),
        };
        let mut exports = SchemaExports::default();

        for direction in directions {
            match direction {
                Direction::Input => exports.input = Some(export_ref.clone()),
                Direction::Output => exports.output = Some(export_ref.clone()),
                Direction::Unknown(_) => {}
            }
        }

        schemas.insert(schema_id.as_str().to_owned(), exports);
    }

    let mut operations: IndexMap<String, OperationTypeExports> = IndexMap::new();

    for operation in &ir.operations {
        let names = require_name(&layout.operation_type_names, &operation.id)?;

        operations.insert(
            operation.id.as_str().to_owned(),
            OperationTypeExports {
                input: ExportRef {
                    module: OPERATION_INPUT_MODULE.to_owned(),
                    export: names.input.clone(),
                },
                output: ExportRef {
                    module: OPERATION_OUTPUT_MODULE.to_owned(),
                    export: names.output.clone(),
                },
                errors: ExportRef {
                    module: OPERATION_ERRORS_MODULE.to_owned(),
                    export: names.errors.clone(),
                },
            },
        );
    }

    Ok(TypesDescriptor {
        style: LinkStyle::Typescript,
        schemas,
        operations,
    })
}

fn name_and_directions<'schema>(
    schema: &KnownSchemaRef<'schema>,
) -> (&'schema Name, &'schema [Direction]) {
    match schema {
        KnownSchemaRef::Object(object) => (&object.name, &object.directions),
        KnownSchemaRef::Map(map) => (&map.name, &map.directions),
        KnownSchemaRef::Union(union) => (&union.name, &union.directions),
    }
}

fn operation_type_identifier(
    operation: &Operation,
    segments: &[String],
    role: Role,
) -> Result<String, TargetFailure> {
    let derived = derive_name(segments, role, None).map_err(|error| {
        InternalError::new(format!(
            "the type names of operation '{}' cannot be derived: {error}",
            operation.id.as_str()
        ))
    })?;

    type_script_identifier(&derived)
}
