//! The checks of an app's Python entries against the distributions the launcher found installed:
//! the framework, its companions and the seampact runtime.

use seampact_diagnostics::InternalError;
use seampact_target::{
    CodeLanguage, CompatibilityKey, CompatibilityMatrix, Generator, PythonFrameworkSupport,
    PythonTargetCompatibility, PythonVersionUnit,
};

use crate::check_level::MatrixCheckLevel;
use crate::compatibility_check::{
    CompatibilityOutcome, EntryTarget, InstalledMinor, TestedSubject, TestedUnit,
    allowed_tested_warnings, below_floor_problem, foreign_framework_problems, is_below_floor,
    report_at_level, untested_problem,
};
use crate::installed_modules::{InstalledModules, PythonDistribution};
use crate::installed_runtime::{runtime_missing_problem, runtime_version_problem};
use crate::installed_version::major_minor_of;
use crate::{CliProblem, TargetEntrySettings, entry_where, located_problem};

const UNRESOLVED_CODE: &str = "framework.version.unresolved";

/// The record the matrix holds for a Python target; `None` for any other target.
pub(crate) fn python_support<'matrix>(
    target: &dyn Generator,
    matrix: &'matrix CompatibilityMatrix,
) -> Option<&'matrix PythonTargetCompatibility> {
    let Some(CompatibilityKey::Native {
        language: CodeLanguage::Python,
        package,
    }) = target.metadata().compatibility
    else {
        return None;
    };

    matrix
        .python_targets
        .iter()
        .find(|record| record.package == package)
}

/// Checks the Python entries of `targets`; an app without one finds nothing, whatever `installed`
/// holds.
///
/// Without a distribution in `installed` nothing is known of the environment, so one warning says
/// so.
///
/// # Errors
///
/// [`InternalError`] when the matrix names a distribution `--installed` reads no version of.
pub(crate) fn check_python_entries(
    targets: &[EntryTarget<'_>],
    installed: Option<&InstalledModules>,
    level: MatrixCheckLevel,
    matrix: &CompatibilityMatrix,
) -> Result<CompatibilityOutcome, InternalError> {
    let mut outcome = CompatibilityOutcome::default();
    let python_entries: Vec<(&EntryTarget<'_>, &PythonTargetCompatibility)> = targets
        .iter()
        .filter_map(|each| python_support(each.target, matrix).map(|record| (each, record)))
        .collect();

    if python_entries.is_empty() {
        return Ok(outcome);
    }

    for (each, record) in &python_entries {
        check_allow_untested_items(&each.entry.settings, record, &mut outcome);
    }

    let Some(installed) = installed.filter(|installed| installed.holds_python_distribution())
    else {
        let locations: Vec<String> = python_entries
            .iter()
            .map(|(each, _)| entry_where(&each.entry.settings.id, None))
            .collect();

        outcome
            .warnings
            .push(installed_not_given_warning(locations.join(", ")));

        return Ok(outcome);
    };

    for (each, record) in &python_entries {
        for framework in frameworks_of(record) {
            let version = installed.version_of(distribution_of(&framework.package)?);

            check_framework(
                &each.entry.settings,
                framework,
                version,
                level,
                &mut outcome,
            );
        }

        let problem = runtime_problem(each, record, installed)?;

        outcome.problems.extend(problem);
    }

    Ok(outcome)
}

/// The framework of a target, then its companions.
fn frameworks_of(
    record: &PythonTargetCompatibility,
) -> impl Iterator<Item = &PythonFrameworkSupport> {
    std::iter::once(&record.framework).chain(&record.companions)
}

/// The distribution `package` of the matrix, with or without its `pypi:`.
fn distribution_of(package: &str) -> Result<PythonDistribution, InternalError> {
    let name = package.strip_prefix("pypi:").unwrap_or(package);

    PythonDistribution::from_name(name).ok_or_else(|| {
        InternalError::new(format!(
            "the matrix names the distribution {package}, which `--installed` reads no version of"
        ))
    })
}

fn check_allow_untested_items(
    entry: &TargetEntrySettings,
    record: &PythonTargetCompatibility,
    outcome: &mut CompatibilityOutcome,
) {
    let known_ids: Vec<&str> = frameworks_of(record)
        .map(|framework| framework.id.as_str())
        .collect();
    let tested_items: Vec<String> = frameworks_of(record)
        .flat_map(|framework| {
            framework
                .tested
                .iter()
                .map(|unit| format!("{}@{unit}", framework.id))
        })
        .collect();

    outcome.problems.extend(foreign_framework_problems(
        entry,
        &known_ids,
        &record.framework.id,
        TestedUnit::Version,
        &entry.allow_untested,
    ));
    outcome.warnings.extend(allowed_tested_warnings(
        entry,
        &tested_items,
        TestedUnit::Version,
        &entry.allow_untested,
    ));
}

fn installed_not_given_warning(location: String) -> CliProblem {
    located_problem(
        "config.matrix.installed-not-given",
        "The run was given no installed Python distributions, so the Python frameworks and the seampact runtime are not checked.".to_owned(),
        "Run it through the `seampact` command of the `seampact-compiler` package, installed in the app's environment, which passes `--installed pypi:<name>=<version>`.",
        location,
    )
}

/// Checks the installed `version` of `framework`, `None` when the environment does not hold it.
fn check_framework(
    entry: &TargetEntrySettings,
    framework: &PythonFrameworkSupport,
    version: Option<&str>,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    let refused = |message: String, fix: String| {
        located_problem(UNRESOLVED_CODE, message, &fix, entry_where(&entry.id, None))
    };
    let PythonFrameworkSupport { id, package, .. } = framework;
    let tested = framework.tested.join(", ");

    let Some(version) = version else {
        outcome.problems.push(refused(
            format!(
                "{package} is not installed, and the target '{}' generates for it, so its version cannot be checked.",
                entry.use_name
            ),
            format!("Install {package} in the app, {id} {tested}, then run seampact again."),
        ));

        return;
    };
    let Some((major, minor)) = major_minor_of(version) else {
        outcome.problems.push(refused(
            format!(
                "{package} '{version}' is installed, a version whose major and minor the compatibility check cannot read."
            ),
            format!("Install a released {package} version, {id} {tested}."),
        ));

        return;
    };
    let unit = match framework.unit {
        PythonVersionUnit::Major => major.to_string(),
        PythonVersionUnit::Minor => format!("{major}.{minor}"),
    };

    if let Some(incompatible) = framework.incompatible.iter().find(|row| row.unit == unit) {
        outcome.problems.push(located_problem(
            "config.matrix.incompatible",
            format!(
                "{package} {version} is installed, and the target '{}' does not work on {id} {unit}: {}",
                entry.use_name, incompatible.reason
            ),
            &format!("Install a version of {package} the target is tested on: {tested}."),
            entry_where(&entry.id, None),
        ));

        return;
    }

    if is_below_floor(major, InstalledMinor::Known(minor), &framework.floor) {
        outcome.problems.push(below_floor_problem(
            entry,
            id,
            package,
            version,
            &framework.floor,
            &format!("{id} {tested}"),
        ));

        return;
    }

    if let Some(tested_minors) = untested_minors(framework, major, minor) {
        let problem = untested_minor_problem(entry, framework, version, tested_minors);

        report_at_level(problem, level, outcome);

        return;
    }

    let allow_item = format!("{id}@{unit}");

    if framework.tested.contains(&unit) || entry.allow_untested.contains(&allow_item) {
        return;
    }

    let subject = TestedSubject {
        id,
        tested: &framework.tested,
        unit: TestedUnit::Version,
    };
    let problem = untested_problem(entry, &subject, package, version, &allow_item);

    report_at_level(problem, level, outcome);
}

/// The tested minors `major`.`minor` is outside of, within a tested major of a framework checked
/// by major.
fn untested_minors(
    framework: &PythonFrameworkSupport,
    major: u64,
    minor: u64,
) -> Option<&[String]> {
    let tested_minors = framework.tested_minors.as_deref()?;
    let is_within_tested_major =
        framework.unit == PythonVersionUnit::Major && framework.tested.contains(&major.to_string());

    if !is_within_tested_major || tested_minors.contains(&format!("{major}.{minor}")) {
        return None;
    }

    Some(tested_minors)
}

fn untested_minor_problem(
    entry: &TargetEntrySettings,
    framework: &PythonFrameworkSupport,
    version: &str,
    tested_minors: &[String],
) -> CliProblem {
    let PythonFrameworkSupport { id, package, .. } = framework;
    let tested = tested_minors.join(", ");

    located_problem(
        "config.matrix.untested-minor",
        format!(
            "{package} {version} is installed, and the target '{}' is tested on {id} {tested} only, so this minor is untested.",
            entry.use_name
        ),
        &format!(
            "Install a tested minor of {package} ({tested}), or keep this one knowing it is untested."
        ),
        entry_where(&entry.id, None),
    )
}

/// The refusal of the runtime of the entry's target: its distribution and the shared one, whose
/// value is the runtime's `RUNTIME_VERSION` constant.
fn runtime_problem(
    each: &EntryTarget<'_>,
    record: &PythonTargetCompatibility,
    installed: &InstalledModules,
) -> Result<Option<CliProblem>, InternalError> {
    let target_runtime = distribution_of(&record.package)?;
    let location = entry_where(&each.entry.settings.id, None);
    let install = format!(
        "`pip install {}=={}`",
        target_runtime.name(),
        each.target.metadata().version
    );
    let shared = PythonDistribution::SeampactCodegen;

    if installed.version_of(target_runtime).is_none() {
        return Ok(Some(runtime_missing_problem(
            target_runtime.name(),
            each.target,
            &install,
            location,
        )));
    }

    let Some(version) = installed.version_of(shared) else {
        return Ok(Some(runtime_missing_problem(
            shared.name(),
            each.target,
            &install,
            location,
        )));
    };

    Ok(runtime_version_problem(
        shared.name(),
        version,
        each.target,
        &install,
        location,
    ))
}
