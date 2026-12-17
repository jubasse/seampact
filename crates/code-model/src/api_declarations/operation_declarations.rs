//! The types of each operation (ADR 0023 "Placement"): its input, made of the path, query,
//! header and body parts it declares; its result interface, implemented by one final class per
//! declared success status and by the typed errors class, which holds one factory per code the
//! operation lists (`OperationTypes.php`).

use seampact_ir::{HandlerResultMember, Operation, Param, Response, ResponseShape};
use seampact_plan::server_forms::{Delivery, handler_headers, is_sensitive};
use seampact_target::{IrLocation, TargetFailure};

use crate::api_declarations::declaration_parts::{
    Constructor, class_members, doc_lines, final_readonly_class, interface_declaration, positional,
    redaction,
};
use crate::api_declarations::file_names::{FileNames, class_type};
use crate::api_declarations::handler_access_declarations::InputAccess;
use crate::api_declarations::{Builder, DeclarationRole, OperationPart};
use crate::api_layout::OperationNames;
use crate::class_file::{PhpClassFile, short_name_of};
use crate::doc_comment_of;
use crate::identifier_names::member_identifier_of;
use crate::languages::php_param_type;
use crate::tree::{
    Declaration, Expression, Member, Method, Modifier, Parameter, Statement, TypeUse, Visibility,
};
use crate::type_mapping::map_type_use;

const BODY_MEMBER: &str = "body";
const ITEMS_MEMBER: &str = "items";
const MIXED_TYPE: &str = "mixed";
const STRING_TYPE: &str = "string";
const INT_TYPE: &str = "int";
const OBJECT_TYPE: &str = "object";
const SELF_TYPE: &str = "self";
const CODE_MEMBER: &str = "code";
const PARAMS_MEMBER: &str = "params";

/// The PHP type of each page fact a paging style reads from the handler (ADR 0002 section 14).
const PAGE_FACT_TYPES: [(&str, &str); 5] = [
    ("nextCursor", "string"),
    ("previousCursor", "string"),
    ("nextSince", "string"),
    ("total", "int"),
    ("more", "bool"),
];

/// The three parameter parts of an input, by the name of the member that holds each.
#[derive(Clone, Copy)]
enum ParamsPart {
    Path,
    Query,
    Headers,
}

impl ParamsPart {
    const ALL: [Self; 3] = [Self::Path, Self::Query, Self::Headers];

    const fn member(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Headers => "headers",
        }
    }

    // The IR's name of the part: `headers` are the `header` params.
    const fn ir_member(self) -> &'static str {
        match self {
            Self::Headers => "header",
            Self::Path | Self::Query => self.member(),
        }
    }

    const fn operation_part(self) -> OperationPart {
        match self {
            Self::Path => OperationPart::Path,
            Self::Query => OperationPart::Query,
            Self::Headers => OperationPart::Headers,
        }
    }

    fn class(self, names: &OperationNames) -> &str {
        match self {
            Self::Path => &names.path,
            Self::Query => &names.query,
            Self::Headers => &names.headers,
        }
    }

    fn params(self, operation: &Operation) -> Vec<&Param> {
        match self {
            Self::Path => operation.params.path.iter().collect(),
            Self::Query => operation.params.query.iter().collect(),
            Self::Headers => handler_headers(operation),
        }
    }
}

impl Builder<'_> {
    /// The declarations of every kept operation the layout names.
    pub(crate) fn operation_declarations(&mut self) -> Result<(), TargetFailure> {
        for kept in &self.input.kept.operations {
            let Some(operation) = self.input.ir.operations.get(kept.index) else {
                continue;
            };
            let Some(names) = self.input.layout.operation(operation.id.as_str()) else {
                continue;
            };
            let at = IrLocation::operation_location(kept.index, operation.id.clone());

            self.operation_part_declarations(operation, names, &at)?;
        }

        Ok(())
    }

    fn operation_part_declarations(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let id = &operation.id;
        let mut input_members: Vec<(&'static str, String)> = Vec::new();

        for part in ParamsPart::ALL {
            let params = part.params(operation);

            if params.is_empty() {
                continue;
            }

            let class = part.class(names);
            let mut file = PhpClassFile::new(self.input.rules, class);
            let declaration = self.params_declaration(&mut file, part, &params, operation, at)?;

            self.push(
                operation_role(operation, part.operation_part()),
                &file,
                declaration,
            );
            input_members.push((part.member(), class.to_owned()));
        }

        self.input_declaration(operation, names, &input_members)?;
        self.scopes_declaration(operation, names, at)?;

        let result = PhpClassFile::new(self.input.rules, &names.result);
        let result_declaration = interface_declaration(
            result.short_name(),
            vec![format!(
                "What the handler of operation '{id}' returns: a declared success, or a declared error."
            )],
        );

        self.push(
            operation_role(operation, OperationPart::Result),
            &result,
            result_declaration,
        );

        for (index, response) in operation.responses.iter().enumerate() {
            let Some(class) = names.responses.get(&response.status) else {
                continue;
            };
            let mut file = PhpClassFile::new(self.input.rules, class);
            let response_at = at.below(&["responses", &index.to_string()]);
            let declaration =
                self.response_declaration(&mut file, names, response, operation, &response_at)?;
            let status = u16::try_from(response.status).unwrap_or_default();

            self.push(
                operation_role(operation, OperationPart::Response(status)),
                &file,
                declaration,
            );
        }

        if let Some(page) = &names.page
            && self.native_page_class(operation).is_none()
        {
            let mut file = PhpClassFile::new(self.input.rules, page);
            let declaration = self.page_declaration(&mut file, operation, at)?;

            self.push(
                operation_role(operation, OperationPart::Page),
                &file,
                declaration,
            );
        }

        self.errors_declaration(operation, names);

        Ok(())
    }

    fn params_declaration(
        &mut self,
        file: &mut PhpClassFile,
        part: ParamsPart,
        params: &[&Param],
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<Declaration, TargetFailure> {
        let id = &operation.id;
        let part_name = part.member();
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!("The {part_name} parameters of operation '{id}'.")],
        );
        let mut constructor = Constructor::default();
        let mut members: Vec<(String, String)> = Vec::new();
        let mut sensitive = Vec::new();

        for (index, param) in params.iter().enumerate() {
            let param_at = at.below(&["params", part.ir_member(), &index.to_string()]);
            let Some(member) = member_identifier_of(self.input.rules, &param.name, None)? else {
                self.refusals.inconsistent(
                    "param.no-segment",
                    &format!("The parameter '{}' yields no name segment", param.name),
                    &param_at,
                );

                continue;
            };

            if let Some((_, claimed)) = members
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&member))
            {
                self.refusals.add(
                    "name.collision",
                    format!(
                        "The property '${member}' would be written for both '{claimed}' and '{}' of the {part_name} parameters of operation '{id}'.",
                        param.name
                    ),
                    "Rename one of the parameters in the contract.",
                    &param_at,
                );

                continue;
            }

            members.push((member.clone(), param.name.clone()));

            let type_use = {
                let mut names = FileNames::new(self.input.layout, file);

                php_param_type(param, self.input.types, &mut names)?
            };

            constructor.promote(&member, type_use, self.input.types);

            if is_sensitive(&param.r#type) {
                sensitive.push(member);
            }
        }

        declaration.members = redacted_class_members(constructor, &sensitive, Vec::new());

        Ok(declaration)
    }

    fn input_declaration(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        input_members: &[(&'static str, String)],
    ) -> Result<(), TargetFailure> {
        let mut file = PhpClassFile::new(self.input.rules, &names.input);
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "The input of operation '{}', as its handler reads it.",
                operation.id
            )],
        );
        let mut constructor = Constructor::default();

        for (member, class) in input_members {
            constructor.promote(
                member,
                TypeUse::named(short_name_of(self.input.rules, class)),
                self.input.types,
            );
        }

        if let Some(input) = &operation.input {
            let type_use = {
                let mut file_names = FileNames::new(self.input.layout, &mut file);

                map_type_use(&input.schema, self.input.types, &mut file_names)?
            };

            constructor.promote(BODY_MEMBER, type_use, self.input.types);
        }

        let access = if self.input.idioms.handler_access_on_input() {
            self.promote_handler_access(&mut constructor, &mut file, operation, names)
        } else {
            InputAccess::default()
        };

        if !constructor.parameters.is_empty() {
            // A signed route's body is the signed payload, redacted whole (ADR 0023 "Redaction");
            // who is calling may hold sensitive data, so it is redacted too.
            let body_redacted = operation
                .input
                .as_ref()
                .is_some_and(|input| input.raw_body || is_sensitive(&input.schema));
            let mut sensitive: Vec<String> = Vec::new();

            if body_redacted {
                sensitive.push(BODY_MEMBER.to_owned());
            }

            sensitive.extend(access.members);
            declaration.members = redacted_class_members(constructor, &sensitive, access.accessors);
        }

        self.push(
            operation_role(operation, OperationPart::Input),
            &file,
            declaration,
        );

        Ok(())
    }

    fn response_declaration(
        &mut self,
        file: &mut PhpClassFile,
        names: &OperationNames,
        response: &Response,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<Declaration, TargetFailure> {
        let status = response.status;
        let fallback = format!("The {status} reply of operation '{}'.", operation.id);
        let mut declaration = final_readonly_class(
            file.short_name(),
            doc_lines(&doc_comment_of(response.docs.as_ref(), &fallback)),
        );

        declaration.implements = vec![class_type(file, &names.result)];

        let Some(body_type_use) = &response.body else {
            if response.shape != ResponseShape::Empty {
                self.refusals.inconsistent(
                    "response.body.missing",
                    &format!("A '{}' response has no body", response.shape),
                    at,
                );
            }

            return Ok(declaration);
        };

        let mut body = if self.discards_mapped_body(response, names, operation) {
            // The page class replaces the body, so the items' import would stay unused.
            let mut scratch = file.clone();
            let mut file_names = FileNames::new(self.input.layout, &mut scratch);

            map_type_use(body_type_use, self.input.types, &mut file_names)?
        } else {
            let mut file_names = FileNames::new(self.input.layout, file);

            map_type_use(body_type_use, self.input.types, &mut file_names)?
        };

        if response.shape == ResponseShape::Table {
            body = TypeUse::Named {
                name: self.input.types.map.to_owned(),
                arguments: vec![TypeUse::named(STRING_TYPE), body],
            };
        }

        if response.shape == ResponseShape::Page {
            let Some(page) = &names.page else {
                self.refusals.inconsistent(
                    "response.page.unpaged",
                    "A 'page' response on an operation without paging",
                    at,
                );

                return Ok(declaration);
            };

            body = match self.native_page_class(operation) {
                None => class_type(file, page),
                Some(native) => TypeUse::Named {
                    name: file.name(native),
                    arguments: vec![TypeUse::named(INT_TYPE), body],
                },
            };
        }

        let mut constructor = Constructor::default();
        let redacts_body = is_sensitive(body_type_use);

        constructor.promote(BODY_MEMBER, body, self.input.types);

        let sensitive = if redacts_body {
            vec![BODY_MEMBER.to_owned()]
        } else {
            Vec::new()
        };

        declaration.members = redacted_class_members(constructor, &sensitive, Vec::new());

        Ok(declaration)
    }

    // Under the Pint style an unused import is a violation: a page class of the target's own
    // takes the place of the mapped body, which then imports nothing.
    fn discards_mapped_body(
        &self,
        response: &Response,
        names: &OperationNames,
        operation: &Operation,
    ) -> bool {
        self.input.rules.follows_pint()
            && response.shape == ResponseShape::Page
            && names.page.is_some()
            && self.native_page_class(operation).is_none()
    }

    fn native_page_class(&self, operation: &Operation) -> Option<&'static str> {
        let style = operation.paging.as_ref()?.style.as_ref()?.as_str();

        self.input
            .idioms
            .native_page_classes
            .iter()
            .find(|(known, _)| *known == style)
            .map(|(_, class)| *class)
    }

    // The page a paged list's handler returns: its items and the facts its paging style reads
    // from the handler, each optional, which the boundary renders into the style's body, headers
    // and links.
    fn page_declaration(
        &mut self,
        file: &mut PhpClassFile,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<Declaration, TargetFailure> {
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "The page operation '{}' answers: its items and the facts its paging style reads.",
                operation.id
            )],
        );
        let mut constructor = Constructor::default();
        let mut item: Option<TypeUse> = None;

        for response in &operation.responses {
            if response.shape == ResponseShape::Page
                && let Some(body) = &response.body
            {
                let mut file_names = FileNames::new(self.input.layout, file);

                item = Some(map_type_use(body, self.input.types, &mut file_names)?);
            }
        }

        constructor.promote(
            ITEMS_MEMBER,
            TypeUse::Named {
                name: self.input.types.list.to_owned(),
                arguments: vec![item.unwrap_or_else(|| TypeUse::named(MIXED_TYPE))],
            },
            self.input.types,
        );

        let style_at = at.below(&["paging", "style"]);
        let style_id = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref());
        let style = style_id.and_then(|id| self.input.ir.pagings.get(id.as_str()));

        let Some(style) = style else {
            let written = style_id.map_or("", |id| id.as_str());

            self.refusals.inconsistent(
                "paging.style.undeclared",
                &format!("The paging style '{written}' is not declared"),
                &style_at,
            );
            declaration.members = redacted_class_members(constructor, &[], Vec::new());

            return Ok(declaration);
        };

        for member in &style.handler_result {
            let Some(fact_type) = page_fact_type(member) else {
                self.refusals.waiting(
                    "paging.handlerResult",
                    &format!("The page fact '{member}'"),
                    &style_at,
                    Delivery::LaterThanOneZero,
                );

                continue;
            };

            constructor.promote_with(
                member.as_str(),
                TypeUse::named(fact_type).nullable(),
                self.input.types,
                |parameter| parameter.default = Some(Expression::Null),
            );
        }

        declaration.members = redacted_class_members(constructor, &[], Vec::new());

        Ok(declaration)
    }

    fn errors_declaration(&mut self, operation: &Operation, names: &OperationNames) {
        let layout = self.input.layout;
        let mut file = PhpClassFile::new(self.input.rules, &names.errors);
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "A declared error of operation '{}', returned by its handler instead of thrown.",
                operation.id
            )],
        );

        declaration.implements = vec![class_type(&mut file, &names.result)];

        let mut constructor = Constructor::default();

        constructor.promote(CODE_MEMBER, TypeUse::named(STRING_TYPE), self.input.types);
        constructor.promote(
            PARAMS_MEMBER,
            TypeUse::named(OBJECT_TYPE).nullable(),
            self.input.types,
        );

        let mut methods = vec![constructor.into_method(Visibility::Private, Vec::new())];
        let mut listed: Vec<&str> = Vec::new();

        for error in &operation.errors {
            let code = error.code.as_str();
            let Some(factory) = layout.error_factory(code) else {
                continue;
            };

            if listed.contains(&code) {
                continue;
            }

            listed.push(code);
            methods.push(self.error_factory_method(&mut file, factory, code));
        }

        declaration.members = class_members(Vec::new(), methods);
        self.push(
            operation_role(operation, OperationPart::Errors),
            &file,
            declaration,
        );
    }

    // `return new self(<code>, $params);`, or with `null` for a code that declares no params.
    fn error_factory_method(&self, file: &mut PhpClassFile, factory: &str, code: &str) -> Method {
        let params_class = self
            .input
            .ir
            .errors
            .get(code)
            .and_then(|error| error.params.as_ref())
            .and_then(|schema| self.input.layout.schema_class(schema.as_str()));
        let mut parameters = Vec::new();
        let params_value = match params_class {
            None => Expression::Null,
            Some(class) => {
                parameters.push(Parameter {
                    name: PARAMS_MEMBER.to_owned(),
                    attributes: Vec::new(),
                    visibility: None,
                    modifiers: Vec::new(),
                    type_use: Some(class_type(file, class)),
                    default: None,
                });

                Expression::Variable(PARAMS_MEMBER.to_owned())
            }
        };
        let created = Expression::New {
            class: SELF_TYPE.to_owned(),
            arguments: positional(vec![
                Expression::StringLiteral(code.to_owned()),
                params_value,
            ]),
        };

        Method {
            visibility: Some(Visibility::Public),
            modifiers: vec![Modifier::Static],
            parameters,
            returns: Some(TypeUse::named(SELF_TYPE)),
            body: Some(vec![Statement::Return(Some(created))]),
            ..Method::new(factory)
        }
    }
}

fn operation_role(operation: &Operation, part: OperationPart) -> DeclarationRole {
    DeclarationRole::OperationPart {
        operation: operation.id.clone(),
        part,
    }
}

fn page_fact_type(member: &HandlerResultMember) -> Option<&'static str> {
    PAGE_FACT_TYPES
        .iter()
        .find(|(fact, _)| *fact == member.as_str())
        .map(|(_, written)| *written)
}

// The members of a class built around `constructor`: the redaction constant first, then the
// constructor, `extra_methods` and `__debugInfo`; none when the constructor takes nothing.
fn redacted_class_members(
    constructor: Constructor,
    sensitive: &[String],
    extra_methods: Vec<Method>,
) -> Vec<Member> {
    let mut constructor = constructor;
    let redacted = redaction(&mut constructor.parameters, sensitive);
    let mut constants = Vec::new();
    let mut methods = vec![constructor.into_method(Visibility::Public, Vec::new())];

    methods.extend(extra_methods);

    if let Some((constant, debug_info)) = redacted {
        constants.push(constant);
        methods.push(debug_info);
    }

    class_members(constants, methods)
}
