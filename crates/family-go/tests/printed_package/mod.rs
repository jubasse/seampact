//! The files of one server of the reference contract, as the tests of `go/familytest` compile them: every module of
//! the family, and the doors through which those tests reach the unexported methods.

use indexmap::IndexSet;
use seampact_code_model::{access_identity, principal_schema};
use seampact_family_go::{
    CheckFunctions, CloneFunctions, GoFramework, GoImports, GoNames, GoPackage, GoWriter,
    OperationNames, RUNTIME_PACKAGE, ReadFunctions, ServerPackage, contract_tables, errors_module,
    go_file, go_names, handlers_module, hooks_module, operations_module, rules_module,
    schemas_module, steps_module, write_new_checks,
};
use seampact_ir::{ContractIr, SchemaId};
use seampact_naming::IdentifierOptions;
use seampact_plan::server_forms::Refusals;
use seampact_target::{FrameworkRouteCheck, Refusal, TargetId};
use seampact_target_testing::TestResult;

use crate::familytest;

pub const MOUNT: &str = "/api";

/// A framework whose context is the request itself.
pub const FRAMEWORK: GoFramework<'static> = GoFramework {
    context_type: "*http.Request",
    context_package: GoPackage::Standard("net/http"),
    set_context: "*c = *c.WithContext(ctx)",
};

/// The files of a generated package.
pub struct Printed {
    pub operations: String,
    pub handlers: String,
    pub hooks: String,
    pub rules: String,
    pub errors: String,
    pub functions: String,
    pub reads: String,
    pub steps: String,
    pub doors: String,
    pub schemas: String,
    pub contracts: String,
}

impl Printed {
    /// Holds the files committed below `directory` of `go/familytest/generated` to these.
    pub fn assert_committed(&self, directory: &str) -> TestResult {
        for (name, file) in [
            ("operations.go", &self.operations),
            ("handlers.go", &self.handlers),
            ("hooks.go", &self.hooks),
            ("rules.go", &self.rules),
            ("errors.go", &self.errors),
            ("contracts.go", &self.contracts),
            ("functions.go", &self.functions),
            ("reads.go", &self.reads),
            ("steps.go", &self.steps),
            ("doors.go", &self.doors),
            ("schemas/schemas.go", &self.schemas),
        ] {
            familytest::assert_committed(&format!("{directory}/{name}"), file)?;
        }

        Ok(())
    }
}

/// The files of the server of `ir` written to `package`, and what the family refuses of it.
pub fn printed(ir: &ContractIr, package: ServerPackage<'_>) -> TestResult<(Printed, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("echo"));
    let names = go_names(ir, &IdentifierOptions::default(), &mut refusals)?;
    let mut clones = CloneFunctions::new(ir, &names, package.schemas_path);
    let mut checks = CheckFunctions::new(ir, &names, package.schemas_path);
    let operations = operations_module(
        ir,
        &names,
        package,
        MOUNT,
        &mut clones,
        &mut checks,
        &mut refusals,
    )?;
    let mut files = Printed {
        doors: String::new(),
        reads: String::new(),
        steps: String::new(),
        handlers: handlers_module(ir, &names, package),
        hooks: hooks_module(ir, &names, package, FRAMEWORK, &mut refusals),
        rules: rules_module(ir, &names, package, &mut refusals),
        errors: errors_module(ir, &names, package, &mut refusals),
        functions: String::new(),
        schemas: schemas_module(ir, &names, &mut refusals),
        contracts: contract_tables(
            ir,
            &names,
            package,
            MOUNT,
            &FrameworkRouteCheck::DEFAULT,
            &mut refusals,
        )?,
        operations,
    };
    let (reads, steps, principals) =
        printed_reads(ir, &names, package, &mut clones, &mut refusals)?;
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    clones.write_functions(&mut imports, &mut writer);
    checks.write_functions(&mut imports, &mut writer);

    files.doors = doors(ir, &names, package, &files.operations, &steps, &principals);
    files.functions = go_file(package.name, &[], &imports, writer);
    files.reads = reads;
    files.steps = steps;

    Ok((files, refusals.into_refusals()))
}

/// The files of the functions that read a request and of the steps that call them, and the names of those that check a principal.
fn printed_reads<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    package: ServerPackage<'run>,
    clones: &mut CloneFunctions<'run>,
    refusals: &mut Refusals,
) -> TestResult<(String, String, Vec<String>)> {
    let mut reads = ReadFunctions::try_new(ir, names, package.schemas_path, refusals)?;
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
    let steps = steps_module(ir, names, package, FRAMEWORK, &mut reads, clones, refusals)?;

    if refusals.is_empty() {
        reads.write_input_methods(&mut imports, refusals, &mut writer)?;
        reads.write_functions(&mut imports, refusals, &mut writer)?;
    }

    let reads = go_file(package.name, &[], &imports, writer);

    Ok((reads, steps, principals))
}

/// The exported functions through which the tests of `go/familytest` reach the unexported methods.
fn doors(
    ir: &ContractIr,
    names: &GoNames,
    package: ServerPackage<'_>,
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

    if names.operations.contains_key("createTask") {
        writer.blank_line();
        writer.line("// CreateTaskIdentity is the identity createTask reads.");
        writer.block(
            "func CreateTaskIdentity() seampact.IdentityContract",
            |body| {
                body.line("return identityCreateTask");
            },
        );
    }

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

    go_file(package.name, &[], &imports, writer)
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
