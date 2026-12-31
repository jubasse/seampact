//! The generation of the `tasks` reference contract by a PHP target, its refusals reduced to codes.

use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator};
use seampact_target_testing::{TestResult, reference_ir, refusals_of};

pub fn generate_tasks(
    generator: &dyn Generator,
    options: Option<&JsonValue>,
) -> TestResult<Result<Generated, Vec<String>>> {
    let ir = reference_ir("tasks")?;
    let defaults = ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ]);
    let outcome = generator.generate(
        &GenerateRequest::new(&ir)
            .with_artefacts(&defaults)
            .with_options(options)
            .with_output_namespace(Some("App\\Tasks")),
    );

    match outcome {
        Ok(generated) => Ok(Ok(generated)),
        Err(failure) => Ok(Err(refusals_of(failure)?
            .into_iter()
            .map(|refusal| refusal.code)
            .collect())),
    }
}
