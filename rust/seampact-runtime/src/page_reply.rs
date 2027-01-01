//! The reply of a page: the slots the request and the handler fill, then the body, the headers and `Link`.

use std::iter;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::failure::Failure;
use crate::headers::Headers;
use crate::input_value::MAX_SAFE_INTEGER;
use crate::page_contract::{PageContract, PageFacts, PagePosition, UrlRole};
use crate::query;
use crate::reply::Reply;
use crate::response_contract::check_sendable;
use crate::template::{self, AbsentMember, ObjectTemplate, Template};

/// What the reply of a page reads of the request: the raw path and query, and the decoded query.
#[derive(Clone, Copy, Debug)]
pub struct PageRequest<'request> {
    /// The path as received.
    pub raw_path: &'request str,
    /// The query as received, without the `?`.
    pub raw_query: &'request str,
    /// The decoded query, from which the limit and the position are read.
    pub query: &'request Map<String, Value>,
}

/// The numbers and the URLs the position of a page gives, `None` where there is none.
#[derive(Debug, Default)]
struct PagePlace {
    page: Option<i64>,
    offset: Option<i64>,
    from: Option<i64>,
    to: Option<i64>,
    first: Option<String>,
    previous: Option<String>,
    next: Option<String>,
    last: Option<String>,
}

/// What numbered pages count from: the limit, the records and the pages.
#[derive(Clone, Copy, Debug)]
struct PageCounts {
    limit: Option<i64>,
    total_pages: Option<u64>,
    item_count: usize,
}

impl PageContract {
    /// The reply of the handler's page, with the headers it answered. The items are those the caller may see.
    ///
    /// A number the request or the arithmetic cannot hold leaves out what follows from it, the next page first.
    ///
    /// # Errors
    ///
    /// The unexpected failure of items that are no JSON array, of numbered pages without a limit, of a page header that
    /// is not a text, or of a header value that HTTP cannot carry.
    pub fn reply(
        &self,
        headers: Headers,
        request: &PageRequest<'_>,
        items: &impl Serialize,
        facts: PageFacts,
    ) -> Result<Reply, Failure> {
        let items = serde_json::to_value(items).map_err(Failure::unexpected)?;
        let Some(item_count) = items.as_array().map(Vec::len) else {
            return Err(Failure::unexpected("the items of a page are not a list"));
        };
        let limit = self.sent_or_default_limit(request.query);
        let counts = PageCounts {
            limit,
            total_pages: facts.total.zip(limit).and_then(page_count),
            item_count,
        };
        let place = match self.position {
            PagePosition::Page | PagePosition::Offset => {
                self.numbered_place(request, &facts, counts)?
            }
            PagePosition::Cursor => self.token_place(
                request.raw_query,
                facts.next_cursor.as_deref(),
                facts.previous_cursor.as_deref(),
            ),
            PagePosition::Since => {
                self.token_place(request.raw_query, facts.next_since.as_deref(), None)
            }
        };
        let own_url = page_url(&query::without_members(request.raw_query, &[]));
        let relations = self.link_relations(&own_url, &place);
        let mut slots = filled_slots([
            ("items", Some(items)),
            ("status", Some(Value::from(self.status))),
            ("path", Some(Value::from(request.raw_path))),
            ("nextCursor", facts.next_cursor.map(Value::from)),
            ("previousCursor", facts.previous_cursor.map(Value::from)),
            ("nextSince", facts.next_since.map(Value::from)),
            ("total", facts.total.map(Value::from)),
            ("more", facts.more.map(Value::from)),
            ("complete", facts.complete.map(Value::from)),
            ("limit", counts.limit.map(Value::from)),
            ("totalPages", counts.total_pages.map(Value::from)),
            ("self", Some(Value::from(own_url))),
            ("page", place.page.map(Value::from)),
            ("offset", place.offset.map(Value::from)),
            ("from", place.from.map(Value::from)),
            ("to", place.to.map(Value::from)),
            ("first", place.first.map(Value::from)),
            ("previous", place.previous.map(Value::from)),
            ("next", place.next.map(Value::from)),
            ("last", place.last.map(Value::from)),
        ]);

        let meta = Template::Object(ObjectTemplate::new(self.meta));

        if let Some(meta) = meta.render_value(&slots, self.absent) {
            slots.insert("meta".to_owned(), meta);
        }

        let body = serde_json::to_vec(&self.body.render(&slots, self.absent))
            .map_err(Failure::unexpected)?;
        let mut fields = Headers::from_iter([("content-type", self.media)]);

        fields.extend(headers);
        let field_count_before_page = fields.iter().len();

        self.append_page_headers(&mut fields, &slots)?;

        if !relations.is_empty() {
            fields.append("link", relations.join(", "));
        }

        check_sendable(&fields)?;

        let page_header_count = fields.iter().len() - field_count_before_page;

        Ok(Reply::new(self.status, fields, body).with_page_headers(page_header_count))
    }

    fn sent_limit<'query>(&self, query: &'query Map<String, Value>) -> Option<&'query Value> {
        self.limit_param.and_then(|name| query.get(name))
    }

    fn sent_or_default_limit(&self, query: &Map<String, Value>) -> Option<i64> {
        match self.sent_limit(query) {
            Some(sent) => sent.as_i64(),
            None => self.default_limit,
        }
    }

    /// A page or offset position: the boundary counts the page, its records and the URLs from the request.
    fn numbered_place(
        &self,
        request: &PageRequest<'_>,
        facts: &PageFacts,
        counts: PageCounts,
    ) -> Result<PagePlace, Failure> {
        if self.default_limit.is_none() && self.sent_limit(request.query).is_none() {
            return Err(Failure::unexpected(
                "the list has numbered pages and no limit. Run `seampact generate` again.",
            ));
        }

        let is_page_number = self.position == PagePosition::Page;
        let first_position = if is_page_number { self.base } else { 0 };
        let sent_position = request
            .query
            .get(self.position_param)
            .map_or(Some(first_position), Value::as_i64);
        let page = sent_position.filter(|_| is_page_number);
        let offset = if is_page_number {
            page.and_then(|page| page.checked_sub(self.base)?.checked_mul(counts.limit?))
        } else {
            sent_position
        };

        // The position value of the page at an index, as the request writes it.
        let position_at = |index: i64| {
            if is_page_number {
                self.base.checked_add(index)
            } else {
                index.checked_mul(counts.limit?)
            }
        };
        let url_with = |position: i64| {
            page_url(&query::with_member(
                request.raw_query,
                self.position_param,
                &position.to_string(),
            ))
        };
        let next_offset = offset.and_then(|offset| offset.checked_add(counts.limit?));
        let has_next = next_offset.is_some_and(|next_offset| match facts.more {
            Some(more) => more,
            None => facts
                .total
                .is_some_and(|total| i128::from(next_offset) < i128::from(total)),
        });

        // An offset the client chose need not fall on a page start: the next page starts one limit further.
        let next_position = if is_page_number {
            offset.and_then(|offset| {
                position_at(offset.checked_div_euclid(counts.limit?)?.checked_add(1)?)
            })
        } else {
            next_offset
        };

        // An offset between two page starts goes back one limit, never below the first record.
        let previous_position = offset.filter(|offset| *offset > 0).and_then(|offset| {
            let previous_offset = offset.checked_sub(counts.limit?)?.max(0);

            if is_page_number {
                position_at(previous_offset.checked_div_euclid(counts.limit?)?)
            } else {
                Some(previous_offset)
            }
        });
        let last_position = counts.total_pages.and_then(|total_pages| {
            position_at(i64::try_from(total_pages.saturating_sub(1)).ok()?)
        });
        // A route refuses a position past 2^53 - 1, so no page links to one.
        let is_accepted = |position: &i64| *position <= MAX_SAFE_INTEGER;
        let item_count = i64::try_from(counts.item_count)
            .ok()
            .filter(|count| *count > 0);

        Ok(PagePlace {
            page,
            offset,
            from: item_count.and_then(|_| offset?.checked_add(1)),
            to: item_count.and_then(|count| offset?.checked_add(count)),
            first: position_at(0).map(url_with),
            previous: previous_position.map(url_with),
            next: next_position
                .filter(|position| has_next && is_accepted(position))
                .map(url_with),
            last: last_position.filter(is_accepted).map(url_with),
        })
    }

    /// A cursor or since position: the URLs carry the tokens the handler returned.
    fn token_place(
        &self,
        raw_query: &str,
        next_token: Option<&str>,
        previous_token: Option<&str>,
    ) -> PagePlace {
        let position_params: Vec<&str> = iter::once(self.position_param)
            .chain(self.before_param)
            .collect();
        let without_position = query::without_members(raw_query, &position_params);
        let url_with = |param: &str, token: &str| {
            page_url(&query::with_member(&without_position, param, token))
        };
        let before_param = self.before_param.unwrap_or(self.position_param);

        PagePlace {
            first: Some(page_url(&without_position)),
            next: next_token.map(|token| url_with(self.position_param, token)),
            previous: previous_token.map(|token| url_with(before_param, token)),
            ..PagePlace::default()
        }
    }

    fn link_relations(&self, own_url: &str, place: &PagePlace) -> Vec<String> {
        self.links
            .iter()
            .filter_map(|link| {
                let url = match link.role {
                    UrlRole::SelfLink => Some(own_url),
                    UrlRole::First => place.first.as_deref(),
                    UrlRole::Previous => place.previous.as_deref(),
                    UrlRole::Next => place.next.as_deref(),
                    UrlRole::Last => place.last.as_deref(),
                }?;

                Some(format!("<{url}>; rel=\"{}\"", link.relation))
            })
            .collect()
    }

    fn append_page_headers(
        &self,
        fields: &mut Headers,
        slots: &Map<String, Value>,
    ) -> Result<(), Failure> {
        for header in self.headers {
            let value = header.value.render_value(slots, AbsentMember::Omitted);
            let Some(value) = value.filter(|value| !value.is_null()) else {
                continue;
            };
            let Some(text) = template::scalar_text(&value) else {
                return Err(Failure::unexpected(format!(
                    "the page header '{}' is not a text value. Run `seampact generate` again.",
                    header.name
                )));
            };

            fields.append(header.name, text);
        }

        Ok(())
    }
}

/// The slots that have a value; a template tells one without from one filled with `null`.
fn filled_slots<const COUNT: usize>(slots: [(&str, Option<Value>); COUNT]) -> Map<String, Value> {
    slots
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), value?)))
        .collect()
}

fn page_count((total, limit): (u64, i64)) -> Option<u64> {
    let limit = u64::try_from(limit).ok().filter(|limit| *limit > 0)?;

    Some(total.div_ceil(limit))
}

/// A query-only reference (RFC 3986): it resolves against the URL the client called, so it keeps a path prefix a
/// reverse proxy stripped. An empty query is `?`, since an empty reference would keep the called query.
fn page_url(query: &str) -> String {
    format!("?{query}")
}
