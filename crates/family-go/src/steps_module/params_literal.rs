//! The parameters the contract gives where it asks a right or a rule, as a Go literal of their type.

use seampact_diagnostics::InternalError;
use seampact_ir::{KnownTypeUseRef, ObjectSchema, ScalarType, Schema, SchemaId, TypeUse};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use crate::go_literal::string_literal;
use crate::go_types::{GoTypes, Shape};
use crate::go_value::one_line_value;
use crate::schemas_module::SCHEMAS_PACKAGE;
use crate::steps_module::access_steps::AccessSteps;
use crate::steps_module::nameless;

/// A value the contract gives and this library does not write.
const PARAMS_CODE: &str = "requirement.params";

impl<'run> AccessSteps<'run, '_> {
    /// The literal of `params`, of the schema `schema_id`; none for a form refused by name. Each request gets its own
    /// value, so a hook that changes one changes no other.
    pub(super) fn params_literal(
        &mut self,
        schema_id: &SchemaId,
        params: &JsonValue,
        at: &IrLocation,
    ) -> Result<Option<String>, InternalError> {
        match (self.ir.schemas.get(schema_id.as_str()), params) {
            (Some(Schema::Object(object)), JsonValue::Object(members)) => {
                self.object_literal(schema_id, object, members, at)
            }
            _ => Ok(self.unwritten("A value that is no plain object", at)),
        }
    }

    fn object_literal(
        &mut self,
        schema_id: &SchemaId,
        object: &'run ObjectSchema,
        members: &JsonObject,
        at: &IrLocation,
    ) -> Result<Option<String>, InternalError> {
        let id = schema_id.as_str();
        let names = self.names;
        let type_name = names
            .schema_types
            .get(id)
            .ok_or_else(|| nameless("schema", id))?;
        let fields = names.fields.get(id).ok_or_else(|| nameless("schema", id))?;
        let is_declared = |key: &String| object.properties.iter().any(|each| each.name == *key);

        if !members.keys().all(is_declared) {
            return Ok(self.unwritten("A member its schema does not name", at));
        }

        let mut written = Vec::new();

        for property in &object.properties {
            let name = property.name.as_str();
            let member_at = at.below(&[name]);
            let Some(value) = members.get(name) else {
                if property.optional && property.default.is_none() {
                    continue;
                }

                return Ok(self.unwritten("A member without its value", &member_at));
            };
            let types = GoTypes::beside_schemas(self.ir, names, self.schemas_path);
            let shape = types.member_shape(schema_id, property);
            let Some(literal) = self.value_literal(&property.r#type, value, &member_at)? else {
                return Ok(None);
            };
            let literal = match shape {
                Shape::Value | Shape::NilValue => literal,
                Shape::Pointer => {
                    let type_text =
                        types.plain_type(&property.r#type, &member_at, self.imports, self.refusals);

                    // A number without its type would be an int.
                    format!("new({type_text}({literal}))")
                }
                Shape::Optional | Shape::OptionalPointer => {
                    return Ok(self.unwritten("An optional value that may be null", &member_at));
                }
            };
            let field = fields.get(name).ok_or_else(|| nameless("member", name))?;

            written.push((field.clone(), literal));
        }

        self.imports.module(self.schemas_path);

        Ok(Some(one_line_value(
            &format!("{SCHEMAS_PACKAGE}.{type_name}"),
            &written,
        )))
    }

    fn value_literal(
        &mut self,
        type_use: &'run TypeUse,
        value: &JsonValue,
        at: &IrLocation,
    ) -> Result<Option<String>, InternalError> {
        let known = KnownTypeUseRef::try_from(type_use);

        match (known, value) {
            (Ok(KnownTypeUseRef::Scalar(scalar)), value) if scalar.format.is_none() => {
                let literal = match (&scalar.r#type, value) {
                    (ScalarType::String, JsonValue::String(text)) => Some(string_literal(text)),
                    (ScalarType::Boolean, JsonValue::Bool(flag)) => Some(flag.to_string()),
                    (ScalarType::Number, JsonValue::Number(number)) => Some(number.to_string()),
                    (ScalarType::Integer, JsonValue::Number(number)) if number.is_integer() => {
                        Some(number.to_string())
                    }
                    _ => None,
                };

                Ok(literal.or_else(|| self.unwritten("A value unlike its schema", at)))
            }
            (Ok(KnownTypeUseRef::Enum(enumeration)), JsonValue::String(text)) => {
                let constants = self.names.enum_constants.get(enumeration.r#enum.as_str());
                let Some(constant) = constants.and_then(|constants| constants.get(text)) else {
                    return Ok(self.unwritten("A value its enum does not list", at));
                };

                self.imports.module(self.schemas_path);

                Ok(Some(format!("{SCHEMAS_PACKAGE}.{constant}")))
            }
            (Ok(KnownTypeUseRef::Ref(reference)), JsonValue::Object(_)) => {
                self.params_literal(&reference.schema, value, at)
            }
            (Ok(KnownTypeUseRef::Array(array)), JsonValue::Array(items)) => {
                let types = GoTypes::beside_schemas(self.ir, self.names, self.schemas_path);
                let type_text = types.plain_type(type_use, at, self.imports, self.refusals);

                if types.item_shape(&array.items) != Shape::Value {
                    return Ok(self.unwritten("A list whose items may be null", at));
                }

                let mut written = Vec::new();

                for (index, item) in items.iter().enumerate() {
                    let Some(literal) =
                        self.value_literal(&array.items, item, &at.at_index(index))?
                    else {
                        return Ok(None);
                    };

                    written.push(literal);
                }

                Ok(Some(format!("{type_text}{{{}}}", written.join(", "))))
            }
            _ => Ok(self.unwritten("A value of this form", at)),
        }
    }

    fn unwritten(&mut self, form: &str, at: &IrLocation) -> Option<String> {
        self.refusals.waiting(
            PARAMS_CODE,
            &format!("{form} in the parameters of a right or a rule"),
            at,
            Delivery::Consumer,
        );

        None
    }
}
