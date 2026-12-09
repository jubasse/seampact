//! One `#[ApiResource]` class of an api (`ResourceFile.php`): the operations of one endpoints
//! interface, each an API Platform operation whose metadata is written in full, so API Platform
//! routes it under the contract's name, path and operation marker, and runs the operation's
//! generated processor with its own request handling off.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Attribute, Expression, Modifier, PHP, PhpClassFile, class_constant,
    class_declaration, doc_lines, exported, instance, named_argument,
};
use seampact_gen_symfony::{FlavourInput, GeneratedClass, inline};
use seampact_ir::Operation;
use seampact_target::TargetFailure;

use crate::convention::{
    EXTRA_PROPERTIES, OPERATION_DEFAULT, OperationSwitch, ResourceOperation, SWITCHES,
    plan_resource_operations,
};
use crate::php::{ApiPlatformPlacement, placement::ResourceGroup};

const RESOURCE_ATTRIBUTE: &str = "ApiPlatform\\Metadata\\ApiResource";
const LINK: &str = "ApiPlatform\\Metadata\\Link";

/// The resource class of each endpoints interface and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation with no processor or no API Platform class.
pub(crate) fn resource_declarations(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
) -> Result<Vec<GeneratedClass>, TargetFailure> {
    input
        .claimed
        .groups()
        .map(|(_, group)| resource_declaration(input, group))
        .collect()
}

fn resource_declaration(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
    group: &ResourceGroup,
) -> Result<GeneratedClass, TargetFailure> {
    let mut file = PhpClassFile::new(&PHP, &group.resource_class);
    let operations: Vec<&Operation> = input
        .operations
        .iter()
        .map(|placed| placed.operation)
        .filter(|operation| {
            group
                .operation_ids
                .iter()
                .any(|id| id == operation.id.as_str())
        })
        .collect();
    let planned = plan_resource_operations(input.ir.api.id.as_str(), &operations, input.routes)?;
    let mut written = Vec::with_capacity(planned.len());

    for operation in &planned {
        written.push(ArrayEntry::listed(operation_expression(
            input, &mut file, operation,
        )?));
    }

    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "The API Platform resource of the contract's '{}' operations; API Platform routes them, the boundary serves them.",
            group.short_name
        )),
        vec![Modifier::Final],
    );

    declaration.attributes = vec![Attribute {
        name: file.type_name(RESOURCE_ATTRIBUTE),
        arguments: vec![
            named_argument(
                "shortName",
                Expression::StringLiteral(group.short_name.clone()),
            ),
            named_argument(
                "operations",
                Expression::Array {
                    layout: ArrayLayout::OnePerLine,
                    entries: written,
                },
            ),
        ],
    }];

    Ok((file, declaration))
}

fn operation_expression(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
    file: &mut PhpClassFile,
    operation: &ResourceOperation,
) -> Result<Expression, TargetFailure> {
    let class_name = file.name(operation.operation_class);
    let processor = file.name(input.claimed.processor_class(&operation.operation_id)?);
    let mut arguments = vec![
        named_argument("uriTemplate", exported(&operation.path)),
        named_argument("name", exported(&operation.route_name)),
        named_argument(
            "defaults",
            inline(vec![ArrayEntry::keyed(
                exported(OPERATION_DEFAULT),
                exported(&operation.operation_id),
            )]),
        ),
    ];
    let variables = uri_variables(file, operation);

    if !variables.is_empty() {
        arguments.push(named_argument("uriVariables", inline(variables)));
    }

    for switch in SWITCHES {
        arguments.push(named_argument(
            switch.name,
            Expression::Boolean(switch.enabled),
        ));
    }

    arguments.push(named_argument(
        "extraProperties",
        inline(EXTRA_PROPERTIES.iter().map(switch_entry).collect()),
    ));
    arguments.push(named_argument("processor", class_constant(&processor)));

    Ok(Expression::NewOnePerLine {
        class: class_name,
        arguments,
    })
}

fn switch_entry(switch: &OperationSwitch) -> ArrayEntry {
    ArrayEntry::keyed(exported(switch.name), Expression::Boolean(switch.enabled))
}

// A link per placeholder; the Link class is imported even for an operation without one.
fn uri_variables(file: &mut PhpClassFile, operation: &ResourceOperation) -> Vec<ArrayEntry> {
    let link = file.name(LINK);
    let resource = file.short_name().to_owned();

    operation
        .placeholders
        .iter()
        .map(|name| {
            ArrayEntry::keyed(
                exported(name),
                instance(
                    &link,
                    vec![
                        named_argument("parameterName", exported(name)),
                        named_argument("fromClass", class_constant(&resource)),
                        named_argument("identifiers", inline(Vec::new())),
                    ],
                ),
            )
        })
        .collect()
}
