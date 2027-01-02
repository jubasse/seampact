//! The reply of a page: its body, headers and `Link` for each way of positioning it.
//!
//! The expected values are those the Node runtime writes for the same pages, unless a test says otherwise.

use std::error::Error;

use seampact_runtime::{
    AbsentMember, CacheContract, CallerKind, Failure, Headers, MemberName, ObjectTemplate,
    PageContract, PageFacts, PageHeader, PageLink, PagePosition, PageRequest, Reply, ReplyTag,
    SlotPath, Template, TemplateMember, TextPart, UrlRole,
};
use serde_json::{Map, Value, json};

const MEDIA: &str = "application/json";

const fn slot(name: &'static str) -> Template {
    Template::Slot(SlotPath::new(name, &[]))
}

const fn member(name: &'static str) -> TemplateMember {
    TemplateMember::new(MemberName::Fixed(name), slot(name))
}

/// Every slot a page reply fills, each under its own name.
const EVERY_SLOT: Template = Template::Object(ObjectTemplate::new(&[
    member("items"),
    member("page"),
    member("offset"),
    member("limit"),
    member("from"),
    member("to"),
    member("total"),
    member("totalPages"),
    member("more"),
    member("self"),
    member("first"),
    member("previous"),
    member("next"),
    member("last"),
    member("path"),
    member("status"),
    member("nextCursor"),
    member("previousCursor"),
    member("nextSince"),
    member("complete"),
]));

const EVERY_LINK: &[PageLink] = &[
    PageLink::new("self", UrlRole::SelfLink),
    PageLink::new("first", UrlRole::First),
    PageLink::new("prev", UrlRole::Previous),
    PageLink::new("next", UrlRole::Next),
    PageLink::new("last", UrlRole::Last),
];

const fn every_slot(position: PagePosition, position_param: &'static str) -> PageContract {
    PageContract::new(
        200,
        MEDIA,
        position,
        position_param,
        EVERY_SLOT,
        AbsentMember::Omitted,
    )
    .with_links(EVERY_LINK)
}

const OFFSET: PageContract = every_slot(PagePosition::Offset, "offset")
    .with_limit_param("limit")
    .with_default_limit(2);
const PAGES: PageContract = every_slot(PagePosition::Page, "page")
    .with_limit_param("size")
    .with_default_limit(2);
const CURSOR: PageContract = every_slot(PagePosition::Cursor, "after")
    .with_before_param("before")
    .with_limit_param("limit")
    .with_default_limit(3);
const FORWARD: PageContract = every_slot(PagePosition::Cursor, "cursor")
    .with_limit_param("limit")
    .with_default_limit(3);
const SINCE: PageContract = every_slot(PagePosition::Since, "since");

/// A page of `item_count` items, asked with that query.
struct Asked {
    raw_query: &'static str,
    query: Value,
    item_count: usize,
    facts: PageFacts,
}

impl Asked {
    fn reply(self, contract: &PageContract, headers: Headers) -> Result<Reply, Failure> {
        let items: Vec<Value> = (0..self.item_count).map(|n| json!({ "n": n })).collect();
        let query = match self.query {
            Value::Object(query) => query,
            _ => Map::new(),
        };
        let request = PageRequest {
            raw_path: "/p",
            raw_query: self.raw_query,
            query: &query,
        };

        contract.reply(headers, &request, &items, self.facts)
    }

    /// The members of the body but the items, then the `Link` header.
    fn rendered(self, contract: &PageContract) -> Result<(Value, String), Failure> {
        let item_count = self.item_count;
        let reply = self.reply(contract, Headers::new())?;
        let mut body: Value = serde_json::from_slice(reply.body()).map_err(Failure::unexpected)?;
        let items = body
            .as_object_mut()
            .and_then(|members| members.remove("items"));

        assert_eq!(
            items.and_then(|items| items.as_array().map(Vec::len)),
            Some(item_count)
        );

        Ok((body, header(&reply, "link").unwrap_or_default()))
    }
}

fn header(reply: &Reply, name: &str) -> Option<String> {
    reply
        .headers()
        .iter()
        .find(|(field_name, _)| *field_name == name)
        .map(|(_, value)| String::from_utf8_lossy(value).into_owned())
}

fn links(relations: &[(&str, &str)]) -> String {
    let written: Vec<String> = relations
        .iter()
        .map(|(relation, url)| format!("<{url}>; rel=\"{relation}\""))
        .collect();

    written.join(", ")
}

fn total(total: u64) -> PageFacts {
    PageFacts {
        total: Some(total),
        ..PageFacts::default()
    }
}

fn more(more: bool, total: u64) -> PageFacts {
    PageFacts {
        more: Some(more),
        total: Some(total),
        ..PageFacts::default()
    }
}

#[test]
fn an_offset_page_writes_its_body_header_and_navigation_links() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "limit=2&offset=2",
        query: json!({ "limit": 2, "offset": 2 }),
        item_count: 2,
        facts: total(7),
    }
    .rendered(&OFFSET)?;

    assert_eq!(
        body,
        json!({
            "offset": 2, "limit": 2, "from": 3, "to": 4, "total": 7, "totalPages": 4,
            "self": "?limit=2&offset=2", "first": "?limit=2&offset=0", "previous": "?limit=2&offset=0",
            "next": "?limit=2&offset=4", "last": "?limit=2&offset=6", "path": "/p", "status": 200,
        })
    );
    assert_eq!(
        link,
        links(&[
            ("self", "?limit=2&offset=2"),
            ("first", "?limit=2&offset=0"),
            ("prev", "?limit=2&offset=0"),
            ("next", "?limit=2&offset=4"),
            ("last", "?limit=2&offset=6"),
        ])
    );

    Ok(())
}

#[test]
fn the_page_headers_follow_the_media_type_and_those_of_the_handler() -> Result<(), Failure> {
    const NUMBERED: PageContract = PageContract::new(
        200,
        MEDIA,
        PagePosition::Offset,
        "offset",
        Template::Object(ObjectTemplate::new(&[member("items"), member("total")])),
        AbsentMember::Omitted,
    )
    .with_default_limit(2)
    .with_headers(&[
        PageHeader::new("X-Total-Count", slot("total")),
        PageHeader::new("X-More", slot("more")),
    ]);

    let reply = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 1,
        facts: total(7),
    }
    .reply(&NUMBERED, Headers::from_iter([("X-Trace", "a")]))?;

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.body(), br#"{"items":[{"n":0}],"total":7}"#.as_slice());
    assert_eq!(
        reply.headers().iter().collect::<Vec<_>>(),
        [
            ("content-type", MEDIA.as_bytes()),
            ("x-trace", b"a".as_slice()),
            ("x-total-count", b"7".as_slice()),
        ]
    );

    Ok(())
}

#[test]
fn a_304_of_a_page_keeps_the_headers_and_the_links_of_the_page() -> Result<(), Failure> {
    const PAGED: PageContract = PageContract::new(
        200,
        MEDIA,
        PagePosition::Offset,
        "offset",
        Template::Object(ObjectTemplate::new(&[member("items")])),
        AbsentMember::Omitted,
    )
    .with_default_limit(2)
    .with_headers(&[PageHeader::new("X-Total-Count", slot("total"))])
    .with_links(EVERY_LINK);

    let page = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 2,
        facts: total(7),
    }
    .reply(
        &PAGED,
        Headers::from_iter([("link", "</v2/p>; rel=\"successor-version\"")]),
    )?;
    let paged_link = page
        .headers()
        .iter()
        .filter(|(name, _)| *name == "link")
        .last()
        .map(|(_, value)| value.to_vec());
    let reply = CacheContract::new(ReplyTag::Body).reply(
        page,
        CallerKind::Anonymous,
        &Headers::from_iter([("if-none-match", "*")]),
    );

    assert_eq!(reply.status(), 304);
    assert_eq!(header(&reply, "x-total-count").as_deref(), Some("7"));
    assert_eq!(
        reply
            .headers()
            .iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["x-total-count", "link", "etag"]
    );
    assert_eq!(header(&reply, "link").map(String::into_bytes), paged_link);

    Ok(())
}

/// Node rounds a count past 2^53; here the header writes the digits the body writes.
#[test]
fn a_page_header_keeps_every_digit_of_a_count_past_the_largest_safe_integer() -> Result<(), Failure>
{
    const COUNTED: PageContract = PageContract::new(
        200,
        MEDIA,
        PagePosition::Offset,
        "offset",
        Template::Object(ObjectTemplate::new(&[member("items"), member("total")])),
        AbsentMember::Omitted,
    )
    .with_default_limit(2)
    .with_headers(&[
        PageHeader::new("X-Total-Count", slot("total")),
        PageHeader::new(
            "Content-Range",
            Template::Text(&[
                TextPart::Fixed("items */"),
                TextPart::Slot(SlotPath::new("total", &[])),
            ]),
        ),
        PageHeader::new("X-From", slot("from")),
    ]);

    let reply = Asked {
        raw_query: "offset=45035996273704950",
        query: json!({ "offset": 45_035_996_273_704_950_i64 }),
        item_count: 1,
        facts: total(u64::MAX),
    }
    .reply(&COUNTED, Headers::new())?;

    assert_eq!(
        header(&reply, "x-total-count").as_deref(),
        Some("18446744073709551615")
    );
    assert_eq!(
        header(&reply, "content-range").as_deref(),
        Some("items */18446744073709551615")
    );
    assert_eq!(
        header(&reply, "x-from").as_deref(),
        Some("45035996273704951")
    );

    Ok(())
}

#[test]
fn an_offset_between_two_page_starts_steps_one_limit_each_way() -> Result<(), Failure> {
    let cases = [
        (
            "offset=4&limit=3",
            4,
            "?limit=3&offset=1",
            "?limit=3&offset=7",
        ),
        (
            "limit=3&offset=1",
            1,
            "?limit=3&offset=0",
            "?limit=3&offset=4",
        ),
    ];

    for (raw_query, offset, previous, next) in cases {
        let (body, _) = Asked {
            raw_query,
            query: json!({ "limit": 3, "offset": offset }),
            item_count: 3,
            facts: total(12),
        }
        .rendered(&OFFSET)?;

        assert_eq!(
            (&body["previous"], &body["next"], &body["last"]),
            (&json!(previous), &json!(next), &json!("?limit=3&offset=9")),
            "{raw_query}"
        );
        assert_eq!(body["from"], json!(offset + 1), "{raw_query}");
    }

    Ok(())
}

#[test]
fn no_next_link_is_written_on_the_last_page_and_no_previous_on_the_first() -> Result<(), Failure> {
    let (_, last) = Asked {
        raw_query: "limit=2&offset=6",
        query: json!({ "limit": 2, "offset": 6 }),
        item_count: 1,
        facts: total(7),
    }
    .rendered(&OFFSET)?;
    let (body, first) = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 2,
        facts: total(7),
    }
    .rendered(&OFFSET)?;

    assert_eq!(
        last,
        links(&[
            ("self", "?limit=2&offset=6"),
            ("first", "?limit=2&offset=0"),
            ("prev", "?limit=2&offset=4"),
            ("last", "?limit=2&offset=6"),
        ])
    );
    assert_eq!(
        first,
        links(&[
            ("self", "?"),
            ("first", "?offset=0"),
            ("next", "?offset=2"),
            ("last", "?offset=6"),
        ])
    );
    assert_eq!(
        (&body["limit"], &body["offset"]),
        (&json!(2), &json!(0)),
        "a query without limit or offset"
    );

    Ok(())
}

#[test]
fn an_empty_page_has_no_from_nor_to() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 0,
        facts: total(0),
    }
    .rendered(&OFFSET)?;

    assert_eq!(
        body,
        json!({
            "offset": 0, "limit": 2, "total": 0, "totalPages": 0, "self": "?",
            "first": "?offset=0", "last": "?offset=0", "path": "/p", "status": 200,
        })
    );
    assert_eq!(
        link,
        links(&[("self", "?"), ("first", "?offset=0"), ("last", "?offset=0")])
    );

    Ok(())
}

#[test]
fn a_list_without_a_limit_cannot_be_rendered_as_numbered_pages() {
    const UNLIMITED: PageContract =
        every_slot(PagePosition::Offset, "offset").with_limit_param("limit");
    let asked = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 1,
        facts: total(7),
    };

    let refused = asked.rendered(&UNLIMITED);

    let cause = refused
        .err()
        .and_then(|failure| failure.source().map(ToString::to_string));

    assert_eq!(
        cause.as_deref(),
        Some("the list has numbered pages and no limit. Run `seampact generate` again.")
    );
}

#[test]
fn a_page_is_numbered_from_its_base() -> Result<(), Failure> {
    let (body, _) = Asked {
        raw_query: "size=2&page=3",
        query: json!({ "size": 2, "page": 3 }),
        item_count: 2,
        facts: more(true, 20),
    }
    .rendered(&PAGES)?;

    assert_eq!(
        body,
        json!({
            "page": 3, "offset": 4, "limit": 2, "from": 5, "to": 6, "total": 20, "totalPages": 10,
            "more": true, "self": "?size=2&page=3", "first": "?size=2&page=1",
            "previous": "?size=2&page=2", "next": "?size=2&page=4", "last": "?size=2&page=10",
            "path": "/p", "status": 200,
        })
    );

    let (body, _) = Asked {
        raw_query: "page=1&limit=2",
        query: json!({ "limit": 2, "page": 1 }),
        item_count: 2,
        facts: total(5),
    }
    .rendered(
        &every_slot(PagePosition::Page, "page")
            .numbered_from(0)
            .with_limit_param("limit"),
    )?;

    assert_eq!(
        (
            &body["offset"],
            &body["first"],
            &body["next"],
            &body["last"]
        ),
        (
            &json!(2),
            &json!("?limit=2&page=0"),
            &json!("?limit=2&page=2"),
            &json!("?limit=2&page=2")
        )
    );

    Ok(())
}

#[test]
fn a_handler_that_says_there_is_no_more_gets_no_next_link() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "size=2&page=2",
        query: json!({ "size": 2, "page": 2 }),
        item_count: 2,
        facts: more(false, 20),
    }
    .rendered(&PAGES)?;

    assert_eq!(body.get("next"), None);
    assert_eq!(
        link,
        links(&[
            ("self", "?size=2&page=2"),
            ("first", "?size=2&page=1"),
            ("prev", "?size=2&page=1"),
            ("last", "?size=2&page=10"),
        ])
    );

    Ok(())
}

#[test]
fn a_style_that_writes_no_link_has_no_link_header() -> Result<(), Failure> {
    const BARE: PageContract = PageContract::new(
        200,
        MEDIA,
        PagePosition::Page,
        "page",
        Template::Object(ObjectTemplate::new(&[member("items")])),
        AbsentMember::Omitted,
    )
    .with_limit_param("size")
    .with_default_limit(2);

    let reply = Asked {
        raw_query: "size=2&page=3",
        query: json!({ "size": 2, "page": 3 }),
        item_count: 2,
        facts: PageFacts {
            more: Some(true),
            ..PageFacts::default()
        },
    }
    .reply(&BARE, Headers::new())?;

    assert_eq!(reply.body(), br#"{"items":[{"n":0},{"n":1}]}"#.as_slice());
    assert_eq!(header(&reply, "link"), None);

    Ok(())
}

#[test]
fn a_cursor_page_takes_the_tokens_the_handler_returned() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "limit=3&after=old",
        query: json!({ "limit": 3, "after": "old" }),
        item_count: 3,
        facts: PageFacts {
            next_cursor: Some("n1".to_owned()),
            previous_cursor: Some("p1".to_owned()),
            ..PageFacts::default()
        },
    }
    .rendered(&CURSOR)?;

    assert_eq!(
        body,
        json!({
            "limit": 3, "self": "?limit=3&after=old", "first": "?limit=3",
            "previous": "?limit=3&before=p1", "next": "?limit=3&after=n1", "path": "/p",
            "status": 200, "nextCursor": "n1", "previousCursor": "p1",
        })
    );
    assert_eq!(
        link,
        links(&[
            ("self", "?limit=3&after=old"),
            ("first", "?limit=3"),
            ("prev", "?limit=3&before=p1"),
            ("next", "?limit=3&after=n1"),
        ])
    );

    Ok(())
}

#[test]
fn a_cursor_style_without_a_before_param_goes_back_through_the_same_one() -> Result<(), Failure> {
    let (_, link) = Asked {
        raw_query: "cursor=c0&limit=3",
        query: json!({ "limit": 3, "cursor": "c0" }),
        item_count: 3,
        facts: PageFacts {
            previous_cursor: Some("p1".to_owned()),
            ..PageFacts::default()
        },
    }
    .rendered(&FORWARD)?;
    let (_, without_tokens) = Asked {
        raw_query: "before=x&limit=3",
        query: json!({ "limit": 3, "before": "x" }),
        item_count: 0,
        facts: PageFacts::default(),
    }
    .rendered(&CURSOR)?;

    assert_eq!(
        link,
        links(&[
            ("self", "?cursor=c0&limit=3"),
            ("first", "?limit=3"),
            ("prev", "?limit=3&cursor=p1"),
        ])
    );
    assert_eq!(
        without_tokens,
        links(&[("self", "?before=x&limit=3"), ("first", "?limit=3")])
    );

    Ok(())
}

#[test]
fn a_since_page_links_forward_only() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "since=t1&q=x",
        query: json!({ "since": "t1", "q": "x" }),
        item_count: 1,
        facts: PageFacts {
            next_since: Some("t2".to_owned()),
            complete: Some(false),
            ..PageFacts::default()
        },
    }
    .rendered(&SINCE)?;

    assert_eq!(
        body,
        json!({
            "self": "?since=t1&q=x", "first": "?q=x", "next": "?q=x&since=t2", "path": "/p",
            "status": 200, "nextSince": "t2", "complete": false,
        })
    );
    assert_eq!(
        link,
        links(&[
            ("self", "?since=t1&q=x"),
            ("first", "?q=x"),
            ("next", "?q=x&since=t2"),
        ])
    );

    Ok(())
}

#[test]
fn the_query_is_kept_as_received_and_made_safe_for_a_link() -> Result<(), Failure> {
    let (body, _) = Asked {
        raw_query: "q=a%20b&t=\"<x>\"&%6Fffset=9&&limit=2&offset=2&p=100%&z=%zz&\u{e9}=#",
        query: json!({ "limit": 2, "offset": 2 }),
        item_count: 2,
        facts: total(9),
    }
    .rendered(&OFFSET)?;

    assert_eq!(
        body["self"],
        json!("?q=a%20b&t=%22%3Cx%3E%22&%6Fffset=9&limit=2&offset=2&p=100%25&z=%25zz&%C3%A9=%23")
    );
    assert_eq!(
        body["next"],
        json!("?q=a%20b&t=%22%3Cx%3E%22&limit=2&p=100%25&z=%25zz&%C3%A9=%23&offset=4")
    );

    Ok(())
}

#[test]
fn a_token_is_encoded_as_a_uri_component() -> Result<(), Failure> {
    let (body, _) = Asked {
        raw_query: "q=a+b",
        query: json!({ "q": "a b" }),
        item_count: 3,
        facts: PageFacts {
            next_cursor: Some("a b+c/=&?!'()*~\u{e9}\"%".to_owned()),
            ..PageFacts::default()
        },
    }
    .rendered(&FORWARD)?;

    assert_eq!(
        body["next"],
        json!("?q=a+b&cursor=a%20b%2Bc%2F%3D%26%3F!'()*~%C3%A9%22%25")
    );

    Ok(())
}

/// Node computes with doubles and writes a rounded page number; here the member is left out.
#[test]
fn a_position_the_arithmetic_cannot_hold_has_no_next_page() -> Result<(), Failure> {
    let (body, link) = Asked {
        raw_query: "size=2&page=9223372036854775807",
        query: json!({ "size": 2, "page": i64::MAX }),
        item_count: 2,
        facts: more(true, 20),
    }
    .rendered(&PAGES)?;

    assert_eq!(
        body,
        json!({
            "page": i64::MAX, "limit": 2, "total": 20, "totalPages": 10, "more": true,
            "self": "?size=2&page=9223372036854775807", "first": "?size=2&page=1",
            "last": "?size=2&page=10", "path": "/p", "status": 200,
        })
    );
    assert_eq!(
        link,
        links(&[
            ("self", "?size=2&page=9223372036854775807"),
            ("first", "?size=2&page=1"),
            ("last", "?size=2&page=10"),
        ])
    );

    // The offset of this page holds, the number of the next one does not.
    let (body, _) = Asked {
        raw_query: "size=1&page=9223372036854775807",
        query: json!({ "size": 1, "page": i64::MAX }),
        item_count: 1,
        facts: more(true, 20),
    }
    .rendered(&PAGES)?;

    assert_eq!(
        (&body["to"], body.get("next"), &body["previous"]),
        (
            &json!(i64::MAX),
            None,
            &json!("?size=1&page=9223372036854775806")
        )
    );

    Ok(())
}

/// A route refuses a position past 2^53 - 1, so no page links to one; Node writes a rounded number there.
#[test]
fn no_next_link_leads_past_the_largest_safe_integer() -> Result<(), Failure> {
    let cases = [
        (
            &PAGES,
            "size=1&page=9007199254740990",
            json!({ "size": 1, "page": 9_007_199_254_740_990_i64 }),
            true,
        ),
        (
            &PAGES,
            "size=1&page=9007199254740991",
            json!({ "size": 1, "page": 9_007_199_254_740_991_i64 }),
            false,
        ),
        (
            &OFFSET,
            "limit=2&offset=9007199254740989",
            json!({ "limit": 2, "offset": 9_007_199_254_740_989_i64 }),
            true,
        ),
        (
            &OFFSET,
            "limit=2&offset=9007199254740990",
            json!({ "limit": 2, "offset": 9_007_199_254_740_990_i64 }),
            false,
        ),
    ];

    for (contract, raw_query, query, has_next) in cases {
        let (body, link) = Asked {
            raw_query,
            query,
            item_count: 1,
            facts: PageFacts {
                more: Some(true),
                ..PageFacts::default()
            },
        }
        .rendered(contract)?;

        assert_eq!(body.get("next").is_some(), has_next, "{raw_query}");
        assert_eq!(link.contains("rel=\"next\""), has_next, "{raw_query}");
    }

    Ok(())
}

#[test]
fn no_last_link_leads_past_the_largest_safe_integer() -> Result<(), Failure> {
    let cases = [
        (&PAGES, "size=1&page=1", 9_007_199_254_740_991_u64, true),
        (&PAGES, "size=1&page=1", 9_007_199_254_740_992, false),
        (&OFFSET, "limit=2&offset=0", 9_007_199_254_740_992, true),
        (&OFFSET, "limit=2&offset=0", 9_007_199_254_740_993, false),
    ];

    for (contract, raw_query, records, has_last) in cases {
        let (body, link) = Asked {
            raw_query,
            query: json!({ "size": 1, "page": 1, "limit": 2, "offset": 0 }),
            item_count: 1,
            facts: total(records),
        }
        .rendered(contract)?;

        assert_eq!(
            body.get("last").is_some(),
            has_last,
            "{raw_query} {records}"
        );
        assert_eq!(
            link.contains("rel=\"last\""),
            has_last,
            "{raw_query} {records}"
        );
    }

    Ok(())
}

#[test]
fn a_position_or_a_limit_too_large_to_read_leaves_out_what_follows_from_it() -> Result<(), Failure>
{
    let (body, _) = Asked {
        raw_query: "size=2&page=9223372036854775808",
        query: json!({ "size": 2, "page": 9_223_372_036_854_775_808_u64 }),
        item_count: 2,
        facts: more(true, 20),
    }
    .rendered(&PAGES)?;

    assert_eq!(
        (body.get("page"), body.get("offset"), body.get("next")),
        (None, None, None)
    );

    let (body, _) = Asked {
        raw_query: "limit=9223372036854775808",
        query: json!({ "limit": 9_223_372_036_854_775_808_u64 }),
        item_count: 2,
        facts: total(20),
    }
    .rendered(&OFFSET)?;

    assert_eq!(
        (body.get("limit"), body.get("totalPages"), body.get("next")),
        (None, None, None)
    );

    Ok(())
}

#[test]
fn a_meta_member_without_a_value_follows_the_format() -> Result<(), Failure> {
    const WITH_META: PageContract = PageContract::new(
        200,
        MEDIA,
        PagePosition::Offset,
        "offset",
        Template::Object(ObjectTemplate::new(&[member("items")]).merging("meta")),
        AbsentMember::Null,
    )
    .with_default_limit(2)
    .with_meta(&[member("totalPages"), member("from")]);

    let reply = Asked {
        raw_query: "",
        query: json!({}),
        item_count: 0,
        facts: total(0),
    }
    .reply(&WITH_META, Headers::new())?;

    assert_eq!(
        serde_json::from_slice::<Value>(reply.body()).ok(),
        Some(json!({ "items": [], "totalPages": 0, "from": null }))
    );

    Ok(())
}

#[test]
fn a_page_header_that_is_no_text_or_would_split_the_reply_is_unexpected() {
    const OBJECT_HEADER: PageContract =
        FORWARD.with_headers(&[PageHeader::new("X-Items", slot("items"))]);
    const TOKEN_HEADER: PageContract =
        FORWARD.with_headers(&[PageHeader::new("X-Next", slot("nextCursor"))]);

    for (contract, token) in [(OBJECT_HEADER, "n1"), (TOKEN_HEADER, "a\r\nset-cookie: b")] {
        let asked = Asked {
            raw_query: "",
            query: json!({}),
            item_count: 1,
            facts: PageFacts {
                next_cursor: Some(token.to_owned()),
                ..PageFacts::default()
            },
        };

        assert!(asked.reply(&contract, Headers::new()).is_err(), "{token:?}");
    }
}
