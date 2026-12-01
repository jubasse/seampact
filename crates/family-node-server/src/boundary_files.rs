//! The files of a Node server boundary.

use seampact_target::GenerateWarning;

/// The artefact of a target that generates its own validators when its entry gives no
/// `validators` link.
pub const OWN_VALIDATORS_ARTEFACT: &str = "validators";

const MODULE_EXTENSION: &str = ".ts";

/// The path of the module `module`, relative to the output root.
#[must_use]
pub fn module_file(module: &str) -> String {
    format!("{module}{MODULE_EXTENSION}")
}

/// The warning for a target whose own validators are listed while a validators link is given.
#[must_use]
pub fn ignored_validators_artefact() -> GenerateWarning {
    GenerateWarning {
        code: "validators.artefact.ignored".to_owned(),
        message: format!(
            "The '{OWN_VALIDATORS_ARTEFACT}' artefact is listed and a validators link is given: the linked validators are used and none are written."
        ),
        fix: format!(
            "Drop '{OWN_VALIDATORS_ARTEFACT}' from the artefacts, or drop the validators link to write the target's own validators."
        ),
        operation: None,
        member: None,
    }
}
