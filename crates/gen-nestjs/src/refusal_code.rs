//! The literal refusal codes of the `nestjs` target, one `const` each, and their list.
//!
//! The codes derived from a form (`<form>.unsupported`) are `NotGeneratedForm`'s.

/// The `reply` option is not one of the reply modes.
pub const OPTIONS_REPLY_INVALID: &str = "options.reply.invalid";

/// A request body has media types with different schemas, which `@nestjs/swagger` cannot hold.
pub const NATIVE_DOCS_REQUEST_BODY_MEDIA_UNSUPPORTED: &str =
    "nativeDocs.requestBody.media.unsupported";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    OPTIONS_REPLY_INVALID,
    NATIVE_DOCS_REQUEST_BODY_MEDIA_UNSUPPORTED,
];
