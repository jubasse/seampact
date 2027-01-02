//! The function of one route: the steps from the request to the handler, and from its answer to the reply.

use seampact_family_rust::{HookMethodNames, RustWriter, STRUCT_VALUE_WIDTH, string_literal};

use super::Bounds;
use super::planned_route::{CachedCaller, Caller, Guests, PlannedRoute, Proof, ServedLimit};

const CHECKED_PRINCIPAL: &str =
    "let checked_principal = identity.checked_principal(&principal, read_principal)?;";

const CHECKED_PRINCIPAL_OR_GUEST: &str = "\
let checked_principal = match &principal {
    Some(principal) => Some(identity.checked_principal(principal, read_principal)?),
    None => None,
};";

const HOOK_REQUEST: &str = "let hook_request = HookRequest::new(&parts);";

const CLAIM: &str = "\
let spawner = store_spawner()?;
let claimed = idempotency
    .claim(&request, caller, Arc::clone(&server.store), spawner)
    .await?;
let guard = match claimed {
    Claimed::Started(guard) => guard,
    Claimed::Replay(reply) => return Ok(reply),
};";

const CALLER_OR_GUEST: &str = "\
let caller = checked_principal
    .as_ref()
    .map(|principal| identity.caller(principal));";

const RELEASING_RULE_CHECK: &str = "\
let checked = violations
    .map_err(Failure::unexpected)
    .and_then(|found| operation.check_violations(found));

if let Err(failure) = checked {
    guard.release().await;

    return Err(failure);
}";

const SETTLED_ANSWER: &str = "\
let outcome = match answer {
    Ok(result) => result.into_reply(parts.uri.path()),
    Err(error) => Err(error.into_failure()),
};

guard.settle_outcome(operation, outcome).await";

/// A hook of a restricted member that fails is an outcome of the operation: its claim is given up, and the store keeps
/// only what the caller may see.
const SETTLED_RESTRICTED_ANSWER: &str = "\
}
.await;

guard.settle_outcome(operation, outcome).await";

/// Found before the context takes the principal.
const KIND_OF_CALLER_OR_GUEST: &str = "\
let caller_kind = if principal.is_some() {
    CallerKind::Identified
} else {
    CallerKind::Anonymous
};";

/// What the task of a reply shares with its request.
const SHARED_WITH_REPLY_TASK: &str = "\
let server = Arc::clone(&server);
let parts = Arc::clone(&parts);";

/// The client may leave while the hooks are asked: the task goes on, so that a retry gets this reply.
const SETTLED_IN_TASK: &str = "\
});

guard.settle_in_task(operation, outcome).await";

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

        if route.replies_in_a_task() {
            body.line("let parts = Arc::new(parts);");
        }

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
    steps.line(&format!(
        "let {request} = read_request(expected, &parts, &headers, body).await?;",
        request = if route.reads_version_header || route.served_limit.is_some() {
            "mut request"
        } else {
            "request"
        }
    ));

    if matches!(route.caller, Caller::Authenticated { .. })
        || !route.access_steps.is_empty()
        || !route.member_steps.is_empty()
        || (route.asks_on_its_reply() && !route.is_idempotent)
    {
        steps.line(HOOK_REQUEST);
    }

    if let Caller::Authenticated {
        hook,
        principal,
        proof,
        guests,
    } = &route.caller
    {
        steps.binding(
            "identity",
            &format!("&contract::{}_IDENTITY", route.table_prefix),
        );

        if *guests == Guests::None {
            write_authentication(steps, route, bounds, hook, proof);
            steps.line("let principal = answer.into_result()?;");

            if route.keeps_principal() {
                write_kept_principal(steps, *guests, principal);
            } else {
                write_principal_check(steps, "&principal", principal);
            }
        } else {
            write_optional_authentication(steps, route, bounds, hook, *guests);

            if route.keeps_principal() {
                write_kept_principal(steps, *guests, principal);
            } else {
                steps.block("if let Some(principal) = &principal", |caller| {
                    write_principal_check(caller, "principal", principal);
                });
            }

            steps.blank_line();
        }
    }

    for step in &route.access_steps {
        step.write(steps, route, bounds);
    }

    if route.reads_version_header {
        steps.block(
            "if let Some(version) = operation.sent_version(&headers)?",
            |sent| sent.line("operation.hand_over_version(&mut request, &version)?;"),
        );
        steps.blank_line();
    }

    if let Some(limit) = &route.served_limit {
        write_served_limit(steps, limit);
    }

    steps.call_after(
        "let input =",
        &format!("validate::{function}("),
        &["&request".to_owned()],
        ")?;",
    );

    if !route.member_steps.is_empty() {
        steps.blank_line();

        for step in &route.member_steps {
            step.write(steps, route, bounds);
        }
    }

    if route.is_idempotent {
        write_claim(steps, route);
    }

    if route.takes_input_rules {
        write_input_rules(steps, route, bounds);
    }

    if route.cached_for == Some(CachedCaller::OfTheRequest) {
        write_text(steps, KIND_OF_CALLER_OR_GUEST);
    }

    write_context(steps, route);
    steps.awaited_call_after(
        "let answer =",
        &format!("handlers::{}::{function}(", route.endpoints_trait),
        &["&server.api", "context", "input"].map(str::to_owned),
    );

    if route.is_idempotent {
        write_settled_reply(steps, route, bounds);
    } else {
        write_reply(steps, route, bounds);
    }
}

/// Writes the reply of the handler's answer, and the settlement of the claim with it.
fn write_settled_reply(steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
    // The constant answer passes the path only, which a page is not written from, and has no step of the cache.
    if route.reply_steps.is_empty() && route.outcomes.page.is_none() && route.cached_for.is_none() {
        write_text(steps, SETTLED_ANSWER);

        return;
    }

    if route.replies_in_a_task() {
        write_text(steps, SHARED_WITH_REPLY_TASK);
        steps.line("let outcome = catch_panic(async move {");
        steps.indented(|outcome| {
            outcome.line(HOOK_REQUEST);
            write_reply(outcome, route, bounds);
        });
        write_text(steps, SETTLED_IN_TASK);

        return;
    }

    steps.line("let outcome = async {");
    steps.indented(|outcome| write_reply(outcome, route, bounds));
    write_text(steps, SETTLED_RESTRICTED_ANSWER);
}

/// Writes the limit the handler is served in the request. A wrong sent value is kept, so its validation refuses it.
fn write_served_limit(steps: &mut RustWriter, limit: &ServedLimit) {
    let bound = |bound: Option<i64>| match bound {
        Some(bound) => format!("Some({bound})"),
        None => "None".to_owned(),
    };

    steps.line("// A wrong sent limit is kept, for the validation to refuse.");
    steps.call(
        "request.serve_limit(",
        &[
            string_literal(&limit.param),
            bound(limit.default_limit),
            bound(limit.clamped_limit),
        ],
        ");",
    );
    steps.blank_line();
}

/// The arguments of `into_reply` before the body the hooks saw.
fn reply_arguments(route: &PlannedRoute<'_>) -> Vec<String> {
    let mut arguments = vec!["parts.uri.path()".to_owned()];

    if route.outcomes.page.is_some() {
        arguments.push("parts.uri.query().unwrap_or_default()".to_owned());
        arguments.push("request.query()".to_owned());
    }

    arguments
}

/// Writes the reply of the handler's answer, without the members the caller has no right to see.
fn write_reply(steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
    steps.call_after(
        "let result =",
        "answer.map_err(",
        &[format!(
            "operations::{}::into_failure",
            route.outcomes.errors
        )],
        ")?;",
    );

    let mut arguments = reply_arguments(route);

    if route.reply_steps.is_empty() {
        steps.blank_line();
        write_last_step(steps, route, &arguments);

        return;
    }

    steps.line("let mut reply_body = result.restricted_body()?;");

    for step in &route.reply_steps {
        step.write(steps, route, bounds);
    }

    arguments.push("&reply_body".to_owned());
    write_last_step(steps, route, &arguments);
}

/// Writes the call that makes the reply, and the cache of it: the tag is of the body this caller may read.
fn write_last_step(steps: &mut RustWriter, route: &PlannedRoute<'_>, arguments: &[String]) {
    let Some(cached_for) = route.cached_for else {
        steps.call("result.into_reply(", arguments, ")");

        return;
    };
    let caller_kind = match cached_for {
        CachedCaller::Anonymous => "CallerKind::Anonymous",
        CachedCaller::Identified => "CallerKind::Identified",
        CachedCaller::OfTheRequest => "caller_kind",
    };

    steps.call_after("let reply =", "result.into_reply(", arguments, ")?;");
    steps.binding("cache", &format!("&contract::{}_CACHE", route.table_prefix));
    steps.blank_line();
    steps.line(&format!("Ok(cache.reply(reply, {caller_kind}, &headers))"));
}

/// Writes the claim of the request on its idempotency key, or the reply of the first request with that key.
fn write_claim(steps: &mut RustWriter, route: &PlannedRoute<'_>) {
    let caller = match &route.caller {
        Caller::Anyone => "let caller = None;",
        Caller::Authenticated {
            guests: Guests::None,
            ..
        } => "let caller = Some(identity.caller(&checked_principal));",
        Caller::Authenticated { .. } => CALLER_OR_GUEST,
    };

    // A restricted member ends with a blank line.
    if route.member_steps.is_empty() {
        steps.blank_line();
    }

    steps.binding(
        "idempotency",
        &format!("&contract::{}_IDEMPOTENCY", route.table_prefix),
    );
    write_text(steps, caller);
    write_text(steps, CLAIM);
    steps.blank_line();
}

/// Writes the input rules of the app. A request they stop gives its claim up before its reply goes out: a corrected
/// retry may bring the same key.
fn write_input_rules(steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
    steps.awaited_call_after(
        "let violations =",
        &format!("{}::{}(", bounds.rules_trait, route.function),
        &["&server.rules".to_owned(), "&input".to_owned()],
    );

    if route.is_idempotent {
        write_text(steps, RELEASING_RULE_CHECK);
        steps.blank_line();
    } else {
        steps.line("operation.check_violations(violations.map_err(Failure::unexpected)?)?;");
    }
}

fn write_text(writer: &mut RustWriter, text: &str) {
    for line in text.lines() {
        writer.line(line);
    }
}

/// Writes what the handler is told of the call.
fn write_context(steps: &mut RustWriter, route: &PlannedRoute<'_>) {
    let opening = format!("operations::{} {{", route.outcomes.context);
    let caller = match &route.caller {
        Caller::Anyone => None,
        Caller::Authenticated { .. } => Some("principal"),
    };
    let fields: Vec<String> = caller
        .into_iter()
        .chain(route.scope_values.iter().copied())
        .map(|field| context_field(route, field))
        .collect();

    if fields.is_empty() {
        steps.binding("context", &format!("{opening}}}"));

        return;
    }

    let written = fields.join(", ");
    let on_one_line = format!("{opening} {written} }}");
    let mut fits_below = false;

    steps.indented(|value| fits_below = value.fits(&format!("{on_one_line};")));

    if written.chars().count() <= STRUCT_VALUE_WIDTH && fits_below {
        steps.binding("context", &on_one_line);

        return;
    }

    let write_fields = |value: &mut RustWriter| {
        value.indented(|lines| {
            for field in &fields {
                lines.line(&format!("{field},"));
            }
        });
        value.line("};");
    };
    let beside = format!("let context = {opening}");

    if steps.fits(&beside) {
        steps.line(&beside);
        write_fields(steps);

        return;
    }

    steps.line("let context =");
    steps.indented(|value| {
        value.line(&opening);
        write_fields(value);
    });
}

/// The field `name` of the context, from the variable of that name: a copy when a question on the reply reads it too.
fn context_field(route: &PlannedRoute<'_>, name: &str) -> String {
    let is_read_later = route
        .reply_steps
        .iter()
        .any(|step| step.reads_variable(name));

    if is_read_later {
        format!("{name}: {name}.clone()")
    } else {
        name.to_owned()
    }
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
            write_question(caller, route, bounds, hook, &[credentials_field()]);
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

            credentials_field()
        }
        Proof::RawBody => (
            "raw_body".to_owned(),
            "request.raw_body().unwrap_or_default()".to_owned(),
        ),
    };

    write_question(steps, route, bounds, hook, &[proof_field]);
}

fn credentials_field() -> (String, String) {
    ("credentials".to_owned(), "&credentials".to_owned())
}

/// Writes the call of `hook`, asked with the operation, the request and `own_fields`.
pub(super) fn write_question(
    steps: &mut RustWriter,
    route: &PlannedRoute<'_>,
    bounds: &Bounds,
    hook: &HookMethodNames,
    own_fields: &[(String, String)],
) {
    steps.line(&format!("let question = hooks::{} {{", hook.request));
    steps.indented(|fields| {
        fields.line(&format!("operation: {},", string_literal(route.id)));
        fields.line("request: &hook_request,");

        for (name, value) in own_fields {
            if name == value {
                fields.line(&format!("{name},"));
            } else {
                fields.struct_field(name, value);
            }
        }
    });
    steps.line("};");
    steps.awaited_call_after(
        "let answer =",
        &format!("{}::{}(", bounds.hooks_trait, hook.method),
        &["&server.hooks".to_owned(), "question".to_owned()],
    );
}

/// Writes the same check where a later step needs the JSON of the principal.
fn write_kept_principal(steps: &mut RustWriter, guests: Guests, type_name: &str) {
    steps.binding(
        "read_principal",
        &format!("schemas::{type_name}::from_input"),
    );
    write_text(
        steps,
        if guests == Guests::None {
            CHECKED_PRINCIPAL
        } else {
            CHECKED_PRINCIPAL_OR_GUEST
        },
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
