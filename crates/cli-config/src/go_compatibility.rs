//! The checks of the Go entries against what the `go.mod` that covers their output directory
//! requires.

use seampact_target::{CodeLanguage, CompatibilityKey, Generator};

use crate::compatibility_check::EntryTarget;
use crate::go_module::GoModule;
use crate::installed_runtime::{UNREADABLE_CODE, runtime_missing_problem, runtime_version_problem};
use crate::{CliProblem, entry_where, located_problem};

/// The module of the core of the runtime, which generated code imports beside its adapter.
const CORE_MODULE: &str = "github.com/jubasse/seampact/go/seampact";

/// The refusal of the runtime of each Go entry of `targets` whose app does not build on it.
///
/// An entry without a readable `go.mod` gets none here: its import path cannot be read either,
/// and reading it refuses the entry.
pub(crate) fn check_go_entries(targets: &[EntryTarget<'_>]) -> Vec<CliProblem> {
    targets.iter().filter_map(runtime_problem).collect()
}

/// The adapter module the code of `target` imports, when it generates Go.
fn adapter_of(target: &dyn Generator) -> Option<&'static str> {
    match target.metadata().compatibility {
        Some(CompatibilityKey::Native {
            language: CodeLanguage::Go,
            package,
        }) => Some(package),
        _ => None,
    }
}

fn runtime_problem(each: &EntryTarget<'_>) -> Option<CliProblem> {
    let adapter = adapter_of(each.target)?;
    let Ok(Some(module)) = GoModule::covering(&each.entry.root) else {
        return None;
    };
    let version = each.target.metadata().version;
    let go_get = format!("`go get {adapter}@v{version} {CORE_MODULE}@v{version}`");
    let location = || entry_where(&each.entry.settings.id, None);

    [adapter, CORE_MODULE]
        .into_iter()
        .find_map(|runtime| match module.version_of(runtime) {
            Ok(None) => Some(runtime_missing_problem(
                runtime,
                each.target,
                &go_get,
                location(),
            )),
            Ok(Some(installed)) => {
                runtime_version_problem(runtime, &installed, each.target, &go_get, location())
            }
            Err(error) => Some(located_problem(
                UNREADABLE_CODE,
                format!("The version of the installed runtime '{runtime}' cannot be read: {error}."),
                &format!(
                    "Repair the directory a `replace` or `go.work` names for it, or require a release: {go_get}."
                ),
                location(),
            )),
        })
}
