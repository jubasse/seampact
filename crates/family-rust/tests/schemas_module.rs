//! The `schemas` and `operations` modules over the reference contract with every form it writes added: `rustfmt` leaves it as it is,
//! clippy accepts it, and it reads and writes the contract's JSON (`compiled/wire_names.rs`). Its `validate` module
//! answers whole requests (`compiled/requests.rs`), and that of the agreement contract its table (`compiled/readers.rs`),
//! both as the Node validators do. Its `rules` module takes the rules of an app (`compiled/rules.rs`),
//! and the `hooks` module of the reference contract its access hooks (`compiled/hooks.rs`), whose principals its
//! `validate` module checks (`compiled/principals.rs`), and its `contract` module the tables its requests and refusals
//! are read by (`compiled/contract.rs`).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use seampact_family_rust::{
    MODULE_LINTS, contract_module, handlers_module, hooks_module, operations_module, rules_module,
    rust_names, schemas_module, validate_module,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::{Refusal, TargetId};
use seampact_target_testing::agreement::TableRow;
use seampact_target_testing::{
    TestResult, add_declaration, add_enum, add_object, add_schema, agreement,
    answer_every_written_form, assert_succeeds, cargo, cargo_doc, check_format,
    contract_with_every_form_and_length, copy_rust_lock_file, json_at_mut, operation_mut, property,
    push, reference, reference_ir, reference_ir_with, reject_stripped_fields, text, with_members,
};
use serde_json::{Value, json};

const RUNTIME_CRATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/seampact-runtime");
const WIRE_NAMES_TEST: &str = include_str!("compiled/wire_names.rs");
const READERS_TEST: &str = include_str!("compiled/readers.rs");
const REQUESTS_TEST: &str = include_str!("compiled/requests.rs");
const OUTCOMES_TEST: &str = include_str!("compiled/outcomes.rs");
const RULES_TEST: &str = include_str!("compiled/rules.rs");
const PRINCIPALS_TEST: &str = include_str!("compiled/principals.rs");
const HANDLERS_TEST: &str = include_str!("compiled/handlers.rs");
const HOOKS_TEST: &str = include_str!("compiled/hooks.rs");
const CONTRACT_TEST: &str = include_str!("compiled/contract.rs");
/// Where a service serves its api, before the paths of the contract.
const MOUNT: &str = "/tasks-service";
/// The view of a request a framework's crate gives the hooks, which a small crate stands for here.
const REQUEST_VIEW: &str = "::framework_view::HookRequest";
const FRAMEWORK_VIEW: &str = "\
/// The view of a request.
#[derive(Clone, Copy, Debug)]
pub struct HookRequest<'request> {
    /// The path of the request.
    pub path: &'request str,
}
";
/// Appended to the `operations` module of the contract with every form, whose conversions are not public.
const OUTCOMES_MODULE: &str = "
#[cfg(test)]
mod outcomes_test {
    include!(\"outcomes.rs\");
}
";
/// Appended to the `validate` module of the contract with every form, whose functions are not public.
const REQUESTS_MODULE: &str = "
#[cfg(test)]
mod requests_test {
    include!(\"requests.rs\");
}
";
/// Appended to the `validate` module of the agreement contract, whose readers are private to its api.
const READERS_MODULE: &str = "
#[cfg(test)]
mod readers_test {
    include!(\"readers.rs\");
    include!(\"table_rows.rs\");
}
";
const APP: &str = "#[path = \"lib.rs\"]\nmod generated;\n\nfn main() {}\n";

/// Gives the principal of the webhooks members the boundary checks: a sensitive one, and types no request has.
fn add_principal_members(document: &mut Value) -> TestResult {
    let required = json!({});
    let sensitive = json!({ "optional": true, "sensitive": true });
    let list = |items: Value| json!({ "kind": "array", "items": items });
    let plan = json!({ "kind": "enum", "enum": "WebhookPlan" });
    let secret = json!({ "kind": "scalar", "type": "string", "refinements": { "minLength": 8 } });
    let seats = json!({ "kind": "scalar", "type": "integer", "refinements": { "minimum": "1" } });

    add_enum(
        document,
        "WebhookPlan",
        &["webhook", "plan"],
        &["monthly", "yearly"],
    )?;
    add_object(
        document,
        "WebhookSender",
        &["webhook", "sender"],
        &[property("seats", &seats, &required)],
    )?;

    for added in ["/enums/WebhookPlan", "/schemas/WebhookSender"] {
        json_at_mut(document, added)?["directions"] = json!(["output"]);
    }

    for member in [
        property("signingSecret", &secret, &sensitive),
        property("plans", &list(plan), &required),
        property("senders", &list(reference("WebhookSender")), &required),
    ] {
        push(document, "/schemas/WebhookCaller/properties", member)?;
    }

    Ok(())
}

/// The reference contract with a right that a public operation asks too, and a principal of several members.
fn contract_with_a_guest() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        add_principal_members(document)?;
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;
        add_declaration(document, "/rights", "tasks.seeEffort", "visits", &json!({}))?;

        // The parameters of a requirement are read whatever the direction of their schema.
        for params in ["/schemas/RecentAuthParams", "/enums/ReauthIntent"] {
            json_at_mut(document, params)?["directions"] = json!(["output"]);
        }

        let subject = json!({ "source": { "in": "path", "name": "taskId" }, "defaulted": true });

        push(
            operation_mut(document, "getTask")?,
            "/requires",
            json!({ "kind": "right", "right": "visits", "subject": subject }),
        )?;
        push(
            operation_mut(document, "health")?,
            "/requires",
            json!({ "kind": "right", "right": "visits" }),
        )
    })
}

fn printed_schemas(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = schemas_module(ir, &names, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

fn printed_operations(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = operations_module(ir, &names, MOUNT, &mut refusals)?;

    Ok((text, refusals.into_refusals()))
}

fn printed_hooks(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = hooks_module(ir, &names, REQUEST_VIEW, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

fn printed_contract(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = contract_module(ir, &names, MOUNT, &mut refusals);

    Ok((text, refusals.into_refusals()))
}

/// The `validate` module of `ir`, whose readers the test of the crate reaches through `read_body`.
fn printed_validation(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = validate_module(ir, &names, &mut refusals)?;

    Ok((text, refusals.into_refusals()))
}

/// The codes and places of the refusals both modules of `ir` give, through one list as a target does.
fn refused_by_both_modules(ir: &ContractIr) -> TestResult<Vec<(String, String)>> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;

    schemas_module(ir, &names, &mut refusals);
    validate_module(ir, &names, &mut refusals)?;

    Ok(refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

/// A slot template of a paging style.
fn slot(name: &str) -> Value {
    json!({ "kind": "slot", "slot": name, "path": [] })
}

/// The paging contract, with a style of each position and every part a style writes beside its body.
fn paged_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasksPaging", |document| {
        let request = json!([
            { "in": "query", "name": "since", "role": "offset" },
            { "in": "query", "name": "limit", "role": "limit" },
        ]);
        let offset = with_members(
            json_at_mut(document, "/pagings/cappedPages")?.clone(),
            &json!({ "id": "skipped", "position": "offset", "request": request }),
        );

        let pagings = json_at_mut(document, "/pagings")?;

        *pagings = with_members(pagings.clone(), &json!({ "skipped": offset }));
        *json_at_mut(operation_mut(document, "listEvents")?, "/paging/style")? = json!("skipped");

        let capped = json_at_mut(document, "/pagings/cappedPages")?;
        let links = ["self", "first", "previous", "next", "last"]
            .map(|role| json!({ "rel": role, "role": role }));

        *json_at_mut(capped, "/handlerResult")? = json!(["total", "more"]);
        *json_at_mut(capped, "/response/headers")? =
            json!([{ "name": "X-Total", "value": slot("total") }]);
        *json_at_mut(capped, "/response/links")? = json!(links);

        let changes = json_at_mut(document, "/pagings/changes")?;

        *json_at_mut(changes, "/absent")? = json!("null");
        *json_at_mut(changes, "/response/meta")? =
            json!([{ "name": "shown", "value": slot("limit") }]);
        push(
            changes,
            "/response/body/members",
            json!({ "name": { "kind": "text", "text": "meta" }, "value": slot("meta") }),
        )?;

        *json_at_mut(document, "/pagings/stripeList/handlerResult")? =
            json!(["nextCursor", "previousCursor", "more"]);

        Ok(())
    })
}

/// The reference contract, whose list of tasks keeps a member of each item behind a right.
fn restricted_page_ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", reject_stripped_fields)
}

/// The modules a page compiles in: its types and its table, with the readers that requirements' params need.
struct PageModules {
    schemas: String,
    operations: String,
    contract: String,
    validation: String,
    rules: String,
}

fn printed_page_modules(ir: &ContractIr) -> TestResult<PageModules> {
    let (schemas, refusals) = printed_schemas(ir)?;

    assert_eq!(refusals, []);

    let (operations, refusals) = printed_operations(ir)?;

    assert_eq!(refusals, []);

    let (contract, refusals) = printed_contract(ir)?;

    assert_eq!(refusals, []);

    let (validation, refusals) = printed_validation(ir)?;

    assert_eq!(refusals, []);

    let mut refusals = Refusals::new(TargetId::new("axum"));
    let rules = rules_module(ir, &rust_names(ir, &mut refusals)?);

    Ok(PageModules {
        schemas,
        operations,
        contract,
        validation,
        rules,
    })
}

fn write_pages(root: &Path, module: &str, pages: &PageModules) -> TestResult {
    let directory = root.join("src").join(module);

    fs::create_dir_all(&directory)?;
    fs::write(
        directory.join("mod.rs"),
        "mod contract;\npub mod operations;\npub mod rules;\npub mod schemas;\nmod validate;\n",
    )?;
    fs::write(directory.join("schemas.rs"), &pages.schemas)?;
    fs::write(directory.join("operations.rs"), &pages.operations)?;
    fs::write(directory.join("contract.rs"), &pages.contract)?;
    fs::write(directory.join("validate.rs"), &pages.validation)?;
    fs::write(directory.join("rules.rs"), &pages.rules)?;

    Ok(())
}

/// Writes the tables of the two contracts that have operations, with the test of those of the second.
fn write_tables(root: &Path, every_form: &ContractIr, with_guest: &ContractIr) -> TestResult {
    for (file, ir) in [
        ("src/contract.rs", every_form),
        ("src/access/contract.rs", with_guest),
    ] {
        let (tables, refusals) = printed_contract(ir)?;

        assert_eq!(refusals, []);
        fs::write(root.join(file), tables)?;
    }

    fs::write(root.join("src/access/contract_test.rs"), CONTRACT_TEST)?;

    Ok(())
}

/// The modules generated from a contract.
struct Modules {
    schemas: String,
    operations: String,
    validation: String,
    rules: String,
    hooks: String,
    handlers: String,
}

fn printed_modules(ir: &ContractIr) -> TestResult<Modules> {
    let (schemas, refusals) = printed_schemas(ir)?;

    assert_eq!(refusals, []);

    let (operations, refusals) = printed_operations(ir)?;

    assert_eq!(refusals, []);

    let (validation, refusals) = printed_validation(ir)?;

    assert_eq!(refusals, []);

    let (hooks, refusals) = printed_hooks(ir)?;

    assert_eq!(refusals, []);

    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let rules = rules_module(ir, &names);
    let handlers = handlers_module(ir, &names);

    assert_eq!(refusals.into_refusals(), []);

    Ok(Modules {
        schemas,
        operations,
        validation,
        rules,
        hooks,
        handlers,
    })
}

/// A crate that uses the runtime of this repository, under its lock file: the modules of the contract with every form
/// at its root, those of the agreement contract in `agreement`, with the tests of its readers, and those of the contract
/// with a guest but its rules in `access`, with the tests of its principals.
fn crate_with(
    every_form: &Modules,
    agreed: &Modules,
    with_guest: &Modules,
    table_rows: &str,
) -> TestResult<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("schemas-crate");
    let manifest = format!(
        "[package]\nname = \"generated-schemas\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nseampact-runtime = {{ path = {RUNTIME_CRATE:?} }}\n\
         framework-view = {{ path = \"framework-view\" }}\n\
         serde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\n\
         [dev-dependencies]\nseampact-runtime = {{ path = {RUNTIME_CRATE:?}, features = [\"validator\"] }}\n\
         validator = {{ version = \"0.21\", features = [\"derive\"] }}\n\n[workspace]\n"
    );

    fs::create_dir_all(root.join("src/agreement"))?;
    fs::create_dir_all(root.join("src/access"))?;
    fs::create_dir_all(root.join("framework-view/src"))?;
    fs::create_dir_all(root.join("tests"))?;
    fs::write(
        root.join("framework-view/Cargo.toml"),
        "[package]\nname = \"framework-view\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    )?;
    fs::write(root.join("framework-view/src/lib.rs"), FRAMEWORK_VIEW)?;
    fs::write(root.join("Cargo.toml"), manifest)?;
    copy_rust_lock_file(&root)?;
    fs::write(
        root.join("src/lib.rs"),
        format!(
            "{MODULE_LINTS}\npub mod access;\nmod agreement;\nmod contract;\npub mod handlers;\npub mod hooks;\npub mod operations;\nmod paged;\nmod restricted;\npub mod rules;\npub mod schemas;\nmod validate;\n"
        ),
    )?;
    fs::write(root.join("src/main.rs"), APP)?;
    fs::write(root.join("src/schemas.rs"), &every_form.schemas)?;
    fs::write(
        root.join("src/operations.rs"),
        format!("{}{OUTCOMES_MODULE}", every_form.operations),
    )?;
    fs::write(root.join("src/outcomes.rs"), OUTCOMES_TEST)?;
    fs::write(
        root.join("src/validate.rs"),
        format!("{}{REQUESTS_MODULE}", every_form.validation),
    )?;
    fs::write(root.join("src/requests.rs"), REQUESTS_TEST)?;
    fs::write(root.join("src/rules.rs"), &every_form.rules)?;
    fs::write(root.join("tests/rules.rs"), RULES_TEST)?;
    fs::write(root.join("src/hooks.rs"), &every_form.hooks)?;
    fs::write(
        root.join("src/access/mod.rs"),
        "mod contract;\n#[cfg(test)]\nmod contract_test;\npub mod handlers;\npub mod hooks;\npub mod operations;\n#[cfg(test)]\nmod principals;\npub mod schemas;\nmod validate;\n",
    )?;
    fs::write(root.join("src/handlers.rs"), &every_form.handlers)?;
    fs::write(root.join("src/access/hooks.rs"), &with_guest.hooks)?;
    fs::write(root.join("src/access/handlers.rs"), &with_guest.handlers)?;
    fs::write(root.join("tests/handlers.rs"), HANDLERS_TEST)?;
    fs::write(
        root.join("src/access/operations.rs"),
        &with_guest.operations,
    )?;
    fs::write(root.join("src/access/schemas.rs"), &with_guest.schemas)?;
    fs::write(root.join("src/access/validate.rs"), &with_guest.validation)?;
    fs::write(root.join("src/access/principals.rs"), PRINCIPALS_TEST)?;
    fs::write(root.join("tests/hooks.rs"), HOOKS_TEST)?;
    fs::write(
        root.join("src/agreement/mod.rs"),
        "pub mod operations;\npub mod rules;\npub mod schemas;\nmod validate;\n",
    )?;
    fs::write(root.join("src/agreement/rules.rs"), &agreed.rules)?;
    fs::write(root.join("src/agreement/operations.rs"), &agreed.operations)?;
    fs::write(root.join("src/agreement/schemas.rs"), &agreed.schemas)?;
    fs::write(
        root.join("src/agreement/validate.rs"),
        format!("{}{READERS_MODULE}", agreed.validation),
    )?;
    fs::write(root.join("src/agreement/readers.rs"), READERS_TEST)?;
    fs::write(root.join("src/agreement/table_rows.rs"), table_rows)?;
    fs::write(root.join("tests/wire_names.rs"), WIRE_NAMES_TEST)?;

    Ok(root)
}

#[test]
fn the_schemas_compile_and_keep_the_contract_s_json() -> TestResult {
    let every_form_ir = contract_with_every_form_and_length()?;
    let with_guest_ir = contract_with_a_guest()?;
    let every_form = printed_modules(&every_form_ir)?;
    let agreed = printed_modules(&agreement::agreement_ir()?)?;
    let with_guest = printed_modules(&with_guest_ir)?;
    let table_rows = table_test(&agreement::table_rows()?.run)?;
    let root = crate_with(&every_form, &agreed, &with_guest, &table_rows)?;

    write_tables(&root, &every_form_ir, &with_guest_ir)?;
    write_pages(&root, "paged", &printed_page_modules(&paged_ir()?)?)?;
    write_pages(
        &root,
        "restricted",
        &printed_page_modules(&restricted_page_ir()?)?,
    )?;

    let formatting = check_format(
        &root,
        &[
            "src/schemas.rs",
            "src/operations.rs",
            "src/rules.rs",
            "src/handlers.rs",
            "src/hooks.rs",
            "src/access/handlers.rs",
            "src/access/contract.rs",
            "src/access/hooks.rs",
            "src/contract.rs",
            "src/access/validate.rs",
            "src/validate.rs",
            "src/agreement/rules.rs",
            "src/agreement/schemas.rs",
            "src/agreement/validate.rs",
            "src/paged/operations.rs",
            "src/paged/contract.rs",
            "src/restricted/operations.rs",
            "src/restricted/contract.rs",
        ],
    )?;

    assert_succeeds("rustfmt --check", &formatting);

    let lints = ["clippy", "--all-targets", "--", "-D", "warnings"];

    assert_succeeds("cargo clippy", &cargo(&root, &lints)?);
    assert_succeeds("cargo doc", &cargo_doc(&root)?);
    assert_succeeds("cargo test", &cargo(&root, &["test"])?);

    Ok(())
}

/// The rows of the agreement table as one test of the generated crate.
fn table_test(rows: &[TableRow]) -> TestResult<String> {
    let mut calls = String::new();

    for row in rows {
        writeln!(
            calls,
            "    compare({:?}, answer({:?}, schemas::{}::from_input), {}, &mut otherwise);",
            row.id, row.body, row.schema, row.is_accepted
        )?;
    }

    Ok(format!(
        "fn compare(row: &'static str, answer: Answer, accepted: bool, otherwise: &mut Vec<&'static str>) {{\n    \
         if (answer == Answer::Converted) != accepted {{\n        otherwise.push(row);\n    }}\n}}\n\n\
         #[test]\nfn the_rows_of_the_table_are_answered_as_expected() {{\n    let mut otherwise = Vec::new();\n\n\
         {calls}\n    assert_eq!(otherwise, Vec::<&str>::new());\n}}\n"
    ))
}

#[test]
fn the_table_rows_run_but_for_those_of_forms_no_app_needs_yet() -> TestResult {
    let rows = agreement::table_rows()?;

    assert_eq!(rows.run.len(), 145);
    assert_eq!(
        rows.left_out.into_iter().collect::<Vec<_>>(),
        [
            ("format date", 8),
            ("format decimal", 8),
            ("format email", 9),
            ("format int64", 7),
            ("format uri", 7),
            ("format uri-reference", 5),
            ("map", 5),
            ("narrowed enum", 3),
            ("output direction, which the types of the server write", 15),
            ("root list, which has no type in `schemas`", 6),
            ("unknown keys ignored", 7),
            ("unknown keys kept", 4),
        ]
    );

    Ok(())
}

#[test]
fn the_reference_contract_has_the_types_of_its_schemas() -> TestResult {
    let (schemas, refusals) = printed_schemas(&reference_ir("tasks")?)?;

    assert_eq!(refusals, []);

    let expected = r#"
#[derive(Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
pub struct UpdateTask {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
"#;

    assert!(schemas.contains(expected), "{schemas}");

    Ok(())
}

/// What `written` holds between `start` and the next line that is `}`.
fn item<'text>(written: &'text str, start: &str) -> TestResult<&'text str> {
    let after = written
        .split_once(start)
        .ok_or_else(|| format!("no '{start}' in {written}"))?
        .1;

    Ok(after
        .split_once("\n}\n")
        .ok_or_else(|| format!("'{start}' has no end"))?
        .0)
}

#[test]
fn an_input_holds_the_parts_its_handler_reads() -> TestResult {
    let ir = contract_with_every_form_and_length()?;
    let (operations, refusals) = printed_operations(&ir)?;

    assert_eq!(refusals, []);

    let expected = "
    pub path: UpdateTaskPath,
    pub headers: UpdateTaskHeaders,
    pub body: schemas::UpdateTask,";

    assert_eq!(item(&operations, "pub struct UpdateTaskInput {")?, expected);

    // The credentials stay at the boundary.
    let expected = "\n    pub idempotency_key: String,";

    assert_eq!(
        item(&operations, "pub struct UpdateTaskHeaders {")?,
        expected
    );

    let expected = "
    pub state: Option<Vec<schemas::TaskState>>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub sort: Option<Vec<String>>,";

    assert_eq!(item(&operations, "pub struct ListTasksQuery {")?, expected);
    assert!(
        operations.contains("pub struct HealthInput {}\n"),
        "{operations}"
    );

    Ok(())
}

#[test]
fn an_operation_takes_rules_when_its_handler_reads_an_input_the_app_owns() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let relayed = json!({ "kind": "operation", "api": "upstream", "id": "getDraft" });

        let draft = operation_mut(document, "getDraft")?;

        *draft = with_members(draft.clone(), &json!({ "relays": relayed }));

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let rules = rules_module(&ir, &rust_names(&ir, &mut refusals)?);

    assert!(rules.contains("fn update_task("), "{rules}");

    for left_out in ["health", "HEALTH", "get_draft", "GET_DRAFT"] {
        assert!(!rules.contains(left_out), "{left_out}: {rules}");
    }

    Ok(())
}

#[test]
fn a_result_has_a_variant_for_each_success_its_handler_answers() -> TestResult {
    let (operations, _) = printed_operations(&contract_with_every_form_and_length()?)?;

    for (start, expected) in [
        (
            "pub struct CreateTaskResponse201 {",
            "\n    pub body: schemas::Task,\n    pub location: String,\n    pub x_rank: Option<i64>,\n    \
             pub x_first: Option<bool>,",
        ),
        (
            "pub enum GetPreferencesResult {",
            "\n    Status200(GetPreferencesResponse200),",
        ),
        (
            "pub struct ListTasksResponse200 {",
            "\n    pub body: Vec<schemas::Task>,",
        ),
        (
            "pub enum PurgeTaskResult {",
            "\n    Status204(PurgeTaskResponse204),",
        ),
    ] {
        assert_eq!(item(&operations, start)?, expected, "{start}");
    }

    assert!(operations.contains("impl From<schemas::Task> for UpdateTaskResult {"));
    assert!(!operations.contains(" for CreateTaskResult {"));
    assert!(!operations.contains(" for PurgeTaskResult {"));

    Ok(())
}

#[test]
fn an_answer_no_module_writes_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;

        let creation = json_at_mut(operation_mut(document, "createTask")?, "/responses/0")?;

        creation["media"] = json!("text/csv");
        creation["headers"] = json!([{
            "name": "X-Ratio",
            "type": { "kind": "scalar", "type": "number", "refinements": {} },
            "required": true,
        }]);

        Ok(())
    })?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(&str, &str)> = refusals
        .iter()
        .map(|refusal| {
            (
                refusal.operation.as_ref().map_or("", |id| id.as_str()),
                refusal.code.as_str(),
            )
        })
        .collect();

    assert_eq!(
        found,
        [
            ("createTask", "response.media.unsupported"),
            ("createTask", "response.header.type.unsupported"),
        ]
    );

    Ok(())
}

#[test]
fn a_header_the_server_writes_is_refused_by_name() -> TestResult {
    let header = |name: &str| {
        json!({
            "name": name,
            "type": { "kind": "scalar", "type": "string", "refinements": {} },
            "required": true,
        })
    };
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        json_at_mut(operation_mut(document, "createTask")?, "/responses/0")?["headers"] = json!([
            header("content-TYPE"),
            header("Content-Length"),
            header("TRANSFER-ENCODING"),
            header("Connection"),
        ]);
        // Without a body, nothing else writes the media.
        json_at_mut(operation_mut(document, "purgeTask")?, "/responses/0")?["headers"] =
            json!([header("Content-Type")]);

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "createTask")
        .ok_or("no createTask")?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();
    let expected: Vec<(String, Option<String>)> = (0..4)
        .map(|index| {
            (
                "response.header.unsupported".to_owned(),
                Some(format!(
                    "/operations/{operation}/responses/0/headers/{index}"
                )),
            )
        })
        .collect();

    assert_eq!(found, expected);

    Ok(())
}

#[test]
fn an_error_no_module_can_describe_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        // Only an IR of a later revision holds a nature this generator does not know.
        *json_at_mut(document, "/errors/api.rate_limited/nature")? = json!("zzz");

        for error in json_at_mut(operation_mut(document, "createTask")?, "/errors")?
            .as_array_mut()
            .ok_or("the errors are no list")?
        {
            if error["code"] == "api.not_found" {
                error["code"] = json!("api.gone");
            } else if error.get("retryHeader").is_some() {
                error["retryHeader"]["unit"] = json!("fortnight");
            }
        }

        Ok(())
    })?;
    let (_, refusals) = printed_operations(&ir)?;
    let found: Vec<(&str, &str)> = refusals
        .iter()
        .map(|refusal| {
            (
                refusal.code.as_str(),
                refusal.member.as_deref().unwrap_or_default(),
            )
        })
        .collect();

    assert_eq!(
        found,
        [
            ("ir.value.unknown", "/errors/api.rate_limited/nature"),
            ("error.code.undeclared", "/operations/2/errors/4"),
            (
                "ir.value.unknown",
                "/operations/2/errors/9/retryHeader/unit"
            ),
        ]
    );

    Ok(())
}

#[test]
fn a_nullable_body_with_proofs_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;

        // A `null` body would be accepted before its proofs are looked for.
        *json_at_mut(operation_mut(document, "purgeTask")?, "/input/schema")? =
            with_members(reference("CreateTask"), &json!({ "nullable": true }));

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "purgeTask")
        .ok_or("no purgeTask")?;
    let (_, refusals) = printed_validation(&ir)?;
    let refused: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();

    assert_eq!(
        refused,
        [(
            "input.proofs.unsupported".to_owned(),
            Some(format!("/operations/{operation}/input/proofs"))
        )]
    );

    Ok(())
}

#[test]
fn a_signed_body_is_never_printed() -> TestResult {
    let ir = reference_ir_with("tasks", reject_stripped_fields)?;
    let (operations, _) = printed_operations(&ir)?;
    let debug = item(&operations, "impl ::std::fmt::Debug for PaymentsInput {")?;

    assert!(
        debug.contains(r#".field("body", &format_args!("[redacted]"))"#),
        "{debug}"
    );

    Ok(())
}

#[test]
fn an_input_member_removed_when_its_right_is_denied_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", answer_every_written_form)?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "updatePreferences")
        .ok_or("no updatePreferences")?;
    let (_, refusals) = printed_operations(&ir)?;
    let refused: Vec<(String, Option<String>)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code.as_str().to_owned(), refusal.member))
        .collect();

    assert_eq!(
        refused,
        [(
            "fieldRight.inputPolicy.strip.unsupported".to_owned(),
            Some(format!("/operations/{operation}/fieldRights/0/inputPolicy"))
        )]
    );

    Ok(())
}

#[test]
fn a_sort_key_a_right_restricts_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        reject_stripped_fields(document)?;
        answer_every_written_form(document)?;

        let sort_key = json_at_mut(operation_mut(document, "listTasks")?, "/paging/sortKeys/0")?;

        sort_key["right"] = json!("tasks.seeEffort");
        sort_key["subject"] = json!({ "source": { "in": "query", "name": "state" } });

        Ok(())
    })?;
    let operation = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == "listTasks")
        .ok_or("no listTasks")?;
    let (_, refusals) = printed_operations(&ir)?;
    let refused: Vec<(&str, Option<&str>)> = refusals
        .iter()
        .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
        .collect();
    let right = format!("/operations/{operation}/paging/sortKeys/0/right");

    assert_eq!(
        refused,
        [("paging.sortKey.right.unsupported", Some(right.as_str()))]
    );

    Ok(())
}

#[test]
fn a_deprecated_declaration_says_so_after_its_docs() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let documented = json!({ "deprecated": true, "docs": { "summary": "The old name." } });
        let bare = json!({ "deprecated": true });
        let members = [
            property("documented", &text(), &documented),
            property("bare", &text(), &bare),
        ];

        add_object(document, "Old", &["old"], &members)?;
        json_at_mut(document, "/schemas/Old")?["deprecated"] = json!(true);

        Ok(())
    })?;
    let (schemas, _) = printed_schemas(&ir)?;
    let expected = "
    /// The old name.
    ///
    /// Deprecated.
    pub documented: String,
    /// Deprecated.
    pub bare: String,";

    assert_eq!(item(&schemas, "pub struct Old {")?, expected);
    assert!(
        schemas.contains("\n/// Deprecated.\n#[derive(Clone, Debug, PartialEq, "),
        "{schemas}"
    );

    Ok(())
}

#[test]
fn two_members_with_one_rust_name_are_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let required = json!({});

        add_object(
            document,
            "Twice",
            &["twice"],
            &[
                property("dueAt", &text(), &required),
                property("due_at", &text(), &required),
            ],
        )
    })?;
    let (_, refusals) = printed_schemas(&ir)?;
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(codes, ["name.collision"]);

    Ok(())
}

#[test]
fn a_pattern_the_regex_crate_cannot_compile_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let looking_ahead = json!({
            "kind": "scalar",
            "type": "string",
            "refinements": { "pattern": { "normalized": "^(?=a)", "source": "^(?=a)" } },
        });
        let code = property("code", &looking_ahead, &json!({}));

        add_object(document, "Coded", &["coded"], &[code])
    })?;

    assert_eq!(
        refused_by_both_modules(&ir)?,
        [(
            "scalar.pattern.unsupported".to_owned(),
            "/schemas/Coded/properties/0/type/refinements/pattern".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn a_union_tagged_by_a_header_is_refused_once_for_both_modules() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        add_object(document, "Waiting", &["waiting"], &[])?;
        add_schema(
            document,
            "Event",
            &["event"],
            &json!({
                "kind": "union",
                "tag": { "in": "header", "name": "X-Event" },
                "variants": [{ "tag": "waiting", "schema": "Waiting" }],
            }),
        )
    })?;

    assert_eq!(
        refused_by_both_modules(&ir)?,
        [(
            "schema.union.header.unsupported".to_owned(),
            "/schemas/Event/tag".to_owned()
        )]
    );

    Ok(())
}

#[test]
fn the_forms_no_app_needs_yet_are_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let wide = json!({
            "kind": "scalar", "type": "integer", "format": "int64", "refinements": {}
        });
        let defaulted = json!({ "optional": true, "default": "draft" });

        add_object(
            document,
            "Waiting",
            &["waiting"],
            &[
                property("size", &wide, &json!({})),
                property("state", &text(), &defaulted),
            ],
        )?;
        add_schema(
            document,
            "Labels",
            &["labels"],
            &json!({ "kind": "map", "values": text() }),
        )?;
        add_schema(
            document,
            "Event",
            &["event"],
            &json!({
                "kind": "union",
                "tag": { "in": "header", "name": "X-Event" },
                "variants": [{ "tag": "waiting", "schema": "Waiting" }],
            }),
        )
    })?;
    let (_, refusals) = printed_schemas(&ir)?;
    let mut codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    codes.sort_unstable();

    assert_eq!(
        codes,
        [
            "format.wide.unsupported",
            "member.default.unsupported",
            "schema.map.unsupported",
            "schema.union.header.unsupported",
        ]
    );

    Ok(())
}

#[test]
fn a_right_and_a_rule_of_one_name_have_two_hooks() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let mut rule = document["rules"]["throttle"].clone();

        rule["id"] = json!("roles");
        document["rules"]["roles"] = rule;
        operation_mut(document, "assignTask")?["requires"]
            .as_array_mut()
            .ok_or("no requires")?
            .push(json!({ "kind": "rule", "rule": "roles", "bucket": "write" }));

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let hooks = rust_names(&ir, &mut refusals)?.hooks;

    assert_eq!(refusals.into_refusals(), []);
    assert_eq!(hooks.hooks_trait.as_deref(), Some("TasksHooks"));
    assert_eq!(hooks.rights["roles"].method, "decide_right_roles");
    assert_eq!(hooks.rights["roles"].denial, "RightRolesDenial");
    assert_eq!(hooks.rules["roles"].method, "decide_rule_roles");
    assert_eq!(hooks.rules["roles"].denial, "RuleRolesDenial");
    assert_eq!(hooks.identities["user"].request, "AuthenticateUser");
    // The identity names no code: the api's own denies.
    assert_eq!(
        hooks.identities["user"].denial_variants["api.unauthenticated"],
        "ApiUnauthenticated"
    );
    assert_eq!(hooks.scope_values["channel"].type_name, "ChannelScope");
    // No operation of this contract calls it.
    assert!(!hooks.identities.contains_key("service"));

    Ok(())
}

#[test]
fn a_right_s_hook_takes_the_words_of_its_code_name() -> TestResult {
    // A right whose name yields no word, one whose code name replaces it, and two names of one
    // spelling that a code name keeps apart.
    let rights = [
        ("*", Some(["everything"].as_slice())),
        ("weird.right", Some(["nice", "right"].as_slice())),
        ("tasks.change", None),
        ("tasks_change", Some(["change", "any", "task"].as_slice())),
    ];
    let ir = reference_ir_with("tasks", |document| {
        for (id, code_name) in rights {
            let added = code_name.map_or_else(
                || json!({}),
                |segments| json!({ "codeName": { "role": "member", "segments": segments } }),
            );

            add_declaration(document, "/rights", "tasks.update", id, &added)?;
            push(
                operation_mut(document, "getTask")?,
                "/requires",
                json!({ "kind": "right", "right": id }),
            )?;
        }

        Ok(())
    })?;
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let hooks = rust_names(&ir, &mut refusals)?.hooks;
    let names_of = |id: &str| {
        let right = &hooks.rights[id];

        (
            right.method.as_str(),
            right.request.as_str(),
            right.denial.as_str(),
        )
    };

    assert_eq!(refusals.into_refusals(), []);
    assert_eq!(
        names_of("*"),
        (
            "decide_right_everything",
            "DecideRightEverything",
            "RightEverythingDenial"
        )
    );
    assert_eq!(
        names_of("weird.right"),
        (
            "decide_right_nice_right",
            "DecideRightNiceRight",
            "RightNiceRightDenial"
        )
    );
    assert_eq!(names_of("tasks.change").0, "decide_right_tasks_change");
    assert_eq!(names_of("tasks_change").0, "decide_right_change_any_task");

    Ok(())
}

/// Removes the unauthenticated error of every operation, as when each takes a guest.
fn drop_unauthenticated_errors(document: &mut Value) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("no operations")?;

    for operation in operations {
        operation["errors"]
            .as_array_mut()
            .ok_or("no errors")?
            .retain(|error| error["code"] != "api.unauthenticated");
    }

    Ok(())
}

#[test]
fn an_identity_without_errors_denies_with_the_api_s_unauthenticated_error() -> TestResult {
    let by_default = reference_ir_with("tasks", drop_unauthenticated_errors)?;
    // The api answers another code: an operation of another identity is the only one that says which.
    let bound_by_the_api = reference_ir_with("tasks", |document| {
        drop_unauthenticated_errors(document)?;
        push(
            operation_mut(document, "payments")?,
            "/errors",
            json!({
                "code": "state.conflict",
                "origin": { "layer": "api", "pointer": "/errors" },
                "roles": [{ "role": "unauthenticated" }],
            }),
        )
    })?;

    for (ir, code, variant) in [
        (by_default, "api.unauthenticated", "ApiUnauthenticated"),
        (bound_by_the_api, "state.conflict", "StateConflict"),
    ] {
        let mut refusals = Refusals::new(TargetId::new("axum"));
        let hooks = rust_names(&ir, &mut refusals)?.hooks;
        let (module, module_refusals) = printed_hooks(&ir)?;
        let variants: Vec<(&str, &str)> = hooks.identities["user"]
            .denial_variants
            .iter()
            .map(|(code, variant)| (code.as_str(), variant.as_str()))
            .collect();

        assert_eq!(refusals.into_refusals(), [], "{code}");
        assert_eq!(module_refusals, [], "{code}");
        assert_eq!(variants, [(code, variant)]);
        assert!(module.contains(&format!("    {variant},\n")), "{module}");
    }

    let undeclared = refused_hooks(|document| {
        drop_unauthenticated_errors(document)?;
        json_at_mut(document, "/errors")?
            .as_object_mut()
            .ok_or("no errors")?
            .remove("api.unauthenticated");

        Ok(())
    })?;

    // Neither identity the api uses lists an error of its own.
    assert_eq!(
        undeclared,
        [
            refusal("error.code.undeclared", "/identities/stripe/errors"),
            refusal("error.code.undeclared", "/identities/user/errors"),
        ]
        .concat()
    );

    Ok(())
}

/// The code and the place of each refusal of the hooks of the reference contract, once `change` is made.
fn refused_hooks(
    change: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Vec<(String, String)>> {
    let (_, refusals) = printed_hooks(&reference_ir_with("tasks", change)?)?;

    Ok(refusals
        .into_iter()
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

#[test]
fn the_id_a_right_is_asked_of_is_looked_for_beside_the_restricted_member() -> TestResult {
    let subject_of = |pointer: &str, is_id_optional: bool| -> TestResult<String> {
        let ir = reference_ir_with("tasks", |document| {
            let list = json!({ "kind": "array", "items": reference("Task") });

            add_object(
                document,
                "TaskBoard",
                &["task", "board"],
                &[
                    property("main", &reference("Task"), &json!({ "nullable": true })),
                    property("a/b", &list, &json!({})),
                ],
            )?;
            push(
                document,
                "/schemas/TaskSearchResult/properties",
                property("board", &reference("TaskBoard"), &json!({})),
            )?;

            *json_at_mut(document, "/schemas/Task/properties/0/optional")? = json!(is_id_optional);
            *json_at_mut(
                operation_mut(document, "searchTasks")?,
                "/fieldRights/0/pointer",
            )? = json!(pointer);

            Ok(())
        })?;
        let (module, _) = printed_hooks(&ir)?;
        let (_, request) = module
            .split_once("pub struct DecideRightTasksSeeEffort<")
            .ok_or("no question")?;
        let (_, subject) = request.split_once("pub subject_id: ").ok_or("no subject")?;

        Ok(subject.lines().next().unwrap_or_default().to_owned())
    };

    for (pointer, is_id_optional, expected) in [
        ("/items/*/effort", false, "&'request str,"),
        ("/board/main/effort", false, "&'request str,"),
        ("/board/a~1b/*/effort", false, "&'request str,"),
        ("/items/*/effort", true, "Option<&'request str>,"),
        // No task holds the member at these places, so nothing promises an id there.
        ("/total", false, "Option<&'request str>,"),
        ("/items/effort", false, "Option<&'request str>,"),
    ] {
        assert_eq!(
            subject_of(pointer, is_id_optional)?,
            expected,
            "{pointer}, optional id: {is_id_optional}"
        );
    }

    Ok(())
}

fn refusal(code: &str, member: &str) -> Vec<(String, String)> {
    vec![(code.to_owned(), member.to_owned())]
}

#[test]
fn a_hook_no_module_writes_is_refused_by_name() -> TestResult {
    let two_principals = refused_hooks(|document| {
        push(
            operation_mut(document, "payments")?,
            "/requires",
            json!({ "kind": "right", "right": "preferences.digest" }),
        )
    })?;
    let variants = refused_hooks(|document| {
        *json_at_mut(document, "/identities/stripe/principal")? =
            json!({ "kind": "variants", "discriminator": "kind", "variants": {} });

        Ok(())
    })?;
    let two_delays = refused_hooks(|document| {
        let throttle = json_at_mut(operation_mut(document, "createTask")?, "/requires/0")?.clone();
        let limited = json!({
            "code": "api.rate_limited",
            "origin": { "layer": "api", "pointer": "/errors" },
        });
        let archive = operation_mut(document, "archiveTask")?;

        push(archive, "/requires", throttle)?;
        push(archive, "/errors", limited)
    })?;
    let other_scope = refused_hooks(|document| {
        let requirement = json_at_mut(operation_mut(document, "searchTasks")?, "/requires/0")?;

        *json_at_mut(requirement, "/subject/source")? =
            json!({ "in": "query", "name": "channelId" });

        Ok(())
    })?;

    assert_eq!(
        two_principals,
        refusal("right.principals.unsupported", "/rights/preferences.digest")
    );
    assert_eq!(
        variants,
        refusal(
            "principal.variants.unsupported",
            "/identities/stripe/principal"
        )
    );
    assert_eq!(
        two_delays,
        refusal("denial.retryHeader.unsupported", "/rules/throttle/errors")
    );
    assert_eq!(
        other_scope,
        refusal(
            "right.subject.source.unsupported",
            "/operations/14/requires/0/subject/source"
        )
    );

    Ok(())
}

/// The codes and places of the refusals of the `contract` module after `edit`.
fn refused_tables(
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Vec<(String, String)>> {
    let (_, refusals) = printed_contract(&reference_ir_with("tasks", edit)?)?;

    Ok(refusals
        .into_iter()
        .map(|refusal| {
            (
                refusal.code.as_str().to_owned(),
                refusal.member.unwrap_or_default(),
            )
        })
        .collect())
}

/// Replaces the member of `updateTask` at `pointer`, below the place of the operation.
fn update_task_with(pointer: &'static str, value: Value) -> impl FnOnce(&mut Value) -> TestResult {
    move |document| {
        *json_at_mut(operation_mut(document, "updateTask")?, pointer)? = value;

        Ok(())
    }
}

/// The place of `member` of `updateTask`, the last operation of the reference contract.
fn at_update_task(member: &str) -> String {
    format!("/operations/16{member}")
}

#[test]
fn a_table_no_step_can_read_is_refused_by_name() -> TestResult {
    let integer = json!({ "kind": "scalar", "type": "integer", "refinements": {} });

    assert_eq!(
        refused_tables(update_task_with("/params/header/2/type", integer))?,
        refusal(
            "idempotency.header.type.unsupported",
            &at_update_task("/idempotency/header")
        )
    );

    for (path, code) in [
        (
            "/v1/tasks/{taskId}:archive",
            "path.segment.mixed.unsupported",
        ),
        ("/v1/a b", "path.segment.encoded.unsupported"),
        ("/v1/a}b", "path.segment.literal.unsupported"),
    ] {
        assert_eq!(
            refused_tables(update_task_with("/path", json!(path)))?,
            refusal(code, &at_update_task("/path")),
            "path {path}"
        );
    }

    Ok(())
}

#[test]
fn the_tables_of_the_most_specific_path_come_first() -> TestResult {
    let (contract, refusals) = printed_contract(&reference_ir("tasks")?)?;
    let place = |table: &str| {
        contract
            .find(&format!("static {table}:"))
            .ok_or_else(|| format!("no table {table}"))
    };

    assert_eq!(refusals, []);
    assert!(place("GET_TASKS_BATCH_REQUEST")? < place("GET_TASK_REQUEST")?);
    assert!(!contract.contains("static HEALTH_IDENTITY"));
    assert!(!contract.contains("static GET_TASK_IDEMPOTENCY"));

    Ok(())
}

#[test]
fn the_version_of_a_write_is_read_from_its_header() -> TestResult {
    let version = json!({ "in": "header", "name": "If-Match" });
    let ir = reference_ir_with("tasks", update_task_with("/concurrency/version", version))?;
    let (contract, refusals) = printed_contract(&ir)?;

    assert_eq!(refusals, []);
    assert!(contract.contains("operation.with_version_header(\"if-match\")"));

    Ok(())
}

fn printed_handlers(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let names = rust_names(ir, &mut refusals)?;
    let text = handlers_module(ir, &names);

    Ok((text, refusals.into_refusals()))
}

#[test]
fn an_app_writes_its_handlers_in_one_trait_per_resource() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(operation_mut(document, "updateTask")?, "/docs")? =
            json!({ "summary": "Changes a task." });

        operation_mut(document, "updateTask")?["deprecated"] = json!({ "since": "2026-01-01", "sunset": "2027-01-01", "origin": { "layer": "api", "pointer": "" } });

        Ok(())
    })?;
    let (handlers, refusals) = printed_handlers(&ir)?;
    let traits: Vec<&str> = handlers
        .lines()
        .filter_map(|line| line.strip_prefix("pub trait ")?.split(':').next())
        .collect();

    assert_eq!(refusals, []);
    assert_eq!(
        traits,
        [
            "TasksEndpoints",
            "DraftsEndpoints",
            "ChannelsEndpoints",
            "PreferencesEndpoints",
            "AppEndpoints",
            "HooksEndpoints",
        ]
    );
    assert!(
        handlers.contains(
            "    /// Answers `updateTask`.
    ///
    /// Changes a task.
    ///
    /// Deprecated.
    fn update_task(
        &self,
        context: operations::UpdateTaskContext<Self::ChannelScope>,
        input: operations::UpdateTaskInput,
    ) -> impl Future<Output = Result<operations::UpdateTaskResult, operations::UpdateTaskErrors>> + Send;
"
        ),
        "{handlers}"
    );

    Ok(())
}

#[test]
fn two_resources_with_one_handler_trait_are_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        operation_mut(document, "health")?["resource"] = json!({ "type": "get2" });
        operation_mut(document, "getDraft")?["resource"] = json!({ "type": "get-2" });

        Ok(())
    })?;
    let (_, refusals) = printed_handlers(&ir)?;
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(codes, ["name.collision"]);

    Ok(())
}

#[test]
fn a_right_on_a_reply_the_boundary_cannot_hold_to_is_refused() -> TestResult {
    let output_right = |schema: &str, pointer: &str| {
        json!([{
            "schema": schema,
            "pointer": pointer,
            "right": "tasks.seeEffort",
            "subject": { "source": { "in": "holderField", "name": "taskId" } },
            "direction": "output",
            "derivedFrom": {
                "derivation": "access.fieldRights",
                "from": [{ "layer": "api", "pointer": "/access" }]
            }
        }])
    };

    for (api, operation_id, right, code) in [
        (
            "tasks",
            "updateTask",
            output_right("UpdateTask", "/effort"),
            "fieldRight.response.missing",
        ),
        (
            "tasksResponses",
            "updateNote",
            output_right("Note", "/revision"),
            "fieldRight.entityTag.unsupported",
        ),
    ] {
        let ir = reference_ir_with(api, |document| {
            *json_at_mut(operation_mut(document, operation_id)?, "/fieldRights")? = right;

            Ok(())
        })?;
        let (_, refusals) = printed_operations(&ir)?;
        let codes: Vec<&str> = refusals
            .iter()
            .filter(|refusal| {
                refusal
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.as_str() == operation_id)
            })
            .map(|refusal| refusal.code.as_str())
            .collect();

        assert_eq!(codes, [code], "{operation_id}");
    }

    Ok(())
}

#[test]
fn a_response_header_the_boundary_cannot_write_is_refused() -> TestResult {
    let without_version = reference_ir_with("tasksResponses", |document| {
        *json_at_mut(operation_mut(document, "updateNote")?, "/concurrency/field")? =
            json!("absent");

        Ok(())
    })?;
    let of_an_identity = reference_ir_with("tasksService", |document| {
        *json_at_mut(document, "/headers/trace/in")? = json!("response");

        for header_use in json_at_mut(document, "/identities/service/headers")?
            .as_array_mut()
            .ok_or("no list")?
        {
            header_use["for"] = json!("all");
        }

        Ok(())
    })?;

    for (ir, code, operation) in [
        (&without_version, "concurrency.etag.field", "updateNote"),
        (
            &of_an_identity,
            "identity.response.header.unsupported",
            "getTask",
        ),
    ] {
        let (_, refusals) = printed_operations(ir)?;

        assert!(
            refusals.iter().any(|refusal| {
                refusal.code == code
                    && refusal
                        .operation
                        .as_ref()
                        .is_some_and(|id| id.as_str() == operation)
            }),
            "{code}: {refusals:?}"
        );
    }

    Ok(())
}

/// The lines of `written` from the one that starts the static `name` to its end.
fn page_table<'text>(written: &'text str, name: &str) -> TestResult<&'text str> {
    let start = format!("static {name}: PageContract = ");

    item_until(written, &start, "\n};")
}

fn item_until<'text>(written: &'text str, start: &str, end: &str) -> TestResult<&'text str> {
    let (_, rest) = written
        .split_once(start)
        .ok_or_else(|| format!("no '{start}'"))?;

    Ok(rest
        .split_once(end)
        .ok_or_else(|| format!("no end of '{start}'"))?
        .0)
}

#[test]
fn a_page_is_a_struct_of_its_items_and_of_what_its_handler_knows() -> TestResult {
    let (operations, _) = printed_operations(&paged_ir()?)?;

    for (start, expected) in [
        (
            "pub struct ListCappedPage {",
            "\n    pub items: Vec<schemas::Note>,\n    pub total: u64,\n    pub more: bool,",
        ),
        (
            "pub struct ListChangesPage {",
            "\n    pub items: Vec<schemas::Note>,\n    pub complete: bool,\n    pub next_since: String,",
        ),
        (
            "pub struct ListNotesPage {",
            "\n    pub items: Vec<schemas::Note>,\n    pub next_cursor: Option<String>,\n    \
             pub previous_cursor: Option<String>,\n    pub more: bool,",
        ),
        (
            "pub struct ListNotesResponse200 {",
            "\n    pub body: ListNotesPage,",
        ),
    ] {
        assert_eq!(item(&operations, start)?, expected, "{start}");
    }

    assert!(operations.contains("impl From<ListNotesPage> for ListNotesResult {"));

    Ok(())
}

#[test]
fn the_reply_of_a_page_is_rendered_from_its_table() -> TestResult {
    let (operations, _) = printed_operations(&paged_ir()?)?;
    let reply = item_until(&operations, "impl ListNotesResult {", "\n}\n")?;

    assert!(
        reply.contains(
            "        raw_path: &str,\n        raw_query: &str,\n        \
             query: &::serde_json::Map<String, ::serde_json::Value>,\n    ) -> Result<Reply, Failure> {"
        ),
        "{reply}"
    );
    assert!(
        reply.contains(
            "let facts = PageFacts {\n                    next_cursor: response.body.next_cursor,\n                    \
             previous_cursor: response.body.previous_cursor,\n                    \
             more: Some(response.body.more),\n                    ..PageFacts::default()\n                };"
        ),
        "{reply}"
    );
    assert!(
        reply.contains(
            "let contract = &super::contract::LIST_NOTES_PAGE;\n\n                \
             contract.reply(Headers::new(), &request, &response.body.items, facts)"
        ),
        "{reply}"
    );

    Ok(())
}

#[test]
fn the_items_of_a_page_are_restricted_as_those_of_a_list() -> TestResult {
    let (operations, _) = printed_operations(&restricted_page_ir()?)?;
    let reply = item_until(&operations, "impl ListTasksResult {", "\n}\n")?;

    assert!(
        reply.contains("RestrictedBody::new(schema, &response.body.items)"),
        "{reply}"
    );
    assert!(
        reply.contains("contract.reply(Headers::new(), &request, body, facts)"),
        "{reply}"
    );

    Ok(())
}

#[test]
fn each_position_of_a_page_has_its_table() -> TestResult {
    let (contract, _) = printed_contract(&paged_ir()?)?;

    for (name, position) in [
        ("LIST_CAPPED_PAGE", "PagePosition::Page,\n        \"page\","),
        (
            "LIST_EVENTS_PAGE",
            "PagePosition::Offset,\n        \"since\",",
        ),
        (
            "LIST_NOTES_PAGE",
            "PagePosition::Cursor,\n        \"starting_after\",",
        ),
        (
            "LIST_CHANGES_PAGE",
            "PagePosition::Since,\n        \"since\",",
        ),
    ] {
        let table = page_table(&contract, name)?;

        assert!(table.contains(position), "{name}: {table}");
        assert!(
            table.contains(".with_limit_param(\"limit\")"),
            "{name}: {table}"
        );
        assert!(table.contains(".with_default_limit(10)"), "{name}: {table}");
    }

    let cursor = page_table(&contract, "LIST_NOTES_PAGE")?;

    assert!(
        cursor.contains(".with_before_param(\"ending_before\")"),
        "{cursor}"
    );
    assert!(cursor.contains("Literal::Text(\"list\")"), "{cursor}");

    Ok(())
}

#[test]
fn a_page_table_holds_the_headers_links_and_meta_of_its_style() -> TestResult {
    let (contract, _) = printed_contract(&paged_ir()?)?;
    let capped = page_table(&contract, "LIST_CAPPED_PAGE")?;
    let changes = page_table(&contract, "LIST_CHANGES_PAGE")?;

    assert!(capped.contains("PageHeader::new(\n"), "{capped}");
    assert!(
        capped.contains("\"X-Total\",\n") && capped.contains("SlotPath::new(\"total\", &[])"),
        "{capped}"
    );

    for role in ["SelfLink", "First", "Previous", "Next", "Last"] {
        assert!(capped.contains(&format!("UrlRole::{role}")), "{capped}");
    }

    assert!(changes.contains("AbsentMember::Null,"), "{changes}");
    assert!(
        changes.contains(".with_meta(") && changes.contains("MemberName::Fixed(\"shown\")"),
        "{changes}"
    );

    Ok(())
}

fn without_member(value: &Value, name: &str) -> TestResult<Value> {
    let mut members = value.as_object().ok_or("no object")?.clone();

    members.remove(name);

    Ok(Value::Object(members))
}

#[test]
fn a_page_the_rust_server_cannot_answer_is_refused_by_name() -> TestResult {
    let twice = reference_ir_with("tasksPaging", |document| {
        let listing = operation_mut(document, "listNotes")?;
        let accepted = with_members(
            json_at_mut(listing, "/responses/0")?.clone(),
            &json!({ "status": 202 }),
        );
        push(listing, "/responses", accepted)
    })?;
    let styleless = reference_ir_with("tasksPaging", |document| {
        let listing = operation_mut(document, "listNotes")?;

        *listing = without_member(listing, "paging")?;

        Ok(())
    })?;

    for (ir, code) in [
        (twice, "response.page.several.unsupported"),
        (styleless, "response.page.style.missing"),
    ] {
        let (_, refusals) = printed_operations(&ir)?;
        let codes: Vec<&str> = refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect();

        assert_eq!(codes, [code]);
    }

    Ok(())
}
