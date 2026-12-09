//! One tool case planned to run on any thread: its tool, the case it settles as and what to run.

use crate::tool_outputs::CaseOutcome;
use crate::tool_run::ToolRun;
use crate::{Fixture, OracleError, RecordedUnit, Tool};

/// What a job runs.
#[derive(Debug, Clone)]
pub(crate) enum ToolWork {
    /// One api of a fixture, converted from its expected IR.
    OpenapiFixture { fixture: Fixture, api: String },
    /// A converted OpenAPI case.
    OpenapiConverted,
    /// A merge case.
    Merge,
    /// The linter on one api of a fixture.
    Lint { fixture: Fixture, api: String },
    /// The global diff table.
    DiffTable,
    /// A diff case.
    Diff,
    /// A bundle case.
    Bundle,
    /// A CLI case.
    Cli,
    /// One recorded call of a CLI case, named by its expected file.
    Recorded { unit: RecordedUnit, name: String },
}

/// One case of one tool.
#[derive(Debug, Clone)]
pub(crate) struct ToolJob {
    pub(crate) tool: Tool,
    /// How the verdict and `differences.yaml` name the case.
    pub(crate) case: String,
    work: ToolWork,
}

impl ToolJob {
    pub(crate) fn new(tool: Tool, case: impl Into<String>, work: ToolWork) -> Self {
        Self {
            tool,
            case: case.into(),
            work,
        }
    }

    /// Runs the case and compares its outputs; nothing is settled yet.
    pub(crate) fn run(&self, context: &ToolRun<'_>) -> Result<CaseOutcome, OracleError> {
        match &self.work {
            ToolWork::OpenapiFixture { fixture, api } => context.fixture_openapi_case(fixture, api),
            ToolWork::OpenapiConverted => context.converted_openapi_case(&self.case),
            ToolWork::Merge => context.merge_case(&self.case),
            ToolWork::Lint { fixture, api } => context.lint_case(fixture, api),
            ToolWork::DiffTable => context.diff_table_case(),
            ToolWork::Diff => context.diff_case(&self.case),
            ToolWork::Bundle => context.bundle_case(&self.case),
            ToolWork::Cli => context.cli_case(&self.case),
            ToolWork::Recorded { unit, name } => {
                context.recorded_case_named(&self.case, *unit, name)
            }
        }
    }
}
