//! What a drf entry asks: the Django targets' shared options, `rules` and the `nativeDocs`
//! switch is not offered, each refusal collected and each refused value read as its default.

use seampact_family_django::{DjangoOptionsInput, DjangoTargetOptions, django_target_options};
use seampact_family_python::{PythonGenerateInput, RulesMode, read_rules_option};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::RulesMode as PlanRulesMode;

use crate::target::DRF_ID;

const OWN_OPTION_KEYS: &[&str] = &["rules"];

/// The options and artefact switches of one drf entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DrfOptions {
    pub(crate) shared: DjangoTargetOptions,
    pub(crate) rules: RulesMode,
}

/// The entry's options and artefacts; every refusal goes to `refusals`.
pub(crate) fn read_options(input: &PythonGenerateInput<'_>, refusals: &mut Refusals) -> DrfOptions {
    let generate = input.input;
    let values = &generate.options.values;
    let shared = django_target_options(
        &DjangoOptionsInput {
            target: DRF_ID,
            own_options: OWN_OPTION_KEYS,
            options: values,
            artefacts: generate.artefacts,
            hook_check: generate.hook_check,
            framework_routes: generate.framework_routes,
        },
        refusals,
    );
    let rules = match read_rules_option(values, refusals) {
        PlanRulesMode::Native => RulesMode::Native,
        PlanRulesMode::SeampactConsistent => RulesMode::SeampactConsistent,
    };

    DrfOptions { shared, rules }
}
