//! The runtime classes generated PHP code imports from the installed packages (ADR 0025 "The
//! runtime packages"): a target's own runtime first, then the shared one of `seampact/codegen`.
//!
//! The tables list the class files of `php/*/runtime/`; a unit test reads those directories and
//! fails on a name with no class file and on a class file with no name.

use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The runtime classes of one installed PHP package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimePackage {
    /// The namespace its classes are declared in.
    pub namespace: &'static str,
    /// The directory of its class files, from the repository root.
    pub directory: &'static str,
    /// The short name of each class, sorted.
    pub classes: &'static [&'static str],
}

impl RuntimePackage {
    fn holds(&self, simple_name: &str) -> bool {
        self.classes.contains(&simple_name)
    }
}

/// The runtime classes a target names: its own package first, then the shared one.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeClasses {
    target: &'static RuntimePackage,
}

impl RuntimeClasses {
    /// The classes of a target whose own runtime is `target`.
    #[must_use]
    pub const fn new(target: &'static RuntimePackage) -> Self {
        Self { target }
    }

    /// The full name of the runtime class `simple_name`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when neither package holds the class: the generator names a
    /// class its runtime lacks.
    pub fn name(&self, simple_name: &str) -> Result<String, TargetFailure> {
        for package in [self.target, &SHARED_RUNTIME] {
            if package.holds(simple_name) {
                return Ok(format!("{}\\{simple_name}", package.namespace));
            }
        }

        Err(InternalError::new(format!(
            "No runtime class {simple_name} exists in {} or {}; the generator names a class its runtime lacks.",
            self.target.namespace, SHARED_RUNTIME.namespace
        ))
        .into())
    }
}

/// The runtime classes `seampact/codegen` ships, shared by every PHP target.
pub const SHARED_RUNTIME: RuntimePackage = RuntimePackage {
    namespace: "Seampact\\Codegen\\Runtime",
    directory: "php/codegen/runtime",
    classes: &[
        "AccessSteps",
        "ApiContract",
        "AppRuleName",
        "AuthenticateCall",
        "BodyRead",
        "BodyReader",
        "BoundaryFailure",
        "BoundaryLog",
        "BoundaryState",
        "CacheHeaders",
        "ContractBypassedException",
        "ContractRefusal",
        "ContractRoute",
        "DebugLookup",
        "Decider",
        "DecodedInput",
        "Denial",
        "Digests",
        "DumpRedaction",
        "FieldRights",
        "FrameworkRefusal",
        "FrameworkRoutes",
        "HandlerAccess",
        "HookCheck",
        "HookLookup",
        "HookSelection",
        "IdempotencyStep",
        "IdempotencyStoreLookup",
        "IncludeParam",
        "InputDecoding",
        "InputRuleCheck",
        "InputRuleSet",
        "InputRulesLookup",
        "Ir",
        "IssueMembers",
        "MemberRoute",
        "Nullability",
        "OpaqueValue",
        "OutgoingCheck",
        "PageReader",
        "PageReply",
        "Presence",
        "PrincipalMembers",
        "PublicOrigin",
        "RawTarget",
        "RelationshipSlots",
        "Rendered",
        "Replies",
        "ReplyVerdict",
        "RequirementCall",
        "RequirementParams",
        "ResourceIris",
        "ResponseHeaders",
        "RouteMatch",
        "RuntimeVersion",
        "ScopeCall",
        "ScopeResolver",
        "SignatureHeader",
        "Templates",
        "TypedInput",
        "UnexpectedErrorListener",
        "UnexpectedFailure",
        "VersionHeader",
        "WireCodec",
        "WireValues",
    ],
};

/// The runtime classes of `seampact/laravel`.
pub const LARAVEL_RUNTIME: RuntimePackage = RuntimePackage {
    namespace: "Seampact\\Laravel\\Runtime",
    directory: "php/laravel/runtime",
    classes: &[
        "AccessMiddleware",
        "BlankStrings",
        "BootCheck",
        "BootCheckFailedException",
        "BoundaryMark",
        "BoundaryMiddleware",
        "ContractExceptionHandling",
        "ContractIssue",
        "ContractRule",
        "ContractServiceProvider",
        "EnumRule",
        "ExceptionRoles",
        "FormSteps",
        "FormatRule",
        "GateDecider",
        "GuestRedirects",
        "HandlerTestRequest",
        "Hooks",
        "InputPartData",
        "InputRules",
        "InputRulesStep",
        "InputStep",
        "InputTree",
        "ItemCountRule",
        "KindMiddleware",
        "Lookup",
        "NumberRule",
        "PaginatorPages",
        "Position",
        "RedactingDumper",
        "ReplayedReply",
        "Services",
        "StringRule",
        "TypeRule",
        "UnknownKeysRule",
    ],
};

/// The runtime classes of `seampact/symfony`.
pub const SYMFONY_RUNTIME: RuntimePackage = RuntimePackage {
    namespace: "Seampact\\Symfony\\Runtime",
    directory: "php/symfony/runtime",
    classes: &[
        "AppConstraintName",
        "BootCheckPass",
        "BoundarySubscriber",
        "Checks",
        "ContractSettings",
        "EnvValue",
        "ExceptionRoles",
        "Format",
        "HookCheckWarmer",
        "Hooks",
        "InputConstraint",
        "InputConstraintValidator",
        "InputPointer",
        "InputRules",
        "InputRulesStep",
        "InputShape",
        "InputWalk",
        "Issue",
        "IssueValidator",
        "JsonType",
        "KeyPolicy",
        "KindRequestMatcher",
        "Member",
        "OperationMark",
        "PatternScope",
        "Regeneration",
        "RouteCheck",
        "Rule",
        "VoterDecider",
        "WarmerChecks",
    ],
};

/// The runtime classes of `seampact/api-platform`.
pub const API_PLATFORM_RUNTIME: RuntimePackage = RuntimePackage {
    namespace: "Seampact\\ApiPlatform\\Runtime",
    directory: "php/api-platform/runtime",
    classes: &[
        "ApiPlatformBoundarySubscriber",
        "OperationMetadataCheck",
        "OperationProcessor",
        "ReplyDecorator",
    ],
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::*;

    const PACKAGES: [&RuntimePackage; 4] = [
        &SHARED_RUNTIME,
        &LARAVEL_RUNTIME,
        &SYMFONY_RUNTIME,
        &API_PLATFORM_RUNTIME,
    ];

    fn class_files_of(package: &RuntimePackage) -> BTreeSet<String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let entries = fs::read_dir(root.join(package.directory))
            .unwrap_or_else(|error| panic!("{} is unreadable: {error}", package.directory));

        entries
            .map(|entry| entry.expect("a directory entry").file_name())
            .filter_map(|name| {
                name.to_string_lossy()
                    .strip_suffix(".php")
                    .map(str::to_owned)
            })
            .collect()
    }

    #[test]
    fn every_runtime_class_file_is_named_and_every_name_has_a_class_file() {
        for package in PACKAGES {
            let named: BTreeSet<String> = package
                .classes
                .iter()
                .map(|name| (*name).to_owned())
                .collect();
            let files = class_files_of(package);

            assert_eq!(
                named.difference(&files).collect::<Vec<_>>(),
                Vec::<&String>::new(),
                "names with no class file in {}",
                package.directory
            );
            assert_eq!(
                files.difference(&named).collect::<Vec<_>>(),
                Vec::<&String>::new(),
                "class files with no name in {}",
                package.directory
            );
        }
    }

    #[test]
    fn a_target_class_wins_over_the_shared_one_and_a_missing_class_is_refused() {
        let laravel = RuntimeClasses::new(&LARAVEL_RUNTIME);

        assert_eq!(
            laravel.name("Hooks").as_deref(),
            Ok("Seampact\\Laravel\\Runtime\\Hooks")
        );
        assert_eq!(
            laravel.name("Replies").as_deref(),
            Ok("Seampact\\Codegen\\Runtime\\Replies")
        );
        assert!(matches!(
            laravel.name("NoSuchClass"),
            Err(TargetFailure::Internal(_))
        ));
    }
}
