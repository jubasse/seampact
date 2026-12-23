//! What `seampact test server` runs: the server conformance cases, sent to a running server or
//! proved by starting the app.
//!
//! A [`ServerCase`] is one case file: its shared header and either the [`HttpCase`] steps sent to
//! the server or the [`BootExpectation`] a boot run checks.

mod app_process;
mod boot_expectation;
mod boot_runner;
mod capture;
mod case_run;
mod case_step;
mod consumer_expectations;
mod contract_path_reader;
mod control_routes;
mod hmac_sha256;
mod http_target;
mod input_rule_pointers;
mod log_lines_check;
mod member_checks;
mod outgoing_request;
mod pack_schema_invalid;
mod pack_suite;
mod received_response;
mod recorded_hook_call;
mod report_file;
mod request_signature;
mod response_check;
mod runner;
mod sample_app_script;
mod server_case;
mod server_suite_error;
mod shipped_cases;
mod step_error;
mod step_expectation;
mod step_request;
mod suite_credentials;
mod variant_app;

pub use app_process::{AppCommand, BOOT_VARIANT_VARIABLE, DEFAULT_APP_TIMEOUT};
pub use boot_expectation::{BootExpectation, BootVariant};
pub use boot_runner::{BootRun, run_boot_suite};
pub use capture::{CREDENTIAL_VARIABLES, Capture, CaptureSource};
pub use case_step::{CaseStep, RequestStep, ScriptStep, StepTiming};
pub use consumer_expectations::ConsumerExpectations;
pub use contract_path_reader::ContractPathReader;
pub use input_rule_pointers::InputRulePointers;
pub use log_lines_check::check_log_lines;
pub use pack_suite::PackSuite;
pub use received_response::{ReceivedResponse, ResponseHeaders};
pub use recorded_hook_call::{RecordedBucket, RecordedHookCall};
pub use report_file::report_file_of;
pub use request_signature::{RequestSignature, STRIPE_V1_SCHEME};
pub use response_check::check_response;
pub use runner::{DEFAULT_REQUEST_TIMEOUT, SuiteRun, run_suite};
pub use sample_app_script::SampleAppScript;
pub use server_case::{CaseBody, HttpCase, ServerCase};
pub use server_suite_error::ServerSuiteError;
pub use shipped_cases::shipped_cases;
pub use step_expectation::{BodyExpectation, LogLinesExpectation, StepExpectation};
pub use step_request::{BodyCoding, BodyCompression, BodyContent, RequestBody, StepRequest};
pub use suite_credentials::SuiteCredentials;
pub use variant_app::{SERVING_LINE_PREFIX, run_suite_with_variant_apps, variant_app_of};
