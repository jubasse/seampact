//! The `composables.ts` of one api for Pinia Colada: `create<Api>Composables` returns the members
//! of `create<Api>Queries` plus a `use*` composable over each options factory. A query composable
//! takes its request and options as a value, a `ref` or a getter, and reads again when they
//! change; a mutation composable that refreshes a resource injects the app's query cache, so it
//! runs where `inject` works, as every composable does.

use seampact_family_front_queries::{UnitsImports, operation_type, plan_forms};
use seampact_family_typescript::{ImportClause, import_statement, property_key};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::InvalidateMode;

use super::queries_module::{PINIA_COLADA_MODULE, refreshes_resource};
use crate::composable_options_parameters::{
    mutation_options_parameter, reactive_options_parameter,
};

fn composable_sources(
    operation: &QueryOperation,
    api: &str,
    invalidate: InvalidateMode,
) -> Vec<String> {
    let names = &operation.names;
    let types = operation_type(operation, api);

    if operation.form == QueryForm::Mutation {
        let cache_argument = if refreshes_resource(operation, invalidate) {
            "useQueryCache(), "
        } else {
            ""
        };
        let options_parameter = mutation_options_parameter(
            operation,
            &format!("MutationCallerOptions<{types}, OnMutateResult>"),
        );

        return vec![format!(
            "{}: <OnMutateResult extends Record<string, unknown> = Record<never, never>>({options_parameter}) => useMutation(queries.{}({cache_argument}options)),",
            property_key(&names.hook),
            names.options
        )];
    }

    let request = format!("request: MaybeRefOrGetter<{types}[\"request\"]>");
    let plain_options =
        reactive_options_parameter(operation, &format!("QueryCallerOptions<{types}>"));
    let plain = format!(
        "{}: ({request}, {plain_options}) => useQuery(() => queries.{}(toValue(request), toValue(options))),",
        property_key(&names.hook),
        names.options
    );

    let Some(infinite) = &names.infinite else {
        return vec![plain];
    };

    let infinite_options =
        reactive_options_parameter(operation, &format!("InfiniteQueryCallerOptions<{types}>"));

    vec![
        plain,
        format!(
            "{}: ({request}, {infinite_options}) => useInfiniteQuery(() => queries.{}(toValue(request), toValue(options))),",
            property_key(&infinite.hook),
            infinite.options
        ),
    ]
}

/// The source of `composables.ts`; `imports` holds the specifiers of the client and the queries
/// module.
#[must_use]
pub fn composables_module_source(
    plan: &QueryPlan,
    invalidate: InvalidateMode,
    imports: &UnitsImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let injects_cache = plan
        .operations
        .iter()
        .any(|operation| refreshes_resource(operation, invalidate));
    let mut colada_names: Vec<&str> = Vec::new();

    if forms.infinite {
        colada_names.push("useInfiniteQuery");
    }

    if forms.mutation {
        colada_names.push("useMutation");
    }

    if forms.query {
        colada_names.push("useQuery");
    }

    if injects_cache {
        colada_names.push("useQueryCache");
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

    let reads_requests = forms.query || forms.infinite;
    let composables: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| composable_sources(operation, api, invalidate))
        .collect();
    let mut import_lines = vec![format!(
        "import {{ {} }} from \"{PINIA_COLADA_MODULE}\";",
        colada_names.join(", ")
    )];

    if reads_requests {
        import_lines.push(r#"import { type MaybeRefOrGetter, toValue } from "vue";"#.to_owned());
    }

    import_lines.push(import_statement(
        ImportClause::TypeNamed("Client"),
        &imports.client,
    ));
    import_lines.push(import_statement(
        ImportClause::Named(&queries_names.join(", ")),
        &imports.queries,
    ));

    [
        import_lines.join("\n"),
        format!(
            r"/** The members of `create{api}Queries` and a composable per operation; bind the result to a PascalCase name (`{api}`). */
export function create{api}Composables(client: Client, settings: {api}QueriesSettings = {{}}) {{
const queries = create{api}Queries(client, settings);

return {{
...queries,
{}
}};
}}",
            composables.join("\n\n")
        ),
        format!(
            "/** What `create{api}Composables` returns. */\nexport type {api}Composables = ReturnType<typeof create{api}Composables>;"
        ),
    ]
    .join("\n\n")
}
