//! The `composables.ts` of one api for `TanStack Query`: `create<Api>Composables` returns the
//! members of `create<Api>Queries` plus a `use*` composable over each options factory. A query
//! composable takes its request and options as a value, a `ref` or a getter, and reads again
//! when they change; `TanStack Query` aborts a disposed query's request through its signal and
//! passes no signal to a mutation.

use seampact_family_front_queries::{
    PlanForms, TanstackHooks, UnitsImports, operation_type, tanstack_hooks_module_source,
};
use seampact_family_typescript::property_key;
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};

use crate::composable_options_parameters::{
    mutation_options_parameter, reactive_options_parameter,
};
use crate::vue_framework::VUE_FRAMEWORK;

const TANSTACK_MODULE: &str = "@tanstack/vue-query";

const VUE_HOOKS: TanstackHooks = TanstackHooks {
    module: TANSTACK_MODULE,
    extra_imports: vue_imports,
    unit_sources: composable_sources,
};

fn vue_imports(forms: PlanForms) -> Vec<String> {
    if forms.query || forms.infinite {
        return vec![r#"import { type MaybeRefOrGetter, toValue } from "vue";"#.to_owned()];
    }

    Vec::new()
}

/// The source of `composables.ts`; `imports` holds the specifiers of the client and the queries
/// module.
#[must_use]
pub fn composables_module_source(plan: &QueryPlan, imports: &UnitsImports) -> String {
    tanstack_hooks_module_source(plan, &VUE_FRAMEWORK, &VUE_HOOKS, None, imports)
}

fn composable_sources(operation: &QueryOperation, api: &str) -> Vec<String> {
    let names = &operation.names;
    let types = operation_type(operation, api);

    if operation.form == QueryForm::Mutation {
        let options_parameter = mutation_options_parameter(
            operation,
            &format!("MutationCallerOptions<{types}, OnMutateResult>"),
        );

        return vec![format!(
            "{}: <OnMutateResult = unknown>({options_parameter}) => useMutation(queries.{}(options)),",
            property_key(&names.hook),
            names.options
        )];
    }

    let request = format!("request: MaybeRefOrGetter<{types}[\"request\"]>");
    let plain_options =
        reactive_options_parameter(operation, &format!("QueryCallerOptions<{types}, Selected>"));
    let plain = format!(
        "{}: <Selected = {types}[\"data\"]>({request}, {plain_options}) => useQuery(() => queries.{}(toValue(request), toValue(options))),",
        property_key(&names.hook),
        names.options
    );

    let Some(infinite) = &names.infinite else {
        return vec![plain];
    };

    let infinite_options = reactive_options_parameter(
        operation,
        &format!("InfiniteQueryCallerOptions<{types}, Selected>"),
    );

    vec![
        plain,
        format!(
            "{}: <Selected = InfiniteData<{types}[\"data\"], {types}[\"request\"]>>({request}, {infinite_options}) => useInfiniteQuery(() => queries.{}(toValue(request), toValue(options))),",
            property_key(&infinite.hook),
            infinite.options
        ),
    ]
}
