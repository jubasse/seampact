//! The values of the request that must be the caller's own, compared once the whole request is checked.

use seampact_code_model::principal_schema;
use seampact_diagnostics::InternalError;
use seampact_ir::{
    Access, Binding, ErrorRole, MemberName, OperationError, Param, Schema, SchemaId, Template,
    TypeUse, ValueSource, ValueSourceIn,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use crate::go_file::GoImports;
use crate::go_types::{GoTypes, Shape};
use crate::operation_names::{BODY_FIELD, MemberNames};
use crate::steps_module::access_steps::AccessSteps;
use crate::steps_module::nameless;
use crate::value_walk::VALUE;

/// The datum of a refusal that names a restricted member. A binding has none.
const RESTRICTED_MEMBER_SLOT: &str = "pointer";
/// The variable of a value taken from a `seampact.Optional`.
const SENT: &str = "sent";

/// One side of a binding, as the condition of its mismatch reads it.
struct BoundSide {
    /// The `seampact.Optional` it is taken from, once at most.
    optional: Option<String>,
    /// The conditions under which it has no value, `null` included.
    absences: Vec<String>,
    /// Its value, once none of them holds.
    text: String,
    type_text: String,
}

impl<'run> AccessSteps<'run, '_> {
    /// Writes the refusal of each value of the request that is not the one of the caller, in the order of the contract.
    ///
    /// A side without a value never matches, not even the other side without one.
    pub(in crate::steps_module) fn bindings(&mut self) -> Result<(), InternalError> {
        let operation = self.operation;

        if operation.bindings.is_empty() {
            return Ok(());
        }

        let Some(refusal) = self.binding_refusal()? else {
            return Ok(());
        };

        for (index, binding) in operation.bindings.iter().enumerate() {
            let at = self.at.below_index("bindings", index);

            self.binding(binding, &refusal, &at)?;
        }

        Ok(())
    }

    fn binding(
        &mut self,
        binding: &Binding,
        refusal: &str,
        at: &IrLocation,
    ) -> Result<(), InternalError> {
        let from = self.sent_side(&binding.from, &at.below(&["from", "in"]))?;
        let to = self.principal_side(&binding.to, &at.below(&["to", "in"]))?;
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(());
        };

        if from.type_text != to.type_text {
            self.refusals.waiting(
                "binding.type",
                "A principal binding between two values of different types",
                at,
                Delivery::Consumer,
            );

            return Ok(());
        }

        let mut conditions = from.absences;

        conditions.extend(to.absences);
        conditions.push(format!("{} != {}", from.text, to.text));

        let taken = from.optional.map_or_else(String::new, |optional| {
            format!("{SENT}, isSent := {optional}.Get(); ")
        });

        self.body
            .block(&format!("if {taken}{}", conditions.join(" || ")), |other| {
                other.line(&format!("return {refusal}"));
            });
        self.body.blank_line();

        Ok(())
    }

    /// The value of the request `source` names; none when it is refused.
    fn sent_side(
        &mut self,
        source: &ValueSource,
        at: &IrLocation,
    ) -> Result<Option<BoundSide>, InternalError> {
        let name = source.name.as_deref().unwrap_or_default();
        let names = self.operation_names;
        let params = &self.operation.params;
        let side = match &source.r#in {
            ValueSourceIn::Path => {
                self.param_side(("Path", names.path.as_ref()), &params.path, name)?
            }
            ValueSourceIn::Query => {
                self.param_side(("Query", names.query.as_ref()), &params.query, name)?
            }
            ValueSourceIn::Body => match self.operation.input.as_ref().map(|input| &input.schema) {
                Some(TypeUse::Ref(body)) => {
                    let place = format!("{VALUE}.{BODY_FIELD}");

                    self.member_side(&place, &body.schema, name)?
                }
                _ => None,
            },
            ValueSourceIn::Principal
            | ValueSourceIn::Scope
            | ValueSourceIn::Header
            | ValueSourceIn::HolderField
            | ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver => None,
            ValueSourceIn::Unknown(unknown) => {
                self.refusals.unknown_value(at, unknown.as_str());

                return Ok(None);
            }
        };

        if side.is_none() {
            self.refuse_side("binding.from", source, at);
        }

        Ok(side)
    }

    /// The value of the caller `source` names; none when it is refused.
    fn principal_side(
        &mut self,
        source: &ValueSource,
        at: &IrLocation,
    ) -> Result<Option<BoundSide>, InternalError> {
        let name = source.name.as_deref().unwrap_or_default();
        let (identity, is_guest_let_in) = match &self.operation.access {
            Access::Identity(access) => (Some(&access.identity), false),
            Access::Optional(access) => (Some(&access.identity), true),
            Access::Public(_) | Access::Unknown(_) => (None, false),
        };
        let schema = identity
            .filter(|_| source.r#in == ValueSourceIn::Principal)
            .and_then(|identity| principal_schema(self.ir, identity));
        let place = format!("{VALUE}.Principal");
        let side = match schema {
            Some(schema) => self.member_side(&place, schema, name)?,
            None => None,
        };
        // An `if` takes one Optional, that of the request.
        let Some(mut side) = side.filter(|side| side.optional.is_none()) else {
            self.refuse_side("binding.to", source, at);

            return Ok(None);
        };

        if is_guest_let_in {
            side.absences.insert(0, format!("{place} == nil"));
        }

        Ok(Some(side))
    }

    fn refuse_side(&mut self, form: &str, source: &ValueSource, at: &IrLocation) {
        let name = source.name.as_deref().unwrap_or_default();

        self.refusals.waiting(
            form,
            &format!(
                "A principal binding that compares '{name}' of '{}'",
                source.r#in
            ),
            at,
            Delivery::Consumer,
        );
    }

    /// The parameter `name` among `params`, a field of the part of the input given with its names.
    fn param_side(
        &mut self,
        part: (&str, Option<&MemberNames>),
        params: &[Param],
        name: &str,
    ) -> Result<Option<BoundSide>, InternalError> {
        let (part, names) = part;
        let field = names.and_then(|names| names.fields.get(name));
        let param = params.iter().find(|param| param.name == name);
        let (Some(field), Some(param)) = (field, param) else {
            return Err(nameless("parameter", name));
        };
        let shape = self.types().param_shape(param);

        Ok(self.side(&format!("{VALUE}.{part}.{field}"), shape, &param.r#type))
    }

    /// The member `name` of the object `schema` at `place`; none when it is no object or has no such member.
    fn member_side(
        &mut self,
        place: &str,
        schema: &SchemaId,
        name: &str,
    ) -> Result<Option<BoundSide>, InternalError> {
        let Some(Schema::Object(object)) = self.ir.schemas.get(schema.as_str()) else {
            return Ok(None);
        };
        let Some(property) = object.properties.iter().find(|each| each.name == name) else {
            return Ok(None);
        };
        let field = self
            .names
            .fields
            .get(schema.as_str())
            .and_then(|fields| fields.get(name))
            .ok_or_else(|| nameless("member", name))?;
        let shape = self.types().member_shape(schema, property);

        Ok(self.side(&format!("{place}.{field}"), shape, &property.r#type))
    }

    /// The value at `place`; none for a type whose values Go cannot compare, or not as the JSON does.
    fn side(&mut self, place: &str, shape: Shape, type_use: &TypeUse) -> Option<BoundSide> {
        // The type is only compared: the file does not name it.
        let type_text =
            self.types()
                .plain_type(type_use, &self.at, &mut GoImports::default(), self.refusals);
        let is_comparable = matches!(type_use, TypeUse::Enum(_))
            || matches!(type_text.as_str(), "string" | "int64" | "float64" | "bool");

        if !is_comparable {
            return None;
        }

        let (optional, absences, text) = match shape {
            Shape::Value => (None, Vec::new(), place.to_owned()),
            Shape::Pointer => (None, vec![format!("{place} == nil")], format!("*{place}")),
            Shape::Optional => (
                Some(place.to_owned()),
                vec!["!isSent".to_owned()],
                SENT.to_owned(),
            ),
            Shape::NilValue | Shape::OptionalPointer => return None,
        };

        Some(BoundSide {
            optional,
            absences,
            text,
            type_text,
        })
    }

    fn types(&self) -> GoTypes<'run> {
        GoTypes::beside_schemas(self.ir, self.names, self.schemas_path)
    }

    /// The error a mismatch answers, the operation's code of a caller who may not; none when it is refused.
    fn binding_refusal(&mut self) -> Result<Option<String>, InternalError> {
        let error = self
            .operation
            .errors
            .iter()
            .find(|error| self.is_forbidden(error))
            .ok_or_else(|| {
                InternalError::new(format!(
                    "the operation '{}' has bindings and no code of the role 'forbidden'",
                    self.operation.id
                ))
            })?;
        let code = error.code.as_str();

        if self.needs_params(error) {
            self.refusals.waiting(
                "binding.params",
                &format!("A principal binding whose refusal '{code}' has parameters"),
                &self.at.below(&["bindings"]),
                Delivery::Consumer,
            );

            return Ok(None);
        }

        let type_name = self
            .names
            .error_types
            .get(code)
            .ok_or_else(|| nameless("error", code))?;

        Ok(Some(format!("{type_name}{{}}")))
    }

    fn is_forbidden(&self, error: &OperationError) -> bool {
        let Some(roles) = &error.roles else {
            let declaration = self.ir.errors.get(error.code.as_str());

            return declaration.is_some_and(|code| code.default == Some(ErrorRole::Forbidden));
        };

        roles
            .iter()
            .any(|binding| binding.role == ErrorRole::Forbidden)
    }

    /// Whether the code cannot be answered bare: one of its parameters is always there, or the contract writes one from
    /// anything else than the restricted member a binding does not have.
    fn needs_params(&self, error: &OperationError) -> bool {
        let schema = self
            .ir
            .errors
            .get(error.code.as_str())
            .and_then(|declaration| declaration.params.as_ref())
            .and_then(|params| self.ir.schemas.get(params.as_str()));
        let is_bare = match schema {
            None => true,
            Some(Schema::Object(object)) => object
                .properties
                .iter()
                .all(|property| property.optional && property.default.is_none()),
            Some(Schema::Union(_) | Schema::Map(_) | Schema::Unknown(_)) => false,
        };
        let template = error
            .roles
            .iter()
            .flatten()
            .find(|binding| binding.role == ErrorRole::Forbidden)
            .and_then(|binding| binding.params.as_ref());

        !is_bare || template.is_some_and(|template| !writes_the_restricted_member_alone(template))
    }
}

fn writes_the_restricted_member_alone(template: &Template) -> bool {
    let Template::Object(object) = template else {
        return false;
    };

    object.merge.is_none()
        && object.members.iter().all(|member| {
            matches!(member.name, MemberName::Text(_))
                && matches!(
                    &member.value,
                    Template::Slot(slot) if slot.slot.as_str() == RESTRICTED_MEMBER_SLOT
                )
        })
}
