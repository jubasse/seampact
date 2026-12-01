//! The success body around a handler's payload: an item, list or table response written in its
//! format's envelope (`{ data: $payload }` for Laravel), and where the payload or a page's items
//! sit in the body.

use crate::bodies::{AbsentRendering, RuntimeTemplate};

/// The response entry members of a success body: its envelope, and where the payload sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuccessEnvelope {
    /// The envelope around the payload; `None` for a bare payload, a page, an empty response or a
    /// refused envelope.
    pub envelope: Option<EnvelopeTemplate>,
    /// The members leading from the body to the payload, or to a page's items; empty for a bare
    /// payload.
    pub payload_path: Vec<String>,
}

/// The format's envelope of an item, list or table body, as the runtime renders it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeTemplate {
    /// The body template, which writes `$payload` under named members.
    pub body: RuntimeTemplate,
    /// How the format renders an absent member.
    pub absent: AbsentRendering,
}
