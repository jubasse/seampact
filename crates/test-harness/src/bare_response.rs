//! A response in bare terms, and the bytes a wire format writes for it.

use std::fmt;

use seampact_json::{JsonObject, JsonValue};

/// What the bare value of a response is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BareShape {
    /// One record.
    Item,
    /// A table of records.
    Table,
    /// A list that does not page.
    List,
    /// One page of a paged list: the value is the items.
    Page,
    /// An error: `code`, the other error members, then the params.
    Error,
    /// No body: the value is `null`.
    Empty,
}

impl BareShape {
    /// The name a case file writes.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Table => "table",
            Self::List => "list",
            Self::Page => "page",
            Self::Error => "error",
            Self::Empty => "empty",
        }
    }
}

impl fmt::Display for BareShape {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A response to write.
#[derive(Debug, Clone, Copy)]
pub struct BareResponse<'run> {
    /// What the value is.
    pub shape: BareShape,
    /// The response in bare terms, as [`FormatReader`](crate::FormatReader) reads it back.
    pub value: &'run JsonValue,
    /// The values of the slots the value does not hold, by slot name: `self`, `resource`,
    /// `collection`, `meta`, the page facts (`total`, `next`, ...) and `itemSelf`, an array with
    /// the URL of each item of a page.
    pub facts: &'run JsonObject,
    /// The record's id member, for a format that writes a record as its id and fields.
    pub id_property: Option<&'run str>,
}

/// A response as a wire format writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenResponse {
    /// The body, `None` for [`BareShape::Empty`].
    pub body: Option<JsonValue>,
    /// The `content-type` of the body.
    pub media: Option<String>,
    /// The headers the format and the paging style write, in their order.
    pub headers: Vec<(String, String)>,
    /// The members of an error that a reader does not get back from the body: the format writes
    /// them nowhere, or only inside a text.
    pub unread_members: Vec<String>,
    /// The facts no template of the response writes.
    pub unwritten_facts: Vec<String>,
}
