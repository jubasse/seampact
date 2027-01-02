//! The files of one api: those of `seampact-family-go`, and `api.go`.

use seampact_diagnostics::InternalError;
use seampact_family_go::{
    GoEntry, GoFramework, GoPackage, ServerPackage, ServerSettings, go_names, package_name,
    read_entry_settings, refuse_skipped_output_path, server_package,
};
use seampact_json::JsonObject;
use seampact_plan::server_forms::{Refusals, handler_form_warnings};
use seampact_target::{GenerateInput, Generated, GeneratedFile, Refused, TargetFailure};

use crate::api_module::api_module;
use crate::path_refusals::refuse_echo_segments;
use crate::target::ECHO_ID;

/// What the app installs where another server has `catchAll`, as Go writes it.
const WRAPPERS: &str = "`api.ErrorHandler`";

const FRAMEWORK: GoFramework<'static> = GoFramework {
    context_type: "*echo.Context",
    context_package: GoPackage::Module(ECHO_PACKAGE),
    set_context: "c.SetRequest(c.Request().WithContext(ctx))",
};

/// The import path of echo, of the major the adapter serves.
pub(crate) const ECHO_PACKAGE: &str = "github.com/labstack/echo/v5";

/// Writes the files of the entry, sorted by path.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal found, [`TargetFailure::Internal`] for a name
/// the generator cannot write, or without the place of the output directory in its module.
pub(crate) fn generate_echo(
    input: &GenerateInput<'_, JsonObject>,
) -> Result<Generated, TargetFailure> {
    let ir = input.ir;
    let mut refusals = Refusals::new(ECHO_ID);
    let naming = read_entry_settings(
        ECHO_ID,
        &GoEntry {
            options: &input.options,
            artefacts: input.artefacts,
            hook_check: input.hook_check,
        },
        WRAPPERS,
        &mut refusals,
    );

    refuse_echo_segments(ir, &mut refusals);

    let path_below_module = input.output_path_below_module.ok_or_else(|| {
        InternalError::new(
            "the echo target has no path of its output directory below its module".to_owned(),
        )
    })?;

    refuse_skipped_output_path(path_below_module, &mut refusals);

    let package = package_name(ir, &input.options, &mut refusals)?;
    let names = go_names(ir, &naming, &mut refusals)?;
    let import_path = input.output_namespace.ok_or_else(|| {
        InternalError::new("the echo target has no import path for its output directory".to_owned())
    })?;
    let schemas_path = format!("{import_path}/schemas");
    let server = ServerPackage {
        // A refused name leaves a refusal, so no file holds the empty one.
        name: package.as_deref().unwrap_or_default(),
        schemas_path: &schemas_path,
    };
    let settings = ServerSettings {
        mount: input.mount,
        framework: FRAMEWORK,
        framework_routes: input.framework_routes,
    };
    let mut modules = server_package(ir, &names, server, settings, &mut refusals)?;
    let found = refusals.into_refusals();

    if !found.is_empty() {
        return Err(Refused(found).into());
    }

    modules.insert("api.go", api_module(ir, &names, server.name));

    let mut files: Vec<GeneratedFile> = modules
        .into_iter()
        .map(|(path, contents)| GeneratedFile {
            path: path.to_owned(),
            contents,
        })
        .collect();

    files.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(Generated {
        files,
        warnings: handler_form_warnings(ir),
    })
}
