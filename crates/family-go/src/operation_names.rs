//! The Go names of the types of an api's operations and errors, in the package its server is written to.

use std::collections::HashSet;

use indexmap::IndexMap;
use seampact_code_model::{endpoints_owner, split_wire_name};
use seampact_ir::{ContractIr, Operation, Param, Response, ResponseShape};
use seampact_naming::{IdentifierOptions, Name, Role};
use seampact_plan::is_answered_by_boundary;
use seampact_plan::server_forms::{Refusals, handler_headers, param_location};
use seampact_target::{IrLocation, TargetFailure};

use crate::name_scope::{NameScope, status_identifier, wire_identifier};
use crate::refusal_code::ENDPOINTS_OWNER_NO_SEGMENT;

const PARAMETER_KIND: &str = "parameter";
pub(crate) const SCOPE_KIND: &str = "scope";
const HEADER_KIND: &str = "response header";
const ERROR_KIND: &str = "error type";
const HANDLER_KIND: &str = "handler";
const ENDPOINTS_KIND: &str = "endpoints interface";
const OPERATION_ID_KIND: &str = "operation id constant";
const INPUT_RULES_KIND: &str = "input rules type";
/// The type of an operation id, which starts the name of each of its constants.
pub(crate) const OPERATION_ID_TYPE: &str = "OperationID";
/// The type of the app's rules, which ends the name of the struct of each operation.
pub(crate) const INPUT_RULES_TYPE: &str = "InputRules";
/// The field of a response that holds its body.
pub(crate) const BODY_FIELD: &str = "Body";

/// The types of one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationNames {
    /// The method of its handler.
    pub method: String,
    /// The constant of its id.
    pub id_constant: String,
    /// The struct of the app's rules of its input; none for a relay and without an input.
    pub input_rules: Option<String>,
    /// The whole input of its handler.
    pub input: String,
    /// The path parameters; none without any.
    pub path: Option<MemberNames>,
    /// The query parameters; none without any.
    pub query: Option<MemberNames>,
    /// The headers its handler reads, those the boundary consumes left out; none without any.
    pub headers: Option<MemberNames>,
    /// The resolved scopes; none without any.
    pub scopes: Option<MemberNames>,
    /// The sealed interface of its successes.
    pub result: String,
    /// The successes its handler answers, by status.
    pub responses: IndexMap<i64, ResponseNames>,
    /// The struct of its page; none without a page.
    pub page: Option<String>,
}

impl OperationNames {
    /// The words of the operation, as its types and its contract variables hold them.
    pub(crate) fn stem(&self) -> &str {
        self.input.strip_suffix("Input").unwrap_or(&self.input)
    }

    /// The variable of `contracts.go` that holds what the runtime reads of the operation.
    #[must_use]
    pub fn operation_value(&self) -> String {
        format!("operation{}", self.stem())
    }
}

/// A struct and its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberNames {
    /// The type.
    pub type_name: String,
    /// The field of each member, by wire name or by scope id.
    pub fields: IndexMap<String, String>,
}

/// The struct of one success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseNames {
    /// The type.
    pub type_name: String,
    /// The field of each header the handler answers, by wire name.
    pub headers: IndexMap<String, String>,
}

/// The types of the operations of `ir`, taken from `server`, the scope of their package. An operation with a refused
/// name is left out.
pub(crate) fn operation_names(
    ir: &ContractIr,
    options: &IdentifierOptions,
    server: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, OperationNames>, TargetFailure> {
    let mut names = IndexMap::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let mut types = OperationTypes {
            operation,
            at: IrLocation::operation_location(index, operation.id.clone()),
            server,
            refusals,
            options,
        };

        if let Some(operation_names) = types.names()? {
            names.insert(operation.id.to_string(), operation_names);
        }
    }

    take_method_names(ir, &names, server, refusals);

    Ok(names)
}

/// Takes the names built on a method. Two operations of one method are refused with their input types already.
fn take_method_names(
    ir: &ContractIr,
    names: &IndexMap<String, OperationNames>,
    server: &mut NameScope,
    refusals: &mut Refusals,
) {
    let mut methods = HashSet::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let Some(operation_names) = names.get(operation.id.as_str()) else {
            continue;
        };

        if !methods.insert(operation_names.method.as_str()) {
            continue;
        }

        let at = IrLocation::operation_location(index, operation.id.clone()).below(&["name"]);

        if let Some(rules) = &operation_names.input_rules {
            server.take(INPUT_RULES_KIND, rules, at.clone(), refusals);
        }

        server.take(
            OPERATION_ID_KIND,
            &operation_names.id_constant,
            at,
            refusals,
        );
    }
}

/// The operations of each interface of handlers, by the name of the interface: one per resource, and one per surface for
/// the operations without a resource. The names are taken from `server`.
pub(crate) fn endpoints_interfaces(
    ir: &ContractIr,
    options: &IdentifierOptions,
    server: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, Vec<String>>, TargetFailure> {
    let mut interfaces: IndexMap<String, Vec<String>> = IndexMap::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());
        let at = match &operation.resource {
            Some(_) => at.below(&["resource", "type"]),
            None => at.below(&["surface"]),
        };
        let id = operation.id.to_string();
        let Some(segments) = endpoints_owner(ir, operation)? else {
            refusals.inconsistent(
                ENDPOINTS_OWNER_NO_SEGMENT,
                &format!(
                    "The operation '{id}' has no resource or surface that yields a name segment for its endpoints \
                     interface"
                ),
                &at,
            );

            continue;
        };
        let role = Role::Endpoints;
        let written = wire_identifier(options, ENDPOINTS_KIND, &id, segments, role, &at, refusals)?;
        let Some(interface) = written else {
            continue;
        };

        if !interfaces.contains_key(&interface) {
            server.take(ENDPOINTS_KIND, &interface, at, refusals);
        }

        interfaces.entry(interface).or_default().push(id);
    }

    Ok(interfaces)
}

/// The type of each error code of `ir`, taken from `server`.
pub(crate) fn error_types(
    ir: &ContractIr,
    options: &IdentifierOptions,
    server: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut types = IndexMap::new();

    for code in ir.errors.keys() {
        let code = code.as_str();
        let at = IrLocation::error_location(code);
        let segments = split_wire_name(code)?;
        let written = wire_identifier(
            options,
            ERROR_KIND,
            code,
            segments,
            Role::Error,
            &at,
            refusals,
        )?;

        if let Some(type_name) = written {
            server.take(ERROR_KIND, &type_name, at, refusals);
            types.insert(code.to_owned(), type_name);
        }
    }

    Ok(types)
}

/// The page response the handler of `operation` answers, and its place among the responses. One alone is written; the
/// others are refused where the successes are written.
pub(crate) fn page_response(operation: &Operation) -> Option<(usize, &Response)> {
    operation
        .responses
        .iter()
        .enumerate()
        .find(|(_, response)| {
            response.shape == ResponseShape::Page && !is_answered_by_boundary(response)
        })
}

struct OperationTypes<'run> {
    options: &'run IdentifierOptions,
    operation: &'run Operation,
    at: IrLocation,
    server: &'run mut NameScope,
    refusals: &'run mut Refusals,
}

impl OperationTypes<'_> {
    fn names(&mut self) -> Result<Option<OperationNames>, TargetFailure> {
        let operation = self.operation;
        let params = &operation.params;
        let input = self.operation_type("input type", &[], Role::Input)?;
        let path = params.path.iter().collect();
        let path = self.params_type("path type", Role::Path, "path", &params.path, path)?;
        let query = params.query.iter().collect();
        let query = self.params_type("query type", Role::Query, "query", &params.query, query)?;
        let headers = self.params_type(
            "headers type",
            Role::Headers,
            "header",
            &params.header,
            handler_headers(operation),
        )?;
        let scopes = self.scopes_type()?;
        let result = self.operation_type("result type", &["result"], Role::Schema)?;
        let responses = self.responses()?;
        let page = self.page_type()?;

        let (Some(input), Some(result)) = (input, result) else {
            return Ok(None);
        };
        // The input type, refused above when the operation has no word, is this name and a suffix: two methods that are
        // equal are refused with their input types.
        let segments = operation.name.segments.clone();
        let id = operation.id.as_str();
        let role = Role::Operation;
        let method = wire_identifier(
            self.options,
            HANDLER_KIND,
            id,
            segments,
            role,
            &self.at,
            self.refusals,
        )?;
        let Some(method) = method else {
            return Ok(None);
        };

        let has_input =
            path.is_some() || query.is_some() || headers.is_some() || operation.input.is_some();
        let input_rules = (has_input && operation.relays.is_none())
            .then(|| format!("{method}{INPUT_RULES_TYPE}"));

        Ok(Some(OperationNames {
            id_constant: format!("{OPERATION_ID_TYPE}{method}"),
            input_rules,
            method,
            input,
            path,
            query,
            headers,
            scopes,
            result,
            responses,
            page,
        }))
    }

    /// The type named after the operation, then `words`, then the suffix of `role`.
    fn operation_type(
        &mut self,
        kind: &'static str,
        words: &[&str],
        role: Role,
    ) -> Result<Option<String>, TargetFailure> {
        let at = self.at.below(&["name"]);

        self.type_at(kind, words, role, None, at)
    }

    fn type_at(
        &mut self,
        kind: &'static str,
        words: &[&str],
        role: Role,
        status: Option<i64>,
        at: IrLocation,
    ) -> Result<Option<String>, TargetFailure> {
        let mut segments = self.operation.name.segments.clone();

        // Without a word of its own, the operation is refused rather than named after `words`.
        if !segments.is_empty() {
            segments.extend(words.iter().map(|word| (*word).to_owned()));
        }

        let id = self.operation.id.as_str();
        let name = Name {
            segments,
            role,
            status,
        };
        let written = status_identifier(self.options, kind, id, &name, &at, self.refusals)?;

        if let Some(type_name) = &written {
            self.server.take(kind, type_name, at, self.refusals);
        }

        Ok(written)
    }

    fn params_type(
        &mut self,
        kind: &'static str,
        role: Role,
        list: &str,
        declared: &[Param],
        read: Vec<&Param>,
    ) -> Result<Option<MemberNames>, TargetFailure> {
        let at = self.at.below(&["params", list]);
        let members = read
            .into_iter()
            .map(|param| (param.name.as_str(), param_location(declared, param, &at)))
            .collect();

        self.member_type(kind, &[], role, PARAMETER_KIND, members)
    }

    fn scopes_type(&mut self) -> Result<Option<MemberNames>, TargetFailure> {
        let at = self.at.below(&["scopes"]);
        let scopes = &self.operation.scopes;
        let members = scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| (scope.scope.as_str(), at.at_index(index)))
            .collect();

        self.member_type(
            "scopes type",
            &["scopes"],
            Role::Schema,
            SCOPE_KIND,
            members,
        )
    }

    /// A struct with a field per name of `members`, each of `member_kind`; none without a member.
    fn member_type(
        &mut self,
        kind: &'static str,
        words: &[&str],
        role: Role,
        member_kind: &'static str,
        members: Vec<(&str, IrLocation)>,
    ) -> Result<Option<MemberNames>, TargetFailure> {
        if members.is_empty() {
            return Ok(None);
        }

        let mut fields = FieldNames::default();

        for (member, at) in members {
            fields.add(self.options, member_kind, member, at, self.refusals)?;
        }

        let type_name = self.operation_type(kind, words, role)?;

        Ok(type_name.map(|type_name| MemberNames {
            type_name,
            fields: fields.written,
        }))
    }

    fn responses(&mut self) -> Result<IndexMap<i64, ResponseNames>, TargetFailure> {
        let mut responses = IndexMap::new();

        for (index, response) in self.operation.responses.iter().enumerate() {
            if is_answered_by_boundary(response) {
                continue;
            }

            let at = self.at.below_index("responses", index);
            let headers = self.header_fields(response, &at)?;
            let status = response.status;
            let type_name = self.type_at("response type", &[], Role::Response, Some(status), at)?;

            if let Some(type_name) = type_name {
                responses.insert(status, ResponseNames { type_name, headers });
            }
        }

        Ok(responses)
    }

    /// The struct of a page its handler returns. Several pages of one operation are refused where they are written.
    fn page_type(&mut self) -> Result<Option<String>, TargetFailure> {
        if page_response(self.operation).is_none() {
            return Ok(None);
        }

        self.operation_type("page type", &["page"], Role::Schema)
    }

    /// The headers the handler answers, those the boundary writes itself left out.
    fn header_fields(
        &mut self,
        response: &Response,
        at: &IrLocation,
    ) -> Result<IndexMap<String, String>, TargetFailure> {
        let mut fields = FieldNames::default();

        if response.body.is_some() {
            let body_at = at.below(&["body"]);

            fields
                .scope
                .take("response body", BODY_FIELD, body_at, self.refusals);
        }

        for (index, header) in response.headers.iter().enumerate() {
            if header.derived_from.is_none() {
                let place = at.below_index("headers", index);

                fields.add(
                    self.options,
                    HEADER_KIND,
                    &header.name,
                    place,
                    self.refusals,
                )?;
            }
        }

        Ok(fields.written)
    }
}

/// The fields of one struct, by wire name.
#[derive(Default)]
struct FieldNames {
    scope: NameScope,
    written: IndexMap<String, String>,
}

impl FieldNames {
    fn add(
        &mut self,
        options: &IdentifierOptions,
        kind: &'static str,
        wire_name: &str,
        at: IrLocation,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        let segments = split_wire_name(wire_name)?;
        let written = wire_identifier(
            options,
            kind,
            wire_name,
            segments,
            Role::Member,
            &at,
            refusals,
        )?;

        if let Some(field) = written {
            self.scope.take(kind, &field, at, refusals);
            self.written.insert(wire_name.to_owned(), field);
        }

        Ok(())
    }
}
