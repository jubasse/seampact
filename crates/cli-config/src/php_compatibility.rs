//! The checks of an app's PHP entries against what Composer installed in the project of each
//! output directory: the framework's version and the seampact runtime.

use std::fs;

use seampact_target::{
    CodeLanguage, CompatibilityKey, CompatibilityMatrix, FrameworkSupport, Generator,
    NativeTargetCompatibility,
};

use crate::check_level::MatrixCheckLevel;
use crate::compatibility_check::{
    CompatibilityOutcome, EntryTarget, InstalledMinor, check_allow_untested,
    check_framework_version, majors_text_of,
};
use crate::composer_packages::{
    ComposerInstall, ComposerInstallProblem, ComposerPackage, read_composer_install,
};
use crate::installed_runtime::{runtime_missing_problem, runtime_version_problem};
use crate::installed_version::{InstalledVersion, major_minor_of};
use crate::{CliProblem, TargetEntrySettings, entry_where, located_problem};

/// The package every PHP target's runtime requires, whose constant versions them all.
const SHARED_RUNTIME_PACKAGE: &str = "seampact/codegen";

/// The file of `seampact/codegen` that declares the runtime's version, which the boot check of the
/// generated code compares with (ADR 0025 "Version guards"): a path repository installs the
/// package as `dev-*`, so its Composer version does not say.
const RUNTIME_VERSION_FILE: &str = "runtime/RuntimeVersion.php";

/// What precedes the version on the line declaring it, as the release stamps it.
const RUNTIME_VERSION_DECLARATION: &str = "public const VERSION = '";

const UNRESOLVED_CODE: &str = "framework.version.unresolved";

const UNREADABLE_CODE: &str = "config.matrix.version-unreadable";

/// The record the matrix holds for a PHP target; `None` for any other target.
pub(crate) fn php_support<'matrix>(
    target: &dyn Generator,
    matrix: &'matrix CompatibilityMatrix,
) -> Option<&'matrix NativeTargetCompatibility> {
    let Some(CompatibilityKey::Native {
        language: CodeLanguage::Php,
        package,
    }) = target.metadata().compatibility
    else {
        return None;
    };

    matrix
        .php_targets
        .iter()
        .find(|record| record.package == package)
}

/// Checks the PHP entries of `targets`.
pub(crate) fn check_php_entries(
    targets: &[EntryTarget<'_>],
    level: MatrixCheckLevel,
    matrix: &CompatibilityMatrix,
) -> CompatibilityOutcome {
    let mut outcome = CompatibilityOutcome::default();

    for each in targets {
        let Some(record) = php_support(each.target, matrix) else {
            continue;
        };
        let entry = &each.entry.settings;

        check_allow_untested(entry, &record.framework, &[], &mut outcome);

        match read_composer_install(&each.entry.root) {
            Err(problem) => {
                let refusal = unknown_install_problem(each, &record.framework, problem);

                outcome.problems.push(refusal);
            }
            Ok(install) => {
                check_php_framework(entry, &record.framework, &install, level, &mut outcome);
                outcome
                    .problems
                    .extend(runtime_problem(each, &record.package, &install));
            }
        }
    }

    outcome
}

fn unknown_install_problem(
    each: &EntryTarget<'_>,
    framework: &FrameworkSupport,
    problem: ComposerInstallProblem,
) -> CliProblem {
    let entry = &each.entry.settings;
    let package = &framework.package;
    let majors = majors_text_of(framework);
    let unchecked = format!(
        "so the version of {package}, the framework the target '{}' generates for, cannot be checked",
        entry.use_name
    );
    let (code, message, fix) = match problem {
        ComposerInstallProblem::NoProject => (
            UNRESOLVED_CODE,
            format!(
                "No composer.json is in the entry's output directory ({}) or above it, {unchecked}.",
                each.entry.root
            ),
            format!(
                "Generate inside the app's Composer project, require {package} there, major {majors}, then run `composer install`."
            ),
        ),
        ComposerInstallProblem::NotInstalled {
            composer_file,
            installed_file,
        } => (
            UNRESOLVED_CODE,
            format!(
                "Composer has not installed the packages of {composer_file} ({installed_file} does not exist), {unchecked}."
            ),
            format!("Require {package}, major {majors}, then run `composer install`."),
        ),
        ComposerInstallProblem::Unreadable { file, reason } => (
            UNREADABLE_CODE,
            format!("{file} cannot be read: {reason}, {unchecked}."),
            format!("Repair {file}, then run `composer install`."),
        ),
    };

    located_problem(code, message, &fix, entry_where(&entry.id, None))
}

fn check_php_framework(
    entry: &TargetEntrySettings,
    framework: &FrameworkSupport,
    install: &ComposerInstall,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    let refused = |message: String, fix: String| {
        located_problem(UNRESOLVED_CODE, message, &fix, entry_where(&entry.id, None))
    };
    let package = &framework.package;
    let majors = majors_text_of(framework);
    let Some(installed) = install.package(package) else {
        outcome.problems.push(refused(
            format!(
                "Composer has not installed {package}, the framework the target '{}' generates for, so its version cannot be checked.",
                entry.use_name
            ),
            format!("Require {package} in the app, major {majors}, then run `composer install`."),
        ));

        return;
    };
    let Some((major, minor)) = major_minor_of(&installed.normalized_version) else {
        outcome.problems.push(refused(
            format!(
                "Composer installed {package} '{}', a version whose major the compatibility check cannot read.",
                installed.version
            ),
            format!("Require a released {package} version, major {majors}."),
        ));

        return;
    };
    let version = InstalledVersion {
        package_name: package.clone(),
        version: installed.version.clone(),
        major,
    };

    check_framework_version(
        entry,
        framework,
        &version,
        InstalledMinor::Known(minor),
        level,
        outcome,
    );
}

/// The refusal of the runtime of the entry's target, whose package is `runtime_package`.
fn runtime_problem(
    each: &EntryTarget<'_>,
    runtime_package: &str,
    install: &ComposerInstall,
) -> Option<CliProblem> {
    let location = entry_where(&each.entry.settings.id, None);
    let require = format!(
        "`composer require {runtime_package}:{}`",
        each.target.metadata().version
    );

    for package in [runtime_package, SHARED_RUNTIME_PACKAGE] {
        if install.package(package).is_none() {
            return Some(runtime_missing_problem(
                package,
                each.target,
                &require,
                location,
            ));
        }
    }

    match runtime_constant(install, install.package(SHARED_RUNTIME_PACKAGE)?) {
        Ok(version) => runtime_version_problem(
            SHARED_RUNTIME_PACKAGE,
            &version,
            each.target,
            &require,
            location,
        ),
        Err(reason) => Some(located_problem(
            UNREADABLE_CODE,
            format!(
                "The version of the installed runtime '{SHARED_RUNTIME_PACKAGE}' cannot be read: {reason}."
            ),
            &format!("Reinstall it: `composer reinstall {SHARED_RUNTIME_PACKAGE}`."),
            location,
        )),
    }
}

/// The version the installed `seampact/codegen` declares, or why it cannot be read.
fn runtime_constant(
    install: &ComposerInstall,
    package: &ComposerPackage,
) -> Result<String, String> {
    let Some(directory) = &package.directory else {
        return Err(format!(
            "{} records no `install-path` for it",
            install.installed_file
        ));
    };
    let file = directory.join(RUNTIME_VERSION_FILE);
    let text = fs::read_to_string(&file).map_err(|error| format!("{file}: {error}"))?;

    text.lines()
        .find_map(|line| {
            line.trim_start()
                .strip_prefix(RUNTIME_VERSION_DECLARATION)?
                .strip_suffix("';")
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("{file} declares no VERSION constant"))
}
