//! The literal refusal codes of the Go server library, one `const` each, and their list.
//!
//! The codes of a form not generated yet are `seampact_target`'s and `seampact_plan`'s.

/// Two identifiers are equal in one package, struct or interface.
pub const NAME_COLLISION: &str = "name.collision";

/// A name has no segment to write an identifier from.
pub const NAME_SEGMENT_MISSING: &str = "name.segment.missing";

/// A name gives a text that is no Go identifier.
pub const NAME_INVALID: &str = "name.invalid";

/// An operation has no segment to name the interface of its endpoints.
pub const ENDPOINTS_OWNER_NO_SEGMENT: &str = "endpoints.owner.no-segment";

/// The package name is a keyword of Go, `main`, `_` or no Go identifier.
pub const PACKAGE_NAME_UNSUPPORTED: &str = "package.name.unsupported";

/// The `./...` pattern of the `go` command skips the output path.
pub const OUT_PACKAGE_UNSUPPORTED: &str = "out.package.unsupported";

/// An object leads back to itself through required members alone: no JSON satisfies it.
pub const SCHEMA_RECURSION_ENDLESS: &str = "schema.recursion.endless";

/// A pattern is past a limit of Go's `regexp`.
pub const SCALAR_PATTERN_UNSUPPORTED: &str = "scalar.pattern.unsupported";

/// The wire name of a member or of a union tag cannot be written in a struct tag.
pub const MEMBER_NAME_UNSUPPORTED: &str = "member.name.unsupported";

/// `hooks` is set, but the package imports the published core.
pub const OPTIONS_HOOKS_UNSUPPORTED: &str = "options.hooks.unsupported";

/// `artefacts.bootCheck.hooks` is not `error`, but a missing hook does not compile.
pub const ARTEFACTS_BOOT_CHECK_HOOKS_UNSUPPORTED: &str = "artefacts.bootCheck.hooks.unsupported";

/// Every code of this module, in declaration order: the list each Go target's metadata names
/// among its `shared` lists.
pub const ALL: &[&str] = &[
    NAME_COLLISION,
    NAME_SEGMENT_MISSING,
    NAME_INVALID,
    ENDPOINTS_OWNER_NO_SEGMENT,
    PACKAGE_NAME_UNSUPPORTED,
    OUT_PACKAGE_UNSUPPORTED,
    SCHEMA_RECURSION_ENDLESS,
    SCALAR_PATTERN_UNSUPPORTED,
    MEMBER_NAME_UNSUPPORTED,
    OPTIONS_HOOKS_UNSUPPORTED,
    ARTEFACTS_BOOT_CHECK_HOOKS_UNSUPPORTED,
];
