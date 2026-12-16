//! The services the api's bundle registers for the API Platform classes
//! (`ApiPlatformFlavour.php`, `bundleStatements`): the reply decorator, each operation's
//! processor, and the metadata check when the boot check is on.

use seampact_code_model::{
    Argument, ArrayEntry, Expression, PhpClassFile, Statement, exported, function_call, instance,
};
use seampact_gen_symfony::{FlavourInput, chained, class_name_of, inline, service_set};
use seampact_target::TargetFailure;

use crate::convention::{
    HOOK_TAG_PREFIX, INPUT_RULES_TAG_SUFFIX, MAIN_PROCESSOR, PROCESSOR_TAG,
    REPLY_DECORATION_PRIORITY,
};
use crate::php::{ApiPlatformPlacement, runtime_class};

const TAGGED_ITERATOR_ARGUMENT: &str =
    "Symfony\\Component\\DependencyInjection\\Argument\\TaggedIteratorArgument";
const CACHE_WARMER_TAG: &str = "kernel.cache_warmer";

/// The statements that register the reply decorator and the processors, then the metadata check
/// when the boot check is on.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks or an operation with no
/// processor.
pub(crate) fn bundle_services(
    file: &mut PhpClassFile,
    input: &FlavourInput<'_, ApiPlatformPlacement>,
) -> Result<Vec<Statement>, TargetFailure> {
    let api = input.ir.api.id.as_str();
    let mut statements = vec![reply_decorator(file, input.claimed, api)];

    for placed in input.operations {
        let operation_id = placed.operation.id.as_str();
        let processor_class = input.claimed.processor_class(operation_id)?;

        // A string id, since the app's resource import may hold the class's own id; API Platform
        // finds the processor by its key.
        statements.push(Statement::Expression(chained(
            service_set(
                exported(&format!("seampact.{api}.processor.{operation_id}")),
                class_name_of(file, processor_class),
            ),
            vec![
                ("autowire", Vec::new()),
                (
                    "tag",
                    vec![
                        exported(PROCESSOR_TAG),
                        inline(vec![ArrayEntry::keyed(
                            exported("key"),
                            class_name_of(file, processor_class),
                        )]),
                    ],
                ),
            ],
        )));
    }

    if input.boot_check.is_some() {
        statements.push(metadata_check(file, input, api)?);
    }

    Ok(statements)
}

fn reply_decorator(
    file: &mut PhpClassFile,
    placement: &ApiPlatformPlacement,
    api: &str,
) -> Statement {
    Statement::Expression(chained(
        service_set(
            exported(&format!("seampact.{api}.reply_decorator")),
            class_name_of(file, placement.reply_decorator_class()),
        ),
        vec![
            (
                "decorate",
                vec![
                    exported(MAIN_PROCESSOR),
                    Expression::Null,
                    Expression::Integer(REPLY_DECORATION_PRIORITY),
                ],
            ),
            (
                "args",
                vec![inline(vec![ArrayEntry::listed(function_call(
                    "service",
                    vec![exported(&format!("seampact.{api}.reply_decorator.inner"))],
                ))])],
            ),
        ],
    ))
}

fn metadata_check(
    file: &mut PhpClassFile,
    input: &FlavourInput<'_, ApiPlatformPlacement>,
    api: &str,
) -> Result<Statement, TargetFailure> {
    let resources: Vec<ArrayEntry> = input
        .claimed
        .groups()
        .map(|(_, group)| ArrayEntry::listed(class_name_of(file, &group.resource_class)))
        .collect();
    let mut processors = Vec::with_capacity(input.operations.len());

    for placed in input.operations {
        let operation_id = placed.operation.id.as_str();

        processors.push(ArrayEntry::keyed(
            exported(operation_id),
            class_name_of(file, input.claimed.processor_class(operation_id)?),
        ));
    }

    let check = class_name_of(file, &runtime_class("OperationMetadataCheck")?);
    let mut arguments = vec![
        ArrayEntry::keyed(exported("$api"), exported(api)),
        ArrayEntry::keyed(exported("$resourceClasses"), inline(resources)),
        ArrayEntry::keyed(exported("$processors"), inline(processors)),
    ];

    // With the input rules on, the Symfony boot check lists the tagged services itself.
    if input.names.input_rules().is_none() {
        arguments.push(tagged_input_rules_argument(file, api));
    }

    Ok(Statement::Expression(chained(
        service_set(exported(&format!("seampact.{api}.metadata_check")), check),
        vec![
            ("autowire", Vec::new()),
            ("args", vec![inline(arguments)]),
            ("tag", vec![exported(CACHE_WARMER_TAG)]),
        ],
    )))
}

fn tagged_input_rules_argument(file: &mut PhpClassFile, api: &str) -> ArrayEntry {
    let tagged_iterator = file.name(TAGGED_ITERATOR_ARGUMENT);
    let input_rules_tag = format!("{HOOK_TAG_PREFIX}{api}{INPUT_RULES_TAG_SUFFIX}");

    ArrayEntry::keyed(
        exported("$inputRules"),
        instance(
            &tagged_iterator,
            vec![Argument::positional(exported(&input_rules_tag))],
        ),
    )
}
