//! The api-declarations builder over the reference contracts, compared with the PHP files the 1.x
//! generators wrote for them (the native oracle trees).

use std::fs;

use seampact_code_model::{
    ApiDeclaration, ApiDeclarationsInput, ApiLayout, Argument, Attribute, DeclarationIdioms,
    DeclarationRole, EnumForm, Expression, HandlerAccessForm, IdentityPart, Item, OperationPart,
    PHP, PHP_TYPES, RecordForm, SourceFile, build_api_declarations, print_source_file,
};
use seampact_ir::{ContractIr, EnumId, ErrorCode, IdentityId, OperationId, SchemaId};
use seampact_plan::server_forms::{KeptFormsRequest, Refusals, plan_kept_forms};
use seampact_target::{Refusal, TargetId};
use seampact_target_testing::{TestResult, reference_ir, reference_ir_with};
use serde_json::{Value, json};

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
    let (declarations, refusals) = build(&ir, &idioms(handler_access), identities_namespace)?;

    assert!(refusals.is_empty(), "{refusals:?}");

    Ok(declarations)
}

// The declarations and every refusal, the layout's and the builder's.
fn build(
    ir: &ContractIr,
    idioms: &DeclarationIdioms,
    identities_namespace: Option<&str>,
) -> TestResult<(Vec<ApiDeclaration>, Vec<Refusal>)> {
    let target = TargetId::new("laravel");
    let kept = plan_kept_forms(
        ir,
        &KeptFormsRequest {
            target,
            releases: &[],
        },
    )?;
    let mut refusals = Refusals::new(target);
    let mut layout = ApiLayout::new(ir, &PHP, NAMESPACE, &kept.plan, &mut refusals)?;

    if let Some(namespace) = identities_namespace {
        layout.claim_identities(ir, &kept.plan, namespace, &mut refusals)?;
    }

    let collected = build_api_declarations(&ApiDeclarationsInput {
        ir,
        kept: &kept.plan,
        rules: &PHP,
        types: &PHP_TYPES,
        idioms,
        target,
        layout: &layout,
    })?;
    let mut found = refusals.into_refusals();

    found.extend(collected.refusals);

    Ok((collected.plan.declarations, found))
}

fn edited(edit: impl FnOnce(&mut Value)) -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        edit(document);

        Ok(())
    })
}

fn only_refusal(ir: &ContractIr) -> TestResult<Refusal> {
    let (_, mut refusals) = build(ir, &idioms(HandlerAccessForm::OnRequest), None)?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");

    Ok(refusals.remove(0))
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

#[test]
fn an_error_with_params_takes_them_in_its_constructor_and_its_factory() -> TestResult {
    let declarations = built("tasks", HandlerAccessForm::OnRequest, None)?;
    let error = find(
        &declarations,
        &DeclarationRole::Error(ErrorCode::new("api.schema_invalid".to_owned())),
    )?;
    let errors = find(
        &declarations,
        &operation_part("getTask", OperationPart::Errors),
    )?;

    let printed_error = printed(error);

    assert!(printed_error.contains("        public readonly ApiSchemaInvalidParams $params,\n    ) {\n        parent::__construct(self::CODE);"));
    assert!(
        printed(errors).contains(
            "public static function apiSchemaInvalid(ApiSchemaInvalidParams $params): self"
        )
    );

    Ok(())
}

#[test]
fn a_member_gets_the_validation_attributes_the_idioms_give() -> TestResult {
    fn length(refinements: &seampact_ir::Refinements) -> Vec<Attribute> {
        refinements
            .min_length
            .map(|minimum| Attribute {
                name: "Length".to_owned(),
                arguments: vec![Argument {
                    name: Some("min".to_owned()),
                    value: Expression::Integer(minimum),
                }],
            })
            .into_iter()
            .collect()
    }

    let ir = reference_ir("tasks")?;
    let with_length = DeclarationIdioms {
        validation_attributes: length,
        ..idioms(HandlerAccessForm::OnRequest)
    };
    let (declarations, refusals) = build(&ir, &with_length, None)?;
    let create_task = find(
        &declarations,
        &DeclarationRole::Schema(SchemaId::new("CreateTask".to_owned())),
    )?;

    assert_eq!(refusals, Vec::new());
    assert!(
        printed(create_task).contains("        #[Length(min: 1)]\n        public string $title,\n")
    );

    Ok(())
}

#[test]
fn a_page_the_framework_pages_natively_is_the_responses_body_and_has_no_class_of_its_own()
-> TestResult {
    let ir = reference_ir("tasks")?;
    let native = DeclarationIdioms {
        native_page_classes: &[("cursor", "Illuminate\\Pagination\\CursorPaginator")],
        ..idioms(HandlerAccessForm::OnRequest)
    };
    let (declarations, _) = build(&ir, &native, None)?;
    let response = find(
        &declarations,
        &operation_part("listTasks", OperationPart::Response(200)),
    )?;
    let text = printed(response);

    assert!(declarations
        .iter()
        .all(|declaration| declaration.role != operation_part("listTasks", OperationPart::Page)));
    assert!(
        text.contains("     * @param CursorPaginator<int, Task> $body\n"),
        "{text}"
    );
    assert!(
        text.contains("        public CursorPaginator $body,\n"),
        "{text}"
    );
    assert!(
        text.contains("use Illuminate\\Pagination\\CursorPaginator;\n"),
        "{text}"
    );

    Ok(())
}

#[test]
fn an_enum_case_two_values_share_is_refused_by_name() -> TestResult {
    let ir = edited(|document| {
        document["enums"]["TaskState"]["values"] = json!(["open", "Open", "done"]);
    })?;
    let refusal = only_refusal(&ir)?;

    assert_eq!(refusal.code, "name.collision");
    assert_eq!(
        refusal.message,
        "The enum case 'Open' would be written for both 'open' and 'Open' of enum 'TaskState'."
    );
    assert_eq!(refusal.member.as_deref(), Some("/enums/TaskState/values/1"));

    Ok(())
}

#[test]
fn a_property_without_a_name_segment_and_two_properties_with_one_name_are_refused() -> TestResult {
    let no_segment =
        edited(|document| document["schemas"]["Task"]["properties"][1]["name"] = json!("$$"))?;
    let refusal = only_refusal(&no_segment)?;

    assert_eq!(refusal.code, "property.no-segment");
    assert_eq!(refusal.message, "The property '$$' yields no name segment.");
    assert_eq!(
        refusal.member.as_deref(),
        Some("/schemas/Task/properties/1")
    );

    let collision =
        edited(|document| document["schemas"]["Task"]["properties"][1]["name"] = json!("task_id"))?;
    let refusal = only_refusal(&collision)?;

    assert_eq!(refusal.code, "name.collision");
    assert_eq!(
        refusal.message,
        "The property '$taskId' would be written for both 'taskId' and 'task_id' of schema 'Task'."
    );

    Ok(())
}

#[test]
fn a_response_without_its_body_is_refused_unless_it_is_empty() -> TestResult {
    let ir = edited(|document| {
        if let Some(response) = document["operations"][7]["responses"][0].as_object_mut() {
            response.remove("body");
        }
    })?;
    let refusal = only_refusal(&ir)?;

    assert_eq!(refusal.code, "response.body.missing");
    assert_eq!(refusal.message, "A 'item' response has no body.");
    assert_eq!(refusal.member.as_deref(), Some("/operations/7/responses/0"));

    Ok(())
}

#[test]
fn a_page_fact_the_generator_does_not_know_is_waiting() -> TestResult {
    let ir = edited(|document| {
        document["pagings"]["cursor"]["handlerResult"] = json!(["nextCursor", "complete"]);
    })?;
    let (_, refusals) = build(&ir, &idioms(HandlerAccessForm::OnRequest), None)?;

    assert_ne!(refusals, Vec::new());
    assert!(
        refusals
            .iter()
            .all(|refusal| refusal.code == "paging.handlerResult.unsupported"),
        "{refusals:?}"
    );
    assert!(
        refusals[0]
            .message
            .starts_with("The page fact 'complete' is not generated"),
        "{}",
        refusals[0].message
    );

    Ok(())
}

#[test]
fn a_principal_without_members_cannot_tell_its_callers_apart() -> TestResult {
    let ir = edited(|document| document["schemas"]["WebhookCaller"]["properties"] = json!([]))?;
    let (_, refusals) = build(
        &ir,
        &idioms(HandlerAccessForm::OnInput),
        Some(SYMFONY_NAMESPACE),
    )?;

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "principal.members.none");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/identities/stripe/principal")
    );

    Ok(())
}

#[test]
fn two_operations_taking_one_class_name_are_refused_by_the_layout() -> TestResult {
    let ir = edited(|document| {
        let segments = document["operations"][0]["name"]["segments"].clone();

        document["operations"][1]["name"]["segments"] = segments;
    })?;
    let (_, refusals) = build(&ir, &idioms(HandlerAccessForm::OnRequest), None)?;

    // The one place of an operation's name keeps the first of its collisions: the response.
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "name.collision");
    assert_eq!(
        refusals[0].message,
        "The PHP class 'App\\Generated\\Api\\ArchiveTaskResponse200' would be written for both the 200 result of operation 'archiveTask' and the 200 result of operation 'assignTask'."
    );
    assert_eq!(refusals[0].member.as_deref(), Some("/operations/1/name"));

    Ok(())
}

#[test]
fn only_the_php_forms_have_a_builder_and_the_others_are_refused_by_name() -> TestResult {
    let ir = reference_ir("tasks")?;
    let record = DeclarationIdioms {
        record_form: RecordForm::Record,
        ..idioms(HandlerAccessForm::OnRequest)
    };

    assert!(matches!(
        build(&ir, &record, None),
        Err(error) if error.to_string().contains("Java and Python forms")
    ));

    Ok(())
}
