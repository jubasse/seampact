//! The cache headers of a success and the 304 of a reply the caller holds, as the generated code asks for them.

use seampact_runtime::{
    CacheContract, CallerKind, EmptyResponse, Failure, Headers, JsonResponse, Reply, ReplyTag,
    strong_etag,
};
use serde_json::json;

const MEDIA: &str = "application/json";
const PRIVATE: &str = "private, max-age=60";
const PUBLIC: &str = "public, max-age=60";
const NO_STORE: &str = "no-store";
const VARY: &str = "Authorization, Accept-Language";
const VERSION_TAG: &str = "\"7\"";

const fn cache(tag: ReplyTag) -> CacheContract {
    CacheContract::new(tag)
        .for_identified(PRIVATE)
        .for_anonymous(PUBLIC)
        .varying_on(VARY)
}

const EXPIRES: &str = "Thu, 01 Jan 2099 00:00:00 GMT";
const BODY: CacheContract = cache(ReplyTag::Body);
const VERSION: CacheContract = cache(ReplyTag::Version);

fn success(headers: &[(&str, &str)]) -> Result<Reply, Failure> {
    JsonResponse::new(200, MEDIA).reply(
        headers.iter().copied().collect(),
        "/v1/tasks/1",
        &json!({ "title": "Plan" }),
    )
}

fn if_none_match(values: &[&str]) -> Headers {
    values
        .iter()
        .map(|value| ("If-None-Match", *value))
        .collect()
}

fn fields(reply: &Reply) -> Vec<(&str, String)> {
    reply
        .headers()
        .iter()
        .map(|(name, value)| (name, String::from_utf8_lossy(value).into_owned()))
        .collect()
}

fn owned<'name>(fields: &[(&'name str, &str)]) -> Vec<(&'name str, String)> {
    fields
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect()
}

#[test]
fn each_kind_of_caller_gets_its_own_cache_control() -> Result<(), Failure> {
    for (caller, cache_control) in [
        (CallerKind::Anonymous, PUBLIC),
        (CallerKind::Identified, PRIVATE),
    ] {
        let reply = cache(ReplyTag::Untagged).reply(success(&[])?, caller, &Headers::new());

        assert_eq!(
            fields(&reply),
            owned(&[
                ("content-type", MEDIA),
                ("cache-control", cache_control),
                ("vary", VARY),
            ]),
            "{caller:?}"
        );
    }

    Ok(())
}

#[test]
fn a_cache_without_a_value_for_the_caller_writes_no_cache_control_nor_vary() -> Result<(), Failure>
{
    let only_identified = CacheContract::new(ReplyTag::Untagged).for_identified(PRIVATE);
    let reply = only_identified.reply(success(&[])?, CallerKind::Anonymous, &Headers::new());

    assert_eq!(fields(&reply), owned(&[("content-type", MEDIA)]));

    Ok(())
}

#[test]
fn a_reply_no_one_may_store_is_still_tagged_and_answers_304() -> Result<(), Failure> {
    let unstored = CacheContract::new(ReplyTag::Body)
        .for_identified(NO_STORE)
        .for_anonymous(NO_STORE);
    let tag = strong_etag(success(&[])?.body());
    let reply = unstored.reply(
        success(&[])?,
        CallerKind::Identified,
        &if_none_match(&[&tag]),
    );

    assert_eq!(reply.status(), 304);
    assert_eq!(
        fields(&reply),
        owned(&[("cache-control", NO_STORE), ("etag", &tag)])
    );

    Ok(())
}

#[test]
fn a_request_without_if_none_match_gets_the_body_and_its_tag() -> Result<(), Failure> {
    let body = success(&[])?.body().to_vec();
    let tag = strong_etag(&body);
    let reply = BODY.reply(success(&[])?, CallerKind::Identified, &Headers::new());

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.body(), body.as_slice());
    assert_eq!(
        fields(&reply),
        owned(&[
            ("content-type", MEDIA),
            ("cache-control", PRIVATE),
            ("vary", VARY),
            ("etag", &tag),
        ])
    );

    Ok(())
}

#[test]
fn a_304_has_the_cache_headers_and_the_tag_without_body_nor_content_type() -> Result<(), Failure> {
    let tag = strong_etag(success(&[])?.body());
    let reply = BODY.reply(
        success(&[])?,
        CallerKind::Anonymous,
        &if_none_match(&[&tag]),
    );

    assert_eq!(reply.status(), 304);
    assert_eq!(reply.body(), [0_u8; 0]);
    assert_eq!(
        fields(&reply),
        owned(&[("cache-control", PUBLIC), ("vary", VARY), ("etag", &tag)])
    );

    Ok(())
}

#[test]
fn a_304_keeps_of_the_handler_only_what_a_cache_updates_from_it() -> Result<(), Failure> {
    let answered = success(&[
        ("etag", VERSION_TAG),
        ("deprecation", "@1"),
        ("link", "</v2/tasks>; rel=\"successor-version\""),
        ("x-handler", "1"),
        ("Vary", "Accept-Language"),
        ("content-location", "/v1/fr/tasks/1"),
        ("expires", EXPIRES),
    ])?;
    let reply = VERSION.reply(answered, CallerKind::Identified, &if_none_match(&["*"]));

    assert_eq!(reply.status(), 304);
    assert_eq!(
        fields(&reply),
        owned(&[
            ("vary", "Accept-Language"),
            ("content-location", "/v1/fr/tasks/1"),
            ("expires", EXPIRES),
            ("cache-control", PRIVATE),
            ("vary", VARY),
            ("etag", VERSION_TAG),
        ])
    );

    Ok(())
}

#[test]
fn if_none_match_is_compared_weakly_over_every_tag_it_lists() -> Result<(), Failure> {
    let cases: [(&[&str], u16); 11] = [
        (&["\"7\""], 304),
        (&["W/\"7\""], 304),
        (&["\"1\", \"7\""], 304),
        (&["\"1\",\"7\" "], 304),
        (&["\"1\", *"], 304),
        (&["*"], 304),
        (&["\"1\"", "\"7\""], 304),
        (&["\"1\""], 200),
        (&["w/\"7\""], 200),
        (&["7"], 200),
        (&[""], 200),
    ];

    for (lines, status) in cases {
        let reply = VERSION.reply(
            success(&[("etag", VERSION_TAG)])?,
            CallerKind::Identified,
            &if_none_match(lines),
        );

        assert_eq!(reply.status(), status, "If-None-Match {lines:?}");
    }

    Ok(())
}

#[test]
fn a_tag_that_holds_a_comma_is_named_by_the_star_only() -> Result<(), Failure> {
    for (line, status) in [("\"a,b\"", 200), ("*", 304)] {
        let reply = VERSION.reply(
            success(&[("etag", "\"a,b\"")])?,
            CallerKind::Identified,
            &if_none_match(&[line]),
        );

        assert_eq!(reply.status(), status, "If-None-Match {line}");
    }

    Ok(())
}

#[test]
fn an_if_none_match_that_is_not_text_names_no_tag() -> Result<(), Failure> {
    let headers = Headers::from_iter([("if-none-match", [0xff_u8, 0xfe].as_slice())]);
    let reply = BODY.reply(success(&[])?, CallerKind::Identified, &headers);

    assert_eq!(reply.status(), 200);

    Ok(())
}

#[test]
fn a_version_tag_goes_out_once() -> Result<(), Failure> {
    let sent = VERSION.reply(
        success(&[("etag", VERSION_TAG)])?,
        CallerKind::Identified,
        &Headers::new(),
    );

    assert_eq!(
        fields(&sent),
        owned(&[
            ("content-type", MEDIA),
            ("etag", VERSION_TAG),
            ("cache-control", PRIVATE),
            ("vary", VARY),
        ])
    );

    Ok(())
}

#[test]
fn a_version_tag_of_a_body_with_restricted_members_never_answers_304() -> Result<(), Failure> {
    let guarded = cache(ReplyTag::VersionWithoutNotModified);

    for line in [VERSION_TAG, "W/\"7\"", "*"] {
        let reply = guarded.reply(
            success(&[("etag", VERSION_TAG)])?,
            CallerKind::Identified,
            &if_none_match(&[line]),
        );

        assert_eq!(reply.status(), 200, "If-None-Match {line}");
        assert_ne!(reply.body(), [0_u8; 0]);
        assert!(fields(&reply).contains(&("etag", VERSION_TAG.to_owned())));
    }

    Ok(())
}

#[test]
fn a_versioned_success_without_a_version_tag_is_tagged_by_its_bytes() -> Result<(), Failure> {
    let tag = strong_etag(success(&[])?.body());

    for kind in [ReplyTag::Version, ReplyTag::VersionWithoutNotModified] {
        let reply = cache(kind).reply(
            success(&[])?,
            CallerKind::Identified,
            &if_none_match(&[&tag]),
        );

        assert_eq!(reply.status(), 304, "{kind:?}");
    }

    Ok(())
}

#[test]
fn the_tag_of_the_body_takes_the_place_of_an_etag_the_reply_had() -> Result<(), Failure> {
    let tag = strong_etag(success(&[])?.body());
    let reply = BODY.reply(
        success(&[("ETag", "\"answered\"")])?,
        CallerKind::Identified,
        &if_none_match(&["\"answered\""]),
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(
        fields(&reply),
        owned(&[
            ("content-type", MEDIA),
            ("cache-control", PRIVATE),
            ("vary", VARY),
            ("etag", &tag),
        ])
    );

    Ok(())
}

#[test]
fn an_untagged_success_keeps_its_own_etag_and_never_answers_304() -> Result<(), Failure> {
    let reply = cache(ReplyTag::Untagged).reply(
        success(&[("etag", VERSION_TAG)])?,
        CallerKind::Identified,
        &if_none_match(&[VERSION_TAG, "*"]),
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(
        fields(&reply),
        owned(&[
            ("content-type", MEDIA),
            ("etag", VERSION_TAG),
            ("cache-control", PRIVATE),
            ("vary", VARY),
        ])
    );

    Ok(())
}

#[test]
fn a_success_without_a_body_takes_no_cache_header() -> Result<(), Failure> {
    let answered = EmptyResponse::new(204).reply(Headers::new())?;
    let reply = BODY.reply(
        answered.clone(),
        CallerKind::Identified,
        &if_none_match(&["*"]),
    );

    assert_eq!(reply, answered);

    Ok(())
}
