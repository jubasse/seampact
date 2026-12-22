//! The client conformance suite of `seampact test client`: its cases, step by step.
//!
//! A case file has the header `seampact test server` cases also have, read by
//! [`CaseHeader`](seampact_test_harness::CaseHeader), then `steps` and `needs`. A step is one
//! call of the generated client, the request it must send, the response it gets and the outcome
//! it must report. [`ClientCase::read`] refuses anything else by its JSON pointer;
//! [`embedded_cases`] reads the cases the binary holds.

mod client_call;
mod client_case;
mod client_step;
mod embedded_cases;
mod expected_outcome;
mod expected_request;
mod header_check;
mod header_map;
mod member_fault;
mod need;
mod scripted_response;

pub use client_call::ClientCall;
pub use client_case::{ClientCase, DEFAULT_APIS};
pub use client_step::{ClientStep, Exchange};
pub use embedded_cases::embedded_cases;
pub use expected_outcome::{ExpectedOutcome, OutcomeKind};
pub use expected_request::ExpectedRequest;
pub use header_check::{HeaderCheck, HeaderPattern};
pub use need::Need;
pub use scripted_response::{ResponseContent, ScriptedResponse};
