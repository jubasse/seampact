//! The settlement of tool case outcomes, one after the other in case order: counts, the ledger of
//! intended differences and the verdict's failures.

use crate::differences::DIFFERENCES_FILE;
use crate::matcher::{ComparedFile, DifferenceLedger, MatchOutcome};
use crate::tool_outputs::CaseOutcome;
use crate::{ExpectedFilesUse, FirstFailure, ToolTally, ToolVerdict};

/// The ledger and the verdict that settled outcomes go into.
pub(crate) struct ToolSettlement {
    ledger: DifferenceLedger,
    verdict: ToolVerdict,
    expected_files: ExpectedFilesUse,
}

impl ToolSettlement {
    pub(crate) fn new(ledger: DifferenceLedger, expected_files: ExpectedFilesUse) -> Self {
        Self {
            ledger,
            verdict: ToolVerdict::default(),
            expected_files,
        }
    }

    /// The verdict with `tallies`, and a problem for each difference that matched no mismatch; a
    /// bless run compares nothing, so no difference is looked for.
    pub(crate) fn into_verdict(self, tallies: Vec<ToolTally>) -> ToolVerdict {
        let mut verdict = self.verdict;

        verdict.tallies = tallies;

        if self.expected_files == ExpectedFilesUse::Compare {
            verdict
                .problems
                .extend(self.ledger.stale_ids().into_iter().map(|id| {
                    format!(
                        "difference {id} matched no mismatch: delete it from {DIFFERENCES_FILE}"
                    )
                }));
        }

        verdict
    }

    /// Counts one case and takes its mismatches into the ledger; the first failing one is named.
    pub(crate) fn settle(&mut self, tally: &mut ToolTally, case: &str, outcome: CaseOutcome) {
        tally.cases += 1;

        let outputs = match outcome {
            CaseOutcome::NotPorted => {
                tally.not_ported += 1;

                if self.expected_files == ExpectedFilesUse::Bless {
                    self.verdict.problems.push(format!(
                        "cannot bless {} case {case}: it is not ported",
                        tally.tool.as_str()
                    ));
                }

                return;
            }
            CaseOutcome::InternalError(message) => {
                tally.differing += 1;
                self.verdict.problems.push(format!(
                    "{} case {case}: internal error: {message}",
                    tally.tool.as_str()
                ));

                return;
            }
            CaseOutcome::Compared(outputs) => outputs,
            CaseOutcome::Blessed(files) => {
                tally.matching += 1;
                self.verdict.blessed.extend(files);

                return;
            }
        };

        let mut has_failure = false;

        for output in &outputs {
            let compared = ComparedFile {
                fixture: case,
                file: &output.file,
            };

            self.ledger.record_compared(compared);

            for mismatch in &output.mismatches {
                let match_outcome = self.ledger.take(compared, mismatch);

                if match_outcome == MatchOutcome::Accepted {
                    continue;
                }

                has_failure = true;

                let texts = (
                    output.expected_text.as_deref(),
                    output.actual_text.as_deref(),
                );
                let failure =
                    || FirstFailure::new(case, &output.name, mismatch, &match_outcome, texts);

                self.verdict
                    .failing_files
                    .note(case, &output.name, mismatch.kind, failure);

                if self.verdict.first_failure.is_none() {
                    self.verdict.first_failure = Some(failure());
                }
            }
        }

        if has_failure {
            tally.differing += 1;
        } else {
            tally.matching += 1;
        }
    }
}
