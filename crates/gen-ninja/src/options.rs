//! What a ninja entry asks: the Django targets' shared options, `rules`, `views` and the
//! `nativeDocs` switch, each refusal collected and each refused value read as its default.

use seampact_family_django::{DjangoOptionsInput, DjangoTargetOptions, django_target_options};
use seampact_family_python::{PythonGenerateInput, RulesMode, read_choice, read_rules_option};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::RulesMode as PlanRulesMode;
use seampact_target::NATIVE_DOCS_ARTEFACT;

use crate::target::NINJA_ID;
use crate::views_mode::{VIEWS_KEY, VIEWS_OPTION, ViewsMode};

const OWN_OPTION_KEYS: &[&str] = &["rules", VIEWS_KEY];

/// The options and artefact switches of one ninja entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NinjaOptions {
    pub(crate) shared: DjangoTargetOptions,
    pub(crate) rules: RulesMode,
    pub(crate) views: ViewsMode,
    pub(crate) native_docs: bool,
}

/// The entry's options and artefacts; every refusal goes to `refusals`.
pub(crate) fn read_options(
    input: &PythonGenerateInput<'_>,
    refusals: &mut Refusals,
) -> NinjaOptions {
    let generate = input.input;
    let values = &generate.options.values;
    let shared = django_target_options(
        &DjangoOptionsInput {
            target: NINJA_ID,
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

    NinjaOptions {
        shared,
        rules,
        views: read_choice(values, &VIEWS_OPTION, VIEWS_KEY, refusals),
        native_docs: generate.artefacts.is_on(NATIVE_DOCS_ARTEFACT),
    }
}
