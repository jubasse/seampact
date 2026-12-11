//! The Python server adapter: a registry entry is a `static` instance of it over a framework's row.

use seampact_json::JsonValue;
use seampact_plan::server_forms::{KeptFormsRequest, plan_kept_forms};
use seampact_target::{
    GenerateInput, Generated, Refused, TargetDefinition, TargetFailure, TargetMetadata,
};

use crate::python_framework::{PythonFramework, PythonGenerateInput};
use crate::python_options::{PythonOptions, parse_python_options};

/// A Python server target: it reads the IR alone, writes one package per api, and consumes and
/// provides no link.
#[derive(Debug)]
pub struct PythonServer {
    /// The framework the target serves.
    pub framework: &'static PythonFramework,
}

impl TargetDefinition for PythonServer {
    type Options = PythonOptions;

    fn metadata(&self) -> &TargetMetadata {
        &self.framework.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<PythonOptions, TargetFailure> {
        parse_python_options(raw).map_err(|refusals| Refused(refusals).into())
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, PythonOptions>,
    ) -> Result<Generated, TargetFailure> {
        let kept = plan_kept_forms(
            input.ir,
            &KeptFormsRequest {
                target: self.framework.row.id,
                releases: &[],
            },
        )?;

        (self.framework.row.generate)(&PythonGenerateInput {
            input,
            kept: &kept,
        })
    }
}
