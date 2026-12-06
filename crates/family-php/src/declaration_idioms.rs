//! How PHP declares what the api-declarations builder decides: a final readonly class with a
//! promoted constructor per record, a backed enum, `RuntimeException` as the exception base, and
//! the hook interface and call of the shared runtime.

use seampact_code_model::{Attribute, DeclarationIdioms, EnumForm, HandlerAccessForm, RecordForm};
use seampact_ir::Refinements;

use crate::handler_access_placement::HandlerAccessPlacement;

/// The exception class an api's exception base extends.
const EXCEPTION_BASE: &str = "\\RuntimeException";

/// The interface every authenticate hook extends (`seampact/hooks`).
const AUTHENTICATE_HOOK: &str = "Seampact\\Hooks\\AuthenticateHook";

/// The class a hook receives with the request, in the shared runtime.
pub(crate) const AUTHENTICATE_CALL: &str = "Seampact\\Codegen\\Runtime\\AuthenticateCall";

/// What differs between the PHP targets in the declarations they write.
#[derive(Debug, Clone, Copy)]
pub struct PhpTargetIdioms {
    /// The interfaces the api's exception base implements, fully qualified.
    pub exception_interfaces: &'static [&'static str],
    /// The class a handler answers instead of the generated page, by paging style id, for a
    /// style the framework pages natively.
    pub native_page_classes: &'static [(&'static str, &'static str)],
    /// How the app registers a hook, a sentence ending the hook interface's comment.
    pub hook_registration: &'static str,
    /// The validation attributes of a member's refinements, none for a target that adds none.
    pub validation_attributes: fn(&Refinements) -> Vec<Attribute>,
}

/// The validation attributes of a target that writes none on its schema members.
#[must_use]
pub fn no_validation_attributes(_refinements: &Refinements) -> Vec<Attribute> {
    Vec::new()
}

/// The declaration idioms of a PHP target that hands its handler the principal and the scopes as
/// `placement` says, and differs as `target` says.
#[must_use]
pub const fn php_declaration_idioms(
    placement: HandlerAccessPlacement,
    target: &PhpTargetIdioms,
) -> DeclarationIdioms {
    DeclarationIdioms {
        record_form: RecordForm::PromotedConstructor,
        enum_form: EnumForm::Backed,
        exception_base: EXCEPTION_BASE,
        validation_attributes: target.validation_attributes,
        handler_access: match placement {
            HandlerAccessPlacement::Input => HandlerAccessForm::OnInput,
            HandlerAccessPlacement::Request => HandlerAccessForm::OnRequest,
        },
        exception_interfaces: target.exception_interfaces,
        native_page_classes: target.native_page_classes,
        authenticate_hook: AUTHENTICATE_HOOK,
        authenticate_call: AUTHENTICATE_CALL,
        hook_registration: target.hook_registration,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_classes::{
        API_PLATFORM_RUNTIME, LARAVEL_RUNTIME, RuntimeClasses, SYMFONY_RUNTIME,
    };

    const TARGET: PhpTargetIdioms = PhpTargetIdioms {
        exception_interfaces: &["Illuminate\\Contracts\\Debug\\ShouldntReport"],
        native_page_classes: &[],
        hook_registration: "tag it",
        validation_attributes: no_validation_attributes,
    };

    #[test]
    fn the_authenticate_call_is_the_class_every_target_resolves_from_the_shared_runtime() {
        for runtime in [&LARAVEL_RUNTIME, &SYMFONY_RUNTIME, &API_PLATFORM_RUNTIME] {
            assert_eq!(
                RuntimeClasses::new(runtime)
                    .name("AuthenticateCall")
                    .as_deref(),
                Ok(AUTHENTICATE_CALL)
            );
        }
    }

    #[test]
    fn the_placement_is_where_the_principal_and_the_scopes_go_and_the_row_fills_the_rest() {
        let on_input = php_declaration_idioms(HandlerAccessPlacement::Input, &TARGET);
        let on_request = php_declaration_idioms(HandlerAccessPlacement::Request, &TARGET);

        assert!(on_input.handler_access_on_input());
        assert!(!on_request.handler_access_on_input());
        assert_eq!(on_input.exception_interfaces, TARGET.exception_interfaces);
        assert_eq!(on_input.exception_base, "\\RuntimeException");
        assert_eq!(
            (on_input.validation_attributes)(&Refinements::default()),
            Vec::new()
        );
    }
}
