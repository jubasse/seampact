//! Reads a response of a wire format back into bare terms.
//!
//! The payload, a page's items, an error's code and params come out as the default format writes
//! them. A success is read with the shape its operation declares, so a body the format would not
//! write fails.

use std::collections::BTreeMap;

use seampact_ir::{Operation, PagingStyle, ResponseShape, Template, WireFormat};
use seampact_json::{JsonObject, JsonValue};

use crate::harness_error::HarnessError;
use crate::operation_match::{SentRequest, operation_answering};
use crate::readable_template::{
    CODE_SLOT, TemplatePlace, refuse_code_only_in_text, refuse_uninvertible,
};
use crate::template_inversion::{Bindings, ITEMS_SLOT, MemberPresence, PAYLOAD_SLOT};

const ERROR_STATUS_FLOOR: u16 = 400;
pub(crate) const PARAMS_SLOT: &str = "params";
pub(crate) const BARE_ERROR_SLOTS: [&str; 7] = [
    CODE_SLOT, "nature", "title", "status", "detail", "instance", "traceId",
];

/// A body in bare terms, and the ways it did not match the format's template.
///
/// With a failure, `json` is the body as the server sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBody {
    /// The body in bare terms.
    pub json: JsonValue,
    /// What does not match, each named by its pointer.
    pub failures: Vec<String>,
}

impl ReadBody {
    fn read(json: JsonValue) -> Self {
        Self {
            json,
            failures: Vec::new(),
        }
    }

    fn unread(body: &JsonValue, failures: Vec<String>) -> Self {
        Self {
            json: body.clone(),
            failures,
        }
    }
}

/// A format and the template its pages are written with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReadFormat<'ir> {
    pub(crate) format: &'ir WireFormat,
    pub(crate) page_body: &'ir Template,
}

impl<'ir> ReadFormat<'ir> {
    /// Refuses a format with a template that cannot be inverted.
    pub(crate) fn try_new(
        format: &'ir WireFormat,
        paging: Option<&'ir PagingStyle>,
    ) -> Result<Self, HarnessError> {
        let page_body = paging
            .and_then(|paging| paging.response.body.as_ref())
            .unwrap_or(&format.success.page.body);
        let place = |place| TemplatePlace {
            format_id: format.id.as_str(),
            place,
        };
        let templates = [
            ("page", page_body),
            ("item", &format.success.item.body),
            ("table", &format.success.table.body),
            ("list", &format.success.list.body),
            ("error", &format.error.body),
        ];

        for (name, template) in templates {
            refuse_uninvertible(template, place(name))?;
        }

        refuse_code_only_in_text(&format.error.body, place("error"))?;

        Ok(Self { format, page_body })
    }
}

/// Reads the responses of the operations of a target, in the format each answers in.
#[derive(Debug)]
pub struct FormatReader<'ir> {
    profile_format: ReadFormat<'ir>,
    route_formats: BTreeMap<&'ir str, &'ir WireFormat>,
    other_formats: BTreeMap<&'ir str, ReadFormat<'ir>>,
    operations: Vec<&'ir Operation>,
}

impl<'ir> FormatReader<'ir> {
    /// The reader of `format` and, when the api pages, of the page body of `paging`.
    ///
    /// An operation that answers in one of `route_formats` (a route that keeps `bare`, say) is
    /// read in that format, with no paging style.
    ///
    /// # Errors
    ///
    /// A format has a template that cannot be inverted.
    pub fn try_new(
        format: &'ir WireFormat,
        paging: Option<&'ir PagingStyle>,
        operations: impl IntoIterator<Item = &'ir Operation>,
        route_formats: impl IntoIterator<Item = &'ir WireFormat>,
    ) -> Result<Self, HarnessError> {
        let profile_format = ReadFormat::try_new(format, paging)?;
        let route_formats: BTreeMap<&str, &WireFormat> = route_formats
            .into_iter()
            .map(|route_format| (route_format.id.as_str(), route_format))
            .collect();
        let other_formats = route_formats
            .iter()
            .filter(|(id, _)| **id != format.id.as_str())
            .map(|(id, route_format)| Ok((*id, ReadFormat::try_new(route_format, None)?)))
            .collect::<Result<_, HarnessError>>()?;

        Ok(Self {
            profile_format,
            route_formats,
            other_formats,
            operations: operations.into_iter().collect(),
        })
    }

    /// The id of the profile's format.
    #[must_use]
    pub fn format_id(&self) -> &'ir str {
        self.profile_format.format.id.as_str()
    }

    /// The media type of the format's success responses.
    #[must_use]
    pub fn media(&self) -> &'ir str {
        &self.profile_format.format.media
    }

    /// The media type of the format's error responses.
    #[must_use]
    pub fn error_media(&self) -> &'ir str {
        &self.profile_format.format.error.media
    }

    /// Reads `body` with the shape the operation answering `request` declares for `status`.
    #[must_use]
    pub fn read(&self, status: u16, body: &JsonValue, request: SentRequest<'_>) -> ReadBody {
        let operation = operation_answering(&self.operations, request);
        let format = operation
            .and_then(|operation| self.route_formats.get(operation.format.as_str()))
            .copied()
            .unwrap_or(self.profile_format.format);

        if status >= ERROR_STATUS_FLOOR {
            return read_error(format, body);
        }

        let format_id = format.id.as_str();
        let Some(operation) = operation else {
            let failure = format!(
                "no operation of the contract answers {} {}, so the suite cannot tell which shape of format '{format_id}' to read",
                request.method, request.path
            );

            return ReadBody::unread(body, vec![failure]);
        };

        if operation.format.as_str() != format_id {
            let failure = format!(
                "the operation '{}' answers in format '{}', but the profile reads format '{format_id}'",
                operation.id, operation.format
            );

            return ReadBody::unread(body, vec![failure]);
        }

        let Some(response) = operation
            .responses
            .iter()
            .find(|response| response.status == i64::from(status))
        else {
            let failure = format!(
                "the operation '{}' declares no {status} response",
                operation.id
            );

            return ReadBody::unread(body, vec![failure]);
        };

        let read_format = self
            .other_formats
            .get(format_id)
            .unwrap_or(&self.profile_format);

        self.read_success(*read_format, &response.shape, operation, body)
    }

    fn read_success(
        &self,
        read_format: ReadFormat<'ir>,
        shape: &ResponseShape,
        operation: &'ir Operation,
        body: &JsonValue,
    ) -> ReadBody {
        let success = &read_format.format.success;
        let (template, slot) = match shape {
            ResponseShape::Item => (&success.item.body, PAYLOAD_SLOT),
            ResponseShape::Table => (&success.table.body, PAYLOAD_SLOT),
            ResponseShape::List => (&success.list.body, PAYLOAD_SLOT),
            ResponseShape::Page => (read_format.page_body, ITEMS_SLOT),
            // Shapes the format does not write: the body is checked as the server sent it.
            ResponseShape::Empty | ResponseShape::Binary | ResponseShape::Redirect => {
                return ReadBody::read(body.clone());
            }
            ResponseShape::Unknown(_) => {
                let failure = format!("the suite cannot read the response shape '{shape}'");

                return ReadBody::unread(body, vec![failure]);
            }
        };

        let id_property = operation.resource.as_ref().and_then(|resource| {
            resource
                .id_property
                .as_deref()
                .or(resource.id_param.as_deref())
        });
        match read_payload(template, slot, id_property, body) {
            Ok(read) => ReadBody::read(read),
            Err(why) => {
                let failure = format!(
                    "the body is no {shape} of format '{}' ({why})",
                    self.format_id()
                );

                ReadBody::unread(body, vec![failure])
            }
        }
    }
}

/// The value `body` holds in `slot` of a success template, or why it holds none.
pub(crate) fn read_payload<'ir>(
    template: &'ir Template,
    slot: &'ir str,
    id_property: Option<&'ir str>,
    body: &JsonValue,
) -> Result<JsonValue, String> {
    let mut bindings = Bindings::with_id_property(id_property);
    let failures = bindings.invert(template, body, "", MemberPresence::Required);

    if !failures.is_empty() {
        return Err(failures.join(", "));
    }

    bindings.data(slot).ok_or_else(|| format!("no ${slot}"))
}

pub(crate) fn read_error(format: &WireFormat, body: &JsonValue) -> ReadBody {
    let mut bindings = Bindings::default();
    let failures = bindings.invert(&format.error.body, body, "", MemberPresence::Optional);

    if !failures.is_empty() {
        return ReadBody::unread(body, failures);
    }

    if bindings.value(CODE_SLOT).is_none() {
        let failure = format!("the error body of format '{}' holds no code", format.id);

        return ReadBody::unread(body, vec![failure]);
    }

    let mut bare = JsonObject::new();

    for slot in BARE_ERROR_SLOTS {
        if let Some(value) = bindings.value(slot) {
            bare.insert(slot.to_owned(), value.clone());
        }
    }

    if let Some(JsonValue::Object(params)) = bindings.value(PARAMS_SLOT) {
        bare.extend(
            params
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        );
    }

    ReadBody::read(JsonValue::Object(bare))
}
