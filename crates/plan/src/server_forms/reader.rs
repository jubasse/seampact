//! The walk of the kept operations that collects the forms a native server target generates and
//! refuses the ones it does not (`KeptForms.php`, its constructor and the reads it calls).

mod access;
mod format;
mod issue_members;
mod map_capability;
mod path_segments;
mod record_wire;
mod types;

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use seampact_diagnostics::InternalError;
use seampact_ir::{
    ContractIr, Direction, EnumId, ErrorCode, FormatId, HttpMethod, IdentityId, Operation,
    OperationId, Param, RELATIONSHIPS_FEATURE, ResponseShape, SchemaId, UnknownQuery, UrlForm,
    ValueSourceIn,
};
use seampact_target::{IrLocation, TargetFailure, TargetId};

use crate::Collected;
use crate::server_forms::handler_forms::refuse_response_headers;
use crate::server_forms::response_header_entries::ResponseHeaderEntries;
use crate::server_forms::{
    ABSOLUTE_URLS_FIX, Delivery, EXTENSION_KEYS_FIX, FormRelease, KeptForms, KeptFormsRequest,
    KeptOperation, OPERATION_FIX, PendingForm, Refusals, ResponseHeaderEntry, StatusHeaders,
    arrival_of, handler_headers,
};

/// Which parameters of an operation a read covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParamPart {
    Path,
    Query,
    Header,
}

impl ParamPart {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Header => "header",
        }
    }
}

/// The state of one walk of the kept operations.
pub(super) struct KeptFormsReader<'run> {
    ir: &'run ContractIr,
    target: TargetId,
    releases: &'run [FormRelease],
    refusals: Refusals,
    operations: Vec<KeptOperation>,
    objects: IndexSet<SchemaId>,
    maps: IndexSet<SchemaId>,
    unions: IndexSet<SchemaId>,
    in_object_property: bool,
    enums: IndexSet<EnumId>,
    errors: IndexSet<ErrorCode>,
    identities: HashSet<IdentityId>,
    response_headers: IndexMap<OperationId, Vec<StatusHeaders>>,
    formats: HashSet<FormatId>,
    format_shapes: HashSet<String>,
    page_templates: HashSet<String>,
    access_declarations: HashSet<String>,
}

impl<'run> KeptFormsReader<'run> {
    pub(super) fn new(ir: &'run ContractIr, request: &KeptFormsRequest<'run>) -> Self {
        Self {
            ir,
            target: request.target,
            releases: request.releases,
            refusals: Refusals::new(request.target),
            operations: Vec::new(),
            objects: IndexSet::new(),
            maps: IndexSet::new(),
            unions: IndexSet::new(),
            in_object_property: false,
            enums: IndexSet::new(),
            errors: IndexSet::new(),
            identities: HashSet::new(),
            response_headers: IndexMap::new(),
            formats: HashSet::new(),
            format_shapes: HashSet::new(),
            page_templates: HashSet::new(),
            access_declarations: HashSet::new(),
        }
    }

    /// Walks every operation of the IR and returns what the entry keeps with the refusals found.
    pub(super) fn read(mut self) -> Result<Collected<KeptForms>, TargetFailure> {
        let ir = self.ir;

        if ir.api.wire.urls == UrlForm::Absolute {
            self.pending_with_fix(
                PendingForm::AbsoluteUrls,
                "urls.absolute",
                "Absolute URLs (`api.wire.urls: absolute`)",
                &IrLocation::root().below(&["api", "wire", "urls"]),
                ABSOLUTE_URLS_FIX,
            );
        }

        if !ir.extension_keys.is_empty() {
            self.refusals.waiting_with_fix(
                "extensionKeys",
                "Typed extension values",
                &IrLocation::root().below(&["extensionKeys"]),
                Delivery::AfterOneZero,
                EXTENSION_KEYS_FIX,
            );
        }

        for (index, operation) in ir.operations.iter().enumerate() {
            self.operations.push(KeptOperation {
                index,
                operation_id: operation.id.clone(),
            });
            self.read_operation(
                operation,
                &IrLocation::operation_location(index, operation.id.clone()),
            )?;
        }

        refuse_response_headers(ir, &mut self.refusals);

        Ok(self.into_collected())
    }

    // The ids come out sorted in byte order, as the 1.x `ksort` leaves them.
    fn into_collected(self) -> Collected<KeptForms> {
        let mut objects: Vec<SchemaId> = self.objects.into_iter().collect();
        let mut maps: Vec<SchemaId> = self.maps.into_iter().collect();
        let mut unions: Vec<SchemaId> = self.unions.into_iter().collect();
        let mut enums: Vec<EnumId> = self.enums.into_iter().collect();
        let mut errors: Vec<ErrorCode> = self.errors.into_iter().collect();

        objects.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        maps.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        unions.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        enums.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        errors.sort_by(|left, right| left.as_str().cmp(right.as_str()));

        Collected {
            plan: KeptForms {
                operations: self.operations,
                objects,
                maps,
                unions,
                enums,
                errors,
                response_headers: self.response_headers,
            },
            refusals: self.refusals.into_refusals(),
        }
    }

    fn pending(&mut self, form: PendingForm, code: &str, description: &str, at: &IrLocation) {
        self.pending_with_fix(form, code, description, at, OPERATION_FIX);
    }

    fn pending_with_fix(
        &mut self,
        form: PendingForm,
        code: &str,
        description: &str,
        at: &IrLocation,
        fix: &str,
    ) {
        if let Some(arrival) = arrival_of(self.releases, form) {
            self.refusals.pending(code, description, at, arrival, fix);
        }
    }

    fn read_operation(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        if let HttpMethod::Unknown(method) = &operation.method {
            self.refusals
                .unknown_value(&at.below(&["method"]), method.as_str());
        }

        if let UnknownQuery::Unknown(unknown) = &operation.unknown_query {
            self.refusals
                .unknown_value(&at.below(&["unknownQuery", "policy"]), unknown.tag());
        }

        self.read_path(operation, at);
        self.read_access(operation, at);
        self.read_format(&operation.format);
        self.read_page_templates(operation)?;
        self.read_member_url_slots(operation, at)?;
        self.read_waiting_members(operation, at);
        self.read_requirements(operation, at);
        self.read_access_declarations(operation);
        self.read_after_one_zero_members(operation, at);
        self.read_params(operation, at);

        if let Some(input) = &operation.input {
            self.read_input(input, &at.below(&["input"]));
        }

        self.read_responses(operation, at)?;
        self.read_operation_errors(operation, at)
    }

    fn read_params(&mut self, operation: &Operation, at: &IrLocation) {
        let handler_header_params = handler_headers(operation);
        let parts: [(ParamPart, Vec<&Param>); 3] = [
            (ParamPart::Path, operation.params.path.iter().collect()),
            (ParamPart::Query, operation.params.query.iter().collect()),
            (ParamPart::Header, handler_header_params),
        ];

        for (part, params) in parts {
            let part_at = at.below(&["params", part.as_str()]);

            for (param_index, param) in params.into_iter().enumerate() {
                self.read_param(part, param, &part_at.at_index(param_index));
            }
        }
    }

    fn read_responses(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        for (response_index, response) in operation.responses.iter().enumerate() {
            let response_at = at.below_index("responses", response_index);

            self.read_response(response, &response_at);

            let headers = ResponseHeaderEntries::new(self.ir, &mut self.refusals).of(
                operation,
                response,
                &response_at,
            )?;

            if !headers.is_empty() {
                self.record_response_headers(&operation.id, response.status, headers)?;
            }

            if response.shape == ResponseShape::Page {
                self.read_page_headers(operation)?;
            }

            if response.body.is_some() {
                self.read_success_shape(&operation.format, &response.shape)?;
            }
        }

        Ok(())
    }

    // A later response of the same status replaces the earlier entries, in the same place.
    fn record_response_headers(
        &mut self,
        operation_id: &OperationId,
        status: i64,
        entries: Vec<ResponseHeaderEntry>,
    ) -> Result<(), TargetFailure> {
        let status = u16::try_from(status).map_err(|_| {
            TargetFailure::Internal(InternalError::new(format!(
                "the response status {status} of operation {operation_id} is no HTTP status"
            )))
        })?;
        let by_status = self
            .response_headers
            .entry(operation_id.clone())
            .or_default();

        match by_status.iter_mut().find(|known| known.status == status) {
            Some(known) => known.entries = entries,
            None => by_status.push(StatusHeaders { status, entries }),
        }

        Ok(())
    }

    fn read_operation_errors(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        for (error_index, error) in operation.errors.iter().enumerate() {
            let error_at = at.below_index("errors", error_index);

            if error.retry_header.is_some() {
                self.pending(
                    PendingForm::RetryHeader,
                    "error.retryHeader",
                    "A retry header on an error",
                    &error_at.below(&["retryHeader"]),
                );
            }

            self.read_error(&error.code, &error_at);

            for (role_index, binding) in error.roles.iter().flatten().enumerate() {
                let binding_at = error_at.below_index("roles", role_index);

                self.read_issue_member_reads(binding, &binding_at, self.target)?;
            }
        }

        Ok(())
    }

    fn read_waiting_members(&mut self, operation: &Operation, at: &IrLocation) {
        let deadline_member = if operation.budget_ms.is_some() {
            "budgetMs"
        } else {
            "deadlineHeader"
        };
        let waiting = [
            (
                PendingForm::Paging,
                "paging",
                operation.paging.is_some(),
                "Paging",
                "paging",
            ),
            (
                PendingForm::Idempotency,
                "idempotency",
                operation.idempotency.is_some(),
                "Idempotency",
                "idempotency",
            ),
            (
                PendingForm::Cache,
                "cache",
                operation.cache.is_some(),
                "Cache and ETag headers",
                "cache",
            ),
            (
                PendingForm::Deadline,
                "deadline",
                operation.budget_ms.is_some() || operation.deadline_header.is_some(),
                "A deadline budget",
                deadline_member,
            ),
            (
                PendingForm::Relays,
                "relays",
                operation.relays.is_some(),
                "A relayed operation",
                "relays",
            ),
        ];

        for (form, code, present, description, member) in waiting {
            if present {
                self.pending(form, code, description, &at.below(&[member]));
            }
        }
    }

    // Forms no boundary runtime of the reference contract runs, refused by name as on the Node
    // and Spring targets.
    fn read_after_one_zero_members(&mut self, operation: &Operation, at: &IrLocation) {
        let members = [
            (
                "principalRequires",
                !operation.principal_requires.is_empty(),
                "A principal requirement",
            ),
            (
                "bindings",
                !operation.bindings.is_empty(),
                "A principal binding",
            ),
            (
                "upstream",
                !operation.upstream.is_empty(),
                "An upstream service call",
            ),
            (
                "features",
                operation
                    .features
                    .iter()
                    .any(|feature| feature.as_str() != RELATIONSHIPS_FEATURE),
                "An operation feature",
            ),
            (
                "degradable",
                operation.degradable.is_some(),
                "A degradable operation",
            ),
        ];

        for (member, present, description) in members {
            if present {
                self.refusals.waiting(
                    member,
                    description,
                    &at.below(&[member]),
                    Delivery::AfterOneZero,
                );
            }
        }

        for (index, field_right) in operation.field_rights.iter().enumerate() {
            if field_right.direction != Direction::Output
                && !is_top_level_pointer(&field_right.pointer)
            {
                self.refusals.waiting(
                    "fieldRight.nestedPointer",
                    "An input field right below the top level",
                    &at.below_index("fieldRights", index).below(&["pointer"]),
                    Delivery::AfterOneZero,
                );
            }
        }

        for (index, scope) in operation.scopes.iter().enumerate() {
            if scope.source.r#in != ValueSourceIn::Path {
                self.refusals.waiting(
                    "scope.source",
                    &format!("A scope id read from '{}'", scope.source.r#in),
                    &at.below_index("scopes", index).below(&["source"]),
                    Delivery::AfterOneZero,
                );
            }
        }
    }
}

// One member below the root: a slash, then at least one character that is no slash.
fn is_top_level_pointer(pointer: &str) -> bool {
    pointer
        .strip_prefix('/')
        .is_some_and(|member| !member.is_empty() && !member.contains('/'))
}

#[cfg(test)]
mod tests;
