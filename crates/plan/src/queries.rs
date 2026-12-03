//! The framework-neutral query plan of one api (ADR 0021 "The shared query plan and front
//! runtime"): per operation its form, the names of its exports, its key and resource, the call
//! options it needs and its next-page rule.
//!
//! Every front family renders it, so the keys, the invalidation and the paging agree across
//! frameworks.

use seampact_ir::OperationId;
use seampact_target::GenerateWarning;

mod next_page_rule;
mod query_plan;

pub use next_page_rule::{
    NextPageEvidence, NextPageRule, PagedPosition, RequestMember, RequestPlacement,
};
pub use query_plan::plan_queries;

/// How an operation is read: a `safe` operation through a query, any other through a mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryForm {
    /// A `safe` operation, read through a query.
    Query,
    /// Any other operation, sent through a mutation.
    Mutation,
}

/// The names one operation adds to the factory's result and to `keys`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryNames {
    /// The operation's base name (ADR 0007), the client method's.
    pub base: String,
    /// `<base>Options` for a query, `<base>MutationOptions` for a mutation.
    pub options: String,
    /// `use<Base>`.
    pub hook: String,
    /// The names of the operation's infinite query, when it has one.
    pub infinite: Option<InfiniteQueryNames>,
}

/// The names of an operation's infinite query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfiniteQueryNames {
    /// `<base>InfiniteOptions`.
    pub options: String,
    /// `use<Base>Infinite`.
    pub hook: String,
    /// `<base>Infinite`, its member of `keys`.
    pub key: String,
}

/// One operation of the query plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryOperation {
    /// The operation's id.
    pub operation_id: OperationId,
    /// Whether it is read through a query or sent through a mutation.
    pub form: QueryForm,
    /// The names it adds to the factory's result and to `keys`.
    pub names: QueryNames,
    /// The resource type a query's key sits under and a mutation invalidates.
    pub resource: Option<String>,
    /// The request headers the client fills itself (idempotency, deadline), as lower-case keys:
    /// never in a key.
    pub filled_header_keys: Vec<String>,
    /// The client method requires `timeoutMs` in its call options.
    pub needs_timeout: bool,
    /// The lower-case request header key of the operation's idempotency key, when it has one.
    pub idempotency_header_key: Option<String>,
    /// The `staleTime` under `staleTime: contract`: the contract's `max-age` in milliseconds,
    /// 0 when the answer is not stored.
    pub freshness_ms: i64,
    /// How its infinite query loads the next page, when it has one.
    pub next_page: Option<NextPageRule>,
}

/// The query plan of one api.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryPlan {
    /// The api's `PascalCase` name, as in `create<Api>Queries`.
    pub api_name: String,
    /// The planned operations, in the IR's order.
    pub operations: Vec<QueryOperation>,
    /// The resource types of the api's operations, sorted, each once.
    pub resources: Vec<String>,
}

/// A query plan with the warnings found while building it: each paged query that keeps only its
/// plain query (`paging.infinite.skipped`), in the IR's order.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedQueries {
    /// The plan.
    pub plan: QueryPlan,
    /// The warnings, which the family returns with its files.
    pub warnings: Vec<GenerateWarning>,
}
