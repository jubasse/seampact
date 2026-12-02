//! The descriptors of the links a server module reads.

use seampact_diagnostics::InternalError;
use seampact_target::{Descriptor, Link, TargetFailure, TypesDescriptor, ValidatorsDescriptor};

/// The validators descriptor of a validators link.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the link holds another kind of descriptor.
pub fn validators_descriptor_of(link: &Link) -> Result<&ValidatorsDescriptor, TargetFailure> {
    match &link.descriptor {
        Descriptor::Validators(descriptor) => Ok(descriptor),
        other => Err(wrong_descriptor("validators", other)),
    }
}

/// The types descriptor of a types link.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the link holds another kind of descriptor.
pub fn types_descriptor_of(link: &Link) -> Result<&TypesDescriptor, TargetFailure> {
    match &link.descriptor {
        Descriptor::Types(descriptor) => Ok(descriptor),
        other => Err(wrong_descriptor("types", other)),
    }
}

fn wrong_descriptor(expected: &str, found: &Descriptor) -> TargetFailure {
    InternalError::new(format!(
        "the {expected} link holds a '{}' descriptor",
        found.kind().as_str()
    ))
    .into()
}
