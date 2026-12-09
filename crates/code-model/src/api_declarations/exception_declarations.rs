//! The exceptions a handler throws (ADR 0012 "Errors the handler answers"): an abstract base per
//! api, implementing the interfaces the target names, and one final class per declared error
//! code with its code, status and params (`ContractExceptions.php`).

use seampact_ir::{ErrorCode, ErrorDecl};

use crate::api_declarations::declaration_parts::{
    Constructor, class_declaration, doc_lines, positional, public_method, self_constant,
};
use crate::api_declarations::file_names::class_type;
use crate::api_declarations::{Builder, DeclarationRole};
use crate::class_file::PhpClassFile;
use crate::doc_comment_of;
use crate::tree::{Constant, Expression, Member, Method, Modifier, Statement, TypeUse, Visibility};

const CONTRACT_CODE_METHOD: &str = "contractCode";
const STATUS_METHOD: &str = "status";
const CODE_CONSTANT: &str = "CODE";
const STATUS_CONSTANT: &str = "STATUS";
const PARAMS_MEMBER: &str = "params";
const PARENT_CLASS: &str = "parent";
const CONSTRUCTOR: &str = "__construct";

impl Builder<'_> {
    /// The api's exception base, then one class per kept error the layout names.
    pub(crate) fn exception_declarations(&mut self) {
        self.exception_base_declaration();

        for code in &self.input.kept.errors {
            let (Some(class), Some(error)) = (
                self.input.layout.error_class(code.as_str()),
                self.input.ir.errors.get(code.as_str()),
            ) else {
                continue;
            };

            let mut file = PhpClassFile::new(self.input.rules, class);
            let declaration = self.error_declaration(&mut file, code, error);

            self.push(DeclarationRole::Error(code.clone()), &file, declaration);
        }
    }

    fn exception_base_declaration(&mut self) {
        let layout = self.input.layout;
        let mut file = PhpClassFile::new(self.input.rules, layout.contract_exception());
        let mut declaration = class_declaration(
            file.short_name(),
            vec![format!(
                "A declared error of api '{}', thrown by a handler.",
                self.input.ir.api.id
            )],
            vec![Modifier::Abstract],
        );

        declaration.extends = vec![TypeUse::named(self.input.idioms.exception_base)];

        for interface in self.input.idioms.exception_interfaces {
            declaration
                .implements
                .push(class_type(&mut file, interface));
        }

        declaration.members = vec![
            Member::Method(abstract_method(CONTRACT_CODE_METHOD, "string")),
            Member::Method(abstract_method(STATUS_METHOD, "int")),
        ];

        self.push(DeclarationRole::ErrorBase, &file, declaration);
    }

    fn error_declaration(
        &self,
        file: &mut PhpClassFile,
        code: &ErrorCode,
        error: &ErrorDecl,
    ) -> crate::tree::Declaration {
        let layout = self.input.layout;
        let fallback = format!("The error '{code}'.");
        let mut declaration = class_declaration(
            file.short_name(),
            doc_lines(&doc_comment_of(Some(&error.docs), &fallback)),
            vec![Modifier::Final],
        );

        declaration.extends = vec![class_type(file, layout.contract_exception())];

        let mut constructor = Constructor::default();

        if let Some(params_class) = error
            .params
            .as_ref()
            .and_then(|schema| layout.schema_class(schema.as_str()))
        {
            let params_type = class_type(file, params_class);
            constructor.promote_with(PARAMS_MEMBER, params_type, self.input.types, |parameter| {
                parameter.modifiers.push(Modifier::Readonly);
            });
        }

        let parent_call = Statement::Expression(Expression::Call {
            callee: Box::new(Expression::StaticMember {
                class: PARENT_CLASS.to_owned(),
                name: CONSTRUCTOR.to_owned(),
            }),
            arguments: positional(vec![self_constant(CODE_CONSTANT)]),
        });

        declaration.members = vec![
            Member::Constant(public_constant(
                CODE_CONSTANT,
                Expression::StringLiteral(code.to_string()),
            )),
            Member::Constant(public_constant(
                STATUS_CONSTANT,
                Expression::Integer(error.http.status),
            )),
            Member::Method(constructor.into_method(Visibility::Public, vec![parent_call])),
            Member::Method(returning_constant(
                CONTRACT_CODE_METHOD,
                "string",
                CODE_CONSTANT,
            )),
            Member::Method(returning_constant(STATUS_METHOD, "int", STATUS_CONSTANT)),
        ];

        declaration
    }
}

fn abstract_method(name: &str, returns: &str) -> Method {
    Method {
        throws: Vec::new(),
        default_value: None,
        modifiers: vec![Modifier::Abstract],
        ..public_method(name, Vec::new(), Some(TypeUse::named(returns)), None)
    }
}

fn returning_constant(name: &str, returns: &str, constant: &str) -> Method {
    public_method(
        name,
        Vec::new(),
        Some(TypeUse::named(returns)),
        Some(vec![Statement::Return(Some(self_constant(constant)))]),
    )
}

fn public_constant(name: &str, value: Expression) -> Constant {
    Constant {
        name: name.to_owned(),
        doc: Vec::new(),
        visibility: Some(Visibility::Public),
        type_use: None,
        value,
    }
}
