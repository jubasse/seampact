//! The wire format forms of an operation: the success envelope, the page templates and headers
//! a paging style writes, and the member URL slots that need a member route.

use seampact_ir::{FormatId, IncludeStyle, Operation, PagingPosition, ResponseShape, Template};
use seampact_json::JsonValue;
use seampact_target::{IrLocation, TargetFailure};

use crate::refusal_code::{FORMAT_SELF_MEMBER_ROUTE, FORMAT_UNDECLARED};
use crate::server_forms::Delivery;
use crate::server_forms::member_route::{RouteCandidate, find_member_route};
use crate::server_forms::reader::KeptFormsReader;
use crate::server_forms::template_slots::{
    PAYLOAD_SLOT, is_scalar_template, slot_path, template_json, template_slots,
};

/// The slots an item, table or list envelope may write that the boundary fills.
const ENVELOPE_SLOTS: [&str; 6] = [PAYLOAD_SLOT, "status", "path", "meta", "self", "resource"];

/// The slot a page template writes for the page number.
const PAGE_SLOT: &str = "page";

/// The slots a page template may write that the page reply fills: the response roles, the
/// request path and status, the format's `$meta` (ADR 0002 section 14), `$resource` and
/// `$itemSelf`. `$collection` and the item id slots only on a target that writes the record wire.
const RENDERED_PAGE_SLOTS: [&str; 23] = [
    "items",
    "nextCursor",
    "previousCursor",
    "more",
    PAGE_SLOT,
    "offset",
    "limit",
    "from",
    "to",
    "total",
    "totalPages",
    "self",
    "first",
    "previous",
    "next",
    "last",
    "nextSince",
    "complete",
    "path",
    "status",
    "meta",
    "resource",
    "itemSelf",
];

/// The member URL slot a page's items write.
const ITEM_SELF_SLOT: &str = "itemSelf";

/// The member URL slot an item response writes.
const SELF_SLOT: &str = "self";

impl KeptFormsReader<'_> {
    // A success envelope the boundary renders around the payload (`{ data: $payload }`), as the
    // Node targets render it: with no format meta member, and per shape a response takes, no
    // success header and no slot beside the payload, the status and the path.
    pub(super) fn read_format(&mut self, format_id: &FormatId) {
        if !self.formats.insert(format_id.clone()) {
            return;
        }

        let ir = self.ir;
        let format_at = IrLocation::root().below(&["formats", format_id.as_str()]);
        let Some(format) = ir.formats.get(format_id.as_str()) else {
            self.refusals.inconsistent(
                FORMAT_UNDECLARED,
                &format!("The format '{format_id}' is not declared"),
                &format_at,
            );

            return;
        };

        if !format.meta.is_empty() {
            self.refusals.waiting(
                "format.meta",
                &format!("The meta members of the format '{format_id}'"),
                &format_at.below(&["meta"]),
                Delivery::AfterOneZero,
            );
        }

        let include_style = format
            .request
            .as_ref()
            .and_then(|request| request.include.as_ref())
            .map(|include| &include.style);

        if let Some(style) = include_style.filter(|style| **style != IncludeStyle::Comma) {
            self.refusals.waiting(
                "format.request.include.style",
                &format!("The include style '{style}' of the format '{format_id}'"),
                &format_at.below(&["request", "include", "style"]),
                Delivery::ContractNeed,
            );
        }
    }

    // The format's shape of a response with a body, read once per format and shape.
    pub(super) fn read_success_shape(
        &mut self,
        format_id: &FormatId,
        response_shape: &ResponseShape,
    ) -> Result<(), TargetFailure> {
        let ir = self.ir;
        let Some(format) = ir.formats.get(format_id.as_str()) else {
            return Ok(());
        };
        let shape = match response_shape {
            ResponseShape::Item => &format.success.item,
            ResponseShape::Table => &format.success.table,
            ResponseShape::List => &format.success.list,
            ResponseShape::Page => &format.success.page,
            _ => return Ok(()),
        };
        let shape_name = response_shape.as_str();

        if !self
            .format_shapes
            .insert(format!("{format_id}/{shape_name}"))
        {
            return Ok(());
        }

        let shape_at =
            IrLocation::root().below(&["formats", format_id.as_str(), "success", shape_name]);

        if !shape.headers.is_empty() {
            self.refusals.waiting(
                "format.success.headers",
                "A success format header",
                &shape_at.below(&["headers"]),
                Delivery::AfterOneZero,
            );
        }

        if *response_shape == ResponseShape::Page {
            return Ok(());
        }

        self.read_success_envelope(&shape.body, response_shape, &shape_at.below(&["body"]))
    }

    fn read_success_envelope(
        &mut self,
        template: &Template,
        response_shape: &ResponseShape,
        body_at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let body = template_json(template)?;
        let payload_written = self
            .envelope_payload_slots()
            .iter()
            .any(|slot| slot_path(&body, slot).is_some());

        if !payload_written {
            self.refusals.waiting(
                "format.success.envelope",
                "A success envelope that does not write `$payload` under named members or merge it",
                body_at,
                Delivery::AfterOneZero,
            );

            return Ok(());
        }

        if matches!(&body, JsonValue::Object(object) if object.text_member("kind") == Some("slot"))
        {
            return Ok(());
        }

        let record_slots = self.record_envelope_slots(response_shape);

        for slot in template_slots(&body) {
            if !ENVELOPE_SLOTS.contains(&slot.as_str()) && !record_slots.contains(&slot.as_str()) {
                self.refusals.waiting(
                    "format.success.slot",
                    &format!("The success envelope slot '${slot}'"),
                    body_at,
                    Delivery::AfterOneZero,
                );
            }
        }

        Ok(())
    }

    // The page body (the style's own, or the format's page), the style's meta and headers, each
    // read once: a slot the page reply does not fill would be dropped from the body, so it is
    // refused by name.
    pub(super) fn read_page_templates(
        &mut self,
        operation: &Operation,
    ) -> Result<(), TargetFailure> {
        let ir = self.ir;
        let Some(style_id) = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
        else {
            return Ok(());
        };
        let Some(style) = ir.pagings.get(style_id.as_str()) else {
            return Ok(());
        };

        let mut templates: Vec<(&Template, IrLocation)> = Vec::new();

        if self.page_templates.insert(format!("paging/{style_id}")) {
            let response_at = IrLocation::root().below(&["pagings", style_id.as_str(), "response"]);

            if let Some(body) = &style.response.body {
                templates.push((body, response_at.below(&["body"])));
            }

            for (index, member) in style.response.meta.iter().enumerate() {
                templates.push((
                    &member.value,
                    response_at.below_index("meta", index).below(&["value"]),
                ));
            }

            for (index, header) in style.response.headers.iter().enumerate() {
                templates.push((
                    &header.value,
                    response_at.below_index("headers", index).below(&["value"]),
                ));
            }
        }

        let page_format = ir.formats.get(operation.format.as_str());
        // The format's page is read once per style too: whether `$page` is filled depends on the
        // style's position.
        let format_page_key = format!("format/{}/{style_id}", operation.format);

        if style.response.body.is_none()
            && let Some(page_format) = page_format
            && self.page_templates.insert(format_page_key)
        {
            templates.push((
                &page_format.success.page.body,
                IrLocation::root().below(&[
                    "formats",
                    operation.format.as_str(),
                    "success",
                    "page",
                    "body",
                ]),
            ));
        }

        // An offset style has no page number of its own: its base is not declared, so the page
        // reply leaves `$page` out.
        let offset_style = style.position == PagingPosition::Offset;
        let rendered_slots: Vec<&str> = RENDERED_PAGE_SLOTS
            .into_iter()
            .filter(|slot| !(offset_style && *slot == PAGE_SLOT))
            .chain(self.record_page_slots().iter().copied())
            .collect();

        for (template, template_at) in templates {
            let mut unrendered: Vec<String> = Vec::new();

            for slot in template_slots(&template_json(template)?) {
                if !rendered_slots.contains(&slot.as_str()) && !unrendered.contains(&slot) {
                    unrendered.push(slot);
                }
            }

            if unrendered.is_empty() {
                continue;
            }

            unrendered.sort();

            let named = unrendered
                .iter()
                .map(|slot| format!("'${slot}'"))
                .collect::<Vec<_>>()
                .join(", ");

            self.refusals.waiting(
                "paging.response.slot",
                &format!("The page slots {named} of the paging style '{style_id}'"),
                &template_at,
                Delivery::AfterOneZero,
            );
        }

        Ok(())
    }

    // `$itemSelf`, and `$self` of an item envelope, are the member URL of a resource that has an
    // id property: the boundary builds it from the resource's member route, so an operation
    // with none is refused rather than answered without the id or with the collection's URL.
    pub(super) fn read_member_url_slots(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let Some(resource) = &operation.resource else {
            return Ok(());
        };

        if resource.id_property.is_none() || self.has_member_route(operation) {
            return Ok(());
        }

        let Some(slot) = self.member_url_slot_written(operation)? else {
            return Ok(());
        };
        let resource_type = &resource.r#type;
        let path = &operation.path;

        self.refusals.add(
            FORMAT_SELF_MEMBER_ROUTE,
            format!(
                "The format writes '${slot}', the member URL of a '{resource_type}', but no route of that resource through its id parameter has a parent path that '{path}' starts with."
            ),
            &format!(
                "Declare a member route for '{resource_type}' beside this operation (a get through its id parameter), or write the format without '${slot}'."
            ),
            at,
        );

        Ok(())
    }

    fn has_member_route(&self, operation: &Operation) -> bool {
        let routes = self.ir.operations.iter().map(|candidate| RouteCandidate {
            resource_type: candidate
                .resource
                .as_ref()
                .map(|resource| resource.r#type.as_str()),
            id_param: candidate
                .resource
                .as_ref()
                .and_then(|resource| resource.id_param.as_deref()),
            path: candidate.path.as_str(),
        });
        let resource_type = operation
            .resource
            .as_ref()
            .map(|resource| resource.r#type.as_str());

        find_member_route(resource_type, &operation.path, routes).is_some()
    }

    // The member URL slot the operation's page items or item responses write, if any.
    fn member_url_slot_written(
        &self,
        operation: &Operation,
    ) -> Result<Option<&'static str>, TargetFailure> {
        for template in self.page_body_templates(operation)? {
            if template_slots(&template)
                .iter()
                .any(|slot| slot == ITEM_SELF_SLOT)
            {
                return Ok(Some(ITEM_SELF_SLOT));
            }
        }

        let format = self.ir.formats.get(operation.format.as_str());
        let writes_item = operation
            .responses
            .iter()
            .any(|response| response.shape == ResponseShape::Item);

        let Some(format) = format else {
            return Ok(None);
        };

        if writes_item
            && template_slots(&template_json(&format.success.item.body)?)
                .iter()
                .any(|slot| slot == SELF_SLOT)
        {
            return Ok(Some(SELF_SLOT));
        }

        Ok(None)
    }

    // The templates a page of the operation writes its items with: the style's own, or the
    // format's.
    fn page_body_templates(&self, operation: &Operation) -> Result<Vec<JsonValue>, TargetFailure> {
        let style = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .and_then(|style_id| self.ir.pagings.get(style_id.as_str()));
        let Some(style) = style else {
            return Ok(Vec::new());
        };

        if let Some(body) = &style.response.body {
            return Ok(vec![template_json(body)?]);
        }

        match self.ir.formats.get(operation.format.as_str()) {
            Some(page_format) => Ok(vec![template_json(&page_format.success.page.body)?]),
            None => Ok(Vec::new()),
        }
    }

    // A page header is written as text: a template that renders an object or an array has no
    // header value.
    pub(super) fn read_page_headers(&mut self, operation: &Operation) -> Result<(), TargetFailure> {
        let ir = self.ir;
        let Some(style_id) = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
        else {
            return Ok(());
        };
        let Some(style) = ir.pagings.get(style_id.as_str()) else {
            return Ok(());
        };
        let response_at = IrLocation::root().below(&["pagings", style_id.as_str(), "response"]);

        for (index, header) in style.response.headers.iter().enumerate() {
            if is_scalar_template(&template_json(&header.value)?) {
                continue;
            }

            self.refusals.waiting(
                "paging.response.header",
                &format!(
                    "The header '{}' of the paging style '{style_id}', written from an object or an array,",
                    header.name
                ),
                &response_at.below_index("headers", index).below(&["value"]),
                Delivery::AfterOneZero,
            );
        }

        Ok(())
    }
}
