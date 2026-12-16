//! Where the client finds a success payload or a page fact: a member path in the JSON body, a
//! response header, a `Link` relation, or a query param of a `Link` target.

use seampact_ir::{
    HeaderTemplate, MemberName, PagingParamPlacement, PagingResponse, PagingRole, PagingStyle,
    SlotTemplate, Template, TextPart, UrlRole, WireFormat,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use super::{FactSource, FactValue, PageFact};
use crate::refusal_code;

/// A page's item path and the facts the client reads from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PageReader {
    /// The member path of the items in the body; empty for a bare list.
    pub(super) items: Vec<String>,
    /// The page facts, each role once, in reading order.
    pub(super) facts: Vec<PageFact>,
}

/// How one response role is read; an optional role is absent or `null` at either end of the list.
struct RoleReading {
    role: &'static str,
    value: FactValue,
    required: bool,
}

const fn reading(role: &'static str, value: FactValue, required: bool) -> RoleReading {
    RoleReading {
        role,
        value,
        required,
    }
}

const RESPONSE_ROLES: [RoleReading; 17] = [
    reading("nextCursor", FactValue::Text, false),
    reading("previousCursor", FactValue::Text, false),
    reading("more", FactValue::Boolean, true),
    reading("page", FactValue::Number, true),
    reading("offset", FactValue::Number, true),
    reading("limit", FactValue::Number, true),
    reading("from", FactValue::Number, false),
    reading("to", FactValue::Number, false),
    reading("total", FactValue::Number, true),
    reading("totalPages", FactValue::Number, true),
    reading("self", FactValue::Text, true),
    reading("first", FactValue::Text, true),
    reading("previous", FactValue::Text, false),
    reading("next", FactValue::Text, false),
    reading("last", FactValue::Text, true),
    reading("nextSince", FactValue::Text, true),
    reading("complete", FactValue::Boolean, true),
];

fn response_role(role: &str) -> Option<&'static RoleReading> {
    RESPONSE_ROLES.iter().find(|reading| reading.role == role)
}

/// Slots the caller already knows (the status, the request path, the resource and collection
/// names): written by the server, never read back.
const KNOWN_TO_CALLER_SLOTS: [&str; 4] = ["status", "path", "resource", "collection"];

/// Slots that rebuild a record from its parts; the client reads a payload only as a whole.
const RECORD_PART_SLOTS: [&str; 6] = ["id", "fields", "item", "itemId", "itemFields", "itemSelf"];

const PAYLOAD_SLOT: &str = "payload";
const ITEMS_SLOT: &str = "items";
const META_SLOT: &str = "meta";
const SELF_SLOT: &str = "self";

/// A cursor link: the relation's role, the cursor fact it gives, and the request roles whose
/// param carries it.
struct CursorLink {
    link_role: UrlRole,
    cursor_role: &'static str,
    request_roles: [PagingRole; 2],
}

const CURSOR_LINKS: [CursorLink; 2] = [
    CursorLink {
        link_role: UrlRole::Next,
        cursor_role: "nextCursor",
        request_roles: [PagingRole::Cursor, PagingRole::After],
    },
    CursorLink {
        link_role: UrlRole::Previous,
        cursor_role: "previousCursor",
        request_roles: [PagingRole::Cursor, PagingRole::Before],
    },
];

/// The slot a success body must write exactly once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CountedSlot {
    /// `$payload` of an item, table or list body.
    Payload,
    /// `$items` of a page body.
    Items,
}

impl CountedSlot {
    const fn name(self) -> &'static str {
        match self {
            Self::Payload => PAYLOAD_SLOT,
            Self::Items => ITEMS_SLOT,
        }
    }

    const fn count_code(self) -> &'static str {
        match self {
            Self::Payload => refusal_code::SUCCESS_PAYLOAD_COUNT,
            Self::Items => refusal_code::SUCCESS_ITEMS_COUNT,
        }
    }
}

/// What a walk calls for each slot: the slot, its member path, its location and the refusals.
type SlotVisitor<'visitor> =
    &'visitor mut dyn FnMut(&SlotTemplate, &[String], &IrLocation, &mut Vec<Refusal>);

/// The member path of `$payload` in an item, table or list body (empty for the bare payload).
pub(super) fn payload_path_of(
    body: &Template,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<Vec<String>> {
    let mut paths: Vec<Vec<String>> = Vec::new();

    walk_template(
        body,
        &[],
        location,
        refusals,
        &mut |slot, path, slot_location, refusals| {
            let name = slot.slot.as_str();

            if name == PAYLOAD_SLOT {
                refuse_slot_member(slot, slot_location, refusals);
                paths.push(path.to_vec());

                return;
            }

            // `$meta` holds the format's meta fields, refused with the format while it declares
            // any; an item's `$self` is its member URL, which the caller builds from the id it
            // holds.
            if name == META_SLOT || name == SELF_SLOT {
                return;
            }

            refuse_unread_slot(slot, slot_location, refusals);
        },
    );

    only_path(&paths, CountedSlot::Payload, location, refusals)
}

/// The facts a page reads, each role once.
struct PageFacts {
    facts: Vec<PageFact>,
}

impl PageFacts {
    fn add(
        &mut self,
        role: &str,
        source: FactSource,
        location: &IrLocation,
        refusals: &mut Vec<Refusal>,
    ) {
        let Some(role_reading) = response_role(role) else {
            refusals.push(refuse_unknown_value_at(location, role));

            return;
        };

        // A role written twice holds one value: the first place read is enough.
        if self.facts.iter().any(|fact| fact.role == role) {
            return;
        }

        // Real servers leave a `Link` relation out at an end of the list (GitHub has no `first`
        // on page 1).
        let required = role_reading.required && !matches!(source, FactSource::Link { .. });

        self.facts.push(PageFact {
            role: role.to_owned(),
            value: role_reading.value,
            required,
            source,
        });
    }
}

/// The state of one page walk: the item paths and the facts found so far.
struct PageReading<'style> {
    response: &'style PagingResponse,
    style_location: IrLocation,
    item_paths: Vec<Vec<String>>,
    facts: PageFacts,
    meta_placed: bool,
}

impl PageReading<'_> {
    fn visit_roles(
        &mut self,
        slot: &SlotTemplate,
        path: &[String],
        location: &IrLocation,
        refusals: &mut Vec<Refusal>,
    ) {
        let name = slot.slot.as_str();

        if name == ITEMS_SLOT {
            refuse_slot_member(slot, location, refusals);
            self.item_paths.push(path.to_vec());

            return;
        }

        if KNOWN_TO_CALLER_SLOTS.contains(&name) {
            return;
        }

        if RECORD_PART_SLOTS.contains(&name) || name == PAYLOAD_SLOT {
            refuse_unread_slot(slot, location, refusals);

            return;
        }

        if refuse_slot_member(slot, location, refusals) {
            return;
        }

        self.facts.add(
            name,
            FactSource::Body {
                path: path.to_vec(),
            },
            location,
            refusals,
        );
    }

    // In the format's page body, `$meta` is joined by the style's `meta` members.
    fn visit_format_page(
        &mut self,
        slot: &SlotTemplate,
        path: &[String],
        location: &IrLocation,
        refusals: &mut Vec<Refusal>,
    ) {
        if slot.slot.as_str() != META_SLOT {
            self.visit_roles(slot, path, location, refusals);

            return;
        }

        self.meta_placed = true;

        let response = self.response;

        for (index, member) in response.meta.iter().enumerate() {
            let mut member_path = path.to_vec();

            member_path.push(member.name.clone());

            let member_location = self
                .style_location
                .below(&["meta", &index.to_string(), "value"]);

            walk_template(
                &member.value,
                &member_path,
                &member_location,
                refusals,
                &mut |slot, path, location, refusals| {
                    self.visit_roles(slot, path, location, refusals);
                },
            );
        }
    }

    // In the style's body, `$meta` holds the format's meta fields only, refused with the format.
    fn visit_style_body(
        &mut self,
        slot: &SlotTemplate,
        path: &[String],
        location: &IrLocation,
        refusals: &mut Vec<Refusal>,
    ) {
        if slot.slot.as_str() != META_SLOT {
            self.visit_roles(slot, path, location, refusals);
        }
    }
}

/// The item path and the facts a page of `style` reads from its body, headers and links.
pub(super) fn page_reader_of(
    style: &PagingStyle,
    format: &WireFormat,
    refusals: &mut Vec<Refusal>,
) -> Option<PageReader> {
    let style_location = IrLocation::root().below(&["pagings", style.id.as_str(), "response"]);
    let response = &style.response;
    let mut page_reading = PageReading {
        response,
        style_location: style_location.clone(),
        item_paths: Vec::new(),
        facts: PageFacts { facts: Vec::new() },
        meta_placed: false,
    };

    match &response.body {
        None => {
            let format_page_location =
                IrLocation::root().below(&["formats", format.id.as_str(), "success", "page"]);

            walk_template(
                &format.success.page.body,
                &[],
                &format_page_location.below(&["body"]),
                refusals,
                &mut |slot, path, location, refusals| {
                    page_reading.visit_format_page(slot, path, location, refusals);
                },
            );
        }
        Some(body) => walk_template(
            body,
            &[],
            &style_location.below(&["body"]),
            refusals,
            &mut |slot, path, location, refusals| {
                page_reading.visit_style_body(slot, path, location, refusals);
            },
        ),
    }

    if !response.meta.is_empty() && !page_reading.meta_placed {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::PAGING_RESPONSE_META_UNPLACED,
            "The paging style's `meta` members have no `$meta` to join",
            &style_location.below(&["meta"]),
        ));
    }

    for (index, header) in response.headers.iter().enumerate() {
        header_fact(
            header,
            &style_location.below(&["headers", &index.to_string()]),
            refusals,
            &mut page_reading.facts,
        );
    }

    for (index, link) in response.links.iter().enumerate() {
        page_reading.facts.add(
            link.role.as_str(),
            FactSource::Link {
                rel: link.rel.clone(),
            },
            &style_location.below(&["links", &index.to_string()]),
            refusals,
        );
    }

    add_link_cursors(style, &mut page_reading.facts, &style_location, refusals);

    let items = only_path(
        &page_reading.item_paths,
        CountedSlot::Items,
        &style_location.below(&["body"]),
        refusals,
    )?;

    Some(PageReader {
        items,
        facts: page_reading.facts.facts,
    })
}

/// The fact a response header of the style reads, when its value is a page role.
fn header_fact(
    header: &HeaderTemplate,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
    facts: &mut PageFacts,
) {
    let value = &header.value;
    let source = FactSource::Header {
        header: header.name.to_lowercase(),
    };
    let value_location = location.below(&["value"]);

    if let Template::Slot(slot) = value {
        if response_role(slot.slot.as_str()).is_none() {
            return;
        }

        if !refuse_slot_member(slot, &value_location, refusals) {
            facts.add(slot.slot.as_str(), source, location, refusals);
        }

        return;
    }

    let Template::Text(text) = value else {
        return;
    };
    let reads_role = text.parts.iter().any(|part| match part {
        TextPart::Slot(slot_part) => response_role(slot_part.slot.as_str()).is_some(),
        _ => false,
    });

    if !reads_role {
        return;
    }

    let only_slot = match text.parts.as_slice() {
        [TextPart::Slot(slot_part)] => Some(slot_part),
        _ => None,
    };

    if let Some(slot_part) = only_slot
        && slot_part.path.is_empty()
    {
        facts.add(slot_part.slot.as_str(), source, location, refusals);

        return;
    }

    let (form, description) = if only_slot.is_some() {
        (
            NotGeneratedForm::PagingResponseHeadersMember,
            "with a member of its role's slot",
        )
    } else {
        (
            NotGeneratedForm::PagingResponseHeadersText,
            "with text around its role",
        )
    };

    refusals.push(refuse_not_generated_yet(
        form,
        &format!("The header '{}', {description},", header.name),
        &value_location,
    ));
}

/// The cursor facts the `next` and `previous` links give, when the style has no body cursor.
fn add_link_cursors(
    style: &PagingStyle,
    facts: &mut PageFacts,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    for cursor_link in &CURSOR_LINKS {
        if facts
            .facts
            .iter()
            .any(|fact| fact.role == cursor_link.cursor_role)
        {
            continue;
        }

        let link = style
            .response
            .links
            .iter()
            .find(|each| each.role == cursor_link.link_role);
        let cursor_param = style.request.iter().find(|role| {
            cursor_link.request_roles.contains(&role.role)
                && role.r#in == PagingParamPlacement::Query
        });

        let (Some(link), Some(cursor_param)) = (link, cursor_param) else {
            continue;
        };

        facts.add(
            cursor_link.cursor_role,
            FactSource::LinkParam {
                rel: link.rel.clone(),
                param: cursor_param.name.clone(),
            },
            &location.below(&["links"]),
            refusals,
        );
    }
}

/// Visits each slot of `template` with its member path; refuses the forms a success body cannot
/// have.
fn walk_template(
    template: &Template,
    path: &[String],
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
    visit_slot: SlotVisitor<'_>,
) {
    match template {
        Template::Slot(slot) => visit_slot(slot, path, location, refusals),
        Template::Literal(_) => {}
        Template::Text(text) => refuse_read_slot_in_text(&text.parts, location, refusals),
        Template::Object(object) => {
            if object.merge.is_some() {
                refusals.push(refuse_not_generated_yet(
                    NotGeneratedForm::FormatTemplate,
                    "A `$merge` in a success body",
                    location,
                ));
            }

            for (index, member) in object.members.iter().enumerate() {
                let member_location = location.below(&["members", &index.to_string()]);
                let MemberName::Text(name) = &member.name else {
                    refusals.push(refuse_not_generated_yet(
                        NotGeneratedForm::FormatTemplate,
                        "A member name slot in a success body",
                        &member_location.below(&["name"]),
                    ));

                    continue;
                };
                let mut member_path = path.to_vec();

                member_path.push(name.text.clone());

                walk_template(
                    &member.value,
                    &member_path,
                    &member_location.below(&["value"]),
                    refusals,
                    visit_slot,
                );
            }
        }
        Template::Array(_) | Template::Each(_) | Template::Group(_) => {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::FormatTemplate,
                &format!("An '{}' template in a success body", template.tag()),
                location,
            ));
        }
        Template::Unknown(_) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["kind"]),
                template.tag(),
            ));
        }
    }
}

fn refuse_read_slot_in_text(
    parts: &[TextPart],
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    let reads_slot = parts.iter().any(|part| match part {
        TextPart::Slot(slot_part) => {
            let name = slot_part.slot.as_str();

            response_role(name).is_some() || name == PAYLOAD_SLOT || name == ITEMS_SLOT
        }
        _ => false,
    });

    if !reads_slot {
        return;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::FormatTemplate,
        "A text template holding a payload or a page role",
        location,
    ));
}

/// Refuses a member of a slot the client reads whole; whether it did.
fn refuse_slot_member(
    slot: &SlotTemplate,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> bool {
    if slot.path.is_empty() {
        return false;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::FormatTemplate,
        &format!("A member of the slot `${}` in a success body", slot.slot),
        location,
    ));

    true
}

fn refuse_unread_slot(slot: &SlotTemplate, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    let name = slot.slot.as_str();

    if KNOWN_TO_CALLER_SLOTS.contains(&name) {
        return;
    }

    refusals.push(
        if RECORD_PART_SLOTS.contains(&name) || name == PAYLOAD_SLOT {
            refuse_not_generated_yet(
                NotGeneratedForm::FormatTemplate,
                &format!("The slot `${name}` in a success body"),
                location,
            )
        } else {
            refuse_unknown_value_at(location, name)
        },
    );
}

fn only_path(
    paths: &[Vec<String>],
    slot: CountedSlot,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<Vec<String>> {
    if let [path] = paths {
        return Some(path.clone());
    }

    refusals.push(refuse_inconsistent_ir(
        slot.count_code(),
        &format!(
            "A success body writes `${}` {} times instead of once",
            slot.name(),
            paths.len()
        ),
        location,
    ));

    None
}
