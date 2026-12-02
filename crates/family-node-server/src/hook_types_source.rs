//! The hook types module: every hook the api's boundary calls, as the app registers them.

use indexmap::IndexSet;
use seampact_family_typescript::string_literal;
use seampact_ir::{ContractIr, Idempotency, Identity, Operation, SchemeId};
use seampact_js::js_key_order;
use seampact_target::{
    ImportSpecifierStyle, Link, Refusal, TargetFailure, TypesDescriptor, refuse_inconsistent_ir,
};

use crate::link_descriptors::types_descriptor_of;
use crate::refusal_code;
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;
use crate::server_types::{
    HOOKS_PACKAGE, RequirementParams, access_identity, denial_type, import_line, principal_type,
    requirement_names, unauthenticated_codes,
};
use crate::type_imports::TypeImports;

const UNKNOWN_TYPE: &str = "unknown";
const NO_PRINCIPAL_TYPE: &str = "null";
const NO_PARAMS_TYPE: &str = "never";
const HOOKS_IMPORTS: [&str; 8] = [
    "AuthenticateHook",
    "AuthenticateRequest",
    "DecideHook",
    "IdempotencyStore",
    "RequirementRequest",
    "ResolvedScope",
    "ResolveScopeHook",
    "ResolveScopeRequest",
];
const RUNTIME_IMPORTS: [&str; 2] = ["DeciderRegistration", "UnexpectedErrorHook"];

// The types of a hook module being written: the types link's descriptor, the module's imports of
// it and the refusals the types push.
struct HookTypes<'run, 'link> {
    ir: &'run ContractIr,
    descriptor: &'run TypesDescriptor,
    imports: TypeImports<'link>,
    refusals: &'run mut Vec<Refusal>,
}

impl HookTypes<'_, '_> {
    fn denial_of(&mut self, codes: &[String]) -> String {
        denial_type(self.ir, self.descriptor, &mut self.imports, codes)
    }

    fn principal_of(&mut self, identity_id: &str) -> String {
        principal_type(
            self.ir,
            identity_id,
            self.descriptor,
            &mut self.imports,
            self.refusals,
        )
    }

    // The distinct principals of the operations, `null` for a public one, in the order met.
    fn identities_of(&mut self, operations: &[&Operation]) -> String {
        let principals: IndexSet<String> = operations
            .iter()
            .map(|operation| match access_identity(&operation.access) {
                Some(identity_id) => self.principal_of(identity_id),
                None => NO_PRINCIPAL_TYPE.to_owned(),
            })
            .collect();

        principals.into_iter().collect::<Vec<String>>().join(" | ")
    }

    fn authenticate_member(&mut self, identity_id: &str) -> String {
        let identity = self.ir.identities.get(identity_id);
        let schemes: IndexSet<&str> = match identity {
            Some(Identity::Credential(credential)) => credential
                .schemes
                .read
                .iter()
                .chain(&credential.schemes.write)
                .chain(&credential.schemes.optional_read)
                .map(SchemeId::as_str)
                .collect(),
            _ => IndexSet::new(),
        };
        let credentials: Vec<String> = schemes
            .iter()
            .map(|scheme| format!("readonly {}?: string", string_literal(scheme)))
            .collect();
        let declared: Vec<String> = match identity {
            Some(Identity::Credential(credential)) => error_codes(&credential.errors),
            Some(Identity::Signed(signed)) => error_codes(&signed.errors),
            Some(Identity::Unknown(_)) | None => Vec::new(),
        };
        let codes = if declared.is_empty() {
            self.denial_of(&unauthenticated_codes(self.ir, identity_id))
        } else {
            self.denial_of(&declared)
        };

        format!(
            "  readonly {}: AuthenticateHook<AuthenticateRequest<{{ {} }}>, {}, {codes}>;",
            string_literal(identity_id),
            credentials.join("; "),
            self.principal_of(identity_id)
        )
    }

    fn decider_member(
        &mut self,
        name: &str,
        codes: &[String],
        operations: &[&Operation],
        params: Option<&RequirementParams>,
    ) -> String {
        let params_type = params.map_or_else(
            || NO_PARAMS_TYPE.to_owned(),
            |params| self.requirement_params_type(params),
        );
        let denial = self.denial_of(codes);

        format!(
            "  readonly {}: RequirementRequest<{denial}, {params_type}, {}>;",
            string_literal(name),
            self.identities_of(operations)
        )
    }

    fn requirement_params_type(&mut self, params: &RequirementParams) -> String {
        let input = self
            .descriptor
            .schemas
            .get(params.schema.as_str())
            .and_then(|exports| exports.input.as_ref());

        let Some(input) = input else {
            self.refusals.push(refuse_inconsistent_ir(
                refusal_code::LINK_TYPES_SCHEMA_MISSING,
                &format!(
                    "The types link has no input type for the params '{}'",
                    params.schema
                ),
                &params.location,
            ));

            return UNKNOWN_TYPE.to_owned();
        };

        self.imports.reference(input)
    }

    fn scope_member(&mut self, scope_id: &str, scope_errors: &[String]) -> String {
        let operations: Vec<&Operation> = self
            .ir
            .operations
            .iter()
            .filter(|operation| {
                operation
                    .scopes
                    .iter()
                    .any(|used| used.scope.as_str() == scope_id)
            })
            .collect();
        let identities = self.identities_of(&operations);

        format!(
            "  readonly {}: ResolveScopeHook<ResolveScopeRequest<unknown, {identities}>, ResolvedScope, {}>;",
            string_literal(scope_id),
            self.denial_of(scope_errors)
        )
    }
}

fn error_codes(codes: &[seampact_ir::ErrorCode]) -> Vec<String> {
    codes.iter().map(|code| code.as_str().to_owned()).collect()
}

// A member no operation needs is optional, so an api with none asks the app for no hooks at all.
fn optional_when_empty<Member>(members: &[Member]) -> &'static str {
    if members.is_empty() { "?" } else { "" }
}

/// The hook types module of the api at `from_file`, typed from the types link `types`.
///
/// A principal or params schema the types link has no type for is pushed on `refusals`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the `types` link holds another kind of descriptor.
pub fn hook_types_source(
    ir: &ContractIr,
    types: &Link,
    from_file: &str,
    refusals: &mut Vec<Refusal>,
    style: ImportSpecifierStyle,
) -> Result<String, TargetFailure> {
    let mut hooks = HookTypes {
        ir,
        descriptor: types_descriptor_of(types)?,
        imports: TypeImports::new(types, from_file, style),
        refusals,
    };

    let identity_ids: Vec<&str> = js_key_order(
        ir.identities
            .iter()
            .map(|(identity_id, _)| (identity_id.as_str(), ())),
    )
    .map(|(identity_id, ())| identity_id)
    .filter(|identity_id| {
        ir.operations
            .iter()
            .any(|operation| access_identity(&operation.access) == Some(identity_id))
    })
    .collect();
    let authenticate: Vec<String> = identity_ids
        .iter()
        .map(|identity_id| hooks.authenticate_member(identity_id))
        .collect();

    let deciders: Vec<String> = requirement_names(ir)
        .iter()
        .map(|requirement| {
            hooks.decider_member(
                &requirement.name,
                &requirement.codes,
                &requirement.operations,
                requirement.params.as_ref(),
            )
        })
        .collect();

    let scope_ids: Vec<(&str, Vec<String>)> = js_key_order(
        ir.scopes
            .iter()
            .map(|(scope_id, scope)| (scope_id.as_str(), error_codes(&scope.errors))),
    )
    .filter(|(scope_id, _)| {
        ir.operations.iter().any(|operation| {
            operation
                .scopes
                .iter()
                .any(|scope| scope.scope.as_str() == *scope_id)
        })
    })
    .collect();
    let scopes: Vec<String> = scope_ids
        .iter()
        .map(|(scope_id, errors)| hooks.scope_member(scope_id, errors))
        .collect();

    let idempotent = ir.operations.iter().any(|operation| {
        operation
            .idempotency
            .as_ref()
            .is_some_and(|idempotency| !matches!(idempotency, Idempotency::Exempt(_)))
    });
    let body = hook_types_body(&authenticate, &deciders, &scopes, idempotent);
    let mut lines = vec![
        import_line(&HOOKS_IMPORTS, HOOKS_PACKAGE, &body),
        import_line(&RUNTIME_IMPORTS, SERVER_RUNTIME_PACKAGE, &body),
    ];

    lines.extend(hooks.imports.lines());
    lines.push(String::new());
    lines.push(body);

    Ok(lines.join("\n"))
}

fn hook_types_body(
    authenticate: &[String],
    deciders: &[String],
    scopes: &[String],
    idempotent: bool,
) -> String {
    let idempotency_store_mark = if idempotent { "" } else { "?" };

    [
        "/** The authenticate hook of each identity an operation uses. */".to_owned(),
        format!("export type AuthenticateHooks = {{\n{}\n}};", authenticate.join("\n")),
        String::new(),
        "/** What the decider of each right and rule receives. */".to_owned(),
        format!("export type DeciderRequests = {{\n{}\n}};", deciders.join("\n")),
        String::new(),
        "/** A decider of some rights and rules, by name, or of all of them. */".to_owned(),
        "export type DeciderEntry = DeciderRegistration<keyof DeciderRequests, DecideHook<DeciderRequests[keyof DeciderRequests]>>;".to_owned(),
        String::new(),
        "/** The resolver of each scope kind an operation uses. */".to_owned(),
        format!("export type ScopeResolvers = {{\n{}\n}};", scopes.join("\n")),
        String::new(),
        "/** Every hook the api's boundary calls, as the app registers them; none when every operation is public. */".to_owned(),
        "export type SeampactHooks = {".to_owned(),
        format!("  readonly authenticate{}: AuthenticateHooks;", optional_when_empty(authenticate)),
        format!("  readonly deciders{}: readonly DeciderEntry[];", optional_when_empty(deciders)),
        format!("  readonly scopeResolvers{}: ScopeResolvers;", optional_when_empty(scopes)),
        format!("  readonly idempotencyStore{idempotency_store_mark}: IdempotencyStore;"),
        "  readonly onUnexpectedError?: UnexpectedErrorHook;".to_owned(),
        "};".to_owned(),
        String::new(),
    ]
    .join("\n")
}
