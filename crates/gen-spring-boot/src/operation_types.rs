//! The Java types of one operation: its input records, its sealed result and its typed error
//! result.

use seampact_code_model::{
    DeclarationKind, JAVA_TYPES, JavaTypeMapper, Member, Modifier, Presence, RecordComponent,
    TypeUse, boxed, is_decimal, is_nullable, java_classes, short_name_of,
};
use seampact_ir::{Operation, Param, Response, ResponseShape};
use seampact_plan::server_forms::{Refusals, is_sensitive};
use seampact_target::{IrLocation, TargetFailure};

use seampact_code_model::{JAVA, identity_of, is_signed};

use crate::java_declarations::public_declaration;
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::member_names::MemberNames;
use crate::page_forms::{PAGEABLE_COMPONENT, PageForms};
use crate::schema_types::generated_record;
use crate::spring_layout::{OperationClasses, SpringLayout};

/// The derivation of the responses an `ETag` adds: no result arm of their own.
pub const ETAG_DERIVATION: &str = "cache.etag";

const STATUS_ARM_PREFIX: &str = "Status";
const BODY_COMPONENT: &str = "body";
const PARAMS_COMPONENT: &str = "params";
const PRINCIPAL_COMPONENT: &str = "principal";
const SCOPES_COMPONENT: &str = "scopes";
const SCOPE_INJECTION_PREFIX: &str = "scope.";
const WILDCARD: &str = "?";
// Header parameters that carry a credential or its CSRF companion: printed redacted, like the
// credentials record, as is a parameter of a sensitive scalar.
const CREDENTIAL_DERIVATION_PREFIXES: [&str; 2] = ["identity.", "csrf."];

/// The Java types of the operations of one api.
pub struct OperationTypes<'layout, 'run> {
    layout: &'layout SpringLayout<'run>,
    paging: &'layout dyn PageForms,
}

impl<'layout, 'run> OperationTypes<'layout, 'run> {
    /// The builder of the types of `layout`'s operations, asking `paging` for the paged ones.
    #[must_use]
    pub fn new(layout: &'layout SpringLayout<'run>, paging: &'layout dyn PageForms) -> Self {
        Self { layout, paging }
    }

    /// The input record of `operation` found at `at`, and the path, query, headers and scopes
    /// records it holds when the operation declares them, the input record last. An operation
    /// whose names the layout refused builds nothing.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn input_types(
        &self,
        operation: &Operation,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<Vec<GeneratedType>, TargetFailure> {
        let Some(classes) = self.layout.operation(operation.id.as_str()) else {
            return Ok(Vec::new());
        };
        let mut names = JavaFileNames::new(self.layout, &classes.input);
        let mut parts = Vec::new();
        let mut components = Vec::new();
        let param_groups = [
            (&classes.path, "path", "path", &operation.params.path),
            (&classes.query, "query", "query", &operation.params.query),
            (
                &classes.headers,
                "headers",
                "header",
                &operation.params.header,
            ),
        ];

        for (class, member, location, params) in param_groups {
            if params.is_empty() {
                continue;
            }

            let params_at = at.below(&["params", location]);

            parts.push(self.params_record(class, params, &params_at, refusals)?);
            components.push(RecordComponent::new(
                member,
                validated_reference(&mut names, class),
            ));
        }

        if let Some(input) = &operation.input {
            // A signed route's body is the signed request's content: printed redacted, like its
            // raw bytes.
            let signed = identity_of(operation)
                .is_some_and(|identity| is_signed(self.layout.ir(), identity));
            let body =
                JavaTypeMapper::new(&mut names).member_type(&input.schema, Presence::Required)?;

            components.push(RecordComponent {
                redacted: signed || is_sensitive(&input.schema),
                ..RecordComponent::new(BODY_COMPONENT, body)
            });
        }

        if self.paging.is_spring_page_list(operation) {
            let pageable = names.name(java_classes::PAGEABLE);

            components.push(RecordComponent {
                injected_as: Some(PAGEABLE_COMPONENT.to_owned()),
                ..RecordComponent::new(PAGEABLE_COMPONENT, TypeUse::named(&pageable))
            });
        }

        // Null for an anonymous caller on an optional-auth route; a public route has no principal
        // component.
        let principal =
            identity_of(operation).and_then(|identity| self.layout.principal_class(identity));

        if let Some(principal) = principal {
            let principal = names.name(principal);

            components.push(RecordComponent {
                injected_as: Some(PRINCIPAL_COMPONENT.to_owned()),
                withheld: true,
                ..RecordComponent::new(PRINCIPAL_COMPONENT, TypeUse::named(&principal))
            });
        }

        if let Some(scopes) = self.scopes_record(operation, classes, at, refusals)? {
            let scopes_class = names.name(&classes.scopes);

            parts.push(scopes);
            components.push(RecordComponent {
                injected_as: Some(SCOPES_COMPONENT.to_owned()),
                withheld: true,
                ..RecordComponent::new(SCOPES_COMPONENT, TypeUse::named(&scopes_class))
            });
        }

        let input = generated_record(&classes.input, &components, &mut names);

        parts.push(names.finish(input));

        Ok(parts)
    }

    /// The sealed result of `operation`: an arm per declared success status, then the typed error
    /// result, and the page record of a paged list, each type of its own file, the result and
    /// the errors last.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn result_types(&self, operation: &Operation) -> Result<Vec<GeneratedType>, TargetFailure> {
        let Some(classes) = self.layout.operation(operation.id.as_str()) else {
            return Ok(Vec::new());
        };
        let mut names = JavaFileNames::new(self.layout, &classes.result);
        let mut result = public_declaration(
            DeclarationKind::Interface,
            short_name_of(&JAVA, &classes.result),
        );
        let mut types = Vec::new();

        result.modifiers = vec![Modifier::Sealed];

        for response in &operation.responses {
            if is_etag_response(response) {
                continue;
            }

            if response.shape == ResponseShape::Page && response.body.is_some() {
                types.extend(self.paging.page_record(operation, response, self.layout)?);
            }

            let arm_class = format!("{}.{STATUS_ARM_PREFIX}{}", classes.result, response.status);
            let body = self.response_body(operation, response, &mut names)?;
            let components: Vec<RecordComponent> = body
                .into_iter()
                .map(|body| RecordComponent {
                    redacted: response.body.as_ref().is_some_and(is_sensitive),
                    ..RecordComponent::new(BODY_COMPONENT, body)
                })
                .collect();
            let arm = nested_record(&arm_class, &components, &classes.result, &mut names);

            result.permits.push(TypeUse::named(&names.name(&arm_class)));
            result.members.push(Member::Declaration(arm));
        }

        let errors = self.errors_type(operation, classes);

        if errors.is_some() {
            result
                .permits
                .push(TypeUse::named(&names.name(&classes.errors)));
        }

        types.push(names.finish(result));
        types.extend(errors);

        Ok(types)
    }

    /// The Java type of the body of `response`, the `body` of its result arm; `None` without a
    /// body or for a shape that has none. Its classes are written through `names`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn response_body(
        &self,
        operation: &Operation,
        response: &Response,
        names: &mut JavaFileNames<'_, '_>,
    ) -> Result<Option<TypeUse>, TargetFailure> {
        let Some(body) = &response.body else {
            return Ok(None);
        };
        let presence = nullability_presence(body);

        match &response.shape {
            ResponseShape::Item => {
                let item = JavaTypeMapper::new(names).member_type(body, presence)?;

                Ok(Some(item))
            }
            ResponseShape::List => {
                let item = page_item_type(body, names)?;

                Ok(Some(generic(names.name(JAVA_TYPES.list), vec![item])))
            }
            ResponseShape::Table => {
                let item = page_item_type(body, names)?;
                let key = TypeUse::named(java_classes::STRING);

                Ok(Some(generic(names.name(JAVA_TYPES.map), vec![key, item])))
            }
            ResponseShape::Page => {
                if self.paging.is_spring_page_list(operation) {
                    let item = page_item_type(body, names)?;

                    return Ok(Some(generic(names.name(java_classes::PAGE), vec![item])));
                }

                let Some(classes) = self.layout.operation(operation.id.as_str()) else {
                    return Ok(None);
                };

                Ok(Some(TypeUse::named(&names.name(&classes.page))))
            }
            ResponseShape::Empty
            | ResponseShape::Binary
            | ResponseShape::Redirect
            | ResponseShape::Unknown(_) => Ok(None),
        }
    }

    fn params_record(
        &self,
        class: &str,
        params: &[Param],
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<GeneratedType, TargetFailure> {
        let mut names = JavaFileNames::new(self.layout, class);
        let components = param_components(params, at, &mut names, refusals)?;
        let record = generated_record(class, &components, &mut names);

        Ok(names.finish(record))
    }

    /// One component per scope the operation runs in, outermost first, each the scope its
    /// resolver answered.
    fn scopes_record(
        &self,
        operation: &Operation,
        classes: &OperationClasses,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<Option<GeneratedType>, TargetFailure> {
        if operation.scopes.is_empty() {
            return Ok(None);
        }

        let record_at = at.below(&["scopes"]);
        let mut names = JavaFileNames::new(self.layout, &classes.scopes);
        let mut member_names = MemberNames::new(record_at.clone());
        let mut components = Vec::new();

        for (index, scope) in operation.scopes.iter().enumerate() {
            let name_at = record_at.at_index(index).below(&["scope"]);
            let Some(name) = member_names.claim(scope.scope.as_str(), None, &name_at, refusals)?
            else {
                continue;
            };
            let resolved = generic(
                names.name(java_classes::RESOLVED_SCOPE),
                vec![TypeUse::named(WILDCARD), TypeUse::named(WILDCARD)],
            );

            components.push(RecordComponent {
                injected_as: Some(format!("{SCOPE_INJECTION_PREFIX}{}", scope.scope)),
                ..RecordComponent::new(&name, resolved)
            });
        }

        let record = generated_record(&classes.scopes, &components, &mut names);

        Ok(Some(names.finish(record)))
    }

    fn errors_type(
        &self,
        operation: &Operation,
        classes: &OperationClasses,
    ) -> Option<GeneratedType> {
        if operation.errors.is_empty() {
            return None;
        }

        let mut names = JavaFileNames::new(self.layout, &classes.errors);
        let result = names.name(&classes.result);
        let mut errors = public_declaration(
            DeclarationKind::Interface,
            short_name_of(&JAVA, &classes.errors),
        );
        let mut arm_names: Vec<&str> = Vec::new();

        errors.modifiers = vec![Modifier::Sealed];
        errors.extends = vec![TypeUse::named(&result)];

        for error in &operation.errors {
            let Some(arm_name) = self.layout.error_arm(&error.code) else {
                continue;
            };

            if arm_names.contains(&arm_name) {
                continue;
            }

            arm_names.push(arm_name);

            let params_class = self
                .layout
                .ir()
                .errors
                .get(error.code.as_str())
                .and_then(|declaration| declaration.params.as_ref())
                .and_then(|schema| self.layout.schema_class(schema));
            let components: Vec<RecordComponent> = params_class
                .into_iter()
                .map(|class| {
                    let written = names.name(class);

                    RecordComponent::new(
                        PARAMS_COMPONENT,
                        JavaTypeMapper::new(&mut names).schema_reference(&written),
                    )
                })
                .collect();
            let arm_class = format!("{}.{arm_name}", classes.errors);
            let arm = nested_record(&arm_class, &components, &classes.errors, &mut names);

            errors.permits.push(TypeUse::named(&names.name(&arm_class)));
            errors.members.push(Member::Declaration(arm));
        }

        Some(names.finish(errors))
    }
}

/// The type of an item of a list, a table or a page: its member type, a primitive boxed.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the item type cannot be mapped.
pub fn page_item_type(
    body: &seampact_ir::TypeUse,
    names: &mut JavaFileNames<'_, '_>,
) -> Result<TypeUse, TargetFailure> {
    let item = JavaTypeMapper::new(names).member_type(body, nullability_presence(body))?;

    Ok(boxed(item))
}

fn nullability_presence(body: &seampact_ir::TypeUse) -> Presence {
    if is_nullable(body) {
        Presence::Nullable
    } else {
        Presence::Required
    }
}

fn is_etag_response(response: &Response) -> bool {
    response
        .derived_from
        .as_ref()
        .is_some_and(|derived| derived.derivation.as_str() == ETAG_DERIVATION)
}

fn generic(name: String, arguments: Vec<TypeUse>) -> TypeUse {
    TypeUse::Named { name, arguments }
}

// A required, validated reference to the record `class`, written through `names`.
fn validated_reference(names: &mut JavaFileNames<'_, '_>, class: &str) -> TypeUse {
    let written = names.name(class);

    JavaTypeMapper::new(names).schema_reference(&written)
}

// A record nested in the sealed interface `outer`, implementing it.
fn nested_record(
    class: &str,
    components: &[RecordComponent],
    outer: &str,
    names: &mut JavaFileNames<'_, '_>,
) -> seampact_code_model::Declaration {
    let outer = names.name(outer);
    let mut record = generated_record(class, components, names);

    record.modifiers = vec![Modifier::Static];
    record.implements = vec![TypeUse::named(&outer)];

    record
}

fn param_components(
    params: &[Param],
    at: &IrLocation,
    names: &mut JavaFileNames<'_, '_>,
    refusals: &mut Refusals,
) -> Result<Vec<RecordComponent>, TargetFailure> {
    let mut member_names = MemberNames::new(at.clone());
    let mut components = Vec::new();

    for (index, param) in params.iter().enumerate() {
        let name_at = at.at_index(index).below(&["name"]);
        let Some(name) = member_names.claim(&param.name, None, &name_at, refusals)? else {
            continue;
        };
        let derivation = param
            .derived_from
            .as_ref()
            .map_or("", |derived| derived.derivation.as_str());
        let presence = Presence::of(!param.required, is_nullable(&param.r#type));
        let type_use = JavaTypeMapper::new(names).member_type(&param.r#type, presence)?;
        let carries_credential = CREDENTIAL_DERIVATION_PREFIXES
            .iter()
            .any(|prefix| derivation.starts_with(prefix));

        components.push(RecordComponent {
            wire_name: Some(param.name.clone()),
            redacted: carries_credential || is_sensitive(&param.r#type),
            written_as_string: is_decimal(&param.r#type),
            ..RecordComponent::new(&name, type_use)
        });
    }

    Ok(components)
}
