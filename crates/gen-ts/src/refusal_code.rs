//! The literal refusal codes of the `ts` target, one `const` each, and their list.
//!
//! The codes derived from a form (`<form>.unsupported`) are `NotGeneratedForm`'s.

/// Two error codes whose words give one key of the `ErrorCode` constant.
pub const ERROR_CODE_KEY_DUPLICATE: &str = "errorCode.key.duplicate";

/// A status the IANA registry has no reason phrase for, so the `Status` constant cannot name it.
pub const STATUS_REASON_PHRASE_UNKNOWN: &str = "status.reasonPhrase.unknown";

/// An error code without a word, so the `ErrorCode` constant cannot name it.
pub const ERROR_CODE_WORDS: &str = "error.code.words";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    ERROR_CODE_KEY_DUPLICATE,
    STATUS_REASON_PHRASE_UNKNOWN,
    ERROR_CODE_WORDS,
];
