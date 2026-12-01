//! The success bodies a server writes around a handler's payload: the IR templates as the
//! boundary runtime renders them, and the format envelope of an item, list or table response
//! (ADR 0002 section 13).

mod runtime_template;
mod success_envelope;

pub use runtime_template::{
    AbsentRendering, NamedRuntimeTemplate, RuntimeTemplate, absent_rendering, runtime_template_of,
};
pub use success_envelope::{EnvelopeTemplate, SuccessEnvelope, success_envelope};
