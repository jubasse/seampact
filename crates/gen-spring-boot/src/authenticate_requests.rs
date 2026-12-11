//! The authenticate request of each identity the kept operations read, and its credentials record
//! (`AuthenticateRequests.kt`).

use seampact_code_model::{
    Member, RecordComponent, Statement, TypeUse, Visibility, java_classes, static_call,
};
use seampact_ir::{CredentialSchemes, Identity, IdentityId, SchemeId};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::hook_classes::{
    AUTHENTICATE_REQUEST, OPERATION_REF, REQUEST_VIEW, SIGNED_REQUEST, SIGNED_TEMPLATE_REQUEST,
};
use crate::java_declarations::{java_method, override_annotation, override_text_method};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::member_names::MemberNames;
use crate::schema_types::generated_record;
use crate::spring_layout::SpringLayout;

const MAP: &str = "java.util.Map";
const CREDENTIALS_COMPONENT: &str = "credentials";
const CSRF_TOKEN_COMPONENT: &str = "csrfToken";
const SIGNATURE_COMPONENT: &str = "signature";
const REQUEST_COMPONENT: &str = "request";
const OPERATION_COMPONENT: &str = "operation";
const EXTENSIONS_COMPONENT: &str = "extensions";
const IDENTITY_METHOD: &str = "identity";

/// The credentials record and the authenticate request of one identity: the request narrows
/// `seampact-hooks`'s `AuthenticateRequest`, and its `toString()` never shows the credentials, the
/// CSRF token or the signature, nor the credentials record its members. A signed identity reads no
/// credential: its request carries the signature the boundary parsed from its header. Nothing for
/// an identity the layout names no classes of.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn authenticate_request_types(
    layout: &SpringLayout<'_>,
    identity_id: &IdentityId,
    refusals: &mut Refusals,
) -> Result<Vec<GeneratedType>, TargetFailure> {
    let (Some(identity), Some(classes)) = (
        layout.ir().identities.get(identity_id.as_str()),
        layout.identity(identity_id),
    ) else {
        return Ok(Vec::new());
    };
    let is_signed = matches!(identity, Identity::Signed(_));
    let schemes = match identity {
        Identity::Credential(credential) => credential_schemes(&credential.schemes),
        Identity::Signed(_) => Vec::new(),
        Identity::Unknown(_) => return Ok(Vec::new()),
    };
    let at = IrLocation::root().below(&["identities", identity_id.as_str(), "schemes"]);
    let mut member_names = MemberNames::new(at);
    let mut credentials_names = JavaFileNames::new(layout, &classes.credentials);
    let mut credential_components = Vec::new();

    for scheme in &schemes {
        let scheme_at = IrLocation::root().below(&["schemes", scheme.as_str()]);
        let Some(name) = member_names.claim(scheme.as_str(), None, &scheme_at, refusals)? else {
            continue;
        };

        // The file imports `Optional` only once a component names it.
        let optional = TypeUse::Named {
            name: credentials_names.name(java_classes::OPTIONAL),
            arguments: vec![TypeUse::named(java_classes::STRING)],
        };

        credential_components.push(RecordComponent {
            redacted: true,
            ..RecordComponent::new(&name, optional)
        });
    }

    let credentials = {
        let record = generated_record(
            &classes.credentials,
            &credential_components,
            &mut credentials_names,
        );

        credentials_names.finish(record)
    };

    let request = request_type(layout, identity_id, classes.request.as_str(), is_signed)?;

    Ok(vec![credentials, request])
}

// The schemes whose credentials an identity reads, in declaration order without repeats.
fn credential_schemes(schemes: &CredentialSchemes) -> Vec<SchemeId> {
    let mut distinct: Vec<SchemeId> = Vec::new();

    for scheme in schemes
        .read
        .iter()
        .chain(&schemes.write)
        .chain(&schemes.optional_read)
    {
        if !distinct.contains(scheme) {
            distinct.push(scheme.clone());
        }
    }

    distinct
}

fn request_type(
    layout: &SpringLayout<'_>,
    identity_id: &IdentityId,
    request_class: &str,
    is_signed: bool,
) -> Result<GeneratedType, TargetFailure> {
    let Some(classes) = layout.identity(identity_id) else {
        return Err(seampact_diagnostics::InternalError::new(format!(
            "The identity '{identity_id}' has no request classes."
        ))
        .into());
    };
    let mut names = JavaFileNames::new(layout, request_class);
    let optional = names.name(java_classes::OPTIONAL);
    let map = names.name(MAP);
    let credentials = names.name(&classes.credentials);
    let request_view = names.name(REQUEST_VIEW);
    let operation_ref = names.name(OPERATION_REF);
    let authenticate_request = names.name(AUTHENTICATE_REQUEST);
    let optional_of = |argument: TypeUse| TypeUse::Named {
        name: optional.clone(),
        arguments: vec![argument],
    };
    let extensions = TypeUse::Named {
        name: map,
        arguments: vec![
            TypeUse::named(java_classes::STRING),
            TypeUse::named(java_classes::OBJECT),
        ],
    };
    let redacted = |name: &str, type_use: TypeUse| RecordComponent {
        redacted: true,
        ..RecordComponent::new(name, type_use)
    };
    let mut components = vec![
        redacted(CREDENTIALS_COMPONENT, TypeUse::named(&credentials)),
        redacted(
            CSRF_TOKEN_COMPONENT,
            optional_of(TypeUse::named(java_classes::STRING)),
        ),
    ];

    if is_signed {
        let signed_template = names.name(SIGNED_TEMPLATE_REQUEST);

        components.push(redacted(
            SIGNATURE_COMPONENT,
            optional_of(TypeUse::named(&signed_template)),
        ));
    }

    components.push(RecordComponent::new(
        REQUEST_COMPONENT,
        TypeUse::named(&request_view),
    ));
    components.push(RecordComponent::new(
        OPERATION_COMPONENT,
        TypeUse::named(&operation_ref),
    ));
    components.push(RecordComponent::new(
        EXTENSIONS_COMPONENT,
        extensions.clone(),
    ));

    let mut record = generated_record(request_class, &components, &mut names);

    record.implements = vec![TypeUse::Named {
        name: authenticate_request,
        arguments: vec![TypeUse::named(&credentials), extensions],
    }];
    record.members.push(Member::Method(override_text_method(
        IDENTITY_METHOD,
        identity_id.as_str(),
    )));

    // A credential identity is never signed.
    if !is_signed {
        let signed_request = names.name(SIGNED_REQUEST);
        let mut signature = java_method(
            SIGNATURE_COMPONENT,
            Visibility::Public,
            Vec::new(),
            Some(optional_of(TypeUse::named(&signed_request))),
            Some(vec![Statement::Return(Some(static_call(
                &optional,
                "empty",
                Vec::new(),
            )))]),
        );

        signature.attributes = vec![override_annotation()];
        record.members.push(Member::Method(signature));
    }

    Ok(names.finish(record))
}
