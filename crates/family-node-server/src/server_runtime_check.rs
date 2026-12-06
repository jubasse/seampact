//! The generate-time check of the runtime package: the runtime installed for the entry's output
//! directory compared with the generator's full version. The runtime serves code of its own
//! `major.minor` from a generator at its patch or an earlier one.
//!
//! The run planning reads the installed version, so this check does no file I/O.

use seampact_diagnostics::InternalError;
use seampact_js::js_number_of_text;
use seampact_json::JsonValue;
use seampact_target::{InstalledRuntimes, Refusal, TargetFailure};

use crate::refusal_code;

/// The package the generated code of every Node server target imports its runtime from.
pub const SERVER_RUNTIME_PACKAGE: &str = "@seampact/server-runtime";

/// The target package that generates, as its refusals name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeGenerator<'package> {
    /// The package's name.
    pub package_name: &'package str,
    /// The package's full version.
    pub package_version: &'package str,
}

/// What an installed runtime version means for a generator's version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeVerdict {
    /// The runtime serves the generator's code.
    Serves,
    /// The runtime is of another `major.minor`, or a version that is no release.
    OtherMinor,
    /// The runtime is of the generator's `major.minor` at an earlier patch.
    OlderPatch,
}

/// The refusals of the runtime installed for the entry; none when it serves the generator's code.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the run planning did not read the runtime package, or read a
/// `version` that is not text.
pub fn server_runtime_refusals(
    installed_runtimes: &InstalledRuntimes,
    generator: &RuntimeGenerator<'_>,
) -> Result<Vec<Refusal>, TargetFailure> {
    let installed = match installed_runtimes.written(SERVER_RUNTIME_PACKAGE) {
        None => {
            return Err(InternalError::new(format!(
                "the run planning did not read the installed {SERVER_RUNTIME_PACKAGE}; the target must list it in its runtime packages"
            ))
            .into());
        }
        Some(JsonValue::Null) => return Ok(vec![runtime_missing(generator)]),
        Some(JsonValue::String(version)) => version,
        Some(_) => {
            return Err(InternalError::new(format!(
                "the installed {SERVER_RUNTIME_PACKAGE} writes a version that is not text; reinstall {SERVER_RUNTIME_PACKAGE}"
            ))
            .into());
        }
    };

    let verdict = runtime_verdict(installed, generator.package_version);

    Ok(match verdict {
        RuntimeVerdict::Serves => Vec::new(),
        RuntimeVerdict::OlderPatch => vec![older_runtime_patch(installed, generator)],
        RuntimeVerdict::OtherMinor => vec![other_runtime_minor(installed, generator)],
    })
}

/// A release version's three numbers, as written.
struct ReleaseVersion<'text> {
    major: &'text str,
    minor: &'text str,
    patch: &'text str,
}

// `^(\d+)\.(\d+)\.(\d+)$`
fn release_version(text: &str) -> Option<ReleaseVersion<'_>> {
    let mut numbers = text.split('.');
    let (major, minor, patch) = (numbers.next()?, numbers.next()?, numbers.next()?);

    if numbers.next().is_some() {
        return None;
    }

    let is_number = |number: &str| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());

    (is_number(major) && is_number(minor) && is_number(patch)).then_some(ReleaseVersion {
        major,
        minor,
        patch,
    })
}

/// Whether the runtime of `installed_version` serves the code of `generator_version`.
#[must_use]
pub fn runtime_verdict(installed_version: &str, generator_version: &str) -> RuntimeVerdict {
    if installed_version == generator_version {
        return RuntimeVerdict::Serves;
    }

    let (Some(installed), Some(generator)) = (
        release_version(installed_version),
        release_version(generator_version),
    ) else {
        return RuntimeVerdict::OtherMinor;
    };

    if installed.major != generator.major || installed.minor != generator.minor {
        return RuntimeVerdict::OtherMinor;
    }

    if js_number_of_text(installed.patch) >= js_number_of_text(generator.patch) {
        RuntimeVerdict::Serves
    } else {
        RuntimeVerdict::OlderPatch
    }
}

fn install_line(version: &str) -> String {
    format!("`npm install {SERVER_RUNTIME_PACKAGE}@{version}`")
}

fn runtime_missing(generator: &RuntimeGenerator<'_>) -> Refusal {
    Refusal::new(
        refusal_code::RUNTIME_MISSING,
        format!(
            "`{} {}` generates code that imports `{SERVER_RUNTIME_PACKAGE}`, which this app does not install.",
            generator.package_name, generator.package_version
        ),
        format!(
            "Install it as a production dependency at the generator's version: {}.",
            install_line(generator.package_version)
        ),
    )
}

fn other_runtime_minor(installed: &str, generator: &RuntimeGenerator<'_>) -> Refusal {
    let written_for = release_version(generator.package_version).map_or_else(
        || generator.package_version.to_owned(),
        |release| format!("{}.{}.x", release.major, release.minor),
    );

    Refusal::new(
        refusal_code::RUNTIME_VERSION_MISMATCH,
        format!(
            "`{SERVER_RUNTIME_PACKAGE} {installed}` is installed, `{} {}` generates for `{written_for}`.",
            generator.package_name, generator.package_version
        ),
        format!(
            "Install the runtime at the generator's version ({}), or move the generator to the runtime's version, `{installed}`.",
            install_line(generator.package_version)
        ),
    )
}

fn older_runtime_patch(installed: &str, generator: &RuntimeGenerator<'_>) -> Refusal {
    Refusal::new(
        refusal_code::RUNTIME_VERSION_MISMATCH,
        format!(
            "`{SERVER_RUNTIME_PACKAGE} {installed}` is older than the generator, `{} {}`.",
            generator.package_name, generator.package_version
        ),
        format!(
            "Install the runtime at `{}` or a later patch: {}.",
            generator.package_version,
            install_line(generator.package_version)
        ),
    )
}

#[cfg(test)]
mod tests;
