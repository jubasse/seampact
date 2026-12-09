//! The symfony target's files for one api (`SymfonyGenerator.php`): the declarations of the
//! shared builder with their Symfony Validator attributes, the endpoints interfaces, the
//! contract class, the identity classes, the route loader, the input resolver, the bundle with
//! its passes, settings, boundary subscriber and access table, the operation attribute and hook
//! interfaces, the input constraint of each operation and the route helpers.

use indexmap::IndexMap;
use seampact_code_model::{
    ApiDeclaration, ApiDeclarationsInput, BoundaryNames, ContractClassInput, PHP, PHP_TYPES,
    RouteHelpersInput, build_api_declarations, claim_route_helper_classes,
    contract_class_declaration, member_identifier_of, print_source_file, route_helper_declarations,
};
use seampact_diagnostics::InternalError;
use seampact_family_php::{
    ArtefactSwitches, BootCheckSwitches, PhpGenerateInput, RuntimeClasses, framework_route_scope_of,
};
use seampact_ir::{Access, ContractIr};
use seampact_plan::server_forms::{Refusals, handler_form_warnings, refuse_restricted_sort_keys};
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, Generated, GeneratedFile, IrLocation, Refusal,
    Refused, TargetFailure,
};

use crate::convention::{ClassRole, plan_loader_routes};
use crate::flavour::{FlavourClaim, FlavourInput, GeneratedClass, SymfonyFlavour};
use crate::php::{
    BundleInput, InputConstraintInput, LoaderDefaults, PlacedOperation, SymfonyNames,
    access_table_declaration, add_schema_constraints, api_identity_declarations,
    boundary_subscriber_declaration, bundle_declaration, controller_pass_declaration,
    endpoints_declarations, input_constraint_declarations, input_resolver_declaration,
    placed_operations, route_loader_declaration, settings_declaration,
};

const INPUT_PRINCIPAL: &str = "inputPrincipal";
const INPUT_SCOPES: &str = "inputScopes";

/// Writes the files of the entry on the placement of `flavour`: every class one file under its
/// PSR-4 directory, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// or a runtime class the generator cannot write.
#[expect(
    clippy::too_many_lines,
    reason = "one straight-line tree of the generation steps in order, one per class group"
)]
pub fn generate_with_flavour<Claimed>(
    flavour: &SymfonyFlavour<Claimed>,
    input: &PhpGenerateInput<'_>,
) -> Result<Generated, TargetFailure> {
    let generate = input.input;
    let ir = generate.ir;
    let options = &generate.options;
    let target = flavour.framework.row.id;
    let mut found: Vec<Refusal> = Vec::new();
    let mut claim_refusals = Refusals::new(target);
    let mut names = SymfonyNames::claim(
        ir,
        &input.plan.kept,
        input.plan.layout.clone(),
        flavour.input_rules,
        &mut claim_refusals,
    )?;
    let operations = placed_operations(ir, &input.plan.kept, &names.layout);
    let claimed = (flavour.claim)(
        &FlavourClaim {
            ir,
            operations: &operations,
        },
        &mut names.layout,
        &mut claim_refusals,
    )?;
    let route_helper_classes = ArtefactSwitches::route_helpers_on(generate.artefacts).then(|| {
        let contract_class = names
            .class_of(ClassRole::Contract)
            .map(str::to_owned)
            .unwrap_or_default();

        claim_route_helper_classes(&mut names.layout, &contract_class, &mut claim_refusals)
    });

    found.extend(claim_refusals.into_refusals());

    let idioms = flavour.framework.row.declaration_idioms();
    let built = build_api_declarations(&ApiDeclarationsInput {
        ir,
        kept: &input.plan.kept,
        rules: &PHP,
        types: &PHP_TYPES,
        idioms: &idioms,
        target,
        layout: &names.layout,
    })?;
    let mut declarations = built.plan.declarations;

    found.extend(built.refusals);
    add_schema_constraints(&mut declarations, ir, options.rules)?;

    let mut classes: Vec<GeneratedClass> = declarations
        .into_iter()
        .map(
            |ApiDeclaration {
                 declaration, names, ..
             }| (names, declaration),
        )
        .collect();
    let boot_check = BootCheckSwitches::of(
        generate.artefacts,
        generate.hook_check,
        generate.framework_routes,
    );

    classes.extend(endpoints_declarations(&names, &operations));
    classes.push(contract_class_declaration(&ContractClassInput {
        ir,
        kept: &input.plan.kept,
        layout: &names.layout,
        names: &boundary_names_of(ir, &names, &operations)?,
        framework_routes: allowed_framework_routes(generate.framework_routes),
        framework_route_scope: framework_route_scope_of(generate.framework_routes),
        mount: generate.mount,
    })?);

    let mut route_refusals = Refusals::new(target);
    let placed_in_ir: Vec<_> = operations
        .iter()
        .map(|placed| (placed.index, placed.operation))
        .collect();
    let routes = plan_loader_routes(&placed_in_ir, generate.mount, &mut route_refusals, |wire| {
        member_identifier_of(&PHP, wire, None)
    })?;

    classes.push(route_loader_declaration(
        ir,
        &names,
        &routes,
        LoaderDefaults {
            responses: options.responses,
            body_validation: options.body_validation,
            framework_etag: options.framework_etag,
            catch_all: options.catch_all,
        },
    )?);
    classes.push(input_resolver_declaration(&names, &operations)?);

    let flavour_input = FlavourInput {
        ir,
        names: &names,
        operations: &operations,
        claimed: &claimed,
        routes: &routes,
        indent_spaces: options.indent_spaces,
        boot_check,
    };

    classes.push(bundle_declaration(
        &BundleInput {
            ir,
            names: &names,
            operations: &operations,
            responses: options.responses,
            body_validation: options.body_validation,
            boot_check,
            framework_route_controllers: flavour.framework_route_controllers,
        },
        |bundle_file| (flavour.bundle_statements)(bundle_file, &flavour_input),
    )?);
    classes.push(controller_pass_declaration(&names, &operations)?);
    classes.push(settings_declaration(ir, &names)?);
    classes.push(boundary_subscriber_declaration(
        &names,
        &operations,
        boot_check,
        &RuntimeClasses::new(flavour.framework.row.runtime).name(flavour.boundary_parent)?,
    )?);
    classes.push(access_table_declaration(ir, &names, &operations)?);
    classes.extend(api_identity_declarations(&names)?);
    classes.extend((flavour.files)(&flavour_input)?);

    let mut operation_refusals = Refusals::new(target);

    for placed in &operations {
        let at = IrLocation::operation_location(placed.index, placed.operation.id.clone());

        refuse_restricted_sort_keys(placed.operation, &at, &mut operation_refusals);
        classes.extend(input_constraint_declarations(
            &InputConstraintInput {
                ir,
                names: &names,
                rules: options.rules,
                operation: placed.operation,
                at: &at,
            },
            &mut operation_refusals,
        )?);
    }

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

    found.extend(route_refusals.into_refusals());
    found.extend(operation_refusals.into_refusals());

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    Ok(Generated {
        files: printed_files(&names, options.indent_spaces, classes)?,
        warnings: handler_form_warnings(ir),
    })
}

// Every class as a file under its PSR-4 directory, sorted by path.
fn printed_files(
    names: &SymfonyNames,
    indent_spaces: usize,
    classes: Vec<GeneratedClass>,
) -> Result<Vec<GeneratedFile>, TargetFailure> {
    let rules = PHP.with_indent_width(indent_spaces);
    let root_namespace = names.layout.namespace().to_owned();
    let mut files = Vec::with_capacity(classes.len());

    for (file, declaration) in classes {
        let path = file.path(&root_namespace).ok_or_else(|| {
            InternalError::new(format!(
                "The class '{}' is not below the namespace '{root_namespace}'.",
                file.class_name()
            ))
        })?;

        files.push(GeneratedFile {
            path,
            contents: print_source_file(&file.source_file(declaration), &rules),
        });
    }

    files.sort_by(|first, second| first.path.cmp(&second.path));

    Ok(files)
}

fn allowed_framework_routes(check: &FrameworkRouteCheck) -> &[FrameworkRouteAllowance] {
    match check {
        FrameworkRouteCheck::On { allowed, .. } => allowed,
        FrameworkRouteCheck::Off => &[],
    }
}

// The names the boundary runtime reads of the target: the contract class, the route loader that
// holds the route table, the listener and rules interfaces, and the principal and scopes classes
// the input of each operation takes beside its wire parts.
fn boundary_names_of(
    ir: &ContractIr,
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
) -> Result<BoundaryNames, TargetFailure> {
    let mut operation_classes = IndexMap::new();

    for placed in operations {
        let operation = placed.operation;
        let mut classes = Vec::new();

        if let Some(principal) = principal_class(ir, names, operation) {
            classes.push((INPUT_PRINCIPAL.to_owned(), principal));
        }

        if let Some(scopes) = names
            .layout
            .operation(operation.id.as_str())
            .and_then(|operation_names| operation_names.scopes.clone())
        {
            classes.push((INPUT_SCOPES.to_owned(), scopes));
        }

        operation_classes.insert(operation.id.clone(), classes);
    }

    Ok(BoundaryNames {
        contract_class: names.class_of(ClassRole::Contract)?.to_owned(),
        routes_class: names.class_of(ClassRole::RouteLoader)?.to_owned(),
        unexpected_error_listener: names
            .class_of(ClassRole::UnexpectedErrorListener)?
            .to_owned(),
        input_rules: names.input_rules().map(str::to_owned),
        operation_classes,
    })
}

// The generated principal class of the operation's identity, `None` on a public route.
fn principal_class(
    _ir: &ContractIr,
    names: &SymfonyNames,
    operation: &seampact_ir::Operation,
) -> Option<String> {
    let identity = match &operation.access {
        Access::Identity(access) => &access.identity,
        Access::Optional(access) => &access.identity,
        _ => return None,
    };

    names
        .layout
        .identity(identity.as_str())
        .map(|classes| classes.principal.clone())
}
