//! A response as the runner read it: the status, the headers, the body text and its JSON value.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use seampact_json::JsonValue;

/// The separator of the values of a header sent more than once.
const REPEATED_HEADER_SEPARATOR: &str = ", ";

/// One response.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedResponse {
    /// The HTTP status.
    pub status: u16,
    /// The headers.
    pub headers: ResponseHeaders,
    /// The body as text.
    pub text: String,
    /// The body's JSON value; `None` when the text is not JSON.
    pub json: Option<JsonValue>,
}

impl ReceivedResponse {
    /// The response, its body parsed when it is JSON.
    #[must_use]
    pub fn new(status: u16, headers: ResponseHeaders, text: String) -> Self {
        let json = serde_json::from_str(&text).ok();

        Self {
            status,
            headers,
            text,
            json,
        }
    }
}

/// The headers by lowercase name, a repeated one holding its values joined with `, `.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResponseHeaders(BTreeMap<String, String>);

impl ResponseHeaders {
    /// The value of the header `name`, written lowercase.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
}

impl<Name: AsRef<str>, Value: AsRef<str>> FromIterator<(Name, Value)> for ResponseHeaders {
    fn from_iter<Headers: IntoIterator<Item = (Name, Value)>>(headers: Headers) -> Self {
        let mut joined: BTreeMap<String, String> = BTreeMap::new();

        for (name, value) in headers {
            match joined.entry(name.as_ref().to_ascii_lowercase()) {
                Entry::Vacant(entry) => {
                    entry.insert(value.as_ref().to_owned());
                }
                Entry::Occupied(mut entry) => {
                    let values = entry.get_mut();

                    values.push_str(REPEATED_HEADER_SEPARATOR);
                    values.push_str(value.as_ref());
                }
            }
        }

        Self(joined)
    }
}
