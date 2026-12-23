//! A consumer's own facts about its run, read from the `--expectations` file.

use std::collections::BTreeMap;
use std::fs;

use camino::Utf8Path;
use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{HarnessError, SuiteProfile, object_at, string_at, string_map_at};

use crate::input_rule_pointers::InputRulePointers;
use crate::runner::check_refused_cases;
use crate::server_case::ServerCase;
use crate::server_suite_error::ServerSuiteError;

const REFUSALS: &str = "refusals";
const INPUT_RULE_POINTERS: &str = "inputRulePointers";
const CROSS_MEMBER: &str = "crossMember";
const UNNAMED: &str = "unnamed";

/// The profiles every server target runs, so one file serves each command line of a consumer.
const TARGET_PROFILES: [SuiteProfile; 3] = [
    SuiteProfile::Default,
    SuiteProfile::HandWritten,
    SuiteProfile::Boot,
];

/// The cases a consumer refuses and where its input rules point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsumerExpectations {
    /// Why the consumer does not run a case, by case id, as the report writes it.
    pub refusals: BTreeMap<String, String>,
    /// Where the `input-rules` case's app rules point.
    pub input_rule_pointers: InputRulePointers,
}

impl ConsumerExpectations {
    /// Reads `file`: a JSON object with optional `refusals` (case id to reason) and
    /// `inputRulePointers` (`crossMember` and `unnamed`).
    ///
    /// # Errors
    ///
    /// The file cannot be read, is not JSON, or holds another member or another kind of value.
    pub fn read(file: &Utf8Path) -> Result<Self, ServerSuiteError> {
        let text = fs::read_to_string(file).map_err(|cause| HarnessError::Unreadable {
            path: file.to_owned(),
            cause,
        })?;
        let value: JsonValue =
            serde_json::from_str(&text).map_err(|cause| HarnessError::NotJson {
                path: file.to_owned(),
                cause,
            })?;

        Self::from_json(&value).map_err(|source| ServerSuiteError::ExpectationsRefused {
            path: file.to_owned(),
            source,
        })
    }

    /// Refuses a refusal naming no case of `profiles`, nor of the profiles every server target runs.
    ///
    /// # Errors
    ///
    /// [`ServerSuiteError::UnknownRefusals`], so a stale refusal is removed.
    pub fn check_refusals(
        &self,
        cases: &[ServerCase],
        profiles: &[SuiteProfile],
    ) -> Result<(), ServerSuiteError> {
        let known = cases.iter().filter(|case| {
            profiles
                .iter()
                .chain(&TARGET_PROFILES)
                .any(|profile| case.header.runs_in_profile(profile))
        });

        check_refused_cases(&self.refusals, known)
    }

    /// The refusals of the cases a run holds.
    #[must_use]
    pub fn refusals_of(&self, cases: &[ServerCase]) -> BTreeMap<String, String> {
        cases
            .iter()
            .filter_map(|case| self.refusals.get_key_value(&case.header.id))
            .map(|(id, reason)| (id.clone(), reason.clone()))
            .collect()
    }

    fn from_json(value: &JsonValue) -> Result<Self, JsonReadError> {
        let members = object_at(Some(value), "", Some(&[REFUSALS, INPUT_RULE_POINTERS]))?;
        let refusals = match members.get(REFUSALS) {
            Some(written) => string_map_at(Some(written), "/refusals")?
                .into_iter()
                .collect(),
            None => BTreeMap::new(),
        };
        let input_rule_pointers = match members.get(INPUT_RULE_POINTERS) {
            Some(written) => pointers_from_json(written)?,
            None => InputRulePointers::default(),
        };

        Ok(Self {
            refusals,
            input_rule_pointers,
        })
    }
}

fn pointers_from_json(value: &JsonValue) -> Result<InputRulePointers, JsonReadError> {
    let members = object_at(
        Some(value),
        "/inputRulePointers",
        Some(&[CROSS_MEMBER, UNNAMED]),
    )?;
    let cross_member = string_at(members.get(CROSS_MEMBER), "/inputRulePointers/crossMember")?;
    let unnamed = string_at(members.get(UNNAMED), "/inputRulePointers/unnamed")?;

    Ok(InputRulePointers {
        cross_member: cross_member.to_owned(),
        unnamed: unnamed.to_owned(),
    })
}
