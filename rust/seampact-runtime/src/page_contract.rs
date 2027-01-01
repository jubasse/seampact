//! What the contract says of a paged list (ADR 0002 section 14), and what its handler returns beside the items.

use crate::template::{AbsentMember, Template, TemplateMember};

/// How a paging style positions a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PagePosition {
    /// The request names a page number.
    Page,
    /// The request names the number of records before the page.
    Offset,
    /// The request names a token the handler returned, after or before the page.
    Cursor,
    /// The request names the token from which the changes are listed.
    Since,
}

/// A page URL a style can link to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UrlRole {
    /// The page the caller asked for.
    SelfLink,
    /// The first page.
    First,
    /// The page before.
    Previous,
    /// The page after.
    Next,
    /// The last page.
    Last,
}

/// A response header a paging style writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageHeader {
    pub(crate) name: &'static str,
    pub(crate) value: Template,
}

impl PageHeader {
    /// A header and the template of its value.
    #[must_use]
    pub const fn new(name: &'static str, value: Template) -> Self {
        Self { name, value }
    }
}

/// A `Link` relation a paging style writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageLink {
    pub(crate) relation: &'static str,
    pub(crate) role: UrlRole,
}

impl PageLink {
    /// A relation and the page URL it links to.
    #[must_use]
    pub const fn new(relation: &'static str, role: UrlRole) -> Self {
        Self { relation, role }
    }
}

/// What a handler returns beside the items: the members its paging style asks for, the others `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PageFacts {
    /// The token of the page after, when there is one.
    pub next_cursor: Option<String>,
    /// The token of the page before, when there is one.
    pub previous_cursor: Option<String>,
    /// The token from which the next changes are listed.
    pub next_since: Option<String>,
    /// The number of records of the whole list.
    pub total: Option<u64>,
    /// Whether records follow the page.
    pub more: Option<bool>,
    /// Whether every change is listed.
    pub complete: Option<bool>,
}

/// The page a list answers: where the request carries its position, and what the paging style writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageContract {
    pub(crate) status: u16,
    pub(crate) media: &'static str,
    pub(crate) position: PagePosition,
    pub(crate) position_param: &'static str,
    pub(crate) before_param: Option<&'static str>,
    pub(crate) base: i64,
    pub(crate) limit_param: Option<&'static str>,
    pub(crate) default_limit: Option<i64>,
    pub(crate) body: Template,
    pub(crate) absent: AbsentMember,
    pub(crate) meta: &'static [TemplateMember],
    pub(crate) headers: &'static [PageHeader],
    pub(crate) links: &'static [PageLink],
}

impl PageContract {
    /// A page of that status and media type, whose body the template writes from the response roles.
    ///
    /// Pages are numbered from 1, and the list takes no limit until one is declared.
    #[must_use]
    pub const fn new(
        status: u16,
        media: &'static str,
        position: PagePosition,
        position_param: &'static str,
        body: Template,
        absent: AbsentMember,
    ) -> Self {
        Self {
            status,
            media,
            position,
            position_param,
            before_param: None,
            base: 1,
            limit_param: None,
            default_limit: None,
            body,
            absent,
            meta: &[],
            headers: &[],
            links: &[],
        }
    }

    /// The same with the query param of the token before the page.
    #[must_use]
    pub const fn with_before_param(mut self, before_param: &'static str) -> Self {
        self.before_param = Some(before_param);

        self
    }

    /// The same with its first page numbered `base`.
    #[must_use]
    pub const fn numbered_from(mut self, base: i64) -> Self {
        self.base = base;

        self
    }

    /// The same with the query param of the limit.
    #[must_use]
    pub const fn with_limit_param(mut self, limit_param: &'static str) -> Self {
        self.limit_param = Some(limit_param);

        self
    }

    /// The same with the limit of a request that names none.
    #[must_use]
    pub const fn with_default_limit(mut self, default_limit: i64) -> Self {
        self.default_limit = Some(default_limit);

        self
    }

    /// The same with the meta members the template reads from the slot `meta`.
    #[must_use]
    pub const fn with_meta(mut self, meta: &'static [TemplateMember]) -> Self {
        self.meta = meta;

        self
    }

    /// The same with the response headers of the style.
    #[must_use]
    pub const fn with_headers(mut self, headers: &'static [PageHeader]) -> Self {
        self.headers = headers;

        self
    }

    /// The same with the `Link` relations of the style.
    #[must_use]
    pub const fn with_links(mut self, links: &'static [PageLink]) -> Self {
        self.links = links;

        self
    }
}
