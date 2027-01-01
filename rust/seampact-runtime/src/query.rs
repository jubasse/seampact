//! The query parameters, decoded from the raw query as a form, and the raw query a link is rewritten from.

use std::collections::BTreeMap;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Map, Value};

use crate::parameter::{ParameterRule, WireDecoding};
use crate::response_headers::NOT_UNRESERVED;

/// The bytes a URI component encodes, as JavaScript's `encodeURIComponent` does.
const NOT_URI_COMPONENT: &AsciiSet = &NOT_UNRESERVED
    .remove(b'!')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// The bytes outside the RFC 3986 query set. `%` is treated apart, since an escape is kept as sent.
const NOT_QUERY_SAFE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b':')
    .remove(b'@')
    .remove(b'/')
    .remove(b'?');

const ESCAPE_DIGITS: usize = 2;

/// The members of a raw query by name.
///
/// A member no rule declares is kept as text, for the validation to refuse it. So is a repeated
/// one, as the list of its values: a proxy that reads the first and a server that reads the last
/// would disagree.
pub(crate) fn decode(rules: &[ParameterRule], raw_query: &str) -> Map<String, Value> {
    let mut values_by_name: BTreeMap<String, Vec<Value>> = BTreeMap::new();

    for raw_member in raw_query.split('&').filter(|member| !member.is_empty()) {
        let (raw_name, raw_value) = raw_member.split_once('=').unwrap_or((raw_member, ""));
        let name = decode_component(raw_name);
        let value = match find_rule(rules, &name) {
            Some(rule) => rule.decode(raw_value, decode_component),
            None => Value::from(decode_component(raw_value)),
        };

        values_by_name.entry(name).or_default().push(value);
    }

    values_by_name
        .into_iter()
        .map(|(name, values)| {
            let value = member_value(find_rule(rules, &name), values);

            (name, value)
        })
        .collect()
}

/// The raw query without the members of those names, every other pair kept as received, made link-safe.
pub(crate) fn without_members(raw_query: &str, names: &[&str]) -> String {
    kept_pairs(raw_query, names).join("&")
}

/// The raw query with the member `name` set to `value` after the others, which are kept as received.
pub(crate) fn with_member(raw_query: &str, name: &str, value: &str) -> String {
    let mut pairs = kept_pairs(raw_query, &[name]);

    pairs.push(format!(
        "{}={}",
        utf8_percent_encode(name, NOT_URI_COMPONENT),
        utf8_percent_encode(value, NOT_URI_COMPONENT)
    ));

    pairs.join("&")
}

fn kept_pairs(raw_query: &str, left_out: &[&str]) -> Vec<String> {
    raw_query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter(|pair| {
            let raw_name = pair.split_once('=').map_or(*pair, |(raw_name, _)| raw_name);

            !left_out.contains(&decode_component(raw_name).as_str())
        })
        .map(link_safe)
        .collect()
}

/// A raw `>` or `"` the server accepted would break the `Link` target built from the pair.
fn link_safe(pair: &str) -> String {
    let mut parts = pair.split('%');
    let mut safe = String::new();

    if let Some(before_any_percent) = parts.next() {
        safe.extend(utf8_percent_encode(before_any_percent, NOT_QUERY_SAFE));
    }

    for after_percent in parts {
        let is_escape = after_percent
            .bytes()
            .take(ESCAPE_DIGITS)
            .filter(u8::is_ascii_hexdigit)
            .count()
            == ESCAPE_DIGITS;

        safe.push_str(if is_escape { "%" } else { "%25" });
        safe.extend(utf8_percent_encode(after_percent, NOT_QUERY_SAFE));
    }

    safe
}

fn find_rule<'rules>(rules: &'rules [ParameterRule], name: &str) -> Option<&'rules ParameterRule> {
    rules.iter().find(|rule| rule.name == name)
}

fn member_value(rule: Option<&ParameterRule>, mut values: Vec<Value>) -> Value {
    let is_repeated_list =
        rule.is_some_and(|rule| matches!(rule.decoding, WireDecoding::RepeatedList(_)));

    if is_repeated_list || values.len() > 1 {
        return Value::Array(values);
    }

    values.pop().unwrap_or_default()
}

/// One form component: `+` is a space, a malformed escape stays, bytes that are not UTF-8 become U+FFFD.
fn decode_component(raw_component: &str) -> String {
    let spaced = raw_component.replace('+', " ");

    percent_decode_str(&spaced).decode_utf8_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameter::ScalarDecoding;
    use serde_json::json;

    const RULES: &[ParameterRule] = &[
        ParameterRule::new("sort", WireDecoding::CommaList(ScalarDecoding::Text)),
        ParameterRule::new("limit", WireDecoding::One(ScalarDecoding::Number)),
        ParameterRule::new("tag", WireDecoding::RepeatedList(ScalarDecoding::Text)),
        ParameterRule::new("score", WireDecoding::RepeatedList(ScalarDecoding::Number)),
        ParameterRule::new("flags", WireDecoding::CommaList(ScalarDecoding::Boolean)),
    ];

    #[track_caller]
    fn assert_decodes(raw_query: &str, expected: &Value) {
        let decoded = Value::Object(decode(RULES, raw_query));

        assert_eq!(&decoded, expected, "query {raw_query:?}");
    }

    #[test]
    fn an_encoded_comma_stays_inside_its_list_item() {
        assert_decodes("sort=a%2Cb,c", &json!({"sort": ["a,b", "c"]}));
    }

    #[test]
    fn names_and_values_decode_as_a_form() {
        assert_decodes(
            "sort=a+b,%2B&limit=10&extra=x%20y&&flag",
            &json!({"sort": ["a b", "+"], "limit": 10, "extra": "x y", "flag": ""}),
        );
        assert_decodes("%6Cimit=1%30", &json!({"limit": 10}));
        assert_decodes(
            "plain=abc&equals=a=b&accented=\u{e9}t\u{e9}&empty=&=nameless",
            &json!({"plain": "abc", "equals": "a=b", "accented": "\u{e9}t\u{e9}", "empty": "", "": "nameless"}),
        );
        assert_decodes("", &json!({}));
    }

    #[test]
    fn malformed_escapes_stay_and_invalid_utf8_is_replaced() {
        assert_decodes(
            "a=100%&b=%zz&c=%FFx&d=%C3",
            &json!({"a": "100%", "b": "%zz", "c": "\u{fffd}x", "d": "\u{fffd}"}),
        );
    }

    #[test]
    fn a_repeated_member_is_the_list_of_its_values() {
        assert_decodes(
            "sort=&limit=1&limit=2&other=x&other=y",
            &json!({"sort": [], "limit": [1, 2], "other": ["x", "y"]}),
        );
        assert_decodes("sort=a,b&sort=c", &json!({"sort": [["a", "b"], ["c"]]}));
    }

    #[test]
    fn a_repeated_list_is_a_list_even_when_sent_once() {
        assert_decodes("tag=a&tag=b", &json!({"tag": ["a", "b"]}));
        assert_decodes("tag=a", &json!({"tag": ["a"]}));
        assert_decodes(
            "tag=a,b&tag=c+d%2Ce&tag=",
            &json!({"tag": ["a,b", "c d,e", ""]}),
        );
    }

    #[test]
    fn list_items_decode_by_their_type() {
        assert_decodes(
            "score=1&score=2.5&score=ten&flags=true,false,maybe",
            &json!({"score": [1, 2.5, "ten"], "flags": [true, false, "maybe"]}),
        );
    }
}
