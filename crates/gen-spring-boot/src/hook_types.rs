//! The hook interfaces of one api: the authenticate hook of each identity and the api's own
//! interfaces of the runtime's hook types (`SpringRegistration.kt`).

use seampact_code_model::{DeclarationKind, JAVA, TypeUse, doc_lines, short_name_of};
use seampact_ir::IdentityId;

use crate::hook_classes::AUTHENTICATE_HOOK;
use crate::java_declarations::public_declaration;
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::spring_layout::{SpringLayout, runtime_class};

/// The authenticate hook interface of each identity the kept operations read: the app's hook bean
/// implements it, narrowed by the identity's request record and principal.
#[must_use]
pub fn authenticate_hook_types(layout: &SpringLayout<'_>) -> Vec<GeneratedType> {
    layout
        .identities()
        .filter_map(|(identity_id, classes)| {
            let principal = layout.principal_class(identity_id)?;

            Some(authenticate_hook_type(
                layout,
                identity_id,
                &classes.hook,
                &classes.request,
                principal,
            ))
        })
        .collect()
}

fn authenticate_hook_type(
    layout: &SpringLayout<'_>,
    identity_id: &IdentityId,
    hook_class: &str,
    request_class: &str,
    principal_class: &str,
) -> GeneratedType {
    let mut names = JavaFileNames::new(layout, hook_class);
    let hook = names.name(AUTHENTICATE_HOOK);
    let request = names.name(request_class);
    let principal = names.name(principal_class);
    let denial = names.name(&runtime_class("Denial"));
    let mut declaration =
        public_declaration(DeclarationKind::Interface, short_name_of(&JAVA, hook_class));

    declaration.doc = doc_lines(&format!(
        "The authenticate hook of the identity '{identity_id}': register one bean implementing it."
    ));
    declaration.extends = vec![TypeUse::Named {
        name: hook,
        arguments: vec![
            TypeUse::named(&request),
            TypeUse::named(&principal),
            TypeUse::named(&denial),
        ],
    }];

    names.finish(declaration)
}

/// The api's own interfaces of the runtime's hook types: two apis share the runtime, so each
/// boundary calls only the deciders, scope resolvers and unexpected-error listeners implementing
/// its own.
#[must_use]
pub fn api_hook_types(layout: &SpringLayout<'_>) -> Vec<GeneratedType> {
    let classes = layout.api_classes();

    vec![
        api_hook_type(layout, &classes.decider, "Decider", "decide hook"),
        api_hook_type(
            layout,
            &classes.scope_resolver,
            "ScopeResolver",
            "scope resolver",
        ),
        api_hook_type(
            layout,
            &classes.unexpected_error_listener,
            "UnexpectedErrorListener",
            "unexpected-error listener",
        ),
    ]
}

fn api_hook_type(
    layout: &SpringLayout<'_>,
    api_class: &str,
    runtime_name: &str,
    hook: &str,
) -> GeneratedType {
    let mut names = JavaFileNames::new(layout, api_class);
    let runtime = names.name(&runtime_class(runtime_name));
    let mut declaration =
        public_declaration(DeclarationKind::Interface, short_name_of(&JAVA, api_class));

    declaration.doc = doc_lines(&format!(
        "The {hook} of the api '{}': its boundary calls the beans implementing this interface, never another api's.",
        layout.ir().api.id
    ));
    declaration.extends = vec![TypeUse::named(&runtime)];

    names.finish(declaration)
}
