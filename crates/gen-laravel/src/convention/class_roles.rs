//! The classes the target writes beside the api's value types, and where they sit
//! (`PhpLayout.php`): under `<namespace>\Laravel`, so a declared schema and a placement class
//! never share a namespace.

/// A class the laravel target names once per api.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassRole {
    /// The route table.
    Routes,
    /// The contract class.
    Contract,
    /// The boundary middleware.
    Boundary,
    /// The access middleware.
    AccessMiddleware,
    /// The unexpected-error listener interface.
    UnexpectedErrorListener,
    /// The input rules interface.
    InputRules,
    /// The service provider.
    ServiceProvider,
}

/// The namespace segment the placement classes sit under.
pub(crate) const PLACEMENT_NAMESPACE_SEGMENT: &str = "Laravel";

impl ClassRole {
    /// Every role, in the order the target claims their names.
    pub(crate) const ALL: [Self; 7] = [
        Self::Routes,
        Self::Contract,
        Self::Boundary,
        Self::AccessMiddleware,
        Self::UnexpectedErrorListener,
        Self::InputRules,
        Self::ServiceProvider,
    ];

    /// The class name of the role for the api named `api_type_name`.
    pub(crate) fn class_name(self, api_type_name: &str) -> String {
        match self {
            Self::Routes => format!("{api_type_name}Routes"),
            Self::Contract => format!("{api_type_name}Contract"),
            Self::Boundary => format!("{api_type_name}Boundary"),
            Self::AccessMiddleware => format!("{api_type_name}AccessMiddleware"),
            Self::UnexpectedErrorListener => "UnexpectedErrorListener".to_owned(),
            Self::InputRules => format!("{api_type_name}InputRules"),
            Self::ServiceProvider => format!("{api_type_name}SeampactServiceProvider"),
        }
    }

    /// What a name collision calls the class.
    pub(crate) const fn owner(self) -> &'static str {
        match self {
            Self::Routes => "the api's route table",
            Self::Contract => "the api's contract class",
            Self::Boundary => "the api's boundary middleware",
            Self::AccessMiddleware => "the api's access middleware",
            Self::UnexpectedErrorListener => "the api's unexpected-error listener interface",
            Self::InputRules => "the api's input rules interface",
            Self::ServiceProvider => "the api's service provider",
        }
    }
}
