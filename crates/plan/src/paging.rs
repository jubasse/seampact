//! A list's paging style as the boundary runtime renders it (its `PagingEntry`, ADR 0002
//! section 14).
//!
//! Where the request carries the position and the limit, what the handler returns beside the
//! items, and the page body, meta members, headers and `Link` relations the style writes from the
//! response roles.

use seampact_ir::{HandlerResultMember, PagingPosition, UrlRole};

use crate::bodies::{AbsentRendering, NamedRuntimeTemplate, RuntimeTemplate};

/// The paging entry of a paged list whose style the boundary renders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagingEntry {
    /// How the style positions a page; a known position, since an unknown one is refused.
    pub position: PagingPosition,
    /// The query param that carries the position.
    pub position_param: String,
    /// The query param of a cursor style's `before` role, when it has one.
    pub before_param: Option<String>,
    /// The number of the first page: the position role's `base`, else 1.
    pub base: i64,
    /// The query param of the `limit` role, when the style has one.
    pub limit_param: Option<String>,
    /// The limit when the request names none.
    pub default_limit: Option<i64>,
    /// The limit a larger request is clamped to, under the `clamp` over-limit policy.
    pub clamped_limit: Option<i64>,
    /// What the handler returns beside the items, in the style's order.
    pub handler_result: Vec<HandlerResultMember>,
    /// How the style renders an absent member.
    pub absent: AbsentRendering,
    /// The page body: the style's own, or the format's page body.
    pub body: RuntimeTemplate,
    /// The style's meta members, in its order.
    pub meta: Vec<NamedRuntimeTemplate>,
    /// The style's response headers, in its order.
    pub headers: Vec<NamedRuntimeTemplate>,
    /// The `Link` relations the style writes, in its order.
    pub links: Vec<PageLink>,
}

/// A `Link` relation a paging style writes, from a URL role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLink {
    /// The link relation.
    pub rel: String,
    /// The URL role it links to.
    pub role: UrlRole,
}
