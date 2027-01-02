//! The literal refusal codes the plan functions answer, one `const` each, and their list.
//!
//! The plan's form-derived codes (`<form>.unsupported`) are `NotGeneratedForm`'s.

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

/// A schema reference in a direction the schema's `directions` do not list.
pub const SCHEMA_DIRECTION_MISSING: &str = "schema.direction.missing";

/// A `minLength` or `maxLength` on a scalar that is not a string.
pub const SCALAR_LENGTH_MISPLACED: &str = "scalar.length.misplaced";

/// A `pattern` on a scalar that is not a string.
pub const SCALAR_PATTERN_MISPLACED: &str = "scalar.pattern.misplaced";

/// A numeric bound on a scalar that is neither an integer nor a number.
pub const SCALAR_BOUND_MISPLACED: &str = "scalar.bound.misplaced";

/// A `multipleOf` step on a scalar that is not an integer.
pub const SCALAR_MULTIPLE_OF_MISPLACED: &str = "scalar.multipleOf.misplaced";

/// A `multipleOf` step that is not a decimal above zero.
pub const SCALAR_MULTIPLE_OF_NOT_POSITIVE: &str = "scalar.multipleOf.notPositive";

/// A deprecation, sunset or successor link header whose operation lacks the deprecation member it
/// is written from.
pub const IR_DEPRECATION_HEADERS: &str = "ir.deprecation.headers";

/// A deprecation or sunset header whose date is not a calendar date.
pub const IR_DEPRECATION_SINCE: &str = "ir.deprecation.since";

/// A successor link header to an operation the api does not declare.
pub const IR_DEPRECATION_SUCCESSOR: &str = "ir.deprecation.successor";

/// An `ETag` derived from a resource whose `If-Match` writes compare different fields.
pub const CONCURRENCY_ETAG_FIELD: &str = "concurrency.etag.field";

/// A paged list whose paging style is not declared.
pub const PAGING_STYLE_UNRESOLVED: &str = "paging.style.unresolved";

/// A page or offset list without a default limit.
pub const PAGING_DEFAULT_LIMIT_MISSING: &str = "paging.defaultLimit.missing";

/// An operation whose format is not declared.
pub const FORMAT_UNRESOLVED: &str = "format.unresolved";

/// A response whose shape has no success shape in its format.
pub const FORMAT_SUCCESS_SHAPE: &str = "format.success.shape";

/// A wire name `__proto__`, which a generated object literal cannot hold as a plain key.
pub const WIRE_NAME_PROTO_UNSUPPORTED: &str = "wire.name.proto.unsupported";

/// A query param with no wire form.
pub const QUERY_WIRE_MISSING: &str = "query.wire.missing";

/// A paging style's `meta` members with no `$meta` slot in the page body to join.
pub const PAGING_RESPONSE_META_UNPLACED: &str = "paging.response.meta.unplaced";

/// A success body that writes `$payload` other than once.
pub const SUCCESS_PAYLOAD_COUNT: &str = "success.payload.count";

/// A page body that writes `$items` other than once.
pub const SUCCESS_ITEMS_COUNT: &str = "success.items.count";

/// The types link has no types for an operation; the node server and fetch client libraries both
/// read it.
pub const LINK_TYPES_OPERATION_MISSING: &str = "link.types.operation.missing";

/// The client link has no method for an operation the query plan reads.
pub const LINK_CLIENT_OPERATION_MISSING: &str = "link.client.operation.missing";

/// A paged query whose style gives no next page keeps its plain query: a warning, not a refusal.
pub const PAGING_INFINITE_SKIPPED: &str = "paging.infinite.skipped";

/// A generated name that another member of the same scope already has.
pub const NAMES_COLLISION: &str = "names.collision";

/// A format a native server target meets in the IR but the IR does not declare.
pub const FORMAT_UNDECLARED: &str = "format.undeclared";

/// A format that writes a member URL (`$itemSelf`, or `$self` on an item) for an operation whose
/// resource has no member route to build it from.
pub const FORMAT_SELF_MEMBER_ROUTE: &str = "format.self.member-route";

/// A `schemaInvalid` role binding that reads an issue member (`field`, `message`) the target does
/// not fill.
pub const ERROR_ISSUE_MEMBER_UNFILLED: &str = "error.issue.member.unfilled";

/// An identity the access of an operation names that the IR does not declare.
pub const IDENTITY_UNDECLARED: &str = "identity.undeclared";

/// A security scheme the IR does not declare, or one this release does not know.
pub const SCHEME_UNRESOLVED: &str = "scheme.unresolved";

/// A throttle bucket a rule requirement names that the IR does not declare.
pub const BUCKET_UNDECLARED: &str = "bucket.undeclared";

/// A schema a native server target meets in the IR but the IR does not declare.
pub const SCHEMA_UNDECLARED: &str = "schema.undeclared";

/// An enum a native server target meets in the IR but the IR does not declare.
pub const ENUM_UNDECLARED: &str = "enum.undeclared";

/// A `multipleOf` step on a native server target's member that is not a nonzero step on an
/// integer.
pub const MULTIPLE_OF_INVALID: &str = "multipleOf.invalid";

/// A path placeholder that names no path parameter of its operation.
pub const PATH_PARAM_MISSING: &str = "path.param.missing";

/// The `rules` option is not one of the rule modes.
pub const OPTIONS_RULES_INVALID: &str = "options.rules.invalid";

/// The `responses` option is not one of the modes.
pub const OPTIONS_RESPONSES_INVALID: &str = "options.responses.invalid";

/// The `bodyValidation` option is not a boolean.
pub const OPTIONS_BODY_VALIDATION_INVALID: &str = "options.bodyValidation.invalid";

/// The `frameworkEtag` option is not one of the modes.
pub const OPTIONS_FRAMEWORK_ETAG_INVALID: &str = "options.frameworkEtag.invalid";

/// The `catchAll` option is not a boolean.
pub const OPTIONS_CATCH_ALL_INVALID: &str = "options.catchAll.invalid";

/// `catchAll` is set, but the target cannot leave, or take, the unknown paths as it says.
pub const OPTIONS_CATCH_ALL_UNSUPPORTED: &str = "options.catchAll.unsupported";

/// `responses` is set, but the target checks no reply as it says.
pub const OPTIONS_RESPONSES_UNSUPPORTED: &str = "options.responses.unsupported";

/// `bodyValidation` is set, but the target checks no reply as it says.
pub const OPTIONS_BODY_VALIDATION_UNSUPPORTED: &str = "options.bodyValidation.unsupported";

/// The `handlers` option of a native target is something else than `perResource`.
pub const OPTIONS_HANDLERS_UNSUPPORTED: &str = "options.handlers.unsupported";

/// A naming option of ADR 0007 is set on a native target, which names with the defaults.
pub const OPTIONS_NAMING_UNSUPPORTED: &str = "options.naming.unsupported";

/// The entry allow-lists `frameworkRoutes`, which no check of its target reads.
pub const FRAMEWORK_ROUTES_UNSUPPORTED: &str = "frameworkRoutes.unsupported";

/// The entry writes `artefacts.bootCheck.frameworkRoutes`, which its target has no check for.
pub const BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED: &str =
    "artefacts.bootCheck.frameworkRoutes.unsupported";

/// Every literal code of the plan, in declaration order: the list each family's metadata names
/// among its `shared` lists.
pub const ALL: &[&str] = &[
    OPTIONS_HANDLERS_UNSUPPORTED,
    OPTIONS_NAMING_UNSUPPORTED,
    FRAMEWORK_ROUTES_UNSUPPORTED,
    BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED,
    ERROR_CODE_UNDECLARED,
    HEADER_NAME_DUPLICATE,
    RESPONSE_BODY_MISSING,
    RESPONSE_PAGE_STYLE_MISSING,
    SCHEMA_REF_UNRESOLVED,
    ENUM_REF_UNRESOLVED,
    SCHEMA_DIRECTION_MISSING,
    SCALAR_LENGTH_MISPLACED,
    SCALAR_PATTERN_MISPLACED,
    SCALAR_BOUND_MISPLACED,
    SCALAR_MULTIPLE_OF_MISPLACED,
    SCALAR_MULTIPLE_OF_NOT_POSITIVE,
    IR_DEPRECATION_HEADERS,
    IR_DEPRECATION_SINCE,
    IR_DEPRECATION_SUCCESSOR,
    CONCURRENCY_ETAG_FIELD,
    PAGING_STYLE_UNRESOLVED,
    PAGING_DEFAULT_LIMIT_MISSING,
    FORMAT_UNRESOLVED,
    FORMAT_SUCCESS_SHAPE,
    WIRE_NAME_PROTO_UNSUPPORTED,
    QUERY_WIRE_MISSING,
    PAGING_RESPONSE_META_UNPLACED,
    SUCCESS_PAYLOAD_COUNT,
    SUCCESS_ITEMS_COUNT,
    LINK_TYPES_OPERATION_MISSING,
    LINK_CLIENT_OPERATION_MISSING,
    PAGING_INFINITE_SKIPPED,
    NAMES_COLLISION,
    FORMAT_UNDECLARED,
    FORMAT_SELF_MEMBER_ROUTE,
    IDENTITY_UNDECLARED,
    SCHEME_UNRESOLVED,
    BUCKET_UNDECLARED,
    SCHEMA_UNDECLARED,
    ENUM_UNDECLARED,
    MULTIPLE_OF_INVALID,
    PATH_PARAM_MISSING,
    OPTIONS_RULES_INVALID,
    OPTIONS_RESPONSES_INVALID,
    OPTIONS_BODY_VALIDATION_INVALID,
    OPTIONS_FRAMEWORK_ETAG_INVALID,
    OPTIONS_CATCH_ALL_INVALID,
    OPTIONS_CATCH_ALL_UNSUPPORTED,
    OPTIONS_RESPONSES_UNSUPPORTED,
    OPTIONS_BODY_VALIDATION_UNSUPPORTED,
];
