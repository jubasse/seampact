//! The `hooks.ts` of one api for SWR (ADR 0021 "SWR"): `create<Api>Hooks` returns the members of
//! `create<Api>Queries` plus `use<Op>(request | null, config?)` over `useSWR`,
//! `use<Op>Infinite` over `useSWRInfinite` and `use<Op>(config?)` over `useSWRMutation`. A
//! write revalidates its resource's queries through the bound `mutate` with a filter on the
//! resource key; SWR's filters skip infinite keys, so the hooks record the key of each mounted
//! infinite query by resource and revalidate those by key. SWR passes no abort signal, and
//! `useSWRMutation` has no retry: each `trigger` draws a new idempotency key.

use seampact_family_front_queries::{PlanForms, UnitsImports, operation_type, plan_forms};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::InvalidateMode;

use crate::options::ReactQueryOptions;

const USE_SWR: &str = "useSWR";

/// The source of `hooks.ts`; `imports` holds the specifiers of the client, the queries module and
/// the runtime.
pub(crate) fn hooks_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    imports: &UnitsImports,
) -> String {
    let api = &plan.api_name;
    let operations = &plan.operations;
    let forms = plan_forms(plan);
    let invalidates = options.invalidate == InvalidateMode::Resource
        && operations
            .iter()
            .any(|operation| invalidates_resource(operation, options));
    let tracks_infinite = options.invalidate == InvalidateMode::Resource
        && operations
            .iter()
            .any(|operation| operation.names.infinite.is_some() && operation.resource.is_some());
    let queries_names = queries_names_of(api, forms, invalidates);

    let mut swr_names: Vec<&str> = Vec::new();

    if forms.query {
        swr_names.push(USE_SWR);
    }

    if invalidates {
        swr_names.extend(["type ScopedMutator", "useSWRConfig"]);
    }

    let mut runtime_names: Vec<&str> = Vec::new();

    if invalidates {
        runtime_names.push("keyStartsWith");
    }

    if tracks_infinite {
        runtime_names.push("MountedKeys");
    }

    let setup = setup_sources(api, invalidates, tracks_infinite);
    let hooks: Vec<String> = operations
        .iter()
        .flat_map(|operation| hook_sources(operation, api, options))
        .collect();
    let mut import_lines: Vec<String> = Vec::new();

    if tracks_infinite {
        import_lines.push("import { useEffect } from \"react\";".to_owned());
    }

    if !swr_names.is_empty() {
        import_lines.push(swr_import(&swr_names));
    }

    if forms.infinite {
        import_lines.push(
            "import useSWRInfinite, { unstable_serialize } from \"swr/infinite\";".to_owned(),
        );
    }

    if forms.mutation {
        import_lines.push("import useSWRMutation from \"swr/mutation\";".to_owned());
    }

    import_lines.push(import_statement(
        ImportClause::TypeNamed("Client"),
        &imports.client,
    ));
    import_lines.push(import_statement(
        ImportClause::Named(&queries_names.join(", ")),
        &imports.queries,
    ));

    if !runtime_names.is_empty() {
        import_lines.push(import_statement(
            ImportClause::Named(&runtime_names.join(", ")),
            &imports.runtime,
        ));
    }

    let mut parts: Vec<String> = options
        .client_directive()
        .map(str::to_owned)
        .into_iter()
        .collect();

    parts.push(import_lines.join("\n"));
    parts.push(format!(
        r"/** The members of `create{api}Queries` and a hook per operation; bind the result to a PascalCase name (`{api}`). */
export function create{api}Hooks(client: Client, settings: {api}QueriesSettings = {{}}) {{
{}

return {{
...queries,
{}
}};
}}",
        setup.join("\n\n"),
        hooks.join("\n\n")
    ));
    parts.push(format!(
        "/** What `create{api}Hooks` returns. */\nexport type {api}Hooks = ReturnType<typeof create{api}Hooks>;"
    ));

    parts.join("\n\n")
}

fn queries_names_of(api: &str, forms: PlanForms, invalidates: bool) -> Vec<String> {
    let mut names = vec![format!("create{api}Queries")];

    if forms.infinite {
        names.push("type InfiniteCallerConfig".to_owned());
    }

    if forms.mutation {
        names.extend(["type MutationCallerConfig", "type MutationKey"].map(str::to_owned));
    }

    if forms.query {
        names.push("type QueryCallerConfig".to_owned());
    }

    names.push(format!("type {api}Operations"));
    names.push(format!("type {api}QueriesSettings"));

    if invalidates {
        names.push(format!("type {api}Resource"));
    }

    if forms.timeout {
        names.push("type WithRequiredCall".to_owned());
    }

    names
}

fn setup_sources(api: &str, invalidates: bool, tracks_infinite: bool) -> Vec<String> {
    let mut setup = vec![format!(
        "const queries = create{api}Queries(client, settings);"
    )];

    if tracks_infinite {
        setup.push(format!(
            "const mountedInfinite = new MountedKeys<{api}Resource>();"
        ));
    }

    if invalidates {
        setup.push(revalidate_resource_source(api, tracks_infinite));
    }

    setup
}

fn swr_import(names: &[&str]) -> String {
    let library_names: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| *name != USE_SWR)
        .collect();
    let default_name = if names.contains(&USE_SWR) {
        USE_SWR
    } else {
        ""
    };
    let named_part = if library_names.is_empty() {
        String::new()
    } else {
        format!("{{ {} }}", library_names.join(", "))
    };
    let parts: Vec<&str> = [default_name, named_part.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();

    format!("import {} from \"swr\";", parts.join(", "))
}

fn revalidate_resource_source(api: &str, tracks_infinite: bool) -> String {
    let infinite_keys = if tracks_infinite {
        ", ...mountedInfinite.keysOf(type).map((key) => mutate(key))"
    } else {
        ""
    };

    format!(
        "// Revalidates the queries of a resource: the filter reaches the plain keys, the recorded keys the infinite queries.\nconst revalidateResource = async (mutate: ScopedMutator, type: {api}Resource): Promise<void> => {{\nconst prefix = queries.keys.resource(type);\n\nawait Promise.all([mutate((key) => keyStartsWith(key, prefix)){infinite_keys}]);\n}};"
    )
}

fn invalidates_resource(operation: &QueryOperation, options: &ReactQueryOptions) -> bool {
    operation.form == QueryForm::Mutation
        && options.invalidate == InvalidateMode::Resource
        && operation.resource.is_some()
}

fn config_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("config: WithRequiredCall<{type_text}>")
    } else {
        format!("config?: {type_text}")
    }
}

fn config_read(operation: &QueryOperation) -> &'static str {
    if operation.needs_timeout {
        "const { call, ...swrConfig } = config;"
    } else {
        "const { call, ...swrConfig } = config ?? {};"
    }
}

fn hook_sources(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> Vec<String> {
    if operation.form == QueryForm::Mutation {
        return vec![mutation_hook_source(operation, api, options)];
    }

    let plain = query_hook_source(operation, api);

    if operation.names.infinite.is_none() {
        return vec![plain];
    }

    vec![plain, infinite_hook_source(operation, api, options)]
}

fn query_hook_source(operation: &QueryOperation, api: &str) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);

    format!(
        "{}: (request: {types}[\"request\"] | null, {}) => {{\n{}\nconst options = request === null ? undefined : queries.{}(request, call);\n\nreturn useSWR<{types}[\"data\"], {types}[\"error\"]>(options === undefined ? null : options.key, options === undefined ? null : options.fetcher, swrConfig);\n}},",
        property_key(&names.hook),
        config_parameter(operation, &format!("QueryCallerConfig<{types}>")),
        config_read(operation),
        names.options
    )
}

fn infinite_hook_source(
    operation: &QueryOperation,
    api: &str,
    options: &ReactQueryOptions,
) -> String {
    let Some(infinite) = &operation.names.infinite else {
        return String::new();
    };

    let types = operation_type(operation, api);
    let track = match &operation.resource {
        Some(resource) if options.invalidate == InvalidateMode::Resource => format!(
            "const infiniteKey = options === undefined ? undefined : unstable_serialize(options.getKey);\n\nuseEffect(() => (infiniteKey === undefined ? undefined : mountedInfinite.add({}, infiniteKey)), [infiniteKey]);\n\n",
            string_literal(resource)
        ),
        _ => String::new(),
    };

    format!(
        "{}: (request: {types}[\"request\"] | null, {}) => {{\n{}\nconst options = request === null ? undefined : queries.{}(request, call);\n\n{track}return useSWRInfinite<{types}[\"data\"], {types}[\"error\"]>(options === undefined ? () => null : options.getKey, options === undefined ? null : options.fetcher, swrConfig);\n}},",
        property_key(&infinite.hook),
        config_parameter(operation, &format!("InfiniteCallerConfig<{types}>")),
        config_read(operation),
        infinite.options
    )
}

fn mutation_hook_source(
    operation: &QueryOperation,
    api: &str,
    options: &ReactQueryOptions,
) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let generics =
        format!("{types}[\"data\"], {types}[\"error\"], MutationKey, {types}[\"request\"]");
    let parameter = config_parameter(operation, &format!("MutationCallerConfig<{types}>"));
    let hook = property_key(&names.hook);
    let read = config_read(operation);

    let resource = match &operation.resource {
        Some(resource) if invalidates_resource(operation, options) => resource,
        _ => {
            return format!(
                "{hook}: ({parameter}) => {{\n{read}\nconst options = queries.{}(call);\n\nreturn useSWRMutation<{generics}>(options.key, options.fetcher, swrConfig);\n}},",
                names.options
            );
        }
    };

    format!(
        "{hook}: ({parameter}) => {{\n{read}\nconst {{ mutate }} = useSWRConfig();\nconst options = queries.{}(call);\n\nreturn useSWRMutation<{generics}>(\noptions.key,\nasync (key, extra) => {{\nconst data = await options.fetcher(key, extra);\n\nawait revalidateResource(mutate, {});\n\nreturn data;\n}},\nswrConfig,\n);\n}},",
        names.options,
        string_literal(resource)
    )
}
