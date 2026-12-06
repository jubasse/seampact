//! The api-declarations builder over the reference contracts, compared with the PHP files the 1.x
//! generators wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{
    ApiDeclaration, ApiDeclarationsInput, ApiLayout, DeclarationIdioms, DeclarationRole, EnumForm,
    HandlerAccessForm, IdentityPart, Item, OperationPart, PHP, PHP_TYPES, RecordForm, SourceFile,
    build_api_declarations, print_source_file,
};
use seampact_ir::{EnumId, IdentityId, OperationId, SchemaId};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::TargetId;
use seampact_target_testing::{TestResult, reference_ir};

const NAMESPACE: &str = "App\\Generated\\Api";
const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native"
);
const GENERATED_HEADER_LINE: usize = 1;

fn no_attributes(_: &seampact_ir::Refinements) -> Vec<seampact_code_model::Attribute> {
    Vec::new()
}

fn idioms(handler_access: HandlerAccessForm) -> DeclarationIdioms {
    DeclarationIdioms {
        record_form: RecordForm::PromotedConstructor,
        enum_form: EnumForm::Backed,
        exception_base: "\\RuntimeException",
        validation_attributes: no_attributes,
        handler_access,
        exception_interfaces: &[],
        native_page_classes: &[],
        authenticate_hook: "Seampact\\Hooks\\AuthenticateHook",
        authenticate_call: "Seampact\\Codegen\\Runtime\\AuthenticateCall",
        hook_registration: "register one service implementing it, with autoconfiguration on",
    }
}

fn built(
    api: &str,
    handler_access: HandlerAccessForm,
    identities_namespace: Option<&str>,
) -> TestResult<Vec<ApiDeclaration>> {
    let ir = reference_ir(api)?;
    let target = TargetId::new("laravel");
    let kept = plan_kept_forms(
        &ir,
        &KeptFormsRequest {
            target,
            releases: &[],
        },
    )?;
    let mut refusals = Refusals::new(target);
    let mut layout = ApiLayout::new(&ir, NAMESPACE, &kept.plan, &mut refusals)?;

    if let Some(namespace) = identities_namespace {
        layout.claim_identities(&ir, &kept.plan, namespace, &mut refusals)?;
    }

    let idioms = idioms(handler_access);
    let collected = build_api_declarations(&ApiDeclarationsInput {
        ir: &ir,
        kept: &kept.plan,
        rules: &PHP,
        types: &PHP_TYPES,
        idioms: &idioms,
        target,
        layout: &layout,
    })?;

    assert!(refusals.is_empty(), "the layout refused");
    assert!(collected.refusals.is_empty(), "{:?}", collected.refusals);

    Ok(collected.plan.declarations)
}

fn printed(declaration: &ApiDeclaration) -> String {
    let file = SourceFile {
        namespace: declaration.namespace.clone(),
        doc: Vec::new(),
        import_groups: vec![declaration.imports.clone()],
        items: vec![Item::Declaration(declaration.declaration.clone())],
    };

    print_source_file(&file, &PHP)
}

// The 1.x file without the line the writer adds under `<?php`.
fn oracle(case: &str, target: &str, relative_path: &str) -> TestResult<String> {
    let text = fs::read_to_string(format!(
        "{ORACLE}/{target}/{case}/app/Generated/Api/{relative_path}"
    ))?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();

    Ok(lines
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != GENERATED_HEADER_LINE)
        .map(|(_, line)| *line)
        .collect())
}

fn find<'declarations>(
    declarations: &'declarations [ApiDeclaration],
    role: &DeclarationRole,
) -> TestResult<&'declarations ApiDeclaration> {
    declarations
        .iter()
        .find(|declaration| &declaration.role == role)
        .ok_or_else(|| format!("no declaration for {role:?}").into())
}

fn operation_part(operation: &str, part: OperationPart) -> DeclarationRole {
    DeclarationRole::OperationPart {
        operation: OperationId::new(operation.to_owned()),
        part,
    }
}

#[test]
fn a_schema_and_an_enum_print_as_the_one_x_files() -> TestResult {
    let declarations = built("tasks", HandlerAccessForm::OnRequest, None)?;
    let task = find(
        &declarations,
        &DeclarationRole::Schema(SchemaId::new("Task".to_owned())),
    )?;
    let state = find(
        &declarations,
        &DeclarationRole::Enum(EnumId::new("TaskState".to_owned())),
    )?;

    assert_eq!(
        printed(task),
        oracle("tasks", "laravel", "Schemas/Task.php")?
    );
    assert_eq!(
        printed(state),
        oracle("tasks", "laravel", "Schemas/TaskState.php")?
    );

    Ok(())
}

const SYMFONY_NAMESPACE: &str = "App\\Generated\\Api\\Symfony";

fn symfony_declarations() -> TestResult<Vec<ApiDeclaration>> {
    built("tasks", HandlerAccessForm::OnInput, Some(SYMFONY_NAMESPACE))
}

fn assert_prints_as_symfony(
    declarations: &[ApiDeclaration],
    role: &DeclarationRole,
    file: &str,
) -> TestResult {
    let declaration = find(declarations, role)?;

    assert_eq!(
        printed(declaration),
        oracle("tasks", "symfony", file)?,
        "{file}"
    );

    Ok(())
}

#[test]
fn the_parts_of_an_operation_print_as_the_one_x_files() -> TestResult {
    let declarations = symfony_declarations()?;

    for (operation, part, file) in [
        ("getTask", OperationPart::Path, "GetTaskPath.php"),
        ("getTask", OperationPart::Result, "GetTaskResult.php"),
        (
            "getTask",
            OperationPart::Response(200),
            "GetTaskResponse200.php",
        ),
        ("getTask", OperationPart::Scopes, "GetTaskScopes.php"),
        ("getTask", OperationPart::Errors, "GetTaskErrors.php"),
        ("listTasks", OperationPart::Page, "ListTasksPage.php"),
        ("listTasks", OperationPart::Query, "ListTasksQuery.php"),
    ] {
        assert_prints_as_symfony(&declarations, &operation_part(operation, part), file)?;
    }

    Ok(())
}

#[test]
fn an_input_holds_its_parts_the_caller_and_the_scopes_redacted() -> TestResult {
    let declarations = symfony_declarations()?;

    for (operation, file) in [
        ("assignTask", "AssignTaskInput.php"),
        ("payments", "PaymentsInput.php"),
        ("getTask", "GetTaskInput.php"),
    ] {
        let role = operation_part(operation, OperationPart::Input);

        assert_prints_as_symfony(&declarations, &role, file)?;
    }

    Ok(())
}

#[test]
fn the_identity_types_print_as_the_one_x_files() -> TestResult {
    let declarations = symfony_declarations()?;
    let stripe = IdentityId::new("stripe".to_owned());

    for (part, file) in [
        (IdentityPart::Hook, "Symfony/StripeAuthenticateHook.php"),
        (IdentityPart::Credentials, "Symfony/StripeCredentials.php"),
        (IdentityPart::Principal, "Symfony/StripePrincipal.php"),
        (
            IdentityPart::PrincipalMembers,
            "Symfony/StripePrincipalMembers.php",
        ),
    ] {
        let role = DeclarationRole::Identity {
            identity: stripe.clone(),
            part,
        };

        assert_prints_as_symfony(&declarations, &role, file)?;
    }

    Ok(())
}

#[test]
fn the_exception_base_extends_the_idioms_base_and_an_error_extends_it() -> TestResult {
    let declarations = symfony_declarations()?;

    assert_prints_as_symfony(
        &declarations,
        &DeclarationRole::ErrorBase,
        "TasksContractException.php",
    )
}
