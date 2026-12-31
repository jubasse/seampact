//! The data forms of an operation: its input, parameters, responses and errors, and the types,
//! enums and schemas they reach.

use std::mem;

use seampact_ir::{
    EnumTypeUse, ErrorCode, InputMediaType, ObjectSchema, OperationInput, Param, Property,
    QueryStyle, QueryWireKind, Response, ResponseShape, ScalarType, ScalarTypeUse, Schema,
    SchemaId, TypeUse, UnionSchema, UnknownKeys, UnknownKeysPolicy, derivation_ids,
};
use seampact_target::IrLocation;

use crate::refusal_code::{ENUM_UNDECLARED, ERROR_CODE_UNDECLARED, SCHEMA_UNDECLARED};
use crate::server_forms::reader::{KeptFormsReader, ParamPart};
use crate::server_forms::{
    Delivery, ERROR_NO_STORE_FIX, FORMAT_DATE_TIME, FORMAT_UUID, PendingForm, arrival_of,
};

/// The formats of a string the native targets generate.
const SUPPORTED_FORMATS: [&str; 2] = [FORMAT_UUID, FORMAT_DATE_TIME];

/// The formats that need more than the language's own number or text.
const WIDE_FORMATS: [&str; 2] = ["int64", "decimal"];

/// The response media the replies write: JSON, and JSON-LD, which `pack-api-platform` declares
/// for its items and pages.
const SUPPORTED_RESPONSE_MEDIA: [&str; 2] = ["application/json", "application/ld+json"];

impl KeptFormsReader<'_> {
    pub(super) fn read_input(&mut self, input: &OperationInput, at: &IrLocation) {
        let media_at = at.below(&["media"]);

        match &input.media {
            InputMediaType::MultipartFormData => self.pending(
                PendingForm::Multipart,
                "input.multipart",
                "A multipart body",
                &media_at,
            ),
            InputMediaType::ApplicationXWwwFormUrlencoded => {
                self.refusals
                    .waiting("input.form", "A form body", &media_at, Delivery::Consumer);
            }
            InputMediaType::ApplicationJson => {}
            InputMediaType::Unknown(media) => {
                self.refusals.unknown_value(&media_at, media.as_str());
            }
        }

        if input.raw_body {
            self.pending(
                PendingForm::RawBody,
                "input.rawBody",
                "A raw body kept for a signature",
                &at.below(&["rawBody"]),
            );
        }

        if input
            .fields
            .as_ref()
            .is_some_and(|fields| !fields.is_empty())
        {
            self.refusals.waiting(
                "input.fields",
                "Body fields beside the input schema",
                &at.below(&["fields"]),
                Delivery::AfterOneZero,
            );
        }

        for (index, proof) in input.proofs.iter().flatten().enumerate() {
            let proof_at = at.below_index("proofs", index);

            self.pending(
                PendingForm::Proofs,
                "input.proofs",
                &format!(
                    "The rule proof field '{}' beside the input schema",
                    proof.name
                ),
                &proof_at,
            );
            self.read_type(&proof.schema, &proof_at.below(&["schema"]));
        }

        self.read_type(&input.schema, &at.below(&["schema"]));
    }

    pub(super) fn read_param(&mut self, part: ParamPart, param: &Param, at: &IrLocation) {
        if param.default.is_some() {
            self.refusals.waiting(
                "param.default",
                "A parameter default",
                &at.below(&["default"]),
                Delivery::AfterOneZero,
            );
        }

        // The runtime reads a query value under its declared name, never `name[]`.
        if let Some(wire) = &param.wire
            && wire.kind == QueryWireKind::List
            && wire.brackets
        {
            self.refusals.waiting(
                "query.list.brackets",
                "A query list in brackets form",
                &at.below(&["wire", "brackets"]),
                Delivery::AfterOneZero,
            );
        }

        let type_at = at.below(&["type"]);

        if matches!(param.r#type, TypeUse::Scalar(_) | TypeUse::Enum(_)) {
            self.read_type(&param.r#type, &type_at);

            return;
        }

        // Only a query parameter may be a list, so only its text names lists.
        let part_name = part.as_str();
        let description = if part == ParamPart::Query {
            "A query parameter that is not a scalar, an enum or a list of them in the form style"
                .to_owned()
        } else {
            format!("A {part_name} parameter that is not a scalar or an enum")
        };
        let form = format!("param.{part_name}.structured");
        let reads_paging = param
            .derived_from
            .as_ref()
            .is_some_and(|derived| derived.derivation == derivation_ids::PAGING_PARAMS);

        if reads_paging {
            self.pending(
                PendingForm::PagingParam,
                &form,
                &format!("{description}, which paging reads,"),
                &type_at,
            );

            return;
        }

        // A query list of scalars or enums is decoded item by item, in its repeat or comma form.
        if part == ParamPart::Query && is_form_scalar_list(param) {
            self.read_type(&param.r#type, &type_at);

            return;
        }

        self.refusals
            .waiting(&form, &description, &type_at, Delivery::Consumer);
    }

    pub(super) fn read_response(&mut self, response: &Response, at: &IrLocation) {
        let shape_at = at.below(&["shape"]);
        let shape_form = match &response.shape {
            ResponseShape::Page => Some(PendingForm::PageResponse),
            ResponseShape::List => Some(PendingForm::ListResponse),
            ResponseShape::Binary => Some(PendingForm::BinaryResponse),
            ResponseShape::Redirect => Some(PendingForm::RedirectResponse),
            _ => None,
        };

        if let Some(form) = shape_form {
            self.pending(
                form,
                "response.shape",
                &format!("A '{}' response", response.shape),
                &shape_at,
            );
        } else if !matches!(
            response.shape,
            ResponseShape::Item | ResponseShape::Table | ResponseShape::Empty
        ) {
            self.refusals
                .unknown_value(&shape_at, response.shape.as_str());
        }

        for (index, header) in response.headers.iter().enumerate() {
            let header_at = at.below_index("headers", index);

            match &header.derived_from {
                None => self.refusals.waiting(
                    "response.header",
                    &format!(
                        "The response header '{}', written by the route,",
                        header.name
                    ),
                    &header_at,
                    Delivery::AfterOneZero,
                ),
                Some(derived) => self.pending(
                    PendingForm::DerivedResponseHeader,
                    "response.header",
                    &format!(
                        "The response header '{}' of '{}'",
                        header.name, derived.derivation
                    ),
                    &header_at,
                ),
            }
        }

        let Some(body) = &response.body else {
            return;
        };
        let record_wire_media = self.record_wire_media();
        let supported_media = response.media.as_deref().is_some_and(|media| {
            SUPPORTED_RESPONSE_MEDIA.contains(&media) || record_wire_media.contains(&media)
        });

        if !supported_media {
            self.refusals.waiting(
                "response.media",
                &format!(
                    "A '{}' response body",
                    response.media.as_deref().unwrap_or("missing")
                ),
                &at.below(&["media"]),
                Delivery::AfterOneZero,
            );
        }

        self.read_type(body, &at.below(&["body"]));
    }

    pub(super) fn read_error(&mut self, code: &ErrorCode, at: &IrLocation) {
        if self.errors.contains(code) {
            return;
        }

        let ir = self.ir;
        let Some(declared) = ir.errors.get(code.as_str()) else {
            self.refusals.inconsistent(
                ERROR_CODE_UNDECLARED,
                &format!("The error code '{code}' is not in the errors registry"),
                at,
            );

            return;
        };

        self.errors.insert(code.clone());

        if declared.no_store == Some(true) {
            self.pending_with_fix(
                PendingForm::ErrorNoStore,
                "error.noStore",
                "An error that forbids caching (noStore)",
                &IrLocation::root().below(&["errors", code.as_str(), "noStore"]),
                ERROR_NO_STORE_FIX,
            );
        }

        if let Some(params) = &declared.params {
            self.read_ref(
                params,
                None,
                &IrLocation::root().below(&["errors", code.as_str(), "params"]),
            );
        }
    }

    pub(super) fn read_type(&mut self, type_use: &TypeUse, at: &IrLocation) {
        match type_use {
            TypeUse::Scalar(scalar) => self.read_scalar(scalar, at),
            TypeUse::Enum(enum_use) => self.read_enum(enum_use, at),
            TypeUse::Ref(reference) => {
                self.read_ref(&reference.schema, reference.unknown_keys.as_ref(), at);
            }
            TypeUse::Array(array) => self.read_type(&array.items, &at.below(&["items"])),
            TypeUse::File(_) => self.pending(PendingForm::File, "type.file", "A file value", at),
            TypeUse::Opaque(_) => {
                self.pending(PendingForm::Opaque, "type.opaque", "An opaque value", at);
            }
            TypeUse::Unknown(unknown) => self
                .refusals
                .unknown_value(&at.below(&["kind"]), unknown.tag()),
        }
    }

    fn read_scalar(&mut self, scalar: &ScalarTypeUse, at: &IrLocation) {
        if let ScalarType::Unknown(unknown) = &scalar.r#type {
            self.refusals
                .unknown_value(&at.below(&["type"]), unknown.as_str());
        }

        let untyped_format = scalar.format.as_deref().filter(|format| {
            !self.is_typed_string(scalar, format) && !self.is_typed_in_principal(format)
        });

        if let Some(format) = untyped_format {
            let format_at = at.below(&["format"]);
            let description = format!("The format '{format}'");

            if WIDE_FORMATS.contains(&format) {
                self.refusals.waiting(
                    "format.wide",
                    &description,
                    &format_at,
                    Delivery::AfterOneZero,
                );
            } else if !SUPPORTED_FORMATS.contains(&format) || scalar.r#type != ScalarType::String {
                self.refusals.waiting(
                    "format.string",
                    &description,
                    &format_at,
                    Delivery::Consumer,
                );
            }
        }

        if scalar.content.is_some() {
            self.refusals.waiting(
                "scalar.content",
                "A JSON string content",
                &at.below(&["content"]),
                Delivery::AfterOneZero,
            );
        }

        if scalar.sensitive == Some(true) {
            self.pending(
                PendingForm::Sensitive,
                "type.sensitive",
                "A sensitive value, which needs redaction",
                at,
            );
        }
    }

    // Whether the target has a type for every value of `format`, which only a string carries.
    fn is_typed_string(&self, scalar: &ScalarTypeUse, format: &str) -> bool {
        scalar.r#type == ScalarType::String && self.reading.typed_string_formats.contains(&format)
    }

    pub(super) fn read_enum(&mut self, enum_use: &EnumTypeUse, at: &IrLocation) {
        let enum_id = &enum_use.r#enum;
        let ir = self.ir;
        let Some(declared) = ir.enums.get(enum_id.as_str()) else {
            self.refusals.inconsistent(
                ENUM_UNDECLARED,
                &format!("The enum '{enum_id}' is not declared"),
                at,
            );

            return;
        };

        if declared.fallback.is_some() {
            self.refusals.waiting(
                "enum.open",
                &format!("The open enum '{enum_id}'"),
                &IrLocation::root().below(&["enums", enum_id.as_str(), "fallback"]),
                Delivery::AfterOneZero,
            );
        }

        self.enums.insert(enum_id.clone());
    }

    // A reference to a schema, from a type use or from the params of a declaration.
    pub(super) fn read_ref(
        &mut self,
        schema_id: &SchemaId,
        unknown_keys: Option<&UnknownKeys>,
        at: &IrLocation,
    ) {
        if unknown_keys.is_some_and(|keys| keys.policy == UnknownKeysPolicy::Keep) {
            self.refusals.waiting(
                "unknownKeys.keep",
                "Unknown keys kept on a value",
                &at.below(&["unknownKeys"]),
                Delivery::AfterOneZero,
            );
        }

        let ir = self.ir;
        let schema_at = IrLocation::root().below(&["schemas", schema_id.as_str()]);

        match ir.schemas.get(schema_id.as_str()) {
            None => self.refusals.inconsistent(
                SCHEMA_UNDECLARED,
                &format!("The schema '{schema_id}' is not declared"),
                at,
            ),
            Some(Schema::Union(union)) => self.read_union(schema_id, union, &schema_at),
            Some(Schema::Map(map)) => self.read_map(schema_id, map, &schema_at),
            Some(Schema::Object(schema)) => self.read_object(schema_id, schema, &schema_at),
            Some(Schema::Unknown(unknown)) => self
                .refusals
                .unknown_value(&schema_at.below(&["kind"]), unknown.tag()),
        }
    }

    // A union the target generates: its variants are kept with it. How its tag is sent is for the target to accept.
    fn read_union(&mut self, schema_id: &SchemaId, union: &UnionSchema, at: &IrLocation) {
        if arrival_of(self.releases, PendingForm::Union).is_some() {
            self.pending(PendingForm::Union, "schema.union", "A union", at);

            return;
        }

        if !self.unions.insert(schema_id.clone()) {
            return;
        }

        let outside_property = mem::replace(&mut self.in_object_property, false);

        for (index, variant) in union.variants.iter().enumerate() {
            let variant_at = at.below_index("variants", index).below(&["schema"]);

            self.read_ref(&variant.schema, None, &variant_at);
        }

        self.in_object_property = outside_property;
    }

    // The default of a member, which no reader fills in.
    pub(super) fn refuse_default(&mut self, property: &Property, at: &IrLocation) {
        if property.default.is_some() {
            self.refusals.waiting(
                "property.default",
                &format!("The default of property '{}'", property.name),
                &at.below(&["default"]),
                Delivery::AfterOneZero,
            );
        }
    }

    fn read_object(&mut self, schema_id: &SchemaId, schema: &ObjectSchema, at: &IrLocation) {
        let known_objects = if self.in_principal {
            &mut self.principal_objects
        } else {
            &mut self.objects
        };

        if !known_objects.insert(schema_id.clone()) {
            return;
        }

        for (index, property) in schema.properties.iter().enumerate() {
            let property_at = at.below_index("properties", index);

            if property.sensitive {
                self.pending(
                    PendingForm::Sensitive,
                    "type.sensitive",
                    &format!(
                        "The sensitive property '{}', which needs redaction",
                        property.name
                    ),
                    &property_at,
                );
            }

            self.refuse_default(property, &property_at);

            let outside_property = mem::replace(&mut self.in_object_property, true);

            self.read_type(&property.r#type, &property_at.below(&["type"]));
            self.in_object_property = outside_property;
        }
    }
}

// A query list of scalars or enums, in the form style.
fn is_form_scalar_list(param: &Param) -> bool {
    let Some(wire) = &param.wire else {
        return false;
    };

    if wire.kind != QueryWireKind::List || wire.style != QueryStyle::Form {
        return false;
    }

    matches!(
        &param.r#type,
        TypeUse::Array(array) if matches!(*array.items, TypeUse::Scalar(_) | TypeUse::Enum(_))
    )
}
