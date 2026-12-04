//! The descriptors of the links a generated module reads.

use crate::{
    ClientDescriptor, Descriptor, Link, TargetFailure, TypesDescriptor, ValidatorsDescriptor,
};
use seampact_diagnostics::InternalError;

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

/// The client descriptor of a client link.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the link holds another kind of descriptor.
pub fn client_descriptor_of(link: &Link) -> Result<&ClientDescriptor, TargetFailure> {
    match &link.descriptor {
        Descriptor::Client(descriptor) => Ok(descriptor),
        other => Err(wrong_descriptor("client", other)),
    }
}

fn wrong_descriptor(expected: &str, found: &Descriptor) -> TargetFailure {
    InternalError::new(format!(
        "the {expected} link holds a '{}' descriptor",
        found.kind().as_str()
    ))
    .into()
}
