//! Header fields as bytes, whatever the framework.

use std::fmt;

/// Between the values of a repeated header read as one, as the Web `Headers` joins them.
const VALUE_SEPARATOR: &str = ", ";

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
    pub fn append(&mut self, name: &str, value: impl Into<Vec<u8>>) {
        self.fields.push((name.to_ascii_lowercase(), value.into()));
    }

    /// The values of a lower-case name joined as one text, each byte read as Latin-1.
    ///
    /// Node reads header bytes so, and the request fingerprints of the two servers have to agree.
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        let values: Vec<String> = self
            .fields
            .iter()
            .filter(|(field_name, _)| field_name == name)
            .map(|(_, value)| value.iter().copied().map(char::from).collect())
            .collect();

        (!values.is_empty()).then(|| values.join(VALUE_SEPARATOR))
    }
}

impl<Name: AsRef<str>, FieldValue: Into<Vec<u8>>> Extend<(Name, FieldValue)> for Headers {
    fn extend<Fields: IntoIterator<Item = (Name, FieldValue)>>(&mut self, fields: Fields) {
        for (name, value) in fields {
            self.append(name.as_ref(), value);
        }
    }
}

impl<Name: AsRef<str>, FieldValue: Into<Vec<u8>>> FromIterator<(Name, FieldValue)> for Headers {
    fn from_iter<Fields: IntoIterator<Item = (Name, FieldValue)>>(fields: Fields) -> Self {
        let mut headers = Self::new();
        headers.extend(fields);

        headers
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

        assert_eq!(headers.text("x-tag").as_deref(), Some("a, b"));
        assert_eq!(headers.text("absent"), None);
    }

    #[test]
    fn bytes_read_as_latin_1() {
        let headers = Headers::from_iter([("x-name", b"caf\xe9".as_slice())]);

        assert_eq!(headers.text("x-name").as_deref(), Some("caf\u{e9}"));
    }

    #[test]
    fn debug_shows_the_names_only() {
        let headers = Headers::from_iter([("Authorization", "Bearer secret")]);

        assert_eq!(format!("{headers:?}"), r#"{"authorization"}"#);
    }
}
