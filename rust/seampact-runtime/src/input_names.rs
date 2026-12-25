//! Where the fields of a generated input are on the wire.

use crate::issue::RequestPart;

/// The parts of an operation's input, each with the names its fields have on the wire.
///
/// The generated `rules.rs` holds one per operation. The `validator` feature reads it to turn the
/// field names of that crate's errors into pointers.
#[derive(Clone, Copy, Debug)]
pub struct InputNames {
    #[cfg_attr(
        not(feature = "validator"),
        expect(dead_code, reason = "only the `validator` feature reads the names")
    )]
    pub(crate) parts: &'static [(RequestPart, WireShape)],
}

impl InputNames {
    /// The parts the operation takes.
    #[must_use]
    pub const fn new(parts: &'static [(RequestPart, WireShape)]) -> Self {
        Self { parts }
    }
}

/// What a value holds that a pointer can enter.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum WireShape {
    /// Nothing: a scalar, or a value of any type.
    Value,
    /// Fields.
    Object(&'static WireFields),
    /// Items of one shape.
    List(&'static WireShape),
    /// Entries under keys the client chooses.
    Map,
}

/// The fields of a generated type.
///
/// A type that contains itself refers to its own `static`, which a plain slice could not.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    not(feature = "validator"),
    expect(dead_code, reason = "only the `validator` feature reads the names")
)]
pub struct WireFields {
    pub(crate) members: &'static [WireMember],
}

impl WireFields {
    /// The fields, in the order of the contract.
    #[must_use]
    pub const fn new(members: &'static [WireMember]) -> Self {
        Self { members }
    }
}

/// A field of a generated type, and its name on the wire.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    not(feature = "validator"),
    expect(dead_code, reason = "only the `validator` feature reads the names")
)]
pub struct WireMember {
    pub(crate) field: &'static str,
    pub(crate) name: &'static str,
    pub(crate) shape: WireShape,
}

impl WireMember {
    /// A field by its Rust name, then its name on the wire and what it holds.
    #[must_use]
    pub const fn new(field: &'static str, name: &'static str, shape: WireShape) -> Self {
        Self { field, name, shape }
    }
}
