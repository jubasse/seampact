//! The errors of an api and of its operations: a constant per code, then an enum per operation, which its handler
//! answers with.

use indexmap::IndexMap;
use seampact_ir::{ContractIr, ErrorDecl, NatureBase, Operation, RetryHeader, RetryUnit, Schema};
use seampact_plan::refuse_undeclared_error_code;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use super::OperationsModule;
use crate::doc_comment::doc_comment;
use crate::rust_names::{OperationOutcomeNames, RustNames};
use crate::rust_types::RustTypes;
use crate::rust_writer::{RustWriter, string_literal};

pub(crate) const ERROR_DERIVE: &str = "#[derive(Debug)]";
const DISPLAY_SIGNATURE: &str =
    "fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result";
const SOURCE_SIGNATURE: &str = "fn source(&self) -> Option<&(dyn ::std::error::Error + 'static)>";
/// What `Display` says of an error the contract does not declare, as the runtime does; its source says the rest.
const INTERNAL_MESSAGE: &str = "the operation failed";

/// An error the handler of an operation, or a hook, answers with.
pub(crate) struct DeclaredError<'run> {
    pub(crate) code: &'run str,
    pub(crate) declaration: &'run ErrorDecl,
    pub(crate) variant: &'run str,
    /// What stands before the constant, in a module beside `operations`.
    pub(crate) constant_path: &'static str,
    /// The constant that describes the code, for the whole api.
    pub(crate) constant: &'run str,
    /// The type of its parameters, for a code that has some.
    pub(crate) params_type: Option<String>,
    pub(crate) delay: Option<DelayText<'run>>,
}

/// The header that repeats the delay of an error on one operation.
pub(crate) struct DelayText<'run> {
    header: &'run RetryHeader,
    unit: &'static str,
}

impl DeclaredError<'_> {
    /// The constant that describes the error on its operation, borrowed.
    fn described(&self) -> String {
        match &self.delay {
            Some(_) => format!("&Self::{}", delay_constant_name(self.constant)),
            None => format!("&{}{}", self.constant_path, self.constant),
        }
    }

    /// The pattern of the variant, whose parameters are bound to `params`.
    fn pattern(&self, params: &str) -> String {
        let variant = self.variant;

        match self.params_type {
            Some(_) => format!("Self::{variant}({params})"),
            None => format!("Self::{variant}"),
        }
    }
}

/// Where the errors of one enum are described.
pub(crate) struct DeclaredErrors<'run> {
    pub(crate) ir: &'run ContractIr,
    pub(crate) types: RustTypes<'run>,
    /// The constant of each code of the api.
    pub(crate) constants: &'run IndexMap<String, String>,
    /// The variant of each code of the enum.
    pub(crate) variants: &'run IndexMap<String, String>,
    pub(crate) constant_path: &'static str,
}

impl<'run> DeclaredErrors<'run> {
    /// The error `code`, which `at` names, with the header of its delay and the place of the header's unit.
    ///
    /// None for a code the api does not declare, refused at `at`.
    pub(crate) fn error(
        &self,
        code: &'run str,
        delay: Option<(&'run RetryHeader, IrLocation)>,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<DeclaredError<'run>> {
        let Some(declaration) = self.ir.errors.get(code) else {
            refusals.add_at_free_places(vec![refuse_undeclared_error_code(code, at)]);

            return None;
        };

        // A name that is missing was refused with the names.
        let variant = self.variants.get(code)?;
        let constant = self.constants.get(code)?;
        let params_type = declaration.params.as_ref().map(|params| {
            let params_at = IrLocation::error_location(code).below(&["params"]);

            self.types
                .schema_type(params.as_str(), &params_at, refusals)
        });

        Some(DeclaredError {
            code,
            declaration,
            variant,
            constant_path: self.constant_path,
            constant,
            params_type,
            delay: delay.and_then(|(header, unit_at)| delay_text(header, &unit_at, refusals)),
        })
    }
}

impl OperationsModule<'_> {
    /// Writes the constant of each error code of the api, whether an operation answers it or the boundary does.
    pub(super) fn error_constants(&mut self, names: &RustNames) {
        for (code, declaration) in &self.ir.errors {
            if let Some(constant) = names.error_constants.get(code.as_str()) {
                self.error_constant(constant, code.as_str(), declaration);
            }
        }
    }

    fn error_constant(&mut self, constant: &str, code: &str, declaration: &ErrorDecl) {
        if let NatureBase::Unknown(unknown) = &declaration.nature {
            let nature_at = IrLocation::error_location(code).below(&["nature"]);

            self.refusals.unknown_value(&nature_at, unknown.as_str());
        }

        let arguments = [
            string_literal(code),
            declaration.http.status.to_string(),
            string_literal(declaration.nature.as_str()),
        ];
        let required = self.required_params(declaration);
        let mut additions = Vec::new();

        if let Some(title) = &declaration.title {
            additions.push(("titled", vec![string_literal(title)]));
        }

        if declaration.no_store == Some(true) {
            additions.push(("sensitive", Vec::new()));
        }

        let head = format!("pub(super) const {constant}: ErrorContract =");
        let opening = "ErrorContract::new(";

        self.writer.blank_line();

        if additions.is_empty() && required.is_empty() {
            self.writer.call_after(&head, opening, &arguments, ");");

            return;
        }

        self.writer.block_with_end(
            &head,
            |body| {
                let last = if required.is_empty() {
                    additions.pop()
                } else {
                    None
                };

                body.call(&format!("let error = {opening}"), &arguments, ");");

                for (method, arguments) in &additions {
                    body.call(&format!("let error = error.{method}("), arguments, ");");
                }

                body.blank_line();

                match last {
                    Some((method, arguments)) => {
                        body.call(&format!("error.{method}("), &arguments, ")");
                    }
                    None => body.call_of_array("error.with_required_params(", &required, ")"),
                }
            },
            "};",
        );
    }

    /// The parameters `declaration` never goes without, as string literals.
    fn required_params(&self, declaration: &ErrorDecl) -> Vec<String> {
        let params = declaration.params.as_ref();
        let Some(Schema::Object(schema)) =
            params.and_then(|params| self.ir.schemas.get(params.as_str()))
        else {
            return Vec::new();
        };

        schema
            .properties
            .iter()
            .filter(|property| !property.optional && property.default.is_none())
            .map(|property| string_literal(&property.name))
            .collect()
    }

    /// Writes the enum of the errors of `operation`, and what the boundary makes of it.
    pub(super) fn errors(
        &mut self,
        operation: &Operation,
        names: &RustNames,
        outcome: &OperationOutcomeNames,
        at: &IrLocation,
    ) {
        let errors = self.declared_errors(operation, names, outcome, at);
        let type_name = &outcome.errors;

        self.writer.blank_line();
        self.writer.line(ERROR_DERIVE);
        self.writer
            .block(&format!("pub enum {type_name}"), |body| {
                error_variants(body, &errors);
                body.line("/// An error the contract does not declare: the api's 500, reported with its cause.");
                body.line("Internal(Box<dyn ::std::error::Error + Send + Sync>),");
            });

        error_conversion(
            &mut self.writer,
            type_name,
            &errors,
            Some("Self::Internal(cause) => Failure::unexpected(cause),"),
        );
        self.error_display(type_name, &errors);
        self.error_source(type_name, &errors);
    }

    fn declared_errors<'run>(
        &mut self,
        operation: &'run Operation,
        names: &'run RustNames,
        outcome: &'run OperationOutcomeNames,
        at: &IrLocation,
    ) -> Vec<DeclaredError<'run>>
    where
        Self: 'run,
    {
        let declared = DeclaredErrors {
            ir: self.ir,
            types: self.types,
            constants: &names.error_constants,
            variants: &outcome.error_variants,
            constant_path: "",
        };
        let mut errors = Vec::with_capacity(operation.errors.len());

        for (index, error) in operation.errors.iter().enumerate() {
            let error_at = at.below_index("errors", index);
            let delay = error
                .retry_header
                .as_ref()
                .map(|header| (header, error_at.below(&["retryHeader", "unit"])));

            errors.extend(declared.error(error.code.as_str(), delay, &error_at, self.refusals));
        }

        errors
    }

    fn error_display(&mut self, type_name: &str, errors: &[DeclaredError<'_>]) {
        self.writer.blank_line();
        self.writer.block(
            &format!("impl ::std::fmt::Display for {type_name}"),
            |body| {
                body.block(DISPLAY_SIGNATURE, |method| {
                    method.block_with_end(
                        "formatter.write_str(match self",
                        |arms| {
                            for error in errors {
                                arms.arm(&error.pattern("_"), &string_literal(error.code), &[], "");
                            }

                            arms.arm(
                                "Self::Internal(_)",
                                &string_literal(INTERNAL_MESSAGE),
                                &[],
                                "",
                            );
                        },
                        "})",
                    );
                });
            },
        );
    }

    fn error_source(&mut self, type_name: &str, errors: &[DeclaredError<'_>]) {
        self.writer.blank_line();
        self.writer.block(
            &format!("impl ::std::error::Error for {type_name}"),
            |body| {
                body.block(SOURCE_SIGNATURE, |method| {
                    method.block("match self", |arms| {
                        arms.line("Self::Internal(cause) => Some(cause.as_ref()),");

                        // The compiler warns of a pattern nothing is left for.
                        if !errors.is_empty() {
                            arms.line("_ => None,");
                        }
                    });
                });
            },
        );
    }
}

/// Writes a variant per error.
pub(crate) fn error_variants(body: &mut RustWriter, errors: &[DeclaredError<'_>]) {
    for error in errors {
        body.lines(&doc_comment(&error.declaration.docs));

        match &error.params_type {
            Some(params_type) => body.call(
                &format!("{}(", error.variant),
                std::slice::from_ref(params_type),
                "),",
            ),
            None => body.line(&format!("{},", error.variant)),
        }
    }
}

/// The header `header` as the runtime describes it; none for a unit this library does not know, refused at `unit_at`.
fn delay_text<'run>(
    header: &'run RetryHeader,
    unit_at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<DelayText<'run>> {
    let Some(unit) = delay_unit(&header.unit) else {
        refusals.unknown_value(unit_at, header.unit.as_str());

        return None;
    };

    Some(DelayText { header, unit })
}

/// The unit as the runtime names it; none for one this library does not know.
pub(crate) const fn delay_unit(unit: &RetryUnit) -> Option<&'static str> {
    match unit {
        RetryUnit::S => Some("DelayUnit::Seconds"),
        RetryUnit::Ms => Some("DelayUnit::Milliseconds"),
        RetryUnit::Unknown(_) => None,
    }
}

/// Writes the conversion of the enum `type_name` to a failure. `internal_arm` is the arm of the variant of an error the
/// contract does not declare, for an enum that has one.
pub(crate) fn error_conversion(
    writer: &mut RustWriter,
    type_name: &str,
    errors: &[DeclaredError<'_>],
    internal_arm: Option<&str>,
) {
    writer.blank_line();
    writer.block(&format!("impl {type_name}"), |body| {
        for error in errors {
            if let Some(delay) = &error.delay {
                delay_constant(body, error, delay);
                body.line("");
            }
        }

        body.line("/// The failure the boundary answers with this error.");
        body.block("pub(super) fn into_failure(self) -> Failure", |method| {
            method.block("match self", |arms| {
                for error in errors {
                    let mut arguments = vec![error.described()];
                    let opening = if error.params_type.is_some() {
                        arguments.push("&params".to_owned());

                        "Failure::declared_with("
                    } else {
                        "Failure::declared("
                    };

                    arms.arm(&error.pattern("params"), opening, &arguments, ")");
                }

                if let Some(arm) = internal_arm {
                    arms.line(arm);
                }
            });
        });
    });
}

/// The name of the constant an enum holds for an error with a delay. No variant can have it: a variant has no
/// underscore before a word, and `E429` or `X` would otherwise be both.
fn delay_constant_name(constant: &str) -> String {
    format!("{constant}_WITH_DELAY")
}

/// Writes the constant of an error on an operation that repeats its delay in a header.
fn delay_constant(body: &mut RustWriter, error: &DeclaredError<'_>, delay: &DelayText<'_>) {
    let arguments = [
        string_literal(&delay.header.name),
        string_literal(&delay.header.param),
        delay.unit.to_owned(),
    ];

    let name = delay_constant_name(error.constant);
    let (path, constant) = (error.constant_path, error.constant);
    let head = format!("const {name}: ErrorContract =");
    let write_value = |value: &mut RustWriter| {
        value.call("let delay = DelayHeader::new(", &arguments, ");");
        value.blank_line();
        value.line(&format!("{path}{constant}.with_delay_header(delay)"));
    };

    if body.fits(&format!("{head} {{")) {
        body.block_with_end(&head, write_value, "};");

        return;
    }

    // `rustfmt` moves the type below the name, and leaves the value where it was.
    body.line(&format!("const {name}:"));
    body.indented(|below| below.line("ErrorContract = {"));
    body.indented(write_value);
    body.line("};");
}
