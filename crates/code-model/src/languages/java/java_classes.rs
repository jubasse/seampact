//! The classes the generated Java names, fully qualified; `java.lang` ones are written bare.

/// `java.lang.String`.
pub const STRING: &str = "String";
/// `java.lang.Object`.
pub const OBJECT: &str = "Object";
/// `java.lang.Override`.
pub const OVERRIDE: &str = "Override";
/// `java.util.Optional`.
pub const OPTIONAL: &str = "java.util.Optional";
/// `java.util.Objects`.
pub const OBJECTS: &str = "java.util.Objects";
/// `java.util.Set`.
pub const SET: &str = "java.util.Set";
/// The api-neutral `Field`, a value that is absent, null or set.
pub const FIELD: &str = "io.github.jubasse.seampact.hooks.Field";
/// The scope a resolver answered.
pub const RESOLVED_SCOPE: &str = "io.github.jubasse.seampact.hooks.ResolvedScope";
/// Jackson's `@JsonIgnore`.
pub const JSON_IGNORE: &str = "com.fasterxml.jackson.annotation.JsonIgnore";
/// Jackson's `@JsonProperty`.
pub const JSON_PROPERTY: &str = "com.fasterxml.jackson.annotation.JsonProperty";
/// Jackson's `@JsonFormat`.
pub const JSON_FORMAT: &str = "com.fasterxml.jackson.annotation.JsonFormat";
/// Jackson's `@JsonInclude`.
pub const JSON_INCLUDE: &str = "com.fasterxml.jackson.annotation.JsonInclude";
/// Jackson's `@JacksonInject`.
pub const JACKSON_INJECT: &str = "com.fasterxml.jackson.annotation.JacksonInject";
/// Jackson's `OptBoolean`.
pub const OPT_BOOLEAN: &str = "com.fasterxml.jackson.annotation.OptBoolean";
/// Spring Data's `Pageable`.
pub const PAGEABLE: &str = "org.springframework.data.domain.Pageable";
/// Spring Data's `Page`.
pub const PAGE: &str = "org.springframework.data.domain.Page";
/// Bean Validation's `@NotNull`.
pub const NOT_NULL: &str = "jakarta.validation.constraints.NotNull";
/// Bean Validation's `@Valid`.
pub const VALID: &str = "jakarta.validation.Valid";
/// Bean Validation's `@Size`.
pub const SIZE: &str = "jakarta.validation.constraints.Size";
/// Bean Validation's `@Min`.
pub const MIN: &str = "jakarta.validation.constraints.Min";
/// Bean Validation's `@Max`.
pub const MAX: &str = "jakarta.validation.constraints.Max";
/// Bean Validation's `@DecimalMin`.
pub const DECIMAL_MIN: &str = "jakarta.validation.constraints.DecimalMin";
/// Bean Validation's `@DecimalMax`.
pub const DECIMAL_MAX: &str = "jakarta.validation.constraints.DecimalMax";
