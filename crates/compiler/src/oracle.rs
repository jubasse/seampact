//! The oracle subject: the compiler as `cargo xtask oracle` runs it over a fixture.
//!
//! It runs the stages that are ported and answers [`SubjectAnswer::NotPorted`] as soon as a run
//! reaches one that is not, so the loader is compared on every fixture whose load stops.

use indexmap::IndexMap;
use seampact_diagnostics::{ApiDiagnostics, InternalError, diagnostics_json};
use seampact_ir::{ContractIr, IrError, SourceMap};
use seampact_json::JsonValue;
use seampact_load::{FsReader, FsReaderError, LoadOptions, LoadRule};
use seampact_oracle::{
    ApiRecord, Compilation, CompiledApi, Fixture, HalfInput, HalfOutput, OracleSubject,
    RecordedCall, RuleIdRegistry, StagePorting, StageRuleIds, SubjectAnswer,
};
use seampact_pipeline::Half;
use thiserror::Error;

use crate::half_watch::{HalfWatch, Unwatched};
use crate::orchestrator::compile_workspace_watched;
use crate::{PipelineApiResult, PipelineOptions, PipelineResult, relay};

mod half;
mod record;
mod recorded_service;
mod replay;

pub use recorded_service::RecordedSchemaService;

/// The halves of one run.
pub const HALVES_IN_A_RUN: usize = Half::RUN_ORDER.len();

/// The stage name of the load rules: the second segment of their ids.
const LOAD_STAGE: &str = "load";

/// The stage name of the validate rules.
const VALIDATE_STAGE: &str = "validate";

/// The stage name of the relay order rule.
const WORKSPACE_STAGE: &str = "workspace";

/// The stage name of the link rules.
const LINK_STAGE: &str = "link";
const FINALIZE_STAGE: &str = "finalize";

/// Why a fixture could not be compiled at all.
#[derive(Debug, Error)]
enum CompileFailure {
    #[error("the fixture directory cannot be read: {0}")]
    Reader(#[from] FsReaderError),
    #[error("{0}")]
    Internal(#[from] InternalError),
    #[error("an IR does not encode: {0}")]
    Encode(#[from] IrError),
}

/// The compiler the oracle checks.
#[derive(Debug, Default)]
pub struct CompilerSubject {
    loaded_fixture: half::LoadedFixtureCache,
}

impl OracleSubject for CompilerSubject {
    fn compile(&self, fixture: &Fixture) -> SubjectAnswer<Compilation> {
        match compile_fixture(fixture) {
            Ok(answer) => answer,
            Err(failure) => SubjectAnswer::InternalError {
                message: failure.to_string(),
            },
        }
    }

    fn run_half(
        &self,
        fixture: &Fixture,
        api: &str,
        half: &str,
        input: &HalfInput<'_>,
        calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        let answer = half::run_fixture_half(&self.loaded_fixture, fixture, api, half, input, calls);

        match answer {
            Ok(answer) => answer,
            Err(failure) => SubjectAnswer::InternalError {
                message: failure.to_string(),
            },
        }
    }

    fn replay_schema_calls(
        &self,
        fixture: &Fixture,
        api: &str,
        input: &HalfInput<'_>,
        calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        let answer = replay::replay_fixture_calls(&self.loaded_fixture, fixture, api, input, calls);

        match answer {
            Ok(answer) => answer,
            Err(failure) => SubjectAnswer::InternalError {
                message: failure.to_string(),
            },
        }
    }

    fn record_halves(&self, fixture: &Fixture) -> SubjectAnswer<Vec<ApiRecord>> {
        match record::record_fixture_halves(fixture) {
            Ok(records) => SubjectAnswer::Ported(records),
            Err(failure) => SubjectAnswer::InternalError {
                message: failure.to_string(),
            },
        }
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry {
            stages: rule_id_stages(),
            porting: StagePorting::Partial,
        }
    }
}

/// The rule ids of every stage, each from the crate that reports them.
fn rule_id_stages() -> Vec<StageRuleIds> {
    let half_stage = |half: Half, rule_ids| StageRuleIds {
        stage: half.pass().as_str(),
        rule_ids,
    };

    vec![
        StageRuleIds {
            stage: LOAD_STAGE,
            rule_ids: LoadRule::RULE_IDS,
        },
        StageRuleIds {
            stage: VALIDATE_STAGE,
            rule_ids: seampact_validate::RULE_IDS,
        },
        StageRuleIds {
            stage: WORKSPACE_STAGE,
            rule_ids: relay::RULE_IDS,
        },
        half_stage(Half::TreeSchemas, seampact_pass_tree_schemas::RULE_IDS),
        half_stage(Half::TreeNodes, seampact_pass_tree_nodes::RULE_IDS),
        half_stage(
            Half::AccessIdentity,
            seampact_pass_access_identity::RULE_IDS,
        ),
        half_stage(Half::AccessRights, seampact_pass_access_rights::RULE_IDS),
        half_stage(Half::DeriveWire, seampact_pass_derive_wire::RULE_IDS),
        half_stage(Half::DeriveErrors, seampact_pass_derive_errors::RULE_IDS),
        StageRuleIds {
            stage: LINK_STAGE,
            rule_ids: seampact_pass_link::RULE_IDS,
        },
        StageRuleIds {
            stage: FINALIZE_STAGE,
            rule_ids: seampact_finalize::RULE_IDS,
        },
    ]
}

fn compile_fixture(fixture: &Fixture) -> Result<SubjectAnswer<Compilation>, CompileFailure> {
    let result = compile_fixture_watched(fixture, &mut Unwatched)?;

    Ok(SubjectAnswer::Ported(compilation_of(&result)?))
}

/// Compiles the fixture, without the `imports` option: a fixture whose workspace declares
/// `imports` is excluded by the oracle.
fn compile_fixture_watched(
    fixture: &Fixture,
    watch: &mut dyn HalfWatch,
) -> Result<PipelineResult, CompileFailure> {
    let reader = FsReader::new(&fixture.directory)?;
    let no_imports = IndexMap::new();
    let options = PipelineOptions {
        load: LoadOptions {
            reader: &reader,
            entry: &fixture.entry,
        },
        imports: &no_imports,
    };

    Ok(compile_workspace_watched(&options, watch)?)
}

fn compilation_of(result: &PipelineResult) -> Result<Compilation, IrError> {
    let api_diagnostics: Vec<ApiDiagnostics<'_>> = result
        .apis
        .iter()
        .map(|api| ApiDiagnostics {
            api: &api.api,
            diagnostics: &api.diagnostics,
        })
        .collect();
    let apis = result
        .apis
        .iter()
        .map(compiled_api_of)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Compilation {
        diagnostics: diagnostics_json(&result.diagnostics, &api_diagnostics),
        apis,
    })
}

fn compiled_api_of(api: &PipelineApiResult) -> Result<CompiledApi, IrError> {
    Ok(CompiledApi {
        api: api.api.clone(),
        ir: api
            .ir
            .as_ref()
            .map(ContractIr::canonical_text)
            .transpose()?,
        source_map: api
            .source_map
            .as_ref()
            .map(SourceMap::canonical_text)
            .transpose()?,
    })
}
