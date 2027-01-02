//! The refusals of the runtime package an app installed for the code of a native target, in the
//! words every ecosystem shares.

use seampact_target::{Generator, RuntimeVerdict, runtime_verdict, written_for_versions};

use crate::{CliProblem, located_problem};

/// The code of an installed runtime whose version cannot be read.
pub(crate) const UNREADABLE_CODE: &str = "config.matrix.version-unreadable";

/// The refusal of a run whose app does not install `runtime`, which `install` adds.
pub(crate) fn runtime_missing_problem(
    runtime: &str,
    target: &dyn Generator,
    install: &str,
    location: String,
) -> CliProblem {
    located_problem(
        "runtime.missing",
        format!(
            "{} generates code that imports `{runtime}`, which this app does not install.",
            generator_of(target)
        ),
        &format!("Install it at the generator's version: {install}."),
        location,
    )
}

/// The refusal of the installed `version` of `runtime`, `None` when it serves the code `target`
/// generates.
pub(crate) fn runtime_version_problem(
    runtime: &str,
    version: &str,
    target: &dyn Generator,
    install: &str,
    location: String,
) -> Option<CliProblem> {
    let generator_version = target.metadata().version;
    let generator = generator_of(target);
    let (message, fix) = match runtime_verdict(version, generator_version) {
        RuntimeVerdict::Serves => return None,
        RuntimeVerdict::OlderPatch => (
            format!("`{runtime} {version}` is older than the generator, {generator}."),
            format!("Install the runtime at `{generator_version}` or a later patch: {install}."),
        ),
        RuntimeVerdict::OtherMinor => {
            let written_for = written_for_versions(generator_version);

            (
                format!(
                    "`{runtime} {version}` is installed, {generator} generates for `{written_for}`."
                ),
                format!(
                    "Install the runtime at the generator's version ({install}), or move the generator to the runtime's version, `{version}`."
                ),
            )
        }
    };

    Some(located_problem(
        "runtime.version-mismatch",
        message,
        &fix,
        location,
    ))
}

fn generator_of(target: &dyn Generator) -> String {
    let metadata = target.metadata();

    format!("`{} {}`", metadata.id, metadata.version)
}
