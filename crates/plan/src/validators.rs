//! The validation rules: what every validator library checks, whatever its syntax.
//!
//! A validators family names every export in its [`ValidatorsLayout`], then plans the schema
//! and operation input validators through [`plan_validators`], or one of its three variants, and
//! renders the plan in its own library.

mod bound_literal;
pub(crate) mod integer_step;
mod layout;
mod operation_input_plan;
mod prototype_wire_name;
mod scalar_plan;
mod schema_plan;
mod type_plan;
mod union_plan;
mod validators_plan;
mod wire_name_check;

pub use bound_literal::bound_literal;
pub use layout::ValidatorsLayout;
pub use operation_input_plan::{BodyPlan, OperationInputPlan};
pub use prototype_wire_name::refuse_prototype_wire_name;
pub use schema_plan::{SchemaPlan, SchemasById};
pub use type_plan::{
    FieldPlan, ObjectPlan, ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan, UnknownKeys,
};
pub use union_plan::{UnionPlan, UnionVariantPlan};
pub use validators_plan::{
    SchemaModules, ValidatorsPlan, plan_validators, plan_validators_collecting_refusals,
    plan_validators_with_written_forms,
};
pub use wire_name_check::{WireNameLimit, plan_validators_within_wire_names};
