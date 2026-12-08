//! The PHP server adapter: a registry entry is a `static` instance of it over a framework's row.

use seampact_json::JsonValue;
use seampact_plan::refusal_gate;
use seampact_target::{GenerateInput, Generated, TargetDefinition, TargetFailure, TargetMetadata};

use crate::generate_prelude::php_generate_prelude;
use crate::options::{PhpOptions, parse_php_options};
use crate::php_framework::{PhpFramework, PhpGenerateInput};

/// A PHP server target: it reads the IR alone, writes one class per file under its PSR-4
/// directory, and consumes and provides no link.
#[derive(Debug)]
pub struct PhpServer {
    /// The framework the target serves.
    pub framework: &'static PhpFramework,
}

impl TargetDefinition for PhpServer {
    type Options = PhpOptions;

    fn metadata(&self) -> &TargetMetadata {
        &self.framework.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<PhpOptions, TargetFailure> {
        let row = &self.framework.row;

        parse_php_options(raw, row.id, row.own_option_keys).map_err(TargetFailure::from)
    }

    fn generate(&self, input: &GenerateInput<'_, PhpOptions>) -> Result<Generated, TargetFailure> {
        let plan = refusal_gate(php_generate_prelude(
            self.framework,
            input,
            input.output_namespace,
        )?)?;

        (self.framework.row.generate)(&PhpGenerateInput { input, plan: &plan })
    }
}
