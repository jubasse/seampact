//! The files of one api: the modules of `seampact-family-rust`, the router of this crate and the
//! `mod.rs` that names them.

use seampact_family_rust::{
    MODULE_LINTS, RustEntry, contract_module, handlers_module, hooks_module, operations_module,
    read_entry_settings, rules_module, rust_names, schemas_module, validate_module,
};
use seampact_json::JsonObject;
use seampact_plan::server_forms::{Refusals, handler_form_warnings};
use seampact_target::{GenerateInput, Generated, GeneratedFile, Refused, TargetFailure};

use crate::router_module::{REQUEST_VIEW, router_module};
use crate::target::AXUM_ID;

const MODULE_DECLARATIONS: &str = "\
mod contract;
pub mod handlers;
pub mod hooks;
pub mod operations;
pub mod router;
pub mod rules;
pub mod schemas;
mod validate;
";

/// Writes the files of the entry, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// the generator cannot write.
pub(crate) fn generate_axum(
    input: &GenerateInput<'_, JsonObject>,
) -> Result<Generated, TargetFailure> {
    let ir = input.ir;
    let mount = input.mount;
    let mut refusals = Refusals::new(AXUM_ID);
    let unknown_paths = read_entry_settings(
        AXUM_ID,
        &RustEntry {
            options: &input.options,
            artefacts: input.artefacts,
            hook_check: input.hook_check,
            framework_routes: input.framework_routes,
        },
        &mut refusals,
    );
    let names = rust_names(ir, &mut refusals)?;
    let modules = [
        ("schemas", schemas_module(ir, &names, &mut refusals)),
        (
            "operations",
            operations_module(ir, &names, mount, &mut refusals)?,
        ),
        ("validate", validate_module(ir, &names, &mut refusals)?),
        ("rules", rules_module(ir, &names)),
        ("handlers", handlers_module(ir, &names)),
        (
            "hooks",
            hooks_module(ir, &names, REQUEST_VIEW, &mut refusals),
        ),
        (
            "contract",
            contract_module(ir, &names, mount, &mut refusals),
        ),
        (
            "router",
            router_module(ir, &names, mount, unknown_paths, &mut refusals),
        ),
    ];
    let found = refusals.into_refusals();

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    let mut files: Vec<GeneratedFile> = modules
        .into_iter()
        .map(|(name, contents)| GeneratedFile {
            path: format!("{name}.rs"),
            contents,
        })
        .collect();

    files.push(GeneratedFile {
        path: "mod.rs".to_owned(),
        contents: format!("{MODULE_LINTS}\n{MODULE_DECLARATIONS}"),
    });
    files.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(Generated {
        files,
        warnings: handler_form_warnings(ir),
    })
}
