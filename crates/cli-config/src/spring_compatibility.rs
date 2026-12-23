//! The checks of an app's Spring Boot entries against the modules its build tool resolved: the
//! runtime, Spring Boot and Spring Security.

use seampact_json::{JsonObject, JsonValue, object_of, stringify_json};
use seampact_target::{
    CodeLanguage, CompatibilityKey, CompatibilityMatrix, FrameworkSupport, Generator,
};

use crate::check_level::MatrixCheckLevel;
use crate::compatibility_check::{
    CompatibilityOutcome, EntryTarget, check_allow_untested, check_framework_version,
    majors_text_of,
};
use crate::installed_modules::{InstalledModules, JvmModule, listed_coordinates};
use crate::installed_version::InstalledVersion;
use crate::{CliProblem, TargetEntrySettings, entry_where, located_problem};

const SPRING_SECURITY_OPTION: &str = "springSecurity";

const MATCHERS_MEMBER: &str = "matchers";

/// The framework the matrix records for a Spring Boot target; `None` for any other target.
pub(crate) fn spring_boot_support<'matrix>(
    target: &dyn Generator,
    matrix: &'matrix CompatibilityMatrix,
) -> Option<&'matrix FrameworkSupport> {
    let Some(CompatibilityKey::Native {
        language: CodeLanguage::Java,
        package,
    }) = target.metadata().compatibility
    else {
        return None;
    };

    matrix
        .jvm_targets
        .iter()
        .find(|record| record.package == package)
        .map(|record| &record.framework)
        .filter(|framework| framework.package == JvmModule::SpringBoot.coordinates())
}

/// Checks the Spring Boot entries of `targets`; an app without one finds nothing, whatever
/// `installed` holds.
///
/// Without `installed` nothing is known of the classpath, so one warning names what is not
/// checked.
pub(crate) fn check_spring_entries(
    targets: &[EntryTarget<'_>],
    installed: Option<&InstalledModules>,
    level: MatrixCheckLevel,
    matrix: &CompatibilityMatrix,
) -> CompatibilityOutcome {
    let mut outcome = CompatibilityOutcome::default();
    let spring_entries: Vec<(&EntryTarget<'_>, &FrameworkSupport)> = targets
        .iter()
        .filter_map(|each| spring_boot_support(each.target, matrix).map(|support| (each, support)))
        .collect();
    let Some((first, _)) = spring_entries.first() else {
        return outcome;
    };
    let entry_locations: Vec<String> = spring_entries
        .iter()
        .map(|(each, _)| entry_where(&each.entry.settings.id, None))
        .collect();
    let app_location = entry_locations.join(", ");

    for (each, framework) in &spring_entries {
        check_allow_untested(&each.entry.settings, framework, &[], &mut outcome);
    }

    let Some(installed) = installed else {
        outcome
            .warnings
            .push(installed_not_given_warning(app_location));

        return outcome;
    };

    outcome
        .problems
        .extend(runtime_problem(installed, first.target, app_location));

    for (each, framework) in &spring_entries {
        let entry = &each.entry.settings;

        match spring_boot_version(entry, framework, installed) {
            Ok(version) => {
                check_framework_version(entry, framework, &version, level, &mut outcome);
            }
            Err(problem) => outcome.problems.push(*problem),
        }

        outcome
            .problems
            .extend(spring_security_problem(entry, installed));
    }

    outcome
}

/// The options `each` generates with: a Spring Boot entry that leaves `springSecurity` out gets it
/// off when `installed` holds no Spring Security, whose beans would not compile.
#[must_use]
pub fn options_with_spring_security_default(
    each: &EntryTarget<'_>,
    installed: Option<&InstalledModules>,
    matrix: &CompatibilityMatrix,
) -> Option<JsonValue> {
    let written = each.entry.settings.options.clone();
    let is_absent = installed
        .is_some_and(|installed| installed.version_of(JvmModule::SpringSecurityWeb).is_none());

    if !is_absent || spring_boot_support(each.target, matrix).is_none() {
        return written;
    }

    let mut options = match written {
        None => JsonObject::new(),
        Some(JsonValue::Object(options)) => options,
        // The target refuses options that are no object.
        other => return other,
    };

    if !options.contains_key(SPRING_SECURITY_OPTION) {
        options.insert(SPRING_SECURITY_OPTION.to_owned(), JsonValue::Bool(false));
    }

    Some(JsonValue::Object(options))
}

fn installed_not_given_warning(location: String) -> CliProblem {
    located_problem(
        "config.matrix.installed-not-given",
        format!(
            "The run was given no installed versions, so {} and {} are not checked, and the Spring Security beans are generated unless 'springSecurity' is false.",
            JvmModule::SpringBoot.coordinates(),
            JvmModule::SpringRuntime.coordinates()
        ),
        &format!(
            "Pass `--installed <group:artifact>=<version>` for each of these the compile classpath of the generated code holds: {}.",
            listed_coordinates()
        ),
        location,
    )
}

fn spring_boot_version(
    entry: &TargetEntrySettings,
    framework: &FrameworkSupport,
    installed: &InstalledModules,
) -> Result<InstalledVersion, Box<CliProblem>> {
    let refused = |message: String, fix: &str| {
        Box::new(located_problem(
            "framework.version.unresolved",
            message,
            fix,
            entry_where(&entry.id, None),
        ))
    };
    let coordinates = JvmModule::SpringBoot.coordinates();
    let tested_majors = majors_text_of(framework);
    let Some(version) = installed.version_of(JvmModule::SpringBoot) else {
        return Err(refused(
            format!(
                "The compile classpath resolves no {coordinates}, so the target '{}' cannot check the Spring Boot version it generates for.",
                entry.use_name
            ),
            &format!(
                "Add Spring Boot {tested_majors} to the app's dependencies (the Spring Boot plugin's starters, or its BOM and spring-boot-starter-webmvc)."
            ),
        ));
    };
    let digits: String = version.chars().take_while(char::is_ascii_digit).collect();
    let major = digits.parse::<u64>().map_err(|_unreadable| {
        refused(
            format!(
                "The compile classpath resolves {coordinates} '{version}', a version whose major the compatibility check cannot read."
            ),
            &format!("Depend on a released {coordinates} version, major {tested_majors}."),
        )
    })?;

    Ok(InstalledVersion {
        package_name: coordinates.to_owned(),
        version: version.to_owned(),
        major,
    })
}

/// The refusal of `springSecurity` written on without the module its beans, or its matchers
/// customizer, compile against.
fn spring_security_problem(
    entry: &TargetEntrySettings,
    installed: &InstalledModules,
) -> Option<CliProblem> {
    let option = object_of(entry.options.as_ref())?.get(SPRING_SECURITY_OPTION)?;
    let members = object_of(Some(option));
    let is_on = *option == JsonValue::Bool(true) || members.is_some();
    let has_matchers =
        members.and_then(|members| members.get(MATCHERS_MEMBER)) == Some(&JsonValue::Bool(true));

    if is_on && installed.version_of(JvmModule::SpringSecurityWeb).is_none() {
        return Some(located_problem(
            "options.springSecurity.unavailable",
            format!(
                "The option 'springSecurity' is {}, but the compile classpath resolves no {}, so the Spring Security beans would not compile.",
                stringify_json(option),
                JvmModule::SpringSecurityWeb.coordinates()
            ),
            "Add spring-boot-starter-security to the app's dependencies, or set 'springSecurity' to false.",
            entry_where(&entry.id, None),
        ));
    }

    if has_matchers
        && installed
            .version_of(JvmModule::SpringSecurityConfig)
            .is_none()
    {
        return Some(located_problem(
            "options.springSecurity.matchers.unavailable",
            format!(
                "The option 'springSecurity' is {}, but the compile classpath resolves no {}, so the matchers customizer would not compile.",
                stringify_json(option),
                JvmModule::SpringSecurityConfig.coordinates()
            ),
            "Add spring-boot-starter-security to the app's dependencies, or set 'springSecurity' to true.",
            entry_where(&entry.id, None),
        ));
    }

    None
}

/// The refusal of the installed runtime, `None` when it serves the code `target` generates: the
/// same version does, and so does a later patch of the same `major.minor`.
fn runtime_problem(
    installed: &InstalledModules,
    target: &dyn Generator,
    location: String,
) -> Option<CliProblem> {
    let runtime = JvmModule::SpringRuntime.coordinates();
    let generator_version = target.metadata().version;
    let generator = format!("`{} {generator_version}`", target.metadata().id);
    let install = format!("declare the dependency `{runtime}:{generator_version}`");
    let Some(version) = installed.version_of(JvmModule::SpringRuntime) else {
        return Some(located_problem(
            "runtime.missing",
            format!(
                "{generator} generates code that imports `{runtime}`, which this app does not install."
            ),
            &format!("Install it at the generator's version: {install}."),
            location,
        ));
    };

    if version == generator_version {
        return None;
    }

    let generator_release = release_numbers(generator_version);
    let same_minor_patches = release_numbers(version)
        .zip(generator_release)
        .filter(|(runtime, generator)| runtime.major_minor == generator.major_minor)
        .map(|(runtime, generator)| (runtime.patch, generator.patch));

    let (message, fix) = match same_minor_patches {
        Some((runtime_patch, generator_patch)) if runtime_patch >= generator_patch => return None,
        Some(_) => (
            format!("`{runtime} {version}` is older than the generator, {generator}."),
            format!("Install the runtime at `{generator_version}` or a later patch: {install}."),
        ),
        None => {
            let written_for = generator_release.map_or_else(
                || generator_version.to_owned(),
                |release| {
                    let (major, minor) = release.major_minor;

                    format!("{major}.{minor}.x")
                },
            );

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

/// The numbers of a release version.
#[derive(Clone, Copy)]
struct ReleaseNumbers {
    major_minor: (u64, u64),
    patch: u64,
}

/// The numbers of `<major>.<minor>.<patch>`; `None` for a prerelease or any other text.
fn release_numbers(version: &str) -> Option<ReleaseNumbers> {
    let numbers: Vec<u64> = version
        .split('.')
        .map(|part| {
            part.chars()
                .all(|character| character.is_ascii_digit())
                .then(|| part.parse().ok())
                .flatten()
        })
        .collect::<Option<_>>()?;
    let [major, minor, patch] = numbers.as_slice() else {
        return None;
    };

    Some(ReleaseNumbers {
        major_minor: (*major, *minor),
        patch: *patch,
    })
}
