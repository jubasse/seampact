//! The literal refusal codes of the `ts` target, one `const` each, and their list.
//!
//! The codes derived from a form (`<form>.unsupported`) are `NotGeneratedForm`'s.

/// Two error codes whose words give one key of the `ErrorCode` constant.
pub const ERROR_CODE_KEY_DUPLICATE: &str = "errorCode.key.duplicate";

/// A status the IANA registry has no reason phrase for, so the `Status` constant cannot name it.
pub const STATUS_REASON_PHRASE_UNKNOWN: &str = "status.reasonPhrase.unknown";

/// An error code without a word, so the `ErrorCode` constant cannot name it.
pub const ERROR_CODE_WORDS: &str = "error.code.words";

/// An operation error whose code is not in the errors registry.
pub const ERROR_CODE_UNDECLARED: &str = "error.code.undeclared";

/// Two headers of one operation whose names differ only by case.
pub const HEADER_NAME_DUPLICATE: &str = "header.name.duplicate";

/// A response with a shape that needs a body and has none.
pub const RESPONSE_BODY_MISSING: &str = "response.body.missing";

/// A page response whose operation has no paging style.
pub const RESPONSE_PAGE_STYLE_MISSING: &str = "response.page.style.missing";

/// A reference to a schema the IR does not declare.
pub const SCHEMA_REF_UNRESOLVED: &str = "schema.ref.unresolved";

/// A reference to an enum the IR does not declare.
pub const ENUM_REF_UNRESOLVED: &str = "enum.ref.unresolved";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    ERROR_CODE_KEY_DUPLICATE,
    STATUS_REASON_PHRASE_UNKNOWN,
    ERROR_CODE_WORDS,
    ERROR_CODE_UNDECLARED,
    HEADER_NAME_DUPLICATE,
    RESPONSE_BODY_MISSING,
    RESPONSE_PAGE_STYLE_MISSING,
    SCHEMA_REF_UNRESOLVED,
    ENUM_REF_UNRESOLVED,
];
