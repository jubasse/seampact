//! Header fields as bytes, whatever the framework.

use std::fmt;
use std::{slice, vec};

/// Between the values of a repeated header read as one, as the Web `Headers` joins them.
const VALUE_SEPARATOR: &str = ", ";

/// The value of a header field, from its bytes or from a text.
///
/// A text is written as Latin-1, one byte per character, as Node writes it and as every seampact server reads it. One
/// with a character past U+00FF has no such form and is written as UTF-8.
#[derive(Clone, PartialEq, Eq)]
pub struct FieldValue(Vec<u8>);

impl From<&str> for FieldValue {
    fn from(text: &str) -> Self {
        let latin_1: Result<Vec<u8>, _> = text.chars().map(u8::try_from).collect();

        Self(latin_1.unwrap_or_else(|_| text.as_bytes().to_vec()))
    }
}

impl From<String> for FieldValue {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

impl From<&[u8]> for FieldValue {
    fn from(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }
}

impl From<Vec<u8>> for FieldValue {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

/// Shows no byte: the value may be a credential.
impl fmt::Debug for FieldValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FieldValue").finish_non_exhaustive()
    }
}

/// Header fields in the order they were added, their names in lower case.
///
/// A name may appear more than once. `Debug` shows the names only, since a value may be a credential.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Headers {
    fields: Vec<(String, Vec<u8>)>,
}

impl Headers {
    /// No header field.
    #[must_use]
    pub const fn new() -> Self {
        Self { fields: Vec::new() }
    }

    /// Adds a field after the others, keeping those of the same name.
    pub fn append(&mut self, name: &str, value: impl Into<FieldValue>) {
        let FieldValue(bytes) = value.into();

        self.fields.push((name.to_ascii_lowercase(), bytes));
    }

    /// Drops every field of that name, whatever its case.
    pub(crate) fn remove(&mut self, name: &str) {
        self.fields
            .retain(|(field_name, _)| !field_name.eq_ignore_ascii_case(name));
    }

    /// Every field in the order it was added: its lower-case name, then its value.
    #[must_use]
    pub fn iter(&self) -> HeadersIter<'_> {
        HeadersIter {
            fields: self.fields.iter(),
        }
    }

    /// The name of the first field whose value no HTTP message can carry, such as one with a line break.
    pub(crate) fn unsendable(&self) -> Option<&str> {
        self.iter()
            .find(|(_, value)| !value.iter().copied().all(is_field_byte))
            .map(|(name, _)| name)
    }

    /// The value of each field of that name, whatever its case, each byte read as Latin-1.
    ///
    /// Node reads header bytes so, and the request fingerprints of the two servers have to agree.
    pub(crate) fn texts(&self, name: &str) -> impl Iterator<Item = String> {
        self.fields
            .iter()
            .filter(|(field_name, _)| field_name.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.iter().copied().map(char::from).collect())
    }

    /// The same values joined as one text; none without a field of that name.
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        let values: Vec<String> = self.texts(name).collect();

        (!values.is_empty()).then(|| values.join(VALUE_SEPARATOR))
    }
}

/// RFC 9110 section 5.5: a tab, a visible character or a byte above ASCII.
fn is_field_byte(byte: u8) -> bool {
    byte == b'\t' || (byte >= b' ' && byte != 0x7f)
}

impl<Name: AsRef<str>, Value: Into<FieldValue>> Extend<(Name, Value)> for Headers {
    fn extend<Fields: IntoIterator<Item = (Name, Value)>>(&mut self, fields: Fields) {
        for (name, value) in fields {
            self.append(name.as_ref(), value);
        }
    }
}

impl<Name: AsRef<str>, Value: Into<FieldValue>> FromIterator<(Name, Value)> for Headers {
    fn from_iter<Fields: IntoIterator<Item = (Name, Value)>>(fields: Fields) -> Self {
        let mut headers = Self::new();
        headers.extend(fields);

        headers
    }
}

impl IntoIterator for Headers {
    type Item = (String, Vec<u8>);
    type IntoIter = vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.fields.into_iter()
    }
}

/// The fields of [`Headers`] in the order they were added. `Debug` shows how many are left.
#[derive(Clone)]
pub struct HeadersIter<'headers> {
    fields: slice::Iter<'headers, (String, Vec<u8>)>,
}

impl<'headers> Iterator for HeadersIter<'headers> {
    type Item = (&'headers str, &'headers [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (name, value) = self.fields.next()?;

        Some((name, value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.fields.size_hint()
    }
}

impl ExactSizeIterator for HeadersIter<'_> {}

impl fmt::Debug for HeadersIter<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HeadersIter")
            .field("left", &self.fields.len())
            .finish()
    }
}

impl<'headers> IntoIterator for &'headers Headers {
    type Item = (&'headers str, &'headers [u8]);
    type IntoIter = HeadersIter<'headers>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl fmt::Debug for Headers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_set()
            .entries(self.fields.iter().map(|(name, _)| name))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_header_reads_as_its_values_joined_whatever_the_case_of_its_name() {
        let headers = Headers::from_iter([("X-Tag", "a"), ("other", "z"), ("x-tag", "b")]);

        assert_eq!(headers.text("X-TAG").as_deref(), Some("a, b"));
        assert_eq!(headers.text("absent"), None);
    }

    #[test]
    fn bytes_read_as_latin_1() {
        let headers = Headers::from_iter([("x-name", b"caf\xe9".as_slice())]);

        assert_eq!(headers.text("x-name").as_deref(), Some("caf\u{e9}"));
    }

    #[test]
    fn a_text_is_written_as_latin_1_unless_a_character_does_not_fit() {
        let cases = [
            ("caf\u{e9}", b"caf\xe9".as_slice()),
            ("\u{ff}", b"\xff"),
            ("\u{e9}\u{20ac}", "\u{e9}\u{20ac}".as_bytes()),
        ];

        for (text, expected) in cases {
            let headers = Headers::from_iter([("x-name", text)]);
            let owned = Headers::from_iter([("x-name", text.to_owned())]);

            assert_eq!(headers.iter().next(), Some(("x-name", expected)), "{text}");
            assert_eq!(headers, owned, "{text}");
        }
    }

    #[test]
    fn a_header_echoed_as_text_keeps_its_bytes() {
        let every_byte: Vec<u8> = (0..=u8::MAX).collect();
        let received = Headers::from_iter([("x-name", every_byte)]);
        let echoed = Headers::from_iter([("x-name", received.text("x-name").unwrap())]);

        assert_eq!(echoed, received);
    }

    #[test]
    fn borrowed_fields_come_in_the_order_they_were_added() {
        let headers = Headers::from_iter([("b", "1"), ("A", "2"), ("b", "3")]);
        let mut seen = Vec::new();

        for (name, value) in &headers {
            seen.push((name, value));
        }

        assert_eq!(seen, [("b", b"1".as_slice()), ("a", b"2"), ("b", b"3")]);
    }

    #[test]
    fn a_value_with_a_control_character_is_unsendable() {
        for value in ["a\r\nset-cookie: b", "a\nb", "a\0", "a\u{7f}"] {
            let headers = Headers::from_iter([("etag", "fine"), ("Location", value)]);

            assert_eq!(headers.unsendable(), Some("location"), "value {value:?}");
        }

        let sendable = Headers::from_iter([("location", "/caf\u{e9}\t x"), ("x-empty", "")]);

        assert_eq!(sendable.unsendable(), None);
    }

    #[test]
    fn debug_shows_the_names_only() {
        let headers = Headers::from_iter([("Authorization", "Bearer secret")]);

        assert_eq!(format!("{headers:?}"), r#"{"authorization"}"#);
        assert!(!format!("{:?}", FieldValue::from("secret")).contains("secret"));
    }
}
