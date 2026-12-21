//! The laravel target's files for one api (`LaravelGenerator.php`): the declarations of the
//! shared builder made to reply through the boundary, the endpoints interfaces, the contract
//! class, the identity classes, the boundary classes, the `FormRequest` and the route of each
//! operation, the route table, the route helpers, `config.php` and `routes.php`.

use indexmap::IndexMap;
use seampact_code_model::{
    ApiDeclaration, ApiDeclarationsInput, BoundaryNames, ContractClassInput, Declaration,
    DeclarationIdioms, PHP_LARAVEL, PHP_TYPES, PhpClassFile, RouteHelpersInput,
    build_api_declarations, claim_route_helper_classes, contract_class_declaration,
    print_source_file, route_helper_declarations,
};
use seampact_diagnostics::InternalError;
use seampact_family_php::{
    ArtefactSwitches, BootCheckSwitches, PhpGenerateInput, framework_route_scope_of,
};
use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::{Refusals, handler_form_warnings, refuse_restricted_sort_keys};
use seampact_target::{Generated, GeneratedFile, IrLocation, Refusal, Refused, TargetFailure};

use crate::convention::{
    ClassRole, LaravelOptions, RouteAction, RoutePlan, RoutesForm, plan_route,
};
use crate::php::{
    BoundaryInput, CONFIG_FILE, FormRequestInput, LaravelNames, ROUTES_FILE, accept_resources,
    boundary_declarations, config_script, decorate_replies, endpoints_declarations,
    form_request_declaration, json_api_resource_declaration, route_table_declaration,
    routes_script,
};
use crate::target::{LARAVEL_FRAMEWORK, pack_paginators_of};

const REQUEST_ROLE: &str = "request";

/// Writes the files of the entry: every class one file under its PSR-4 directory, and the two
/// scripts at its root, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// or a runtime class the generator cannot write.
pub(crate) fn generate_laravel(input: &PhpGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let options = LaravelOptions::read(&generate.options)?;
    let target = LARAVEL_FRAMEWORK.row.id;
    let mut found: Vec<Refusal> = Vec::new();
    let mut claim_refusals = Refusals::new(target);
    let mut names = LaravelNames::claim(
        ir,
        &input.plan.kept,
        input.plan.layout.clone(),
        &mut claim_refusals,
    )?;
    let contract_class = names.class_of(ClassRole::Contract)?.to_owned();
    let route_helper_classes = ArtefactSwitches::route_helpers_on(generate.artefacts).then(|| {
        claim_route_helper_classes(&mut names.layout, &contract_class, &mut claim_refusals)
    });

    found.extend(claim_refusals.into_refusals());

    let idioms = DeclarationIdioms {
        native_page_classes: pack_paginators_of(ir),
        ..LARAVEL_FRAMEWORK.row.declaration_idioms()
    };
    let built = build_api_declarations(&ApiDeclarationsInput {
        ir,
        kept: &input.plan.kept,
        rules: &PHP_LARAVEL,
        types: &PHP_TYPES,
        idioms: &idioms,
        target,
        layout: &names.layout,
    })?;
    let mut declarations = built.plan.declarations;

    found.extend(built.refusals);
    decorate_replies(&mut declarations, ir, &names)?;
    accept_resources(&mut declarations, &names)?;

    let mut classes: Vec<(PhpClassFile, Declaration)> = declarations
        .into_iter()
        .map(
            |ApiDeclaration {
                 declaration, names, ..
             }| (names, declaration),
        )
        .collect();

    classes.extend(endpoints_declarations(ir, &input.plan.kept, &names)?);

    for (collection, class_name) in names.json_api_resources() {
        classes.push(json_api_resource_declaration(
            collection, class_name, &names,
        )?);
    }

    let framework_routes = generate.framework_routes.allowed_routes();
    let boundary_names = boundary_names_of(ir, &names)?;

    classes.push(contract_class_declaration(&ContractClassInput {
        ir,
        kept: &input.plan.kept,
        layout: &names.layout,
        names: &boundary_names,
        framework_routes,
        framework_route_scope: framework_route_scope_of(generate.framework_routes),
        mount: generate.mount,
    })?);
    classes.extend(boundary_declarations(&BoundaryInput {
        ir,
        names: &names,
        boot_check: BootCheckSwitches::of(
            generate.artefacts,
            generate.hook_check,
            generate.framework_routes,
        ),
    })?);

    let mut operation_refusals = Refusals::new(target);
    let (operation_classes, route_plan) =
        operation_classes(input, &options, &names, &mut operation_refusals)?;

    classes.extend(operation_classes);
    classes.push(route_table_declaration(ir, &names, &options, &route_plan)?);

    if let Some(helper_classes) = &route_helper_classes {
        let mut helper_refusals = Refusals::new(target);
        let wire_values = names.runtime("WireValues")?;
        let helpers = route_helper_declarations(
            helper_classes,
            &RouteHelpersInput {
                ir,
                kept: &input.plan.kept,
                layout: &names.layout,
                types: &PHP_TYPES,
                mount: generate.mount,
                wire_values_class: &wire_values,
            },
            &mut helper_refusals,
        )?;

        classes.extend(helpers);
        found.extend(helper_refusals.into_refusals());
    }

    found.extend(operation_refusals.into_refusals());

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    let files = printed_files(ir, &names, &options, &route_plan, classes)?;

    Ok(Generated {
        files,
        warnings: handler_form_warnings(ir),
    })
}

// The `FormRequest` of each kept operation, and its route.
fn operation_classes(
    input: &PhpGenerateInput<'_>,
    options: &LaravelOptions,
    names: &LaravelNames,
    operation_refusals: &mut Refusals,
) -> Result<(Vec<(PhpClassFile, Declaration)>, RoutePlan), TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let mut classes = Vec::new();
    let mut route_plan = RoutePlan::default();

    for kept_operation in &input.plan.kept.operations {
        let Some(operation) = ir.operations.get(kept_operation.index) else {
            continue;
        };
        let Some(operation_names) = names.layout.operation(operation.id.as_str()) else {
            continue;
        };
        let at = IrLocation::operation_location(kept_operation.index, operation.id.clone());

        refuse_restricted_sort_keys(operation, &at, operation_refusals);
        classes.push(form_request_declaration(
            &FormRequestInput {
                ir,
                names,
                mode: options.rules,
                operation,
                at: &at,
            },
            operation_refusals,
        )?);

        let action = RouteAction {
            endpoints_class: operation_names.endpoints.clone(),
            method_name: operation_names.method.clone(),
        };
        let route = plan_route(
            ir,
            operation,
            action,
            generate.mount,
            &at,
            operation_refusals,
            |wire_name| {
                seampact_code_model::member_identifier_of(
                    &seampact_code_model::PHP,
                    wire_name,
                    None,
                )
            },
        )?;

        if let Some(route) = route {
            route_plan.push(route);
        }
    }

    Ok((classes, route_plan))
}

// Every class as a file under its PSR-4 directory, the two scripts at the root, sorted by path.
fn printed_files(
    ir: &ContractIr,
    names: &LaravelNames,
    options: &LaravelOptions,
    route_plan: &RoutePlan,
    classes: Vec<(PhpClassFile, Declaration)>,
) -> Result<Vec<GeneratedFile>, TargetFailure> {
    let rules = PHP_LARAVEL.with_indent_width(options.indent_spaces);
    let root_namespace = names.layout.namespace().to_owned();
    let mut files = Vec::with_capacity(classes.len() + 2);

    for (file, declaration) in classes {
        files.push(class_file(&file, declaration, &root_namespace, &rules)?);
    }

    files.push(GeneratedFile {
        path: CONFIG_FILE.to_owned(),
        contents: print_source_file(&config_script(ir, names, options)?, &rules),
    });

    if options.routes == RoutesForm::File {
        files.push(GeneratedFile {
            path: ROUTES_FILE.to_owned(),
            contents: print_source_file(&routes_script(ir, names, route_plan)?, &rules),
        });
    }

    files.sort_by(|first, second| first.path.cmp(&second.path));

    Ok(files)
}

fn class_file(
    file: &PhpClassFile,
    declaration: Declaration,
    root_namespace: &str,
    rules: &seampact_code_model::LanguageRules,
) -> Result<GeneratedFile, TargetFailure> {
    let path = file.path(root_namespace).ok_or_else(|| {
        InternalError::new(format!(
            "The class '{}' is not below the namespace '{root_namespace}'.",
            file.class_name()
        ))
    })?;

    Ok(GeneratedFile {
        path,
        contents: print_source_file(&file.source_file(declaration), rules),
    })
}

// The names the boundary runtime reads of the target: the contract and route table classes,
// the listener and rules interfaces, and the `FormRequest` of each operation.
fn boundary_names_of(
    ir: &ContractIr,
    names: &LaravelNames,
) -> Result<BoundaryNames, TargetFailure> {
    let mut operation_classes = IndexMap::new();

    for (operation_id, request) in names.requests() {
        let operation = operation_named(ir, operation_id)?;

        operation_classes.insert(
            operation.id.clone(),
            vec![(REQUEST_ROLE.to_owned(), request.clone())],
        );
    }

    Ok(BoundaryNames {
        contract_class: names.class_of(ClassRole::Contract)?.to_owned(),
        routes_class: names.class_of(ClassRole::Routes)?.to_owned(),
        unexpected_error_listener: names
            .class_of(ClassRole::UnexpectedErrorListener)?
            .to_owned(),
        input_rules: Some(names.class_of(ClassRole::InputRules)?.to_owned()),
        operation_classes,
    })
}

fn operation_named<'ir>(
    ir: &'ir ContractIr,
    operation_id: &str,
) -> Result<&'ir Operation, TargetFailure> {
    ir.operations
        .iter()
        .find(|operation| operation.id.as_str() == operation_id)
        .ok_or_else(|| {
            InternalError::new(format!(
                "The operation '{operation_id}' has a FormRequest and is not in the IR."
            ))
            .into()
        })
}
