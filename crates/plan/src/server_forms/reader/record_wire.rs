//! The record wire (a JSON:API resource object: its media, `$id`, `$fields` and `$collection`),
//! which only some targets write: the others refuse it by name.

use seampact_ir::ResponseShape;
use seampact_target::TargetId;

use crate::server_forms::reader::KeptFormsReader;
use crate::server_forms::template_slots::PAYLOAD_SLOT;

/// The targets whose boundary fills the record slots and writes the record media.
const RECORD_WIRE_TARGETS: [&str; 1] = ["laravel"];

/// The response media only a record wire target writes, beside JSON and JSON-LD.
const RECORD_WIRE_MEDIA: [&str; 1] = ["application/vnd.api+json"];

/// The slot that holds the record without its id member.
const FIELDS_SLOT: &str = "fields";

/// The slots of an item envelope the boundary fills from the record.
const ITEM_ENVELOPE_SLOTS: [&str; 9] = [
    "collection",
    "id",
    FIELDS_SLOT,
    "relationships",
    "included",
    "itemCollection",
    "itemId",
    "itemFields",
    "itemSelf",
];

/// The slots of a table or list envelope the boundary fills from the operation's collection.
const COLLECTION_ENVELOPE_SLOTS: [&str; 1] = ["collection"];

/// The slots of a page template the boundary fills from the collection and each element.
const RECORD_PAGE_SLOTS: [&str; 6] = [
    "collection",
    "itemId",
    "itemFields",
    "itemCollection",
    "itemRelationships",
    "included",
];

/// The slots that can hold what the handler returns, `$fields` when the envelope writes the record.
const RECORD_PAYLOAD_SLOTS: [&str; 2] = [PAYLOAD_SLOT, FIELDS_SLOT];

impl KeptFormsReader<'_> {
    // The response media the target writes beyond JSON and JSON-LD.
    pub(super) fn record_wire_media(&self) -> &'static [&'static str] {
        if writes_record_wire(self.target) {
            return &RECORD_WIRE_MEDIA;
        }

        &[]
    }

    // The slots whose value is what the handler returns: an envelope writing one of them is rendered.
    pub(super) fn envelope_payload_slots(&self) -> &'static [&'static str] {
        if writes_record_wire(self.target) {
            return &RECORD_PAYLOAD_SLOTS;
        }

        &[PAYLOAD_SLOT]
    }

    // The record slots an envelope of this shape may write, filled by the boundary from the record.
    pub(super) fn record_envelope_slots(&self, shape: &ResponseShape) -> &'static [&'static str] {
        if !writes_record_wire(self.target) {
            return &[];
        }

        if *shape == ResponseShape::Item {
            return &ITEM_ENVELOPE_SLOTS;
        }

        &COLLECTION_ENVELOPE_SLOTS
    }

    // The record slots a page template may write, beyond the slots every target fills.
    pub(super) fn record_page_slots(&self) -> &'static [&'static str] {
        if writes_record_wire(self.target) {
            return &RECORD_PAGE_SLOTS;
        }

        &[]
    }
}

fn writes_record_wire(target: TargetId) -> bool {
    RECORD_WIRE_TARGETS.contains(&target.as_str())
}
