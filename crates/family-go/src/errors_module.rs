//! The file of an api's errors: a value type per code, which a handler or a hook returns as an `error`.

use seampact_ir::{ContractIr, ErrorDecl};
use seampact_plan::refuse_undeclared_error_code;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use crate::doc_comment::declaration_comment;
use crate::go_file::{GoImports, go_file};
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE};
use crate::go_value::one_line_value;
use crate::go_writer::{GoField, GoWriter};
use crate::operations_module::ServerPackage;
use crate::redaction::SensitiveSchemas;
use crate::schemas_module::SCHEMAS_PACKAGE;

const PARAMS_FIELD: &str = "Params";

/// The file `errors.go` of `package`: the errors of `ir` in the order of their codes, whether an operation answers them
/// or the boundary does.
#[must_use]
pub fn errors_module(
    ir: &ContractIr,
    names: &GoNames,
    package: ServerPackage<'_>,
    refusals: &mut Refusals,
) -> String {
    let types = GoTypes::beside_schemas(ir, names, package.schemas_path);
    let sensitive = SensitiveSchemas::of(ir);
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();
    let mut errors: Vec<(&str, &ErrorDecl)> = ir
        .errors
        .iter()
        .map(|(code, declaration)| (code.as_str(), declaration))
        .collect();

    errors.sort_unstable_by_key(|(code, _)| *code);
    refuse_undeclared_codes(ir, refusals);

    for (code, declaration) in errors {
        // A name `GoNames` lacks was refused there.
        let Some(type_name) = names.error_types.get(code) else {
            continue;
        };
        let params = declaration.params.as_ref().map(|params| {
            let at = IrLocation::error_location(code).below(&["params"]);
            let params_type = types.schema_type(params.as_str(), &at, refusals);

            imports.module(package.schemas_path);

            format!("{SCHEMAS_PACKAGE}.{params_type}")
        });
        let error = ErrorType {
            api: ir.api.id.as_str(),
            code,
            declaration,
            type_name,
            params,
        };
        let holds_a_secret = declaration
            .params
            .as_ref()
            .is_some_and(|params| sensitive.contains(params.as_str()));

        imports.module(RUNTIME_PACKAGE);
        error.write(&mut writer);

        if holds_a_secret {
            for package in ["fmt", "io", "log/slog"] {
                imports.standard(package);
            }

            error.write_without_params(&mut writer);
        }
    }

    go_file(package.name, &[], &imports, writer)
}

fn refuse_undeclared_codes(ir: &ContractIr, refusals: &mut Refusals) {
    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        for (index, error) in operation.errors.iter().enumerate() {
            let code = error.code.as_str();

            if !ir.errors.contains_key(code) {
                let error_at = at.below_index("errors", index);

                refusals.add_at_free_places(vec![refuse_undeclared_error_code(code, &error_at)]);
            }
        }
    }
}

struct ErrorType<'run> {
    api: &'run str,
    code: &'run str,
    declaration: &'run ErrorDecl,
    type_name: &'run str,
    /// The type of its parameters, for a code that has some.
    params: Option<String>,
}

impl ErrorType<'_> {
    fn write(&self, writer: &mut GoWriter) {
        let type_name = self.type_name;
        let code = string_literal(self.code);
        let sentence = format!("{type_name} is the error {} of the contract.", self.code);
        let fields: Vec<GoField> = self
            .params
            .iter()
            .map(|params| GoField {
                comment: Vec::new(),
                name: Some(PARAMS_FIELD.to_owned()),
                type_text: params.clone(),
                tag: None,
            })
            .collect();
        let mut detail = vec![
            ("API".to_owned(), string_literal(self.api)),
            ("Code".to_owned(), code.clone()),
        ];
        let mut receiver = type_name.to_owned();

        if self.params.is_some() {
            detail.push(("Params".to_owned(), format!("e.{PARAMS_FIELD}")));
            receiver.insert_str(0, "e ");
        }

        writer.blank_line();
        writer.lines(&declaration_comment(
            &sentence,
            &self.declaration.docs,
            None,
        ));
        writer.structure(type_name, &fields);
        writer.blank_line();
        writer.line("// Error is the code of the error.");
        writer.block(&format!("func ({type_name}) Error() string"), |body| {
            body.line(&format!("return {code}"));
        });
        writer.blank_line();
        writer.line("// ContractError is what the boundary answers.");
        writer.block(
            &format!("func ({receiver}) ContractError() seampact.ErrorDetail"),
            |body| {
                let detail = one_line_value("seampact.ErrorDetail", &detail);

                body.line(&format!("return {detail}"));
            },
        );
    }

    /// Writes the methods that keep the parameters, a secret among them, out of a text and of a log.
    fn write_without_params(&self, writer: &mut GoWriter) {
        let type_name = self.type_name;

        writer.blank_line();
        writer.line("// GoString is the text of Error.");
        writer.block(&format!("func (e {type_name}) GoString() string"), |body| {
            body.line("return e.Error()");
        });
        writer.blank_line();
        writer.line("// Format writes the text of Error, whatever the verb.");
        writer.block(
            &format!("func (e {type_name}) Format(state fmt.State, _ rune)"),
            |body| body.line("_, _ = io.WriteString(state, e.Error())"),
        );
        writer.blank_line();
        writer.line("// LogValue is the text of Error, since the parameters hold a secret.");
        writer.block(
            &format!("func (e {type_name}) LogValue() slog.Value"),
            |body| body.line("return slog.StringValue(e.Error())"),
        );
    }
}
