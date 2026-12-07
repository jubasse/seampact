//! The validated options of a laravel entry: the shared options of every PHP target, and
//! `routes` (`LaravelOptions.php`, `RoutesForm.php`).

use seampact_family_php::PhpOptions;
use seampact_plan::target_options::{
    EnumeratedOption, FrameworkEtagMode, ResponsesMode, RulesMode, read_enumerated_option,
};
use seampact_target::{Refused, TargetFailure};

/// The option key the target reads itself.
pub(crate) const ROUTES_KEY: &str = "routes";

/// The refusal code of a `routes` value outside its set.
pub(crate) const OPTIONS_ROUTES_INVALID: &str = "options.routes.invalid";

/// How the app registers the contract routes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RoutesForm {
    /// `Route::seampact()` in the app's own routes file.
    #[default]
    Macro,
    /// A generated `routes.php`.
    File,
}

const ROUTES_OPTION: EnumeratedOption<RoutesForm> = EnumeratedOption::new(
    ROUTES_KEY,
    &[("macro", RoutesForm::Macro), ("file", RoutesForm::File)],
    OPTIONS_ROUTES_INVALID,
)
.with_fix("Set 'routes' to 'macro' (the default) or another listed value.");

/// The options the generated files depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LaravelOptions {
    /// The spaces of one indentation level.
    pub indent_spaces: usize,
    /// How the routes are registered.
    pub routes: RoutesForm,
    /// Whose value rules the generated validation uses.
    pub rules: RulesMode,
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
}

impl LaravelOptions {
    /// The options of `shared`, with the target's own `routes` read from its raw members.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Refused`] when `routes` is outside its set.
    pub(crate) fn read(shared: &PhpOptions) -> Result<Self, TargetFailure> {
        let mut refusals = Vec::new();
        let routes = read_enumerated_option(&shared.own, &ROUTES_OPTION, &mut refusals);

        if !refusals.is_empty() {
            return Err(Refused(refusals).into());
        }

        Ok(Self {
            indent_spaces: shared.indent_spaces,
            routes,
            rules: shared.rules,
            responses: shared.responses,
            body_validation: shared.body_validation,
            framework_etag: shared.framework_etag,
            catch_all: shared.catch_all,
        })
    }
}
