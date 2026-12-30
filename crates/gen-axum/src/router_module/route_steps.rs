//! The function of one route: the steps from the request to the handler, and from its answer to the reply.

use seampact_family_rust::{HookMethodNames, RustWriter, string_literal};

use super::Bounds;
use super::planned_route::{Caller, Guests, PlannedRoute, Proof};

const CREDENTIALS_FIELD: &str = "credentials: &credentials,";

/// Writes the function of `route`.
///
/// Every call of the app goes through its trait: a method call on an operation named `into` or `clone` would reach the
/// one of the standard library.
pub(super) fn write_route_steps(
    writer: &mut RustWriter,
    route: &PlannedRoute<'_>,
    bounds: &Bounds,
) {
    writer.signature(
        &format!("async fn {}(", route.function),
        &["State(server): State<Arc<Self>>", "request: Request"].map(str::to_owned),
        ") -> Response {",
    );
    writer.indented(|body| {
        let prefix = &route.table_prefix;

        body.binding("operation", &format!("&contract::{prefix}_OPERATION"));
        body.binding("expected", &format!("&contract::{prefix}_REQUEST"));
        body.line("let (parts, body) = request.into_parts();");
        body.line("let steps = async {");
        body.indented(|steps| write_steps(steps, route, bounds));
        body.line("};");
        body.line("let outcome = catch_panic(steps).await;");
        body.blank_line();
        body.line("respond(operation, &parts, outcome, |error| {");
        body.indented(|hook| {
            hook.call(
                &format!("{}::on_unexpected_error(", bounds.hooks_trait),
                &["&server.hooks".to_owned(), "error".to_owned()],
                ");",
            );
        });
        body.line("})");
    });
    writer.line("}");
}

fn write_steps(steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
    let function = route.function;

    steps.line("let headers = request_headers(&parts.headers);");
    steps.line("let request = read_request(expected, &parts, &headers, body).await?;");

    if let Caller::Authenticated {
        hook,
        principal,
        proof,
        guests,
    } = &route.caller
    {
        steps.line("let hook_request = HookRequest::new(&parts);");
        steps.binding(
            "identity",
            &format!("&contract::{}_IDENTITY", route.table_prefix),
        );

        if *guests == Guests::None {
            write_authentication(steps, route, bounds, hook, proof);
            steps.line("let principal = answer.into_result()?;");
            write_principal_check(steps, "&principal", principal);
        } else {
            write_optional_authentication(steps, route, bounds, hook, *guests);
            steps.block("if let Some(principal) = &principal", |caller| {
                write_principal_check(caller, "principal", principal);
            });
            steps.blank_line();
        }
    }

    steps.call_after(
        "let input =",
        &format!("validate::{function}("),
        &["&request".to_owned()],
        ")?;",
    );

    if route.takes_input_rules {
        steps.awaited_call_after(
            "let violations =",
            &format!("{}::{function}(", bounds.rules_trait),
            &["&server.rules".to_owned(), "&input".to_owned()],
        );
        steps.line("operation.check_violations(violations.map_err(Failure::unexpected)?)?;");
    }

    write_context(steps, &route.outcomes.context, &route.caller);
    steps.awaited_call_after(
        "let answer =",
        &format!("handlers::{}::{function}(", route.endpoints_trait),
        &["&server.api", "context", "input"].map(str::to_owned),
    );
    steps.call_after(
        "let result =",
        "answer.map_err(",
        &[format!(
            "operations::{}::into_failure",
            route.outcomes.errors
        )],
        ")?;",
    );
    steps.blank_line();
    steps.line("result.into_reply(parts.uri.path())");
}

/// Writes what the handler is told of the call.
fn write_context(steps: &mut RustWriter, type_name: &str, caller: &Caller<'_>) {
    let opening = format!("operations::{type_name} {{");

    let Caller::Authenticated { .. } = caller else {
        steps.binding("context", &format!("{opening}}}"));

        return;
    };
    let on_one_line = format!("{opening} principal }}");
    let mut fits_below = false;

    steps.indented(|value| fits_below = value.fits(&format!("{on_one_line};")));

    if fits_below {
        steps.binding("context", &on_one_line);

        return;
    }

    steps.line("let context =");
    steps.indented(|value| {
        value.line(&opening);
        value.indented(|fields| fields.line("principal,"));
        value.line("};");
    });
}

/// Writes the authentication of a caller who is a guest without credentials.
fn write_optional_authentication(
    steps: &mut RustWriter,
    route: &PlannedRoute<'_>,
    bounds: &Bounds,
    hook: &HookMethodNames,
    guests: Guests,
) {
    let principal = if guests == Guests::WithoutValidCredentials {
        "answer.into_caller_or_guest()?"
    } else {
        "Some(answer.into_result()?)"
    };

    steps.line("let principal = match identity.credentials(&headers)? {");
    steps.indented(|arms| {
        arms.block("Some(credentials) =>", |caller| {
            write_question(caller, route, bounds, hook, CREDENTIALS_FIELD);
            caller.blank_line();
            caller.line(principal);
        });
        arms.line("None => None,");
    });
    steps.line("};");
    steps.blank_line();
}

/// Writes the authentication of a caller who must prove who they are.
fn write_authentication(
    steps: &mut RustWriter,
    route: &PlannedRoute<'_>,
    bounds: &Bounds,
    hook: &HookMethodNames,
    proof: &Proof,
) {
    let proof_field = match proof {
        Proof::Credentials => {
            steps.line("let credentials = identity.required_credentials(&headers)?;");

            CREDENTIALS_FIELD
        }
        Proof::RawBody => "raw_body: request.raw_body().unwrap_or_default(),",
    };

    write_question(steps, route, bounds, hook, proof_field);
}

/// Writes the call of the authenticate hook `hook`.
fn write_question(
    steps: &mut RustWriter,
    route: &PlannedRoute<'_>,
    bounds: &Bounds,
    hook: &HookMethodNames,
    proof_field: &str,
) {
    steps.line(&format!("let question = hooks::{} {{", hook.request));
    steps.indented(|fields| {
        fields.line(&format!("operation: {},", string_literal(route.id)));
        fields.line("request: &hook_request,");
        fields.line(proof_field);
    });
    steps.line("};");
    steps.awaited_call_after(
        "let answer =",
        &format!("{}::{}(", bounds.hooks_trait, hook.method),
        &["&server.hooks".to_owned(), "question".to_owned()],
    );
}

/// Writes the check of `principal`, a borrowed value of the schema type `type_name`.
fn write_principal_check(steps: &mut RustWriter, principal: &str, type_name: &str) {
    steps.call(
        "identity.checked_principal(",
        &[
            principal.to_owned(),
            format!("schemas::{type_name}::from_input"),
        ],
        ")?;",
    );
}
