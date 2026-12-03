//! How an infinite query builds its next page's request from the page facts the client read
//! (ADR 0021 "Paged lists"): the request member that carries the position, the limit, and the
//! facts that say whether a page follows.

/// Where a request role sits in the client's request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequestPlacement {
    /// A query parameter.
    Query,
    /// A request header.
    Header,
}

impl RequestPlacement {
    /// The placement as the front runtime's `RequestMember` writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Query => "query",
            Self::Header => "header",
        }
    }
}

/// A request role's member: a query parameter by its name, or a header by its lower-case key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RequestMember {
    /// Where the role sits.
    pub placement: RequestPlacement,
    /// The query parameter's name, or the header's lower-case key.
    pub key: String,
}

/// A fact that tells a page or an offset list that a page follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NextPageEvidence {
    /// The page says whether more follow.
    More,
    /// The number of pages.
    TotalPages,
    /// The number of items, read with a limit.
    Total,
    /// A `next` link.
    Next,
}

impl NextPageEvidence {
    /// Every fact, in the order the front runtime reads them.
    pub const ALL: [Self; 4] = [Self::More, Self::TotalPages, Self::Total, Self::Next];

    /// The fact as the front runtime names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::More => "more",
            Self::TotalPages => "totalPages",
            Self::Total => "total",
            Self::Next => "next",
        }
    }
}

/// How a page or an offset list positions its pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PagedPosition {
    /// A page number.
    Page,
    /// An item offset.
    Offset,
}

impl PagedPosition {
    /// The position as the front runtime's `NextPageRule` writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Offset => "offset",
        }
    }
}

/// How an infinite query loads the next page of a paged operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextPageRule {
    /// The next cursor the page carries goes into `member`.
    Cursor {
        /// The request member of the cursor.
        member: RequestMember,
    },
    /// The next page number or offset goes into `member`, while the evidence says a page follows.
    Paged {
        /// A page number or an item offset.
        position: PagedPosition,
        /// The request member of the page number or offset.
        member: RequestMember,
        /// The request member of the limit, when the style has one.
        limit: Option<RequestMember>,
        /// The operation's default limit, when it declares one.
        default_limit: Option<i64>,
        /// The first page's number; 0 for an offset.
        base: i64,
        /// The facts that say a page follows, in [`NextPageEvidence::ALL`] order; never empty.
        evidence: Vec<NextPageEvidence>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_each_fact_once_in_the_runtime_order() {
        let names: Vec<&str> = NextPageEvidence::ALL
            .iter()
            .map(|fact| fact.as_str())
            .collect();

        assert_eq!(names, ["more", "totalPages", "total", "next"]);
    }
}
