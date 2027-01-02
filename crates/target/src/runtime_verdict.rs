//! Whether an installed runtime package serves the code of a generator: the generator's version
//! does, and so does a later patch of the same `major.minor`.

use seampact_js::js_number_of_text;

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

/// The runtime versions a refusal says the generator writes for: `<major>.<minor>.x` of a release,
/// else the generator's version itself.
#[must_use]
pub fn written_for_versions(generator_version: &str) -> String {
    release_version(generator_version).map_or_else(
        || generator_version.to_owned(),
        |release| format!("{}.{}.x", release.major, release.minor),
    )
}

#[cfg(test)]
mod tests {
    use super::{RuntimeVerdict, runtime_verdict, written_for_versions};

    #[test]
    fn a_version_that_is_no_release_is_of_another_minor() {
        assert_eq!(
            runtime_verdict("1.4.2-beta.1", "1.4.2"),
            RuntimeVerdict::OtherMinor
        );
        assert_eq!(runtime_verdict("1.4", "1.4.2"), RuntimeVerdict::OtherMinor);
        assert_eq!(
            runtime_verdict("1.4.2", "1.4.2.0"),
            RuntimeVerdict::OtherMinor
        );
        assert_eq!(
            runtime_verdict("1.04.2", "1.4.2"),
            RuntimeVerdict::OtherMinor
        );
        assert_eq!(
            runtime_verdict("1.4.2-beta.1", "1.4.2-beta.1"),
            RuntimeVerdict::Serves
        );
    }

    #[test]
    fn compares_patches_as_numbers() {
        assert_eq!(runtime_verdict("1.4.10", "1.4.9"), RuntimeVerdict::Serves);
        assert_eq!(
            runtime_verdict("1.4.9", "1.4.10"),
            RuntimeVerdict::OlderPatch
        );
        assert_eq!(
            runtime_verdict("1.4.99999999999999999999", "1.4.99999999999999999998"),
            RuntimeVerdict::Serves
        );
    }

    #[test]
    fn a_minor_below_1_0_is_another_line_of_generated_code() {
        assert_eq!(runtime_verdict("0.1.4", "0.1.0"), RuntimeVerdict::Serves);
        assert_eq!(
            runtime_verdict("0.2.0", "0.1.0"),
            RuntimeVerdict::OtherMinor
        );
        assert_eq!(
            runtime_verdict("0.1.9", "0.2.0"),
            RuntimeVerdict::OtherMinor
        );
        assert_eq!(written_for_versions("0.1.0"), "0.1.x");
    }

    #[test]
    fn writes_for_the_minor_of_a_release_and_for_a_prerelease_itself() {
        assert_eq!(written_for_versions("1.4.2"), "1.4.x");
        assert_eq!(written_for_versions("2.0.0-alpha.1"), "2.0.0-alpha.1");
    }
}
