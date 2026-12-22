//! What `seampact test server` runs: the server conformance cases, sent to a running server.
//!
//! A [`ServerCase`] is one case file: its shared header and either the [`HttpCase`] steps sent to
//! the server or the [`BootExpectation`] a boot run checks.

mod boot_expectation;
mod capture;
mod case_step;
mod header_expectation;
mod member_checks;
mod recorded_hook_call;
mod request_signature;
mod sample_app_script;
mod server_case;
mod step_expectation;
mod step_request;

pub use boot_expectation::{BootExpectation, BootVariant};
pub use capture::{CREDENTIAL_VARIABLES, Capture, CaptureSource};
pub use case_step::{CaseStep, RequestStep, ScriptStep, StepTiming};
pub use header_expectation::HeaderExpectation;
pub use recorded_hook_call::{RecordedBucket, RecordedHookCall};
pub use request_signature::{RequestSignature, STRIPE_V1_SCHEME};
pub use sample_app_script::SampleAppScript;
pub use server_case::{CaseBody, HttpCase, ServerCase};
pub use step_expectation::{BodyExpectation, LogLinesExpectation, StepExpectation};
pub use step_request::{BodyCoding, BodyCompression, BodyContent, RequestBody, StepRequest};
