//! What Symfony decides, as plain data: the input shape of each operation, the constraints of a
//! schema member and the number bounds. Nothing here imports the code-model tree or printer.

mod class_roles;
mod constraint_plan;
mod input_plan;
mod number_bounds;
mod route_loader_plan;

pub use class_roles::ClassRole;
pub(crate) use class_roles::PLACEMENT_NAMESPACE_SEGMENT;
pub(crate) use constraint_plan::{
    ConstraintArgument, ConstraintPlan, MemberConstraints, member_constraints,
};
pub(crate) use input_plan::{
    Check, ConstraintValue, InputPlan, InputPlanner, MemberPlan, NativeConstraint, Nullability,
    Presence, UnknownKeys,
};
pub use route_loader_plan::LoaderRoute;
pub(crate) use route_loader_plan::plan_loader_routes;
