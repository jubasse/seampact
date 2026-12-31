//! The `frameworkDocs` switch of an entry: only a server target reads it, and only some can
//! switch their framework's own document off.

use seampact_cli_config::{
    CliProblem, FrameworkDocsSwitch, TargetEntrySettings, entry_where, located_problem,
};
use seampact_target::{FrameworkDocsOff, Generator, TargetRole};

const NO_SWITCH_FIX: &str = "Remove `frameworkDocs: off` from the entry: this target writes no switch for its framework's own document.";

/// The problems of `frameworkDocs` on `entry`: a target that is no server, or `off` on a target
/// that cannot switch the document off.
#[must_use]
pub fn framework_docs_problems(
    entry: &TargetEntrySettings,
    target: &dyn Generator,
) -> Vec<CliProblem> {
    let Some(switch) = entry.framework_docs else {
        return Vec::new();
    };
    let metadata = target.metadata();

    if metadata.role != TargetRole::Server {
        return vec![located_problem(
            "config.key.unsupported",
            format!(
                "The target '{}' is no server target, so it cannot read 'frameworkDocs'.",
                entry.use_name
            ),
            "Remove 'frameworkDocs' from the entry; it belongs to a server target's entry.",
            entry_where(&entry.id, None),
        )];
    }

    if switch != FrameworkDocsSwitch::Off {
        return Vec::new();
    }

    let FrameworkDocsOff::Refused { fix } = metadata.framework_docs_off else {
        return Vec::new();
    };

    vec![located_problem(
        "config.frameworkDocs.unsupported",
        format!(
            "The target '{}' cannot switch its framework's own OpenAPI document off.",
            entry.use_name
        ),
        fix.unwrap_or(NO_SWITCH_FIX),
        entry_where(&entry.id, None),
    )]
}

#[cfg(test)]
mod tests {
    use seampact_gen_nestjs::NESTJS;
    use seampact_json::JsonValue;
    use serde_json::json;

    use super::*;

    #[test]
    fn framework_docs_off_on_nestjs_is_refused_with_the_fix_that_removes_the_swagger_setup_call() {
        let written =
            json!({ "id": "server", "use": "nestjs", "api": "tasks", "frameworkDocs": "off" });
        let entry = JsonValue::try_from(written)
            .map(|json| TargetEntrySettings::from_json(&json))
            .expect("a JSON value")
            .expect("a target entry");

        let problems: Vec<(String, String, Option<String>)> =
            framework_docs_problems(&entry, &NESTJS)
                .into_iter()
                .map(|problem| (problem.code, problem.fix, problem.location))
                .collect();

        assert_eq!(
            problems,
            [(
                "config.frameworkDocs.unsupported".to_owned(),
                "remove the `SwaggerModule.setup` call".to_owned(),
                Some("entry 'server'".to_owned()),
            )]
        );
    }
}
