//! What a fastapi entry asks: `rules`, the run-time defaults and the artefact switches, each
//! refusal collected and each refused value read as its default.

use seampact_family_python::{
    INPUT_RULES_KEY, PythonArtefactSwitches, PythonGenerateInput, RulesMode, RunTimeDefaults,
    read_input_rules_option, read_rules_option, read_run_time_defaults, refuse_unknown_options,
    refuse_unsupported_option_values,
};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::RulesMode as PlanRulesMode;

use crate::target::FASTAPI_ID;

const OWN_OPTION_KEYS: &[&str] = &["rules", INPUT_RULES_KEY];

/// The options and artefact switches of one fastapi entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FastApiOptions {
    pub(crate) rules: RulesMode,
    pub(crate) input_rules: bool,
    pub(crate) defaults: RunTimeDefaults,
    pub(crate) switches: PythonArtefactSwitches,
}

/// The entry's options and artefacts; every refusal goes to `refusals`.
pub(crate) fn read_options(
    input: &PythonGenerateInput<'_>,
    refusals: &mut Refusals,
) -> FastApiOptions {
    let generate = input.input;
    let values = &generate.options.values;

    refuse_unknown_options(FASTAPI_ID, values, OWN_OPTION_KEYS, refusals);
    refuse_unsupported_option_values(FASTAPI_ID, values, refusals);

    let rules = match read_rules_option(values, refusals) {
        PlanRulesMode::Native => RulesMode::Native,
        PlanRulesMode::SeampactConsistent => RulesMode::SeampactConsistent,
    };

    FastApiOptions {
        rules,
        input_rules: read_input_rules_option(values, refusals),
        defaults: read_run_time_defaults(values, refusals),
        switches: PythonArtefactSwitches::read(
            generate.artefacts,
            generate.hook_check,
            generate.framework_routes,
            refusals,
        ),
    }
}
