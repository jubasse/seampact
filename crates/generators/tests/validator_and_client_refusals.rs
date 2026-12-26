//! What the validator and client targets refuse by name: a recorded contract generated through
//! the registry.

mod support;

use seampact_target::LinkSet;
use seampact_target_testing::{TestResult, golden_ir};
use support::{answer, answers_of, refusals_of_generating};

const VALIDATOR_TARGETS: [&str; 3] = ["zod", "yup", "class-validator"];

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
