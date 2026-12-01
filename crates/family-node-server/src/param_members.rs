//! The members of an object params schema, which tell whether a params argument is required.

use seampact_ir::{ContractIr, Schema};

/// A member of a params object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamMember {
    /// The member's name.
    pub name: String,
    /// Whether a value must be given: not optional and without a default.
    pub required: bool,
}

/// The members of the params schema `params_schema` when it is a declared object schema.
#[must_use]
pub fn object_param_members(
    ir: &ContractIr,
    params_schema: Option<&str>,
) -> Option<Vec<ParamMember>> {
    let Some(Schema::Object(schema)) = params_schema.and_then(|id| ir.schemas.get(id)) else {
        return None;
    };

    Some(
        schema
            .properties
            .iter()
            .map(|property| ParamMember {
                name: property.name.clone(),
                required: !property.optional && property.default.is_none(),
            })
            .collect(),
    )
}

/// The names of `members`; `None` when there is none to name.
#[must_use]
pub fn names_of(members: Option<&[ParamMember]>) -> Option<Vec<String>> {
    let members = members.filter(|members| !members.is_empty())?;

    Some(members.iter().map(|member| member.name.clone()).collect())
}

/// Whether the params schema `params_schema` needs a value for the call: it has a required
/// member, or its members are not known.
#[must_use]
pub fn params_require_a_member(
    params_schema: Option<&str>,
    members: Option<&[ParamMember]>,
) -> bool {
    if params_schema.is_none() {
        return false;
    }

    members.is_none_or(|members| members.iter().any(|member| member.required))
}
