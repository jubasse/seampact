//! The framework-neutral steps the seampact Rust server targets run around an app's handlers.
//!
//! The code `seampact generate` writes into an app calls this crate, through the adapter crate of
//! its framework. Every step is synchronous and names no framework, except the idempotency claim, which awaits
//! the app's store.
//!
//! The feature `validator` adds `violations_from`, for input rules written with that crate. It needs Rust 1.88.

mod body_proofs;
mod boot_check;
mod cache_reply;
mod canonical_json;
mod content_coding;
mod contract_params;
mod decision_request;
mod digest;
mod error_contract;
mod failure;
mod field;
mod headers;
mod hook_result;
mod idempotency;
mod idempotency_guard;
mod idempotency_store;
mod identity;
mod input_names;
mod input_object;
mod input_place;
mod input_value;
mod issue;
mod json_number;
mod method;
mod operation;
mod page_contract;
mod page_reply;
mod parameter;
mod path_template;
mod pattern;
mod query;
mod reply;
mod request;
mod request_body;
mod response_contract;
mod response_headers;
mod restricted_body;
mod restricted_field;
mod strict_json;
mod task_spawner;
mod template;
mod text_format;
mod unexpected_error;
#[cfg(feature = "validator")]
mod validator_errors;
mod version_header;
mod violation;

pub use body_proofs::BodyProofs;
pub use boot_check::{BootCheck, BootError, UrlForm};
pub use cache_reply::{CacheContract, CallerKind, ReplyTag};
pub use contract_params::ContractParams;
pub use decision_request::{FieldDirection, Purpose, ThrottleBucket};
pub use digest::{
    IdempotencyKeyParts, idempotency_key, request_fingerprint, strong_etag, throttle_key,
};
pub use error_contract::{DelayHeader, DelayUnit, ErrorContract, ErrorFormat};
pub use failure::{BoxError, Failure, RefusalRole};
pub use field::Field;
pub use headers::{FieldValue, Headers, HeadersIter};
pub use hook_result::{Authentication, Decision, ScopeResolution};
pub use idempotency::{Caller, Claimed, IdempotencyContract};
pub use idempotency_guard::IdempotencyGuard;
pub use idempotency_store::{
    ClaimId, IdempotencyBegin, IdempotencyClaim, IdempotencyStore, StoredReply,
};
pub use identity::{CredentialLocation, CredentialSource, Credentials, IdentityContract};
pub use input_names::{InputNames, WireFields, WireMember, WireShape};
pub use input_object::InputObject;
pub use input_value::{InputValue, Invalid, build_value};
pub use issue::{Issue, Issues, RequestPart};
pub use method::Method;
pub use operation::{ApiContract, FailureReply, OperationContract, RefusalContract};
pub use page_contract::{PageContract, PageFacts, PageHeader, PageLink, PagePosition, UrlRole};
pub use page_reply::PageRequest;
pub use parameter::{ParameterRule, ScalarDecoding, WireDecoding};
pub use path_template::{PathSegment, PathTemplate};
pub use pattern::Pattern;
pub use reply::Reply;
pub use request::{DecodedRequest, RequestContract, RequestHead, RequestRefusal};
pub use request_body::{BodyContract, RawBody};
pub use response_contract::{EmptyResponse, JsonResponse};
pub use response_headers::{entity_tag, successor_link};
pub use restricted_body::{RestrictedBody, RestrictedHolder};
pub use task_spawner::{StoreTask, TaskSpawner};
pub use template::{
    AbsentMember, EachTemplate, GroupTemplate, Literal, MemberName, ObjectTemplate, SlotPath,
    Template, TemplateMember, TextPart,
};
pub use text_format::{is_date_time, is_uuid};
pub use unexpected_error::{UnexpectedError, log_unexpected_error};
#[cfg(feature = "validator")]
pub use validator_errors::violations_from;
pub use violation::Violation;

/// This crate's version. The boot check compares it with the version of the generator that wrote the app's code.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
