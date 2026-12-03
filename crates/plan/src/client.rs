//! The fetch client's reading of the contract (ADR 0021): what the generated client tells its
//! runtime about each operation, and where it finds a success payload and a page's facts.
//!
//! A client family renders each operation's plan into the runtime's `OperationPlan` value, and
//! the MSW target writes its mock answers from the same plan, so a mock answers only what the
//! client reads. Every form the client cannot send or read is refused by name while planning.

use seampact_ir::{ErrorCode, HttpMethod};

use crate::{FilledIdempotency, QueryListWire};

mod operation_plan;
mod success_plan;
mod success_reader;
mod wire_format;

pub use operation_plan::plan_operation;
pub use wire_format::refuse_format_forms;

/// One operation's plan, with what the client's method type needs beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOperation {
    /// What the generated client tells its runtime about the operation.
    pub plan: OperationPlan,
    /// The headers the client fills itself, as lower-case request keys: the method type makes
    /// them optional.
    pub filled_header_keys: Vec<String>,
    /// A deadline header with no budget: the caller passes the timeout the header carries.
    pub needs_timeout: bool,
}

/// What the generated client tells its runtime about one operation; the runtime's
/// `OperationPlan` type checks the generated value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationPlan {
    /// The operation's method; an unknown one is refused and kept.
    pub method: HttpMethod,
    /// The operation's path template, as the IR writes it.
    pub path: String,
    /// The query params the client sends, in the operation's order; a refused one is left out.
    pub query: Vec<QueryParamPlan>,
    /// The header params, in the operation's order.
    pub headers: Vec<RequestHeaderPlan>,
    /// Whether the request has a JSON body.
    pub has_json_body: bool,
    /// The derived idempotency policy's headers, when the operation has one.
    pub idempotency: Option<FilledIdempotency>,
    /// The operation's time budget in milliseconds.
    pub budget_ms: Option<i64>,
    /// The header that carries the deadline.
    pub deadline_header: Option<String>,
    /// How the client reads each success, in the responses' order; the derived `304` is left out.
    pub successes: Vec<SuccessPlan>,
    /// Whether the operation answers a derived `304 Not Modified` (an `ETag` revalidation).
    pub not_modified: bool,
    /// The declared errors the client recognises, in the operation's order.
    pub errors: Vec<ErrorPlan>,
}

/// A query param the client sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryParamPlan {
    /// The param's wire name.
    pub name: String,
    /// How its value goes on the wire.
    pub wire: QueryParamWire,
}

/// How a query value goes on the wire, in `style: form`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryParamWire {
    /// One text value.
    Text,
    /// One number value.
    Number,
    /// A list, sent as its [`QueryListWire`] says.
    List(QueryListWire),
}

impl QueryParamWire {
    /// The form as the client runtime names it: `text`, `number`, `list` or `repeatedList`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::List(list_wire) => list_wire.as_str(),
        }
    }
}

/// A header param of the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestHeaderPlan {
    /// The lower-case key the caller passes the value under.
    pub key: String,
    /// The header's name as the IR writes it.
    pub wire_name: String,
}

/// How the client reads one success response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuccessPlan {
    /// A success with no body.
    Empty {
        /// The response status.
        status: i64,
    },
    /// An item, table or list body, its payload at `payload`.
    Payload {
        /// The response status.
        status: i64,
        /// The response shape.
        shape: PayloadShape,
        /// The member path of the payload in the body; empty for the bare payload.
        payload: Vec<String>,
    },
    /// A page of a paged list.
    Page {
        /// The response status.
        status: i64,
        /// The member path of the items in the body; empty for a bare list.
        items: Vec<String>,
        /// The page facts the client reads, each role once, in reading order.
        facts: Vec<PageFact>,
    },
}

/// The response shapes whose body carries a payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PayloadShape {
    /// One record.
    Item,
    /// A record table.
    Table,
    /// An unpaged list.
    List,
}

impl PayloadShape {
    /// The shape as the IR and the client runtime write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Table => "table",
            Self::List => "list",
        }
    }
}

/// A declared error the client recognises by its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorPlan {
    /// The error code.
    pub code: ErrorCode,
    /// The status the errors registry gives it.
    pub status: i64,
    /// The members of its params schema, when it declares one.
    pub params: Option<Vec<String>>,
}

/// One fact of a page, named after its response role (ADR 0002 section 14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFact {
    /// The response role, such as `nextCursor` or `total`.
    pub role: String,
    /// The kind of value the role holds.
    pub value: FactValue,
    /// Whether every page carries it; a `Link` relation never is, since servers leave one out
    /// at an end of the list.
    pub required: bool,
    /// Where the client finds it.
    pub source: FactSource,
}

/// The kind of value a page fact holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FactValue {
    /// A number.
    Number,
    /// A text.
    Text,
    /// A boolean.
    Boolean,
}

impl FactValue {
    /// The kind as the client runtime names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Text => "text",
            Self::Boolean => "boolean",
        }
    }
}

/// Where the client finds a page fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FactSource {
    /// A member path in the JSON body.
    Body {
        /// The member path.
        path: Vec<String>,
    },
    /// A response header.
    Header {
        /// The header name.
        header: String,
    },
    /// A `Link` relation.
    Link {
        /// The relation.
        rel: String,
    },
    /// A query param of a `Link` target: the cursor of the `next` or `previous` page.
    LinkParam {
        /// The relation.
        rel: String,
        /// The query param that carries the value.
        param: String,
    },
}

#[cfg(test)]
mod tests {
    use seampact_ir::{QueryWireKind, ResponseShape};

    use super::*;

    #[test]
    fn writes_each_payload_shape_as_a_known_ir_response_shape() {
        for shape in [PayloadShape::Item, PayloadShape::Table, PayloadShape::List] {
            assert!(ResponseShape::known(shape.as_str()).is_some(), "{shape:?}");
        }
    }

    #[test]
    fn writes_a_single_query_value_as_its_ir_wire_kind() {
        assert_eq!(
            QueryWireKind::known(QueryParamWire::Text.as_str()),
            Some(QueryWireKind::Text)
        );
        assert_eq!(
            QueryWireKind::known(QueryParamWire::Number.as_str()),
            Some(QueryWireKind::Number)
        );
    }
}
