//! The cache of a success: its `Cache-Control`, `Vary` and `ETag`, and the 304 of a reply the caller still holds.

use crate::digest::strong_etag;
use crate::headers::Headers;
use crate::reply::Reply;

const NOT_MODIFIED_STATUS: u16 = 304;

const ETAG: &str = "etag";
const IF_NONE_MATCH: &str = "if-none-match";

const WEAK_PREFIX: &str = "W/";
const ANY_TAG: &str = "*";
const TAG_SEPARATOR: char = ',';

/// Who asks, for the choice of `Cache-Control`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallerKind {
    /// A guest, or any caller of a route without identity.
    Anonymous,
    /// A caller with a principal.
    Identified,
}

/// Where the `ETag` of a success comes from, and whether `If-None-Match` can answer it with a 304.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReplyTag {
    /// No tag of the cache's: an `ETag` the reply has stays as it is, and `If-None-Match` is not read.
    Untagged,
    /// The tag of the encoded body, in place of any `ETag` the reply has.
    Body,
    /// The `ETag` the reply has, written from the item's version. A reply without one is tagged as [`ReplyTag::Body`].
    Version,
    /// As [`ReplyTag::Version`], but the version's tag never answers 304.
    ///
    /// For a body with restricted members: two callers may read different bodies of one version.
    VersionWithoutNotModified,
}

/// The tag of one reply.
enum EntityTag {
    Absent,
    OfVersion(String),
    OfBody(String),
}

/// What the contract says of the cache of an operation's successes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[must_use]
pub struct CacheContract {
    tag: ReplyTag,
    anonymous: Option<&'static str>,
    identified: Option<&'static str>,
    vary: Option<&'static str>,
}

impl CacheContract {
    /// A cache with that kind of tag, and neither `Cache-Control` nor `Vary`.
    pub const fn new(tag: ReplyTag) -> Self {
        Self {
            tag,
            anonymous: None,
            identified: None,
            vary: None,
        }
    }

    /// The same with the `Cache-Control` of an anonymous caller.
    pub const fn for_anonymous(mut self, cache_control: &'static str) -> Self {
        self.anonymous = Some(cache_control);

        self
    }

    /// The same with the `Cache-Control` of an identified caller.
    pub const fn for_identified(mut self, cache_control: &'static str) -> Self {
        self.identified = Some(cache_control);

        self
    }

    /// The same with the value of `Vary`, the names joined with `, `.
    pub const fn varying_on(mut self, vary: &'static str) -> Self {
        self.vary = Some(vary);

        self
    }

    /// The success as it goes out: with its cache headers, or the 304 when the request names its tag.
    ///
    /// The reply is the encoded one, after the rights, so that a tag of the body is of what this caller reads. A
    /// success without a body takes no cache header. A 304 keeps the headers of a page and the reply's own `Vary`,
    /// `Content-Location` and `Expires`, and drops every other header the reply had.
    pub fn reply(&self, reply: Reply, caller: CallerKind, request_headers: &Headers) -> Reply {
        if reply.body().is_empty() {
            return reply;
        }

        let tag = self.entity_tag(&reply);

        if let Some(held_tag) = self.held_tag(&tag, request_headers) {
            let mut headers: Headers = reply.not_modified_headers().collect();

            self.append_cache_headers(&mut headers, caller);
            headers.append(ETAG, held_tag);

            return Reply::new(NOT_MODIFIED_STATUS, headers, Vec::new());
        }

        let (status, mut headers, body) = reply.into_parts();

        self.append_cache_headers(&mut headers, caller);

        if let EntityTag::OfBody(body_tag) = tag {
            headers.remove(ETAG);
            headers.append(ETAG, body_tag);
        }

        Reply::new(status, headers, body)
    }

    fn entity_tag(&self, reply: &Reply) -> EntityTag {
        let version_tag = match self.tag {
            ReplyTag::Untagged => return EntityTag::Absent,
            ReplyTag::Body => None,
            ReplyTag::Version | ReplyTag::VersionWithoutNotModified => reply.headers().text(ETAG),
        };

        version_tag.map_or_else(
            || EntityTag::OfBody(strong_etag(reply.body())),
            EntityTag::OfVersion,
        )
    }

    /// The tag of the reply when the request says the caller holds it, so that a 304 answers.
    fn held_tag<'tag>(&self, tag: &'tag EntityTag, request_headers: &Headers) -> Option<&'tag str> {
        let compared = match tag {
            EntityTag::Absent => return None,
            EntityTag::OfVersion(_) if self.tag == ReplyTag::VersionWithoutNotModified => {
                return None;
            }
            EntityTag::OfVersion(compared) | EntityTag::OfBody(compared) => compared,
        };
        let if_none_match = request_headers.text(IF_NONE_MATCH)?;

        names_tag(&if_none_match, compared).then_some(compared)
    }

    fn append_cache_headers(&self, headers: &mut Headers, caller: CallerKind) {
        let cache_control = match caller {
            CallerKind::Anonymous => self.anonymous,
            CallerKind::Identified => self.identified,
        };

        if let Some(cache_control) = cache_control {
            headers.append("cache-control", cache_control);
        }

        if let Some(vary) = self.vary {
            headers.append("vary", vary);
        }
    }
}

/// Whether an `If-None-Match` value names the tag, by the weak comparison.
///
/// The value is cut at every comma, as Node cuts it, so only `*` names a tag that holds one.
fn names_tag(if_none_match: &str, tag: &str) -> bool {
    if_none_match
        .split(TAG_SEPARATOR)
        .map(str::trim)
        .any(|listed| {
            listed == ANY_TAG || listed == tag || listed.strip_prefix(WEAK_PREFIX) == Some(tag)
        })
}
