//! The client conformance suite of `seampact test client`: its cases, step by step.
//!
//! A case file has the header `seampact test server` cases also have, read by
//! [`CaseHeader`](seampact_test_harness::CaseHeader), then `steps` and `needs`. A step is one
//! call of the generated client, the request it must send, the response it gets and the outcome
//! it must report. [`ClientCase::read`] refuses anything else by its JSON pointer;
//! [`embedded_cases`] reads the cases the binary holds. A [`ReferenceContract`] is the contract
//! they call, compiled in memory, and a [`WireResponse`] is a step's response written in it.
//! A [`ClientSession`] plans a run and judges what a driver sends and posts; a [`FakeServer`]
//! serves it on a local port.

mod client_call;
mod client_case;
mod client_session;
mod client_step;
mod client_suite_error;
mod embedded_cases;
mod expected_outcome;
mod expected_request;
mod fake_server;
mod http_message;
mod member_fault;
mod need;
mod outcome_check;
mod reference_contract;
mod request_check;
mod scripted_response;
mod wire_response;

pub use client_call::ClientCall;
pub use client_case::{ClientCase, DEFAULT_APIS};
pub use client_session::{ClientSession, RunOptions};
pub use client_step::{ClientStep, Exchange};
pub use client_suite_error::ClientSuiteError;
pub use embedded_cases::{embedded_case_values, embedded_cases};
pub use expected_outcome::{ExpectedOutcome, OutcomeKind};
pub use expected_request::ExpectedRequest;
pub use fake_server::FakeServer;
pub use need::Need;
pub use reference_contract::ReferenceContract;
pub use scripted_response::{ResponseContent, ScriptedResponse};
pub use wire_response::WireResponse;
