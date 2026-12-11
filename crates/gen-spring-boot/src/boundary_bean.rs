//! The bean name of the api's boundary, and the parameter that takes the boundary by that name.

use seampact_code_model::{Expression, JAVA, Parameter, TypeUse, identifier_of, parameter};
use seampact_naming::Role;
use seampact_target::TargetFailure;

use crate::java_declarations::value_annotation;
use crate::java_file_names::JavaFileNames;
use crate::spring_layout::SpringLayout;

const QUALIFIER: &str = "org.springframework.beans.factory.annotation.Qualifier";
const REGISTRATION_SEGMENT: &str = "seampact";
const BOUNDARY_SUFFIX: &str = "Boundary";
const BOUNDARY_PARAMETER: &str = "boundary";

/// The api's name with the registration segment, as a member name: the prefix of every bean the
/// configuration registers.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn registration_prefix(layout: &SpringLayout<'_>) -> Result<String, TargetFailure> {
    let mut segments = layout.ir().api.name.segments.clone();

    segments.push(REGISTRATION_SEGMENT.to_owned());

    identifier_of(&JAVA, &segments, Role::Member, None)
}

/// The name the api's boundary bean is registered by.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn boundary_bean_name(layout: &SpringLayout<'_>) -> Result<String, TargetFailure> {
    Ok(format!("{}{BOUNDARY_SUFFIX}", registration_prefix(layout)?))
}

/// A bean method's parameter that takes the api's boundary bean by its name: every api's boundary
/// is a `SeampactBoundary` of the shared runtime, so a parameter matched by type alone would find
/// two.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn boundary_parameter(
    layout: &SpringLayout<'_>,
    type_use: TypeUse,
    names: &mut JavaFileNames<'_, '_>,
) -> Result<Parameter, TargetFailure> {
    let qualifier = names.name(QUALIFIER);

    Ok(Parameter {
        attributes: vec![value_annotation(
            &qualifier,
            Expression::StringLiteral(boundary_bean_name(layout)?),
        )],
        ..parameter(BOUNDARY_PARAMETER, Some(type_use))
    })
}
