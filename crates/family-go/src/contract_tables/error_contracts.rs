//! The values of the error codes of an operation and of its error format.

use seampact_ir::{ErrorDecl, Operation, OperationError, RetryHeader, RetryUnit, Schema, UnionTag};
use seampact_plan::bodies::{AbsentRendering, absent_rendering};
use seampact_target::IrLocation;

use super::ContractTables;
use super::templates::template_literal;
use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_line_value};

impl ContractTables<'_, '_> {
    /// The name of the value of the code of `error`, written for the operation `stem` when the operation repeats a
    /// delay in a header; none for a code refused where the errors are written.
    pub(super) fn error_contract(
        &mut self,
        error: &OperationError,
        stem: &str,
        at: &IrLocation,
    ) -> Option<String> {
        let code = error.code.as_str();
        let declaration = self.ir.errors.get(code)?;
        let type_name = self.names.error_types.get(code)?;
        let delay = error
            .retry_header
            .as_ref()
            .and_then(|header| self.delay_header(header, &at.below(&["retryHeader", "unit"])));
        let name = match &delay {
            Some(_) => format!("contract{type_name}Of{stem}"),
            None => format!("contract{type_name}"),
        };

        if !self.errors.contains_key(&name) {
            let value = self.error_value(code, declaration, delay);

            self.errors.insert(name.clone(), value);
        }

        Some(name)
    }

    fn error_value(
        &mut self,
        code: &str,
        declaration: &ErrorDecl,
        delay: Option<String>,
    ) -> String {
        let mut entries = vec![
            ("Code".to_owned(), string_literal(code)),
            ("Status".to_owned(), declaration.http.status.to_string()),
            (
                "Nature".to_owned(),
                string_literal(declaration.nature.as_str()),
            ),
        ];

        if let Some(title) = &declaration.title {
            entries.push(("Title".to_owned(), string_literal(title)));
        }

        let required = self.required_params(declaration);

        if !required.is_empty() {
            entries.push((
                "RequiredParams".to_owned(),
                format!("[]string{{{}}}", required.join(", ")),
            ));
        }

        if let Some(delay) = delay {
            entries.push(("DelayHeader".to_owned(), delay));
        }

        if declaration.no_store == Some(true) {
            entries.push(("Sensitive".to_owned(), "true".to_owned()));
        }

        keyed_value("&seampact.ErrorContract", &entries)
    }

    /// The parameters the code never goes without, as string literals.
    fn required_params(&self, declaration: &ErrorDecl) -> Vec<String> {
        let schema = declaration
            .params
            .as_ref()
            .and_then(|params| self.ir.schemas.get(params.as_str()));

        match schema {
            Some(Schema::Object(object)) => object
                .properties
                .iter()
                .filter(|property| !property.optional && property.default.is_none())
                .map(|property| string_literal(&property.name))
                .collect(),
            Some(Schema::Union(union)) => match &union.tag {
                UnionTag::Body(tag) => vec![string_literal(&tag.property)],
                // Refused where the schemas are written.
                UnionTag::Header(_) | UnionTag::Unknown(_) => Vec::new(),
            },
            // A map has no parameter of a fixed name; an unknown kind is refused with the schemas.
            Some(Schema::Map(_) | Schema::Unknown(_)) | None => Vec::new(),
        }
    }

    fn delay_header(&mut self, header: &RetryHeader, unit_at: &IrLocation) -> Option<String> {
        let unit = match &header.unit {
            RetryUnit::S => None,
            RetryUnit::Ms => Some("seampact.DelayInMilliseconds"),
            RetryUnit::Unknown(unknown) => {
                self.refusals.unknown_value(unit_at, unknown.as_str());

                return None;
            }
        };
        let mut entries = vec![
            ("Name".to_owned(), string_literal(&header.name)),
            ("Parameter".to_owned(), string_literal(&header.param)),
        ];

        if let Some(unit) = unit {
            entries.push(("Unit".to_owned(), unit.to_owned()));
        }

        Some(one_line_value("&seampact.DelayHeader", &entries))
    }

    /// The name of the value of the error format of `operation`; none for a format the contract lacks.
    pub(super) fn error_format(&mut self, operation: &Operation) -> Option<String> {
        let id = operation.format.as_str();
        let at = IrLocation::root().below(&["formats", id]);
        let Some(format) = self.ir.formats.get(id) else {
            self.refusals.inconsistent(
                "format.unresolved",
                &format!("The format '{id}' is not declared"),
                &at,
            );

            return None;
        };
        let position = self
            .ir
            .formats
            .keys()
            .position(|each| each.as_str() == id)
            .unwrap_or_default();
        let name = match position {
            0 => "errorFormat".to_owned(),
            other => format!("errorFormat{}", other + 1),
        };

        if !self.formats.contains_key(&name) {
            let error_at = at.below(&["error"]);

            if !format.error.headers.is_empty() {
                self.refuse_format_headers(&error_at);
            }

            let mut unrendered = Vec::new();
            let absent = absent_rendering(&format.absent, &at.below(&["absent"]), &mut unrendered);
            let body = template_literal(
                &format.error.body,
                &error_at.below(&["body"]),
                self.refusals,
            );
            let mut entries = vec![
                ("Media".to_owned(), string_literal(&format.error.media)),
                ("Body".to_owned(), body),
            ];

            if absent == AbsentRendering::Null {
                entries.push(("AbsentNull".to_owned(), "true".to_owned()));
            }

            self.refusals.add_at_free_places(unrendered);
            self.formats
                .insert(name.clone(), keyed_value("&seampact.ErrorFormat", &entries));
        }

        Some(name)
    }

    fn refuse_format_headers(&mut self, error_at: &IrLocation) {
        self.refusals
            .add_at_free_places(vec![seampact_target::refuse_not_generated_yet(
                seampact_target::NotGeneratedForm::FormatErrorHeaders,
                "Error format headers",
                &error_at.below(&["headers"]),
            )]);
    }
}
