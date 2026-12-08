//! The classes the symfony target writes beside the api's value types, and where they sit
//! (`SymfonyPlacement.php`): under `<namespace>\Symfony`, the api's own ones prefixed with its
//! type name and the ones the app implements as the runtime names them.

/// The namespace segment the placement classes sit under.
pub(crate) const PLACEMENT_NAMESPACE_SEGMENT: &str = "Symfony";

/// A class the symfony target names once per api.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassRole {
    /// The bundle the app lists in `config/bundles.php`.
    Bundle,
    /// The compiler pass that points each endpoints interface at its service.
    ControllerPass,
    /// The route loader.
    RouteLoader,
    /// The input value resolver.
    InputResolver,
    /// The settings the bundle configuration fills.
    Settings,
    /// The contract class.
    Contract,
    /// The boundary subscriber.
    Boundary,
    /// The access table.
    Access,
    /// The attribute that marks a handler.
    OperationAttribute,
    /// The decider interface.
    Decider,
    /// The scope resolver interface.
    ScopeResolver,
    /// The unexpected-error listener interface.
    UnexpectedErrorListener,
    /// The input rules interface.
    InputRules,
}

impl ClassRole {
    /// Every role, in the order the target claims their names.
    pub(crate) const ALL: [Self; 13] = [
        Self::Bundle,
        Self::ControllerPass,
        Self::RouteLoader,
        Self::InputResolver,
        Self::Settings,
        Self::Contract,
        Self::Boundary,
        Self::Access,
        Self::OperationAttribute,
        Self::Decider,
        Self::ScopeResolver,
        Self::UnexpectedErrorListener,
        Self::InputRules,
    ];

    /// The class name of the role for the api named `api_type_name`: the app implements the
    /// operation attribute, decider, scope resolver and listener under the name the runtime
    /// gives them, one set per api.
    pub(crate) fn class_name(self, api_type_name: &str) -> String {
        match self {
            Self::Bundle => format!("{api_type_name}SeampactBundle"),
            Self::ControllerPass => format!("{api_type_name}ControllerPass"),
            Self::RouteLoader => format!("{api_type_name}RouteLoader"),
            Self::InputResolver => format!("{api_type_name}InputResolver"),
            Self::Settings => format!("{api_type_name}Settings"),
            Self::Contract => format!("{api_type_name}Contract"),
            Self::Boundary => format!("{api_type_name}Boundary"),
            Self::Access => format!("{api_type_name}Access"),
            Self::InputRules => format!("{api_type_name}InputRules"),
            Self::OperationAttribute => "SeampactOperation".to_owned(),
            Self::Decider => "Decider".to_owned(),
            Self::ScopeResolver => "ScopeResolver".to_owned(),
            Self::UnexpectedErrorListener => "UnexpectedErrorListener".to_owned(),
        }
    }

    /// What a name collision calls the class.
    pub(crate) const fn owner(self) -> &'static str {
        match self {
            Self::Bundle => "the api's bundle",
            Self::ControllerPass => "the api's controller pass",
            Self::RouteLoader => "the api's route loader",
            Self::InputResolver => "the api's input resolver",
            Self::Settings => "the api's settings",
            Self::Contract => "the api's contract class",
            Self::Boundary => "the api's boundary subscriber",
            Self::Access => "the api's access table",
            Self::OperationAttribute => "the api's operation attribute",
            Self::Decider => "the api's decider interface",
            Self::ScopeResolver => "the api's scope resolver interface",
            Self::UnexpectedErrorListener => "the api's unexpected-error listener interface",
            Self::InputRules => "the api's input rules interface",
        }
    }
}
