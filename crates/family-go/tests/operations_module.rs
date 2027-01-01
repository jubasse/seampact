//! The files `operations.go` and `errors.go` over the reference contract with the forms it lacks. The tests of
//! `go/familytest` call what they hold.

mod familytest;

use indexmap::IndexSet;
use seampact_code_model::{access_identity, principal_schema};
use seampact_family_go::{
    CheckFunctions, CloneFunctions, GoFramework, GoImports, GoNames, GoPackage, GoWriter,
    OperationNames, RUNTIME_PACKAGE, ReadFunctions, ServerPackage, contract_tables, errors_module,
    go_file, go_names, handlers_module, hooks_module, operations_module, rules_module,
    schemas_module, steps_module, write_new_checks,
};
use seampact_ir::{ContractIr, SchemaId};
use seampact_plan::server_forms::Refusals;
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, FrameworkRouteScope, Refusal, RouteCheckOrigin,
    TargetId,
};
use seampact_target_testing::{
    TestResult, add_object, add_schema, answer_every_written_form, json_at_mut, json_items_at_mut,
    operation_mut, property, reference, reference_ir_with, reject_stripped_fields, text,
    with_members,
};
use serde_json::{Value, json};

const PACKAGE: ServerPackage<'static> = ServerPackage {
    name: "calls",
    schemas_path: "github.com/jubasse/seampact/go/familytest/generated/calls/schemas",
};

/// A framework whose context is the request itself.
const MOUNT: &str = "/api";

const FRAMEWORK: GoFramework<'static> = GoFramework {
    context_type: "*http.Request",
    context_package: GoPackage::Standard("net/http"),
};

/// The files of a generated package.
struct Printed {
    operations: String,
    handlers: String,
    hooks: String,
    rules: String,
    errors: String,
    functions: String,
    reads: String,
    steps: String,
    doors: String,
    schemas: String,
    contracts: String,
}

fn printed(ir: &ContractIr) -> TestResult<(Printed, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("echo"));
    let names = go_names(ir, &mut refusals)?;
    let mut clones = CloneFunctions::new(ir, &names, PACKAGE.schemas_path);
    let mut checks = CheckFunctions::new(ir, &names, PACKAGE.schemas_path);
    let operations = operations_module(
        ir,
        &names,
        PACKAGE,
        MOUNT,
        &mut clones,
        &mut checks,
        &mut refusals,
    )?;
    let mut files = Printed {
        doors: String::new(),
        reads: String::new(),
        steps: String::new(),
        handlers: handlers_module(ir, &names, PACKAGE),
        hooks: hooks_module(ir, &names, PACKAGE, FRAMEWORK, &mut refusals),
        rules: rules_module(ir, &names, PACKAGE, &mut refusals),
        errors: errors_module(ir, &names, PACKAGE, &mut refusals),
        functions: String::new(),
        schemas: schemas_module(ir, &names, &mut refusals),
        contracts: contract_tables(
            ir,
            &names,
            PACKAGE,
            MOUNT,
            &FrameworkRouteCheck::DEFAULT,
            &mut refusals,
        )?,
        operations,
    };
    let (reads, steps, principals) = printed_reads(ir, &names, &mut clones, &mut refusals)?;
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    clones.write_functions(&mut imports, &mut writer);
    checks.write_functions(&mut imports, &mut writer);

    files.doors = doors(ir, &names, &files.operations, &steps, &principals);
    files.functions = go_file(PACKAGE.name, &[], &imports, writer);
    files.reads = reads;
    files.steps = steps;

    Ok((files, refusals.into_refusals()))
}

/// The files of the functions that read a request and of the steps that call them, and the names of those that check a principal.
fn printed_reads<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    clones: &mut CloneFunctions<'run>,
    refusals: &mut Refusals,
) -> TestResult<(String, String, Vec<String>)> {
    let mut reads = ReadFunctions::try_new(ir, names, PACKAGE.schemas_path, refusals)?;
    let principal_schemas: IndexSet<&SchemaId> = ir
        .operations
        .iter()
        .filter_map(access_identity)
        .filter_map(|access| principal_schema(ir, access.identity))
        .collect();
    let mut principals = Vec::new();

    for schema_id in principal_schemas {
        principals.push(reads.principal(schema_id)?);
    }

    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();
    let steps = steps_module(ir, names, PACKAGE, FRAMEWORK, &mut reads, clones, refusals)?;

    if refusals.is_empty() {
        reads.write_input_methods(&mut imports, refusals, &mut writer)?;
        reads.write_functions(&mut imports, refusals, &mut writer)?;
    }

    let reads = go_file(PACKAGE.name, &[], &imports, writer);

    Ok((reads, steps, principals))
}

/// The exported functions through which the tests of `go/familytest` reach the unexported methods.
fn doors(
    ir: &ContractIr,
    names: &GoNames,
    operations: &str,
    steps: &str,
    principals: &[String],
) -> String {
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    imports.module(RUNTIME_PACKAGE);
    imports.standard("net/http");
    write_new_checks(ir, names, &mut imports, &mut writer);

    writer.blank_line();
    writer.line("// NewProblems is one error of every problem New finds whatever the framework.");
    writer.block(
        "func NewProblems(generator string, handlers Handlers, hooks Hooks, store seampact.IdempotencyStore) error",
        |body| body.line("return errors.Join(newProblems(generator, handlers, hooks, store)...)"),
    );

    writer.blank_line();
    writer.line("// Operations are the contract's operations.");
    writer.block("func Operations() []*seampact.Operation", |body| {
        body.line("return api.Operations");
    });

    writer.blank_line();
    writer.line("// API is what the contract says of the api.");
    writer.block("func API() *seampact.API", |body| {
        body.line("return api");
    });

    writer.blank_line();
    writer.line("// CreateTaskIdentity is the identity createTask reads.");
    writer.block(
        "func CreateTaskIdentity() seampact.IdentityContract",
        |body| {
            body.line("return identityCreateTask");
        },
    );

    for function in principals {
        let name = format!("V{}", function.trim_start_matches('v'));

        writer.blank_line();
        writer.line(&format!("// {name} checks a principal."));
        writer.block(&format!("func {name}(at seampact.Cursor)"), |body| {
            body.line(&format!("{function}(at)"));
        });
    }

    let successors: Vec<&str> = ir
        .operations
        .iter()
        .filter(|operation| {
            operation
                .deprecated
                .as_ref()
                .is_some_and(|it| it.successor.is_some())
        })
        .map(|operation| operation.id.as_str())
        .collect();

    for (id, operation) in &names.operations {
        input_doors(operation, steps, &mut writer);
        serve_door(operation, steps, &mut writer);

        let result = &operation.result;
        let (first, others) = result.split_at_checked(1).unwrap_or((result, ""));
        let method = format!("{}{others}", first.to_lowercase());

        // A link to a successor needs the exchange of a request, which the door of `serve` has.
        if !successors.contains(&id.as_str()) {
            writer.blank_line();
            writer.line(&format!("// Reply{result} is the reply of a {result}."));
            writer.block(
                &format!("func Reply{result}(result {result}) (seampact.Reply, error)"),
                |body| body.line(&format!("return result.{method}()")),
            );
        }

        for part in [&operation.path, &operation.query, &operation.headers] {
            let Some(part) = part else { continue };
            let type_name = &part.type_name;

            if operations.contains(&format!("(value {type_name}) clone()")) {
                writer.blank_line();
                writer.line(&format!("// Clone{type_name} copies a {type_name}."));
                writer.block(
                    &format!("func Clone{type_name}(value {type_name}) {type_name}"),
                    |body| body.line("return value.clone()"),
                );
            }
        }
    }

    go_file(PACKAGE.name, &[], &imports, writer)
}

/// The functions that run the steps of one operation, each up to the one it is named after.
fn input_doors(operation: &OperationNames, steps: &str, writer: &mut GoWriter) {
    let input = &operation.input;

    writer.blank_line();
    writer.line(&format!("// Read{input} reads the {input} of a request."));
    writer.block(
        &format!("func Read{input}(x *seampact.Exchange, issues *seampact.Issues) {input}"),
        |body| {
            body.line(&format!("var input {input}"));
            body.blank_line();
            body.line("input.read(x, issues)");
            body.blank_line();
            body.line("return input");
        },
    );

    writer.blank_line();
    writer.line(&format!(
        "// Access{input} is the {input} of a request once the hooks let its caller through."
    ));
    writer.block(
        &format!(
            "func Access{input}(c *http.Request, x *seampact.Exchange, hooks Hooks) ({input}, error)"
        ),
        |body| {
            body.line(&format!("var input {input}"));
            body.blank_line();
            body.line("err := input.access(c, x, hooks)");
            body.blank_line();
            body.line("return input, err");
        },
    );

    writer.blank_line();
    writer.line(&format!(
        "// Check{input} is the {input} of a request its access steps let in, once its checks and its rules pass. A retry has the stored\n// reply of its first request instead."
    ));
    writer.block(
        &format!(
            "func Check{input}(c *http.Request, x *seampact.Exchange, hooks Hooks, store seampact.IdempotencyStore, rules InputRules) ({input}, *seampact.StoredResponse, error)"
        ),
        |body| {
            let stop_on_error = |body: &mut GoWriter| {
                body.block("if err != nil", |stopped| {
                    stopped.line("return input, nil, err");
                });
                body.blank_line();
            };

            body.line(&format!("input, err := Access{input}(c, x, hooks)"));
            stop_on_error(body);
            body.line("err = input.check(c, x, hooks)");
            stop_on_error(body);

            if steps.contains(&format!("(value *{input}) claim(")) {
                body.line("replay, isReplay, err := input.claim(x, store)");
                stop_on_error(body);
                body.block("if isReplay", |answered| {
                    answered.line("return input, &replay, nil");
                });
                body.blank_line();
            }

            if operation.input_rules.is_some() {
                body.line("err = input.applyRules(x, rules)");
                stop_on_error(body);
            }

            body.line("return input, nil, nil");
        },
    );
}

/// The function that serves one operation, with the same arguments whatever the operation.
fn serve_door(operation: &OperationNames, steps: &str, writer: &mut GoWriter) {
    let method = &operation.method;
    let mut arguments = vec!["c", "x", "handlers", "hooks"];

    if steps.contains(&format!("(value *{}) claim(", operation.input)) {
        arguments.push("store");
    }

    if operation.input_rules.is_some() {
        arguments.push("rules");
    }

    writer.blank_line();
    writer.line(&format!(
        "// Serve{method} is the reply of {method} to a request."
    ));
    writer.block(
        &format!(
            "func Serve{method}(c *http.Request, x *seampact.Exchange, handlers Handlers, hooks Hooks, store seampact.IdempotencyStore, rules InputRules) (seampact.StoredResponse, error)"
        ),
        |body| body.line(&format!("return serve{method}({})", arguments.join(", "))),
    );
}

fn param(name: &str, type_use: &Value, required: bool) -> Value {
    json!({ "name": name, "type": type_use, "required": required })
}

fn scalar(kind: &str) -> Value {
    json!({ "kind": "scalar", "type": kind, "refinements": {} })
}

/// Adds a rule's proof to the body of the operation `id`.
fn add_proof(document: &mut Value, id: &str) -> TestResult {
    let input = json_at_mut(operation_mut(document, id)?, "/input")?;
    let token = with_members(
        text(),
        &json!({ "refinements": { "minLength": 1, "maxLength": 512 }, "sensitive": true }),
    );
    let proof = json!({
        "name": "reauthToken",
        "schema": token,
        "derivedFrom": { "derivation": "rule.proof", "from": [] },
    });

    *input = with_members(input.clone(), &json!({ "proofs": [proof] }));

    Ok(())
}

/// Makes the body of an operation a union, sent with a proof beside its tag.
fn add_proof_beside_a_union(document: &mut Value) -> TestResult {
    let union = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": [
            { "tag": "archive", "schema": "ArchiveTask" },
            { "tag": "assign", "schema": "AssignTaskInput" },
        ],
    });

    add_schema(document, "Archival", &["archival"], &union)?;
    json_at_mut(operation_mut(document, "archiveTask")?, "/input")?["schema"] =
        reference("Archival");

    add_proof(document, "archiveTask")
}

/// Declares the error `code`: the one of a refused access, with `added`.
fn add_error(document: &mut Value, code: &str, added: &Value) -> TestResult {
    let forbidden = json_at_mut(document, "/errors/api.forbidden")?.clone();
    let declaration = with_members(with_members(forbidden, &json!({ "code": code })), added);

    json_at_mut(document, "/errors")?
        .as_object_mut()
        .ok_or("the errors are no object")?
        .insert(code.to_owned(), declaration);

    Ok(())
}

/// Makes the caller of the operation `id` optional, with `on_refused` for a credential its hook refuses.
fn open_to_guests(document: &mut Value, id: &str, on_refused: &str) -> TestResult {
    let access = json_at_mut(operation_mut(document, id)?, "/access")?;

    *access = with_members(
        access.clone(),
        &json!({ "kind": "optional", "reason": "Anyone may look.", "onRefused": on_refused }),
    );

    Ok(())
}

/// Makes the operation `id` refuse a credential with a code that the other operations of its identity do not declare.
fn refuse_a_credential_with_another_code(document: &mut Value, id: &str) -> TestResult {
    const CODE: &str = "session.expired";

    for error in json_items_at_mut(operation_mut(document, id)?, "/errors")? {
        if error["code"] == "api.unauthenticated" {
            error["code"] = json!(CODE);
        }
    }

    add_error(document, CODE, &json!({ "http": { "status": 401 } }))
}

/// Gives the webhook's principal a union one of whose variants holds its tag alone.
fn add_empty_variant_to_a_principal(document: &mut Value) -> TestResult {
    let union = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": [
            { "tag": "visitor", "schema": "Visitor" },
            { "tag": "key", "schema": "Key" },
        ],
    });

    add_object(document, "Visitor", &["visitor"], &[])?;
    add_schema(document, "CallerKind", &["caller", "kind"], &union)?;
    json_items_at_mut(document, "/schemas/WebhookCaller/properties")?.push(property(
        "kind",
        &reference("CallerKind"),
        &json!({}),
    ));

    Ok(())
}

/// Makes the operation `id` read the version it writes from in `If-Match`, with the codes of a version that is missing
/// or stale.
fn add_header_version(document: &mut Value, id: &str) -> TestResult {
    let codes = [
        ("api.precondition_required", 428, "preconditionRequired"),
        ("api.precondition_failed", 412, "preconditionFailed"),
    ];

    for (code, status, role) in codes {
        add_error(
            document,
            code,
            &json!({ "http": { "status": status }, "default": role }),
        )?;
        json_items_at_mut(operation_mut(document, id)?, "/errors")?.push(json!({
            "code": code,
            "origin": { "layer": "api", "pointer": "/errors" },
        }));
    }

    let operation = operation_mut(document, id)?;
    let derived_from = json!({ "derivation": "concurrency.version", "from": [] });

    *operation = with_members(
        operation.clone(),
        &json!({ "concurrency": {
            "version": { "in": "header", "name": "If-Match" },
            "field": "version",
            "derivedFrom": derived_from,
        } }),
    );
    json_items_at_mut(operation, "/params/header")?.push(with_members(
        param("If-Match", &text(), true),
        &json!({ "derivedFrom": derived_from }),
    ));

    Ok(())
}

/// Lowers a limit above the largest one of the list `id`, whose parameter then has no maximum.
fn clamp_the_limit(document: &mut Value, id: &str) -> TestResult {
    let list = operation_mut(document, id)?;

    *json_at_mut(list, "/paging/overLimit")? = json!("clamp");

    for param in json_items_at_mut(list, "/params/query")? {
        if param["name"] == "limit" {
            *json_at_mut(param, "/type/refinements")? = json!({ "minimum": "1" });
        }
    }

    Ok(())
}

/// Accepts null for the member `name` of `schema`.
fn accept_null(document: &mut Value, schema: &str, name: &str) -> TestResult {
    for property in json_items_at_mut(document, &format!("/schemas/{schema}/properties"))? {
        if property["name"] == name {
            json_at_mut(property, "/type")?["nullable"] = json!(true);
        }
    }

    Ok(())
}

/// Adds `importTasks`, a copy of `createTask` whose body is a list of what `createTask` takes.
fn import_tasks(document: &mut Value) -> TestResult {
    let mut import = operation_mut(document, "createTask")?.clone();
    let body = json_at_mut(&mut import, "/input/schema")?;

    *body = json!({ "kind": "array", "items": body.clone() });
    *json_at_mut(&mut import, "/id")? = json!("importTasks");
    *json_at_mut(&mut import, "/name/segments")? = json!(["import", "tasks"]);
    *json_at_mut(&mut import, "/path")? = json!("/v1/channels/{channelId}/tasks/import");
    json_items_at_mut(document, "/operations")?.push(import);

    Ok(())
}

/// Adds `discardDraft`, a copy of `deleteDraft` for anyone, who may send no idempotency key.
fn discard_a_draft_as_anyone(document: &mut Value) -> TestResult {
    let mut discard = operation_mut(document, "deleteDraft")?.clone();

    *json_at_mut(&mut discard, "/id")? = json!("discardDraft");
    *json_at_mut(&mut discard, "/name/segments")? = json!(["discard", "draft"]);
    *json_at_mut(&mut discard, "/path")? = json!("/v1/drafts/{draftId}");
    *json_at_mut(&mut discard, "/access")? = json!({
        "kind": "public",
        "reason": "The link to the draft is the secret.",
        "origin": { "layer": "api", "pointer": "/access" },
    });
    *json_at_mut(&mut discard, "/csrf")? = Value::Null;
    *json_at_mut(&mut discard, "/idempotency/required")? = json!(false);

    let headers = json_items_at_mut(&mut discard, "/params/header")?;

    headers.retain(|header| header["name"] == "Idempotency-Key");

    for header in headers {
        header["required"] = json!(false);
    }

    json_items_at_mut(&mut discard, "/errors")?.retain(|error| {
        error["code"] != "api.unauthenticated" && error["code"] != "api.csrf_invalid"
    });
    json_items_at_mut(document, "/operations")?.push(discard);

    Ok(())
}

/// Gives each access a cache whose headers depend on it: a directive for both kinds of caller, for one of them, and
/// `no-store` whatever the directives hold. A reply with a restricted member gets an `ETag`. The handler of one may answer a `Vary` of its own.
fn cache_for_each_caller(document: &mut Value) -> TestResult {
    const ANONYMOUS: &str = "public, max-age=60";
    const IDENTIFIED: &str = "private, max-age=60";

    let reference = json_at_mut(operation_mut(document, "getPreferences")?, "/cache")?.clone();
    let anonymous = json!({ "caller": "anonymous", "cacheControl": ANONYMOUS });
    let identified = json!({ "caller": "identified", "cacheControl": IDENTIFIED });

    for (id, changes) in [
        (
            "getPreferences",
            json!({ "perCallerKind": [anonymous, identified] }),
        ),
        (
            "getChannel",
            json!({ "perCallerKind": [anonymous], "etag": false }),
        ),
        (
            "listChannels",
            json!({ "perCallerKind": [identified], "etag": false }),
        ),
        ("getDraft", json!({ "vary": [], "etag": false })),
        (
            "health",
            json!({ "perCallerKind": [anonymous], "vary": [], "etag": false }),
        ),
        (
            "createTask",
            json!({ "noStore": true, "vary": [], "etag": false }),
        ),
        (
            "getTask",
            json!({ "perCallerKind": [], "vary": [], "etag": true }),
        ),
    ] {
        operation_mut(document, id)?["cache"] = with_members(reference.clone(), &changes);
    }

    json_items_at_mut(
        operation_mut(document, "getChannel")?,
        "/responses/0/headers",
    )?
    .push(json!({ "name": "Vary", "type": text(), "required": false }));

    Ok(())
}

/// Adds `reviseTask` and `readTask`, copies of `updateTask` and `getTask` whose version is in the headers `If-Match` and
/// `ETag`. Both are deprecated as `legacyNote` is, each for the operation it copies; the read is cached with an `ETag`.
fn add_versioned_copies(document: &mut Value) -> TestResult {
    let mut legacy_note = Value::Null;
    let mut concurrency = Value::Null;

    reference_ir_with("tasksResponses", |responses| {
        legacy_note = operation_mut(responses, "legacyNote")?.clone();
        concurrency = operation_mut(responses, "updateNote")?["concurrency"].clone();

        Ok(())
    })?;

    *json_at_mut(&mut concurrency, "/field")? = json!("version");

    for (id, copied, last_segment) in [
        ("reviseTask", "updateTask", "revise"),
        ("readTask", "getTask", "read"),
    ] {
        let mut copy = operation_mut(document, copied)?.clone();
        let mut deprecated = json_at_mut(&mut legacy_note, "/deprecated")?.clone();

        *json_at_mut(&mut deprecated, "/successor/api")? = json!("tasks");
        *json_at_mut(&mut deprecated, "/successor/id")? = json!(copied);
        *json_at_mut(&mut copy, "/id")? = json!(id);
        *json_at_mut(&mut copy, "/name/segments")? = json!([last_segment, "task"]);
        *json_at_mut(&mut copy, "/path")? = json!(format!(
            "/v1/channels/{{channelId}}/tasks/{{taskId}}/{last_segment}"
        ));
        copy = with_members(copy, &json!({ "deprecated": deprecated }));
        json_items_at_mut(&mut copy, "/responses/0/headers")?
            .extend(json_items_at_mut(&mut legacy_note, "/responses/0/headers")?.clone());
        json_items_at_mut(document, "/operations")?.push(copy);
    }

    add_header_version(document, "reviseTask")?;
    operation_mut(document, "reviseTask")?["concurrency"] = concurrency;

    let cache = operation_mut(document, "getPreferences")?["cache"].clone();

    operation_mut(document, "readTask")?["cache"] = with_members(
        cache,
        &json!({ "perCallerKind": [], "vary": [], "etag": true }),
    );

    Ok(())
}

/// Writes the items of the reference under `data`, and deprecates its cached operation, whose 304 then leaves out the
/// deprecation header.
fn envelope_the_items_and_deprecate_the_cached_operation(document: &mut Value) -> TestResult {
    let formats = json_at_mut(document, "/formats")?
        .as_object_mut()
        .ok_or("the formats are no object")?;

    for format in formats.values_mut() {
        *json_at_mut(format, "/success/item/body")? = json!({
            "kind": "object",
            "members": [{
                "name": { "kind": "text", "text": "data" },
                "value": { "kind": "slot", "slot": "payload", "path": [] },
            }],
        });
    }

    let preferences = operation_mut(document, "getPreferences")?;
    let origin = preferences["origin"].clone();

    preferences["deprecated"] =
        json!({ "since": "2026-12-31", "sunset": "2027-06-30", "origin": origin });
    let response = json_at_mut(preferences, "/responses/0")?;

    response["headers"] = json!([{
        "name": "Deprecation",
        "type": scalar("string"),
        "required": true,
        "semantic": "deprecation",
        "derivedFrom": { "derivation": "deprecation.headers", "from": [origin] },
    }]);

    Ok(())
}

/// Requires `from` of a request of the operation `id` to be the member `to` of its caller, with the refusal a compiled
/// contract declares for it.
fn bind(document: &mut Value, id: &str, from: &Value, to: &str) -> TestResult {
    let operation = operation_mut(document, id)?;
    let forbidden = json!({
        "code": "api.forbidden",
        "derivedFrom": { "derivation": "binding.mismatch", "from": [] },
        "roles": [{
            "role": "forbidden",
            "params": { "kind": "object", "members": [{
                "name": { "kind": "text", "text": "pointer" },
                "value": { "kind": "slot", "slot": "pointer", "path": [] },
            }] },
        }],
    });
    let errors = json_items_at_mut(operation, "/errors")?;

    errors.retain(|error| error["code"] != "api.forbidden");
    errors.push(forbidden);

    json_items_at_mut(operation, "/bindings")?.push(json!({
        "from": from,
        "to": { "in": "principal", "name": to },
        "origin": { "layer": "api", "pointer": "/bindings" },
    }));

    Ok(())
}

/// Binds a value of each presence to a caller who always has the member, may lack it, or may be absent.
fn bind_the_caller(document: &mut Value) -> TestResult {
    json_items_at_mut(document, "/schemas/UserPrincipal/properties")?.push(property(
        "deputyId",
        &with_members(text(), &json!({ "nullable": true })),
        &json!({}),
    ));
    accept_null(document, "TaskQuery", "text")?;

    bind(
        document,
        "assignTask",
        &json!({ "in": "body", "name": "userId" }),
        "userId",
    )?;
    bind(
        document,
        "getChannel",
        &json!({ "in": "path", "name": "channelId" }),
        "userId",
    )?;
    bind(
        document,
        "searchTasks",
        &json!({ "in": "body", "name": "text" }),
        "deputyId",
    )?;

    bind(
        document,
        "searchTasks",
        &json!({ "in": "query", "name": "note" }),
        "userId",
    )
}

/// Has the right of `/effort` of the reply of `assignTask` asked of a member that is never a text.
fn ask_the_right_of_a_member_by_what_is_no_text(document: &mut Value) -> TestResult {
    let assign = operation_mut(document, "assignTask")?;

    *json_at_mut(assign, "/fieldRights/0/subject/source/name")? = json!("version");

    Ok(())
}

/// Has `getTasksBatch` ask, for the state of each task, a right that guests may have, and adds `previewTasks`, its copy for
/// anyone.
fn show_the_state_of_tasks_to_guests(document: &mut Value) -> TestResult {
    let see_state = with_members(
        json_at_mut(document, "/rights/tasks.seeEffort")?.clone(),
        &json!({ "id": "tasks.seeState", "guest": "The state of a shared task is no secret." }),
    );

    json_at_mut(document, "/rights")?
        .as_object_mut()
        .ok_or("the rights are no object")?
        .insert("tasks.seeState".to_owned(), see_state);

    let batch = operation_mut(document, "getTasksBatch")?;
    let state_right = with_members(
        json_at_mut(batch, "/fieldRights/0")?.clone(),
        &json!({ "pointer": "/state", "right": "tasks.seeState" }),
    );

    json_items_at_mut(batch, "/fieldRights")?.push(state_right);

    let mut preview = batch.clone();

    *json_at_mut(&mut preview, "/id")? = json!("previewTasks");
    *json_at_mut(&mut preview, "/name/segments")? = json!(["preview", "tasks"]);
    *json_at_mut(&mut preview, "/path")? = json!("/v1/channels/{channelId}/tasks/preview");
    *json_at_mut(&mut preview, "/callerKinds")? = json!(["anonymous"]);
    *json_at_mut(&mut preview, "/params/header")? = json!([]);
    *json_at_mut(&mut preview, "/access")? = json!({
        "kind": "public",
        "reason": "Anyone may look.",
        "origin": { "layer": "api", "pointer": "/access" },
    });
    json_items_at_mut(&mut preview, "/errors")?
        .retain(|error| error["code"] != "api.unauthenticated");
    json_items_at_mut(document, "/operations")?.push(preview);

    Ok(())
}

/// The reference contract, with each presence of a parameter, a secret in each part of a call, an anonymous caller, and
/// a list and a table of values that Go does not check by itself.
/// Answers every written form, without the members of the reference contract Go has no step for yet.
fn answer_every_form_go_writes(document: &mut Value) -> TestResult {
    answer_every_written_form(document)?;

    for (id, member) in [("listTasks", "filteredBy"), ("searchTasks", "budgetMs")] {
        operation_mut(document, id)?
            .as_object_mut()
            .ok_or("the operation is no object")?
            .remove(member)
            .ok_or_else(|| format!("{id} has no {member}"))?;
    }

    Ok(())
}

fn contract_with_every_call() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |document| {
        let secret = with_members(text(), &json!({ "sensitive": true }));
        let date_time = with_members(text(), &json!({ "format": "date-time" }));
        let labels = json!({ "kind": "array", "items": text() });

        answer_every_form_go_writes(document)?;
        reject_stripped_fields(document)?;
        envelope_the_items_and_deprecate_the_cached_operation(document)?;
        add_object(
            document,
            "Key",
            &["key"],
            &[
                property("name", &text(), &json!({})),
                property("secret", &secret, &json!({})),
            ],
        )?;

        let search = operation_mut(document, "searchTasks")?;

        *json_at_mut(search, "/params/query")? = json!([
            param("count", &scalar("integer"), true),
            param("labels", &labels, false),
            param("since", &date_time, false),
            param(
                "note",
                &with_members(text(), &json!({ "nullable": true })),
                false
            ),
            param("token", &secret, true),
        ]);

        let draft = operation_mut(document, "getDraft")?;

        *json_at_mut(draft, "/responses/0/body")? = reference("Key");
        discard_a_draft_as_anyone(document)?;
        add_header_version(document, "deleteDraft")?;
        clamp_the_limit(document, "listTasks")?;
        accept_null(document, "CreateTask", "effort")?;
        import_tasks(document)?;
        add_versioned_copies(document)?;
        show_the_state_of_tasks_to_guests(document)?;
        add_proof(document, "updateTask")?;
        add_proof_beside_a_union(document)?;
        add_empty_variant_to_a_principal(document)?;

        open_to_guests(document, "getChannel", "anonymous")?;
        open_to_guests(document, "getPreferences", "anonymous")?;
        open_to_guests(document, "getTasksBatch", "anonymous")?;
        open_to_guests(document, "listChannels", "reject")?;
        open_to_guests(document, "deleteDraft", "reject")?;

        // A refused credential answers nothing there, so a compiled contract declares no code for it.
        for id in ["getChannel", "getPreferences", "getTasksBatch"] {
            json_items_at_mut(operation_mut(document, id)?, "/errors")?
                .retain(|error| error["code"] != "api.unauthenticated");
        }

        cache_for_each_caller(document)?;
        ask_the_right_of_a_member_by_what_is_no_text(document)?;
        refuse_a_credential_with_another_code(document, "listChannels")?;
        bind_the_caller(document)?;

        add_error(document, "key.sealed", &json!({ "params": "Key" }))
    })
}

#[test]
fn an_allowed_route_of_every_method_has_no_method_and_the_others_are_in_upper_case() -> TestResult {
    let ir = contract_with_every_call()?;
    let mut refusals = Refusals::new(TargetId::new("echo"));
    let names = go_names(&ir, &mut refusals)?;
    let allowance = |method: &str, path: &str| FrameworkRouteAllowance {
        method: Some(method.to_owned()),
        path: path.to_owned(),
        reason: "Outside the contract.".to_owned(),
    };
    let check = FrameworkRouteCheck::On {
        allowed: vec![allowance("ALL", "/docs/**"), allowance("get", "/health")],
        scope: FrameworkRouteScope::Strict,
        origin: RouteCheckOrigin::Written,
    };

    let contracts = contract_tables(&ir, &names, PACKAGE, MOUNT, &check, &mut refusals)?;

    assert!(contracts.contains("{Path: \"/docs/**\"},"), "{contracts}");
    assert!(
        contracts.contains("{Method: \"GET\", Path: \"/health\"},"),
        "{contracts}"
    );
    assert!(
        contracts.contains("seampact.FrameworkRoutesStrict"),
        "{contracts}"
    );

    Ok(())
}

#[test]
fn the_committed_package_has_every_call() -> TestResult {
    let (files, refusals) = printed(&contract_with_every_call()?)?;

    assert_eq!(refusals, []);

    familytest::assert_committed("calls/operations.go", &files.operations)?;
    familytest::assert_committed("calls/handlers.go", &files.handlers)?;
    familytest::assert_committed("calls/hooks.go", &files.hooks)?;
    familytest::assert_committed("calls/rules.go", &files.rules)?;
    familytest::assert_committed("calls/errors.go", &files.errors)?;
    familytest::assert_committed("calls/contracts.go", &files.contracts)?;
    familytest::assert_committed("calls/functions.go", &files.functions)?;
    familytest::assert_committed("calls/reads.go", &files.reads)?;
    familytest::assert_committed("calls/steps.go", &files.steps)?;
    familytest::assert_committed("calls/doors.go", &files.doors)?;
    familytest::assert_committed("calls/schemas/schemas.go", &files.schemas)
}

/// The refusals of the reference contract after `edit`, as sorted texts.
fn refused(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<Vec<String>> {
    let ir = reference_ir_with("tasks", |document| {
        answer_every_form_go_writes(document)?;
        reject_stripped_fields(document)?;
        edit(document)
    })?;
    let (_, refusals) = printed(&ir)?;
    let mut messages: Vec<String> = refusals
        .into_iter()
        .map(|refusal| format!("{}: {}", refusal.code, refusal.message))
        .collect();

    messages.sort_unstable();

    Ok(messages)
}

#[test]
fn two_types_with_one_go_name_are_refused_naming_both() -> TestResult {
    let messages = refused(|document| {
        *json_at_mut(operation_mut(document, "getDraft")?, "/name/segments")? =
            json!(["get", "task"]);

        add_error(document, "api_forbidden", &json!({}))?;

        let search = operation_mut(document, "searchTasks")?;

        *json_at_mut(search, "/params/query")? =
            json!([param("due", &text(), true), param("Due", &text(), true)]);

        json_items_at_mut(
            operation_mut(document, "createTask")?,
            "/responses/0/headers",
        )?
        .push(json!({ "name": "Body", "type": text(), "required": true }));

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "name.collision: The error type at /errors/api.forbidden and the error type at \
             /errors/api_forbidden both give the Go name 'APIForbiddenError'.",
            "name.collision: The input type at /operations/5/name of the operation 'getDraft' and \
             the input type at /operations/7/name of the operation 'getTask' both give the Go name \
             'GetTaskInput'.",
            "name.collision: The parameter at /operations/14/params/query/0 of the operation \
             'searchTasks' and the parameter at /operations/14/params/query/1 of the operation \
             'searchTasks' both give the Go name 'Due'.",
            "name.collision: The response body at /operations/2/responses/0/body of the operation \
             'createTask' and the response header at /operations/2/responses/0/headers/4 of the \
             operation 'createTask' both give the Go name 'Body'.",
            "name.collision: The response type at /operations/5/responses/0 of the operation \
             'getDraft' and the response type at /operations/7/responses/0 of the operation \
             'getTask' both give the Go name 'GetTaskResponse200'.",
        ]
    );

    Ok(())
}

/// Declares the `member` `id` as a copy of `copied`, and has the operation `operation_id` ask it as it asks `copied`.
fn ask_a_copy(
    document: &mut Value,
    member: &str,
    copied: &str,
    id: &str,
    (operation_id, asks, key): (&str, &str, &str),
) -> TestResult {
    let declaration = json_at_mut(document, &format!("/{member}/{copied}"))?.clone();
    let declarations = json_at_mut(document, &format!("/{member}"))?;

    *declarations = with_members(
        declarations.clone(),
        &json!({ id: with_members(declaration, &json!({ "id": id })) }),
    );

    let asked = json_items_at_mut(operation_mut(document, operation_id)?, asks)?;
    let ask = asked
        .iter()
        .find(|each| each[key] == copied)
        .ok_or("the operation does not ask it")?
        .clone();

    asked.push(with_members(ask, &json!({ key: id })));

    Ok(())
}

#[test]
fn a_hook_whose_name_or_field_is_taken_is_refused() -> TestResult {
    let messages = refused(|document| {
        let search_requires = ("searchTasks", "/requires", "right");
        let search_scopes = ("searchTasks", "/scopes", "scope");

        ask_a_copy(
            document,
            "rights",
            "tasks.read",
            "tasks_read",
            search_requires,
        )?;
        ask_a_copy(document, "scopes", "channel", "principal", search_scopes)
    })?;

    assert_eq!(
        messages,
        [
            "name.collision: The hook at /rights/tasks.read and the hook at /rights/tasks_read both \
             give the Go name 'DecideRightTasksReadRequest'.",
            "name.collision: The scope at /scopes/principal gives the Go name 'Principal', which \
             the requests of the hooks keep for a field of their own.",
        ]
    );

    Ok(())
}

#[test]
fn the_forms_no_app_needs_yet_are_refused_by_name() -> TestResult {
    let messages = refused(|document| {
        let health = operation_mut(document, "health")?;

        *json_at_mut(health, "/responses/0/shape")? = json!("page");

        let draft = operation_mut(document, "getDraft")?;

        *json_at_mut(draft, "/responses/0/media")? = json!("text/csv");

        let creation = operation_mut(document, "createTask")?;

        json_items_at_mut(creation, "/responses/0/headers")?.extend([
            json!({ "name": "Content-Type", "type": text(), "required": true }),
            json!({ "name": "X-Ratio", "type": scalar("number"), "required": true }),
        ]);
        json_items_at_mut(creation, "/errors")?.push(json!({
            "code": "task.unknown",
            "origin": { "layer": "api", "pointer": "/errors" },
        }));

        let preferences = operation_mut(document, "getPreferences")?;

        *json_at_mut(preferences, "/cache/perCallerKind/0/caller")? = json!("partner");

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "error.code.undeclared: The error code 'task.unknown' is not in the errors registry in \
             operation 'createTask' at /operations/2/errors/11.",
            "ir.value.unknown: The value 'partner' is not one the echo target knows.",
            "response.header.type.unsupported: The response header 'X-Ratio', which is no text, \
             integer or boolean, is not generated by the echo target yet: it waits for an app that \
             needs it.",
            "response.header.unsupported: The response header 'Content-Type', which the server \
             writes itself, in operation 'createTask' is not generated yet.",
            "response.media.unsupported: A 'text/csv' response body is not generated by the echo \
             target yet: it waits for an app that needs it.",
            "response.shape.unsupported: A 'page' response is not generated by the echo target \
             yet: it waits for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn a_version_the_answered_item_does_not_hold_is_refused() -> TestResult {
    let messages = refused(|document| {
        add_versioned_copies(document)?;

        let read = operation_mut(document, "readTask")?;

        *json_at_mut(read, "/responses/0/body")? = reference("Channel");
        *json_at_mut(read, "/fieldRights")? = json!([]);

        Ok(())
    })?;

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("has no property 'version' to write its ETag from"),
        "{messages:?}"
    );

    Ok(())
}

#[test]
fn an_input_member_removed_when_its_right_is_denied_is_refused() -> TestResult {
    let messages = refused(|document| {
        let preferences = operation_mut(document, "updatePreferences")?;

        *json_at_mut(preferences, "/fieldRights/0/inputPolicy")? = json!("strip");

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "fieldRight.inputPolicy.strip.unsupported: An input member removed when its right is \
             denied is not generated by the echo target yet: it waits for an app that needs it."
        ]
    );

    Ok(())
}

#[test]
fn a_right_on_a_member_of_a_reply_no_step_can_ask_is_refused() -> TestResult {
    let messages = refused(|document| {
        *json_at_mut(operation_mut(document, "getTask")?, "/fieldRights/0/schema")? =
            json!("Channel");
        add_versioned_copies(document)?;
        *json_at_mut(
            operation_mut(document, "reviseTask")?,
            "/fieldRights/0/pointer",
        )? = json!("/version");
        *json_at_mut(operation_mut(document, "readTask")?, "/fieldRights")? = json!([]);

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "fieldRight.entityTag.unsupported: An ETag written from 'version', a member that asks a \
             right is not generated by the echo target yet: it waits for an app that needs it.",
            "fieldRight.response.missing: No response of the operation has a body of the schema \
             'Channel', whose member asks a right.",
        ]
    );

    let messages = refused(|document| {
        operation_mut(document, "archiveTask")?["fieldRights"][0]["always"] = json!("absent");
        *json_at_mut(document, "/rights/tasks.seeEffort/subject/idSchema")? = scalar("integer");

        for operation in json_items_at_mut(document, "/operations")? {
            if operation["id"] != "assignTask" {
                json_items_at_mut(operation, "/fieldRights")?
                    .retain(|field_right| !field_right["always"].is_null());
            }
        }

        Ok(())
    })?;

    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("fieldRight.always.unsupported: ")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("fieldRight.subject.type.unsupported: ")),
        "{messages:?}"
    );

    Ok(())
}

/// Has `getTask` answer the union `Entry` of `Task` and of a note, whose members are `note_members`, and ask its right of
/// the member at `pointer` of `body`: `Entry` itself, or `Board`, which holds a list of entries.
fn answer_an_entry(
    document: &mut Value,
    note_members: &[Value],
    body: &str,
    pointer: &str,
) -> TestResult {
    let entry = json!({
        "kind": "union",
        "tag": { "in": "body", "property": "kind" },
        "variants": [
            { "tag": "task", "schema": "Task" },
            { "tag": "note", "schema": "Note" },
        ],
    });
    let entries = json!({ "kind": "array", "items": reference("Entry") });

    add_object(document, "Note", &["note"], note_members)?;
    add_schema(document, "Entry", &["entry"], &entry)?;
    add_object(
        document,
        "Board",
        &["board"],
        &[property("entries", &entries, &json!({}))],
    )?;

    let read = operation_mut(document, "getTask")?;

    *json_at_mut(read, "/responses/0/body")? = reference(body);
    *json_at_mut(read, "/fieldRights/0/schema")? = json!(body);
    *json_at_mut(read, "/fieldRights/0/pointer")? = json!(pointer);

    Ok(())
}

/// The bodies that hold an `Entry`, each with the pointer to the effort of its entries.
const ENTRY_PLACES: [(&str, &str); 2] = [("Entry", "/effort"), ("Board", "/entries/*/effort")];

#[test]
fn a_member_of_a_reply_that_another_variant_leaves_open_is_refused_by_name() -> TestResult {
    let note = [
        property("taskId", &text(), &json!({})),
        property("effort", &scalar("integer"), &json!({})),
    ];

    for (body, pointer) in ENTRY_PLACES {
        let messages = refused(|document| answer_an_entry(document, &note, body, pointer))?;

        assert_eq!(
            messages,
            [format!(
                "fieldRight.union.unsupported: The route 'getTask' asks a right for the member \
                 '{pointer}', which the variant 'Note' of a union sends without that restriction: \
                 restrict it with the same right in both variants, or rename one of the two members."
            )]
        );
    }

    Ok(())
}

#[test]
fn a_member_of_a_reply_that_the_other_variant_lacks_is_accepted() -> TestResult {
    let note = [property("taskId", &text(), &json!({}))];

    for (body, pointer) in ENTRY_PLACES {
        let messages = refused(|document| answer_an_entry(document, &note, body, pointer))?;

        assert_eq!(messages, [""; 0], "{body}");
    }

    Ok(())
}

#[test]
fn the_subject_of_a_right_is_a_pointer_when_an_object_of_a_reply_may_lack_it() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        answer_every_form_go_writes(document)?;
        reject_stripped_fields(document)?;
        json_items_at_mut(document, "/schemas/Task/properties")?.push(property(
            "ownerId",
            &text(),
            &json!({ "optional": true }),
        ));
        *json_at_mut(
            operation_mut(document, "getTask")?,
            "/fieldRights/0/subject/source/name",
        )? = json!("ownerId");

        Ok(())
    })?;
    let (files, refusals) = printed(&ir)?;

    assert_eq!(refusals, []);
    assert!(
        files.hooks.contains("\tSubjectID *string\n"),
        "{}",
        files.hooks
    );
    assert!(
        files.steps.contains("SubjectID: new(subjectID),"),
        "{}",
        files.steps
    );

    Ok(())
}

/// The ids `getTask` may ask its right of when it answers a task or a note, each with the type the hook is given: one the
/// task always has, one it may lack, and one only the note has.
const ENTRY_SUBJECTS: [(&str, &str); 3] = [
    ("taskId", "string"),
    ("ownerId", "*string"),
    ("noteId", "*string"),
];

#[test]
fn the_subject_of_a_right_is_a_pointer_only_when_a_holder_of_its_member_may_lack_it() -> TestResult
{
    let note = [property("noteId", &text(), &json!({}))];

    for (body, pointer) in ENTRY_PLACES {
        for (subject, type_text) in ENTRY_SUBJECTS {
            let ir = reference_ir_with("tasks", |document| {
                answer_every_form_go_writes(document)?;
                reject_stripped_fields(document)?;
                answer_an_entry(document, &note, body, pointer)?;
                json_items_at_mut(document, "/schemas/Task/properties")?.push(property(
                    "ownerId",
                    &text(),
                    &json!({ "optional": true }),
                ));
                *json_at_mut(
                    operation_mut(document, "getTask")?,
                    "/fieldRights/0/subject/source/name",
                )? = json!(subject);

                Ok(())
            })?;
            let (files, refusals) = printed(&ir)?;

            let request = files
                .hooks
                .split("type DecideRightTasksSeeEffortRequest struct {")
                .nth(1)
                .and_then(|after| after.split("\n}").next())
                .ok_or("no request of the right")?;

            assert_eq!(refusals, []);
            assert!(
                request.contains(&format!("\tSubjectID {type_text}\n")),
                "{subject} of {body}: {request}"
            );
        }
    }

    Ok(())
}

/// Has the hook that decides the only right of `updateTask` told about a value of `source`.
fn read_the_subject_from(document: &mut Value, source: &Value) -> TestResult {
    let update = operation_mut(document, "updateTask")?;

    *json_at_mut(update, "/requires/0/subject/source")? = source.clone();

    Ok(())
}

#[test]
fn a_value_no_check_reads_before_the_hooks_is_refused() -> TestResult {
    let messages = refused(|document| {
        *json_at_mut(document, "/buckets/write/key")? = json!([{ "in": "body", "name": "title" }]);

        read_the_subject_from(document, &json!({ "in": "body", "name": "title" }))
    })?;

    assert_eq!(
        messages,
        [
            "bucket.key.unsupported: A value read from 'title' of 'body' for a hook is not \
             generated by the echo target yet: it waits for an app that needs it.",
            "right.subject.source.unsupported: A value read from 'title' of 'body' for a hook is \
             not generated by the echo target yet: it waits for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn a_binding_go_cannot_compare_or_answer_is_refused() -> TestResult {
    let title = json!({ "in": "body", "name": "title" });
    let messages = refused(|document| {
        let states = json!({ "in": "body", "name": "states" });
        let version = json!({ "in": "body", "name": "expectedVersion" });
        let header = json!({ "in": "header", "name": "X-User" });

        bind(document, "searchTasks", &states, "userId")?;
        bind(document, "updateTask", &version, "userId")?;
        bind(document, "purgeTask", &header, "userId")?;
        bind(document, "createTask", &title, "userId")?;

        let errors = json_items_at_mut(operation_mut(document, "createTask")?, "/errors")?;
        let forbidden = errors.last_mut().ok_or("the operation has no error")?;

        *json_at_mut(forbidden, "/roles/0/params/members/0/value")? =
            json!({ "kind": "literal", "value": "/title" });

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "binding.from.unsupported: A principal binding that compares 'X-User' of 'header' is \
             not generated by the echo target yet: it waits for an app that needs it.",
            "binding.from.unsupported: A principal binding that compares 'states' of 'body' is not \
             generated by the echo target yet: it waits for an app that needs it.",
            "binding.params.unsupported: A principal binding whose refusal 'api.forbidden' has \
             parameters is not generated by the echo target yet: it waits for an app that needs it.",
            "binding.type.unsupported: A principal binding between two values of different types is \
             not generated by the echo target yet: it waits for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn a_member_of_a_caller_who_may_be_absent_is_refused() -> TestResult {
    let messages = refused(|document| {
        open_to_guests(document, "createTask", "reject")?;
        open_to_guests(document, "updateTask", "anonymous")?;

        read_the_subject_from(document, &json!({ "in": "principal", "name": "userId" }))
    })?;

    assert_eq!(
        messages,
        [
            "bucket.key.unsupported: A value read from 'userId' of 'principal' for a hook is not \
             generated by the echo target yet: it waits for an app that needs it.",
            "right.subject.source.unsupported: A value read from 'userId' of 'principal' for a \
             hook is not generated by the echo target yet: it waits for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn an_identity_whose_every_denial_makes_a_guest_has_the_code_of_a_refused_credential() -> TestResult
{
    let ir = reference_ir_with("tasks", |document| {
        answer_every_form_go_writes(document)?;
        reject_stripped_fields(document)?;

        let visitor = with_members(
            json_at_mut(document, "/identities/user")?.clone(),
            &json!({ "id": "visitor" }),
        );

        json_at_mut(document, "/identities")?["visitor"] = visitor;
        json_at_mut(operation_mut(document, "getChannel")?, "/access")?["identity"] =
            json!("visitor");
        open_to_guests(document, "getChannel", "anonymous")?;
        json_items_at_mut(operation_mut(document, "getChannel")?, "/errors")?
            .retain(|error| error["code"] != "api.unauthenticated");

        Ok(())
    })?;
    let (files, refusals) = printed(&ir)?;

    assert_eq!(refusals, []);

    let (_, steps) = files
        .steps
        .split_once("hooks.AuthenticateVisitor(")
        .ok_or("no step asks who calls under the identity")?;
    let answer = steps
        .lines()
        .find(|line| line.contains("seampact.Answered("))
        .ok_or("the answer of the hook is not checked")?;

    assert_eq!(
        answer.trim(),
        "principal, err = seampact.Answered(principal, err, \"api.unauthenticated\")"
    );

    let (docs, _) = files
        .hooks
        .split_once("\tAuthenticateVisitor(")
        .ok_or("no hook tells who calls under the identity")?;
    let (_, docs) = docs.rsplit_once("\n\n").unwrap_or(("", docs));

    assert!(docs.contains("APIUnauthenticatedError"), "{docs}");

    Ok(())
}

#[test]
fn a_guest_beside_signed_callers_is_refused() -> TestResult {
    let messages = refused(|document| open_to_guests(document, "payments", "anonymous"))?;

    assert_eq!(
        messages,
        [
            "access.optional.signed.unsupported: A guest beside callers who sign their requests \
             is not generated by the echo target yet: it waits for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn the_parameters_of_a_requirement_no_literal_writes_are_refused() -> TestResult {
    let messages = refused(|document| {
        let date_time = with_members(text(), &json!({ "format": "date-time" }));

        json_items_at_mut(document, "/schemas/RecentAuthParams/properties")?.push(property(
            "since",
            &date_time,
            &json!({}),
        ));
        json_items_at_mut(document, "/schemas/RolesParams/properties")?.push(property(
            "note",
            &with_members(text(), &json!({ "nullable": true })),
            &json!({ "optional": true, "nullable": true }),
        ));

        *json_at_mut(operation_mut(document, "purgeTask")?, "/requires/0/params")? =
            json!({ "intent": "purge_task", "since": "2026-01-01T00:00:00Z" });
        *json_at_mut(operation_mut(document, "assignTask")?, "/requires/0/params")? =
            json!({ "allowed": ["owner"], "note": "An owner." });

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "requirement.params.unsupported: A value of this form in the parameters of a right or \
             a rule is not generated by the echo target yet: it waits for an app that needs it.",
            "requirement.params.unsupported: An optional value that may be null in the parameters \
             of a right or a rule is not generated by the echo target yet: it waits for an app \
             that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn a_hook_asked_with_values_of_two_types_is_refused() -> TestResult {
    let messages = refused(|document| {
        let channel = operation_mut(document, "getChannel")?;

        *json_at_mut(channel, "/params/path/0/type")? = scalar("integer");

        Ok(())
    })?;

    assert_eq!(
        messages,
        [
            "hook.value.type.unsupported: The value of 'ID' for ResolveChannel, whose schema in \
             the operation has another type, is not generated by the echo target yet: it waits \
             for an app that needs it.",
        ]
    );

    Ok(())
}

#[test]
fn a_relay_has_no_rules() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        answer_every_form_go_writes(document)?;

        let creation = operation_mut(document, "createTask")?;

        *creation = with_members(
            creation.clone(),
            &json!({ "relays": { "api": "tasks", "id": "createTask", "kind": "httpOperation" } }),
        );

        Ok(())
    })?;
    let (files, _) = printed(&ir)?;

    assert!(
        files.rules.contains("type AssignTaskInputRules struct"),
        "{}",
        files.rules
    );
    assert!(!files.rules.contains("CreateTask"), "{}", files.rules);

    Ok(())
}

#[test]
fn a_right_no_guest_is_asked_for_always_has_a_caller() -> TestResult {
    let (files, refusals) = printed(&contract_with_every_call()?)?;

    assert_eq!(refusals, []);

    let question = files
        .hooks
        .split("type DecideRightTasksSeeEffortRequest struct {")
        .nth(1)
        .and_then(|rest| rest.split("\n}").next())
        .ok_or("the hooks have no question for the right `tasks.seeEffort`")?;

    assert!(
        question.contains("\tPrincipal schemas.UserPrincipal\n"),
        "{question}"
    );

    Ok(())
}

#[test]
fn the_members_no_step_writes_are_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        answer_every_written_form(document)?;
        reject_stripped_fields(document)?;
        add_the_members_no_step_writes(document, "getDraft")
    })?;
    let (_, refusals) = printed(&ir)?;

    assert_eq!(
        refused_places(&refusals),
        [
            "/api/wire/urls urls.absolute.unsupported",
            "/extensionKeys extensionKeys.unsupported",
            "getDraft deadlineHeader deadline.unsupported",
            "getDraft degradable degradable.unsupported",
            "getDraft features features.unsupported",
            "getDraft filteredBy filteredBy.unsupported",
            "getDraft principalRequires principalRequires.unsupported",
            "getDraft relays relays.unsupported",
            "getDraft upstream upstream.unsupported",
            "listTasks filteredBy filteredBy.unsupported",
            "searchTasks budgetMs deadline.unsupported",
        ]
    );

    Ok(())
}

/// Adds to the operation `id` and to the api each member of the contract the family writes nothing of.
fn add_the_members_no_step_writes(document: &mut Value, id: &str) -> TestResult {
    let operation = operation_mut(document, id)?;
    let origin = json!({ "layer": "api", "pointer": "/x" });

    *operation = with_members(
        operation.clone(),
        &json!({
            "principalRequires": [{ "field": "verified", "origin": origin }],
            "upstream": ["billing"],
            "features": ["exports"],
            "degradable": { "paths": ["/title"], "origin": origin },
            "filteredBy": "tasks.seeEffort",
            "relays": { "api": "tasks", "id": "createTask", "kind": "httpOperation" },
            "deadlineHeader": "X-Deadline",
        }),
    );
    document["extensionKeys"] = json!({
        "rank": {
            "id": "rank",
            "prefix": "acme",
            "key": "rank",
            "schema": scalar("integer"),
            "places": [],
            "origin": origin,
        },
    });
    document["api"]["wire"]["urls"] = json!("absolute");

    Ok(())
}

/// Where each refusal is and its code, sorted: the operation and its member, or the member of the api.
fn refused_places(refusals: &[Refusal]) -> Vec<String> {
    let mut places: Vec<String> = refusals
        .iter()
        .map(|refusal| {
            let member = refusal.member.as_deref().unwrap_or_default();
            let code = refusal.code.as_str();

            match &refusal.operation {
                Some(operation) => {
                    let name = member.rsplit('/').next().unwrap_or_default();

                    format!("{} {name} {code}", operation.as_str())
                }
                None => format!("{member} {code}"),
            }
        })
        .collect();

    places.sort_unstable();

    places
}
