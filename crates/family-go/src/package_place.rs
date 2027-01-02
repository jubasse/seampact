//! Where the package of an api goes: its name, and the output path the `go` command must not skip (ADR 0032 "The
//! generated tree").

use crate::refusal_code::{OUT_PACKAGE_UNSUPPORTED, PACKAGE_NAME_UNSUPPORTED};
use seampact_diagnostics::InternalError;
use seampact_ir::ContractIr;
use seampact_json::JsonObject;
use seampact_naming::{Language, Role, is_reserved};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure, refusal_code};

pub(crate) const PACKAGE_OPTION: &str = "package";
const OUT_OPTION: &str = "out";

/// The name of the package of the api of `ir`: the option `package`, else the api's segments joined. None when it is
/// refused.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the list of reserved words cannot be read.
pub fn package_name(
    ir: &ContractIr,
    options: &JsonObject,
    refusals: &mut Refusals,
) -> Result<Option<String>, TargetFailure> {
    let at = IrLocation::root().below(&[PACKAGE_OPTION]);
    let name = match options.get(PACKAGE_OPTION) {
        None => ir.api.name.segments.concat(),
        Some(written) => {
            let Some(text) = written.as_text() else {
                refusals.add(
                    refusal_code::OPTIONS_INVALID,
                    "The option 'package' is not a text.".to_owned(),
                    "Write the name of a Go package, such as `tasks`.",
                    &at,
                );

                return Ok(None);
            };

            text.to_owned()
        }
    };

    let is_keyword = is_reserved(&name, Language::Go, Role::Schema)
        .map_err(|error| InternalError::new(error.to_string()))?;

    if is_keyword || !is_package_identifier(&name) {
        refusals.add(
            PACKAGE_NAME_UNSUPPORTED,
            format!(
                "'{name}' is no name of a Go package: it is a keyword, `main`, `_`, or not letters, digits and `_` after a first letter or `_`."
            ),
            "Set the option `package` to another name.",
            &at,
        );

        return Ok(None);
    }

    Ok(Some(name))
}

fn is_package_identifier(name: &str) -> bool {
    let starts_well = name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_');

    starts_well
        && name != "_"
        && name != "main"
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// Refuses the output path `path_below_module`, written with `/` from the directory of `go.mod`, when `./...` skips one
/// of its elements; true when it is refused.
pub fn refuse_skipped_output_path(path_below_module: &str, refusals: &mut Refusals) -> bool {
    let skipped = path_below_module.split('/').find(|element| {
        let is_hidden = element.starts_with('.') && *element != "." && *element != "..";

        is_hidden || element.starts_with('_') || matches!(*element, "testdata" | "vendor")
    });

    let Some(element) = skipped else {
        return false;
    };

    refusals.add(
        OUT_PACKAGE_UNSUPPORTED,
        format!(
            "The output path '{path_below_module}' holds '{element}', which `go vet ./...` and `go test ./...` skip."
        ),
        "Write the package elsewhere, such as `outDir: internal/generated`.",
        &IrLocation::root().below(&[OUT_OPTION]),
    );

    true
}
