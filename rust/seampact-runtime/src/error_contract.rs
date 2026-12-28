//! What the contract says of its error codes, and the reply each one becomes.

use serde_json::{Map, Value};

use crate::canonical_json;
use crate::headers::Headers;
use crate::reply::Reply;
use crate::template::{AbsentMember, Template};

const MILLISECONDS_PER_SECOND: f64 = 1000.0;

/// The unit a header writes a delay in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DelayUnit {
    /// Whole seconds, rounded up.
    Seconds,
    /// Milliseconds.
    Milliseconds,
}

/// A header that repeats a delay an error code carries in its parameters, such as `Retry-After`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DelayHeader {
    name: &'static str,
    parameter: &'static str,
    unit: DelayUnit,
}

impl DelayHeader {
    /// A header written from the parameter of that name, which counts milliseconds.
    #[must_use]
    pub const fn new(name: &'static str, parameter: &'static str, unit: DelayUnit) -> Self {
        Self {
            name,
            parameter,
            unit,
        }
    }

    /// Nothing when the parameters hold no such delay: the code may leave it optional.
    fn text(&self, params: Option<&Value>) -> Option<String> {
        let milliseconds = params?
            .get(self.parameter)?
            .as_f64()
            .filter(|delay| *delay >= 0.0)?;

        let delay = match self.unit {
            DelayUnit::Seconds => (milliseconds / MILLISECONDS_PER_SECOND).ceil(),
            DelayUnit::Milliseconds => milliseconds,
        };

        Some(canonical_json::number_text(delay))
    }
}

/// An error code of the contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorContract {
    pub(crate) code: &'static str,
    status: u16,
    nature: &'static str,
    title: Option<&'static str>,
    delay_header: Option<DelayHeader>,
    sensitive: bool,
    required_params: &'static [&'static str],
}

impl ErrorContract {
    /// A code with its status and its nature.
    #[must_use]
    pub const fn new(code: &'static str, status: u16, nature: &'static str) -> Self {
        Self {
            code,
            status,
            nature,
            title: None,
            delay_header: None,
            sensitive: false,
            required_params: &[],
        }
    }

    /// The same code with its written title.
    #[must_use]
    pub const fn titled(mut self, title: &'static str) -> Self {
        self.title = Some(title);

        self
    }

    /// The same code with the header that repeats its delay.
    #[must_use]
    pub const fn with_delay_header(mut self, header: DelayHeader) -> Self {
        self.delay_header = Some(header);

        self
    }

    /// The same code with sensitive parameters: its reply says `Cache-Control: no-store`.
    #[must_use]
    pub const fn sensitive(mut self) -> Self {
        self.sensitive = true;

        self
    }

    /// The same code with the parameters it never goes without: an answer that lacks one is the api's 500.
    #[must_use]
    pub const fn with_required_params(mut self, names: &'static [&'static str]) -> Self {
        self.required_params = names;

        self
    }

    pub(crate) fn missing_parameter(&self, params: Option<&Value>) -> Option<&'static str> {
        self.required_params
            .iter()
            .copied()
            .find(|name| params.and_then(|params| params.get(name)).is_none())
    }
}

/// How an api writes its errors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorFormat {
    media: &'static str,
    body: Template,
    absent: AbsentMember,
}

impl ErrorFormat {
    /// A media type and the template of a body, which reads `code`, `title`, `status`, `nature` and `params`.
    #[must_use]
    pub const fn new(media: &'static str, body: Template, absent: AbsentMember) -> Self {
        Self {
            media,
            body,
            absent,
        }
    }

    pub(crate) fn reply(&self, error: &ErrorContract, params: Option<Value>) -> Reply {
        let mut headers = Headers::from_iter([("content-type", self.media)]);

        if let Some(header) = error.delay_header {
            headers.extend(
                header
                    .text(params.as_ref())
                    .map(|delay| (header.name, delay)),
            );
        }

        if error.sensitive {
            headers.append("cache-control", "no-store");
        }

        let mut slots = Map::new();
        slots.insert("code".to_owned(), Value::from(error.code));
        slots.insert("status".to_owned(), Value::from(error.status));
        slots.insert("nature".to_owned(), Value::from(error.nature));
        slots.extend(
            error
                .title
                .map(|title| ("title".to_owned(), Value::from(title))),
        );
        slots.extend(params.map(|params| ("params".to_owned(), params)));

        let body = self.body.render(&slots, self.absent);

        Reply::new(error.status, headers, body.to_string().into_bytes())
    }
}
