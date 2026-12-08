//! The routes: their order, and the path segments a router cannot read as the contract writes
//! them.
//!
//! Each framework row writes its router's syntax as a `static` [`RouterSyntax`]; the plan reads
//! the segments it refuses from there, in the row's order.

/// What a framework's router cannot read in a contract path, as its framework row writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouterSyntax {
    /// The segments the router reads as syntax, refused by name in this order: one refusal per
    /// operation and kind, all operations of a kind before the next kind.
    pub refused_segments: &'static [RefusedSegment],
}

/// A kind of path segment a router reads as syntax, refused by name until a form is proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusedSegment {
    /// A static segment that starts with `:` or holds `*`, such as `:batch`: a router without
    /// escapes (Hono, Next.js) reads it as a param or a wildcard (`path.segment.literal`).
    Literal,
    /// A segment that mixes a placeholder with literal text, such as `{id}:archive`: a router that
    /// reads a param up to the next `/` (find-my-way, Hono) reads it as one param
    /// (`path.segment.mixed`).
    Mixed,
}

mod path_placeholder;
mod path_segment_refusals;
mod route_order;

pub use path_placeholder::{contains_placeholder, is_whole_placeholder};
pub use path_segment_refusals::{encoded_segment_refusals, refuse_router_segments};
pub use route_order::compare_route_specificity;
