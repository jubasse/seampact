//! What the validator and client targets refuse by name: a recorded contract generated through
//! the registry.

mod support;

use seampact_target::LinkSet;
use seampact_target_testing::{TestResult, golden_ir};
use support::{answer, answers_of, refusals_of_generating, types_links};

const VALIDATOR_TARGETS: [&str; 3] = ["zod", "yup", "class-validator"];

const HTTP_CLIENT_TARGETS: [&str; 2] = ["fetch", "axios"];

#[test]
fn every_http_client_refuses_the_hal_member_templates_of_a_success_body() -> TestResult {
    let ir = golden_ir("pack-hal", "tasks")?;

    let links = types_links(&ir)?;

    for target in HTTP_CLIENT_TARGETS {
        let mut refusals = refusals_of_generating(target, &ir, &links, &["client"])?;

        // HAL also answers with a media type the clients wait for.
        refusals.retain(|refusal| refusal.code == "format.template.unsupported");

        assert_eq!(
            answers_of(&refusals),
            [
                answer(
                    "format.template.unsupported",
                    "",
                    "/formats/hal/success/item/body",
                ),
                answer(
                    "format.template.unsupported",
                    "",
                    "/pagings/halPages/response/body/members/0/value/members/0/name",
                ),
            ],
            "target {target}"
        );
    }

    Ok(())
}

#[test]
fn every_validator_target_refuses_ignored_and_kept_unknown_keys() -> TestResult {
    let ir = golden_ir("agreement", "agreement")?;

    for target in VALIDATOR_TARGETS {
        let mut refusals =
            refusals_of_generating(target, &ir, &LinkSet::default(), &["validators"])?;

        // The recorded contract also holds schema forms these targets wait for.
        refusals.retain(|refusal| refusal.operation.is_some());

        assert_eq!(
            answers_of(&refusals),
            [
                answer(
                    "unknownKeys.ignore.unsupported",
                    "echoIgnoreKeys",
                    "/operations/6/input/schema/unknownKeys/policy",
                ),
                answer(
                    "unknownKeys.keep.unsupported",
                    "echoKeepKeys",
                    "/operations/8/input/schema/unknownKeys/policy",
                ),
            ],
            "target {target}"
        );
    }

    Ok(())
}
