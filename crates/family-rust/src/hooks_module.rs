//! The `hooks` module: the trait of the app's access hooks, with what each hook is asked and what it denies with.

mod denials;
mod requests;

use indexmap::IndexMap;
use seampact_code_model::{
    RequirementMember, RequirementName, identity_of, requirement_declarations,
};
use seampact_ir::{ContractIr, Docs, Identity, Operation};
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use crate::access_types::AccessTypes;
use crate::doc_comment::doc_comment;
use crate::rust_names::{HookMethodNames, RustNames};
use crate::rust_types::RustTypes;
use crate::rust_writer::RustWriter;
pub use requests::{HookRequest, HookRequestField, HookValue};

/// `Future` is imported for an app whose edition has it in no prelude.
const IMPORTS: &str = "\
use ::seampact_runtime::{
    Authentication, Credentials, Decision, DelayHeader, DelayUnit, ErrorContract, Failure, Purpose,
    ScopeResolution, ThrottleBucket, UnexpectedError, log_unexpected_error,
};
use ::std::future::Future;

use super::operations;
use super::schemas;";
const UNEXPECTED_ERROR_HOOK: [&str; 2] = [
    "/// Hears a failure the contract does not declare, once its request answers the api's 500.",
    "fn on_unexpected_error(&self, error: UnexpectedError<'_>)",
];

/// The text of the `hooks` module of `ir`: a method per identity, scope, right and rule its operations use.
///
/// `request_view` is the path of the framework's view of a request, a type with one lifetime.
/// A form this library does not write is refused through `refusals`.
pub fn hooks_module(
    ir: &ContractIr,
    names: &RustNames,
    request_view: &str,
    refusals: &mut Refusals,
) -> String {
    let mut module = HooksModule::new(ir, names, request_view, refusals);
    let hooks = module.hooks();
    let mut writer = RustWriter::new();

    writer.line(IMPORTS);

    // A name `RustNames` lacks was refused there.
    if let Some(trait_name) = &names.hooks.hooks_trait {
        hooks_trait(&mut writer, trait_name, names, &hooks);
    }

    for hook in &hooks {
        hook.request.write(&mut writer, hook.names);
        module.denial(&mut writer, hook);
    }

    writer.finish()
}

/// What each hook of `ir` is asked with, by the name of its struct. The arguments are those of [`hooks_module`].
pub fn hook_requests(
    ir: &ContractIr,
    names: &RustNames,
    request_view: &str,
    refusals: &mut Refusals,
) -> IndexMap<String, HookRequest> {
    HooksModule::new(ir, names, request_view, refusals)
        .hooks()
        .into_iter()
        .map(|hook| (hook.names.request.clone(), hook.request))
        .collect()
}

/// One hook of the api.
struct Hook<'run> {
    names: &'run HookMethodNames,
    /// What the hook does, for its method.
    summary: String,
    /// What it speaks of, such as "the right `roles`".
    subject: String,
    docs: &'run Docs,
    request: HookRequest,
    /// The type of its answer, whose arguments are `answer_arguments`.
    answer: &'static str,
    answer_arguments: Vec<String>,
    /// The operations that call it.
    operations: Vec<&'run Operation>,
    at: IrLocation,
}

struct HooksModule<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    access: AccessTypes<'run>,
    types: RustTypes<'run>,
    request_view: &'run str,
    refusals: &'run mut Refusals,
}

impl<'run> HooksModule<'run> {
    const fn new(
        ir: &'run ContractIr,
        names: &'run RustNames,
        request_view: &'run str,
        refusals: &'run mut Refusals,
    ) -> Self {
        Self {
            ir,
            names,
            access: AccessTypes::new(ir, names),
            types: RustTypes::beside_schemas(ir, names),
            request_view,
            refusals,
        }
    }

    fn hooks(&mut self) -> Vec<Hook<'run>> {
        let mut hooks = self.identity_hooks();

        hooks.extend(self.scope_hooks());

        for asked in requirement_declarations(self.ir) {
            hooks.extend(self.requirement_hook(asked));
        }

        hooks
    }

    fn identity_hooks(&mut self) -> Vec<Hook<'run>> {
        let mut hooks = Vec::new();

        for (id, names) in &self.names.hooks.identities {
            let Some(identity) = self.ir.identities.get(id.as_str()) else {
                continue;
            };
            let at = IrLocation::root().below(&["identities", id]);
            let docs = match identity {
                Identity::Credential(credential) => &credential.docs,
                Identity::Signed(signed) => &signed.docs,
                Identity::Unknown(unknown) => {
                    self.refusals
                        .unknown_value(&at.below(&["kind"]), unknown.tag());

                    continue;
                }
            };
            let operations: Vec<&Operation> = self
                .ir
                .operations
                .iter()
                .filter(|operation| identity_of(operation).is_some_and(|read| read.as_str() == id))
                .collect();
            let principal = self.access.principal(&operations, self.refusals);
            let subject = format!("the identity `{id}`");

            hooks.push(Hook {
                names,
                summary: format!("Tells who calls under {subject}."),
                request: self.authenticate_request(id, identity),
                answer: "Authentication",
                answer_arguments: principal
                    .map(|principal| principal.type_text)
                    .into_iter()
                    .chain([names.denial.clone()])
                    .collect(),
                subject,
                docs,
                operations,
                at,
            });
        }

        hooks
    }

    fn scope_hooks(&mut self) -> Vec<Hook<'run>> {
        let mut hooks = Vec::new();

        for (id, names) in &self.names.hooks.scopes {
            let (Some(scope), Some(value)) = (
                self.ir.scopes.get(id.as_str()),
                self.names.hooks.scope_values.get(id),
            ) else {
                continue;
            };
            let operations: Vec<&Operation> = self
                .ir
                .operations
                .iter()
                .filter(|operation| {
                    operation
                        .scopes
                        .iter()
                        .any(|each| each.scope.as_str() == id)
                })
                .collect();
            let subject = format!("the scope `{id}`");

            hooks.push(Hook {
                names,
                summary: format!("Finds the app's value of {subject}."),
                request: self.resolve_request(id, scope, &operations),
                answer: "ScopeResolution",
                answer_arguments: vec![format!("Self::{}", value.type_name), names.denial.clone()],
                subject,
                docs: &scope.docs,
                operations,
                at: IrLocation::root().below(&["scopes", id]),
            });
        }

        hooks
    }

    fn requirement_hook(&mut self, asked: RequirementName<'run>) -> Option<Hook<'run>> {
        let id = asked.name.as_str();
        let hooks = &self.names.hooks;
        let (names, docs, request, kind) = match asked.member {
            RequirementMember::Rights => {
                let right = self.ir.rights.get(id)?;
                let request = self.right_request(&asked, right);

                (hooks.rights.get(id)?, &right.docs, request, "right")
            }
            RequirementMember::Rules => {
                let rule = self.ir.rules.get(id)?;
                let request = self.rule_request(&asked, rule);

                (hooks.rules.get(id)?, &rule.docs, request, "rule")
            }
        };
        let subject = format!("the {kind} `{id}`");

        Some(Hook {
            names,
            summary: format!("Decides {subject}."),
            subject,
            docs,
            request,
            answer: "Decision",
            answer_arguments: vec![names.denial.clone()],
            at: IrLocation::root().below(&[asked.member.as_str(), id]),
            operations: asked.operations,
        })
    }
}

fn hooks_trait(writer: &mut RustWriter, trait_name: &str, names: &RustNames, hooks: &[Hook<'_>]) {
    writer.blank_line();
    writer.line(
        "/// The app's access hooks, which the boundary calls before the handler of an operation.",
    );
    writer.block(
        &format!("pub trait {trait_name}: Send + Sync + 'static"),
        |body| {
            for (id, value) in &names.hooks.scope_values {
                let type_name = &value.type_name;

                body.line(&format!("/// The app's value of the scope `{id}`."));
                body.line(&format!("type {type_name}: Send + Sync + 'static;"));
                body.line("");
            }

            for hook in hooks {
                hook_method(body, hook);
                body.line("");
            }

            let [comment, signature] = UNEXPECTED_ERROR_HOOK;

            body.line(comment);
            body.block(signature, |statements| {
                statements.line("log_unexpected_error(error);");
            });
        },
    );
}

fn hook_method(body: &mut RustWriter, hook: &Hook<'_>) {
    let docs = doc_comment(hook.docs);

    body.line(&format!("/// {}", hook.summary));

    if !docs.is_empty() {
        body.line("///");
        body.lines(&docs);
    }

    body.line(&format!("fn {}(", hook.names.method));
    body.indented(|parameters| {
        parameters.line("&self,");
        parameters.type_arguments(
            &format!("request: {}<", hook.names.request),
            &hook.request.arguments_in_trait(),
            ">,",
        );
    });

    body.future_answer(hook.answer, &hook.answer_arguments);
}
