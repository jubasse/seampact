//! The hooks or composables module of one api for `TanStack Query` (ADR 0021 "The generated API"):
//! `create<Api>Hooks` returns the members of `create<Api>Queries` plus a `use*` function over
//! each options factory. What every framework shares is here; a framework gives its package, its
//! extra imports and the lines of one operation's function.

use seampact_family_typescript::{ImportClause, import_statement};
use seampact_plan::queries::{QueryOperation, QueryPlan};

use crate::front_framework::FrontFramework;
use crate::front_modules::UnitsImports;
use crate::operation_sources::{PlanForms, plan_forms};

/// What differs between the frameworks' `TanStack Query` hooks modules.
#[derive(Debug, Clone, Copy)]
pub struct TanstackHooks {
    /// The framework's `TanStack Query` package, as `@tanstack/react-query`.
    pub module: &'static str,
    /// The import lines the framework adds after the `TanStack` import, from the forms the plan
    /// takes.
    pub extra_imports: fn(forms: PlanForms) -> Vec<String>,
    /// The members the framework writes for one operation: its function, and its infinite
    /// query's.
    pub unit_sources: fn(operation: &QueryOperation, api: &str) -> Vec<String>,
}

/// The source of the units module; `client_directive` is the line the module starts with, when
/// the framework and its options ask for one.
#[must_use]
pub fn tanstack_hooks_module_source(
    plan: &QueryPlan,
    framework: &FrontFramework,
    hooks: &TanstackHooks,
    client_directive: Option<&str>,
    imports: &UnitsImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);

    let mut tanstack_names: Vec<&str> = Vec::new();

    if forms.infinite {
        tanstack_names.extend(["type InfiniteData", "useInfiniteQuery"]);
    }

    if forms.mutation {
        tanstack_names.push("useMutation");
    }

    if forms.query {
        tanstack_names.push("useQuery");
    }

    let create_queries = format!("create{api}Queries");
    let operations_type = format!("type {api}Operations");
    let settings_type = format!("type {api}QueriesSettings");
    let mut queries_names: Vec<&str> = vec![&create_queries];

    if forms.infinite {
        queries_names.push("type InfiniteQueryCallerOptions");
    }

    if forms.mutation {
        queries_names.push("type MutationCallerOptions");
    }

    if forms.query {
        queries_names.push("type QueryCallerOptions");
    }

    queries_names.extend([operations_type.as_str(), settings_type.as_str()]);

    if forms.timeout {
        queries_names.push("type WithRequiredCall");
    }

    let mut import_lines = vec![import_statement(
        ImportClause::Named(&tanstack_names.join(", ")),
        hooks.module,
    )];

    import_lines.extend((hooks.extra_imports)(forms));
    import_lines.push(import_statement(
        ImportClause::TypeNamed("Client"),
        &imports.client,
    ));
    import_lines.push(import_statement(
        ImportClause::Named(&queries_names.join(", ")),
        &imports.queries,
    ));

    let unit_members: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| (hooks.unit_sources)(operation, api))
        .collect();
    let noun = framework.unit_noun;
    let suffix = framework.units_suffix;
    let mut parts: Vec<String> = client_directive.map(str::to_owned).into_iter().collect();

    parts.push(import_lines.join("\n"));
    parts.push(format!(
        r"/** The members of `create{api}Queries` and a {noun} per operation; bind the result to a PascalCase name (`{api}`). */
export function create{api}{suffix}(client: Client, settings: {api}QueriesSettings = {{}}) {{
const queries = create{api}Queries(client, settings);

return {{
...queries,
{}
}};
}}",
        unit_members.join("\n\n")
    ));
    parts.push(format!(
        "/** What `create{api}{suffix}` returns. */\nexport type {api}{suffix} = ReturnType<typeof create{api}{suffix}>;"
    ));

    parts.join("\n\n")
}
