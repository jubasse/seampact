//! The rule ids the stages declare, held against the keys of `fixtures/expected/rule-coverage.json`.

use std::collections::HashSet;

use camino::Utf8Path;
use indexmap::{IndexMap, IndexSet};
use seampact_diagnostics::RuleId;
use seampact_js::cmp_utf16;
use seampact_json::{JsonObject, JsonValue, indented_json};

use crate::OracleError;
use crate::fixtures::read_text;

/// The member of a diagnostic that holds its rule id.
const RULE_MEMBER: &str = "rule";

/// The rule coverage file, relative to the repository root.
pub const RULE_COVERAGE_FILE: &str = "fixtures/expected/rule-coverage.json";

/// The fixtures `rule-coverage.json` lists for each rule id.
type ListedFixtures = IndexMap<String, Vec<String>>;

/// The rule ids one stage declares: its `RULES` constant.
#[derive(Debug, Clone, Copy)]
pub struct StageRuleIds {
    /// The stage, as the second segment of its ids names it (`load`, `tree`).
    pub stage: &'static str,
    /// Every id the stage can emit; run-time ids (the finalize schema and invariant rules) are not
    /// listed, as `rule-coverage.json` does not list them.
    pub rule_ids: &'static [RuleId],
}

/// Whether every stage of the compiler is ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagePorting {
    /// Some stages are not ported: their ids are missing from the registry.
    Partial,
    /// Every stage is ported: the registry lists every id.
    Complete,
}

/// The rule ids of the ported stages, every stage filling its own entry.
#[derive(Debug, Clone)]
pub struct RuleIdRegistry {
    /// One entry per ported stage.
    pub stages: Vec<StageRuleIds>,
    /// Whether every stage is ported.
    pub porting: StagePorting,
}

impl RuleIdRegistry {
    /// The registry of a subject that has ported no stage.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            stages: Vec::new(),
            porting: StagePorting::Partial,
        }
    }
}

/// The rule ids of a registry held against the coverage keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleIdCheck {
    /// How many distinct coverage keys the registry declares.
    pub declared: usize,
    /// How many keys `rule-coverage.json` has.
    pub total: usize,
    /// Whether every stage is ported, so the two sets must be equal.
    pub porting: StagePorting,
    /// One line per problem: an id no key names, or a key no stage declares once all are ported.
    pub problems: Vec<String>,
}

/// The rule ids the fixtures' diagnostics reported, each with those fixtures in run order.
#[derive(Debug, Default)]
pub(crate) struct ObservedRuleIds {
    fixtures_by_rule_id: IndexMap<String, IndexSet<String>>,
}

/// `rule-coverage.json` as a bless run writes it.
#[derive(Debug)]
pub(crate) struct BlessedRuleCoverage {
    pub(crate) text: String,
    pub(crate) rule_ids: IndexSet<String>,
    /// One line per observed id the registry does not declare.
    pub(crate) problems: Vec<String>,
}

impl ObservedRuleIds {
    pub(crate) fn note(&mut self, fixture: &str, diagnostics: &JsonValue) {
        match diagnostics {
            JsonValue::Object(members) => {
                for (name, member) in members {
                    if name == RULE_MEMBER
                        && let JsonValue::String(rule_id) = member
                    {
                        self.fixtures_by_rule_id
                            .entry(rule_id.clone())
                            .or_default()
                            .insert(fixture.to_owned());
                    }

                    self.note(fixture, member);
                }
            }
            JsonValue::Array(items) => {
                for item in items {
                    self.note(fixture, item);
                }
            }
            _ => {}
        }
    }

    /// Whether a fixture reported `rule_id`.
    pub(crate) fn holds(&self, rule_id: &str) -> bool {
        self.fixtures_by_rule_id.contains_key(rule_id)
    }

    /// Every id the registry declares, with the fixtures that reported it, none when uncovered.
    pub(crate) fn coverage(&self, registry: &RuleIdRegistry) -> BlessedRuleCoverage {
        let mut rule_ids: Vec<&str> = registry
            .stages
            .iter()
            .flat_map(|stage| stage.rule_ids.iter().map(RuleId::as_str))
            .collect();

        rule_ids.sort_by(|left, right| cmp_utf16(left, right));
        rule_ids.dedup();

        let problems = self
            .fixtures_by_rule_id
            .keys()
            .filter(|observed| !rule_ids.contains(&observed.as_str()))
            .map(|observed| format!("rule id {observed} is reported but no stage declares it"))
            .collect();
        let coverage: JsonObject = rule_ids
            .iter()
            .map(|rule_id| {
                let fixtures = self
                    .fixtures_by_rule_id
                    .get(*rule_id)
                    .into_iter()
                    .flatten()
                    .map(|fixture| JsonValue::text(fixture))
                    .collect();

                ((*rule_id).to_owned(), JsonValue::Array(fixtures))
            })
            .collect();

        BlessedRuleCoverage {
            text: indented_json(&JsonValue::Object(coverage)),
            rule_ids: rule_ids.into_iter().map(str::to_owned).collect(),
            problems,
        }
    }

    /// One line per rule id, declared and listed, whose listed fixtures are not the ones
    /// observed; one line when the file differs from what a bless writes in any other way.
    ///
    /// Every selected fixture must have been compiled. The ids declared or listed only are left
    /// to [`rule_id_check`].
    pub(crate) fn coverage_differences(
        &self,
        repository_root: &Utf8Path,
        registry: &RuleIdRegistry,
    ) -> Result<Vec<String>, OracleError> {
        let path = repository_root.join(RULE_COVERAGE_FILE);
        let text = read_text(&path)?;
        let listed = listed_fixtures(&path, &text)?;
        let coverage = self.coverage(registry);
        let mut differences = Vec::new();

        for (rule_id, listed_for_rule) in &listed {
            if !coverage.rule_ids.contains(rule_id) {
                continue;
            }

            let observed: Vec<&String> = self
                .fixtures_by_rule_id
                .get(rule_id)
                .into_iter()
                .flatten()
                .collect();

            if listed_for_rule.iter().ne(observed.iter().copied()) {
                differences.push(format!(
                    "rule id {rule_id}: {RULE_COVERAGE_FILE} lists the fixtures {listed_for_rule:?}, \
                     the run observed {observed:?}: bless the whole run"
                ));
            }
        }

        let same_rule_ids = listed.len() == coverage.rule_ids.len()
            && listed
                .keys()
                .all(|rule_id| coverage.rule_ids.contains(rule_id));

        if differences.is_empty() && same_rule_ids && text != coverage.text {
            differences.push(format!(
                "{RULE_COVERAGE_FILE} is not written as a bless writes it: bless the whole run"
            ));
        }

        Ok(differences)
    }

    /// Whether `compiled_fixtures` report other rule ids than the coverage file lists for them.
    pub(crate) fn changes_coverage_of(
        &self,
        repository_root: &Utf8Path,
        compiled_fixtures: &HashSet<&str>,
    ) -> Result<bool, OracleError> {
        let path = repository_root.join(RULE_COVERAGE_FILE);
        let listed = listed_fixtures(&path, &read_text(&path)?)?;

        let listed_reports: HashSet<(&str, &str)> = listed
            .iter()
            .flat_map(|(rule_id, fixtures)| {
                fixtures
                    .iter()
                    .map(|fixture| (rule_id.as_str(), fixture.as_str()))
            })
            .filter(|(_, fixture)| compiled_fixtures.contains(fixture))
            .collect();
        let observed_reports: HashSet<(&str, &str)> = self
            .fixtures_by_rule_id
            .iter()
            .flat_map(|(rule_id, fixtures)| {
                fixtures
                    .iter()
                    .map(|fixture| (rule_id.as_str(), fixture.as_str()))
            })
            .collect();

        Ok(listed_reports != observed_reports)
    }
}

/// Holds the registry against the keys of `rule-coverage.json`.
///
/// # Errors
///
/// When the coverage file cannot be read or is no JSON object.
pub fn check_rule_ids(
    repository_root: &Utf8Path,
    registry: &RuleIdRegistry,
) -> Result<RuleIdCheck, OracleError> {
    let coverage_keys = coverage_keys(repository_root)?;

    Ok(rule_id_check(registry, &coverage_keys))
}

fn coverage_keys(repository_root: &Utf8Path) -> Result<IndexSet<String>, OracleError> {
    let path = repository_root.join(RULE_COVERAGE_FILE);
    let listed = listed_fixtures(&path, &read_text(&path)?)?;
    let mut rule_ids: Vec<String> = listed.into_keys().collect();

    rule_ids.sort_by(|left, right| cmp_utf16(left, right));

    Ok(rule_ids.into_iter().collect())
}

/// Reads `text`, the coverage file at `path`.
fn listed_fixtures(path: &Utf8Path, text: &str) -> Result<ListedFixtures, OracleError> {
    serde_json::from_str(text).map_err(|source| OracleError::Json {
        path: path.to_owned(),
        source,
    })
}

/// Holds the registry against a set of coverage keys.
#[must_use]
pub fn rule_id_check(registry: &RuleIdRegistry, coverage_keys: &IndexSet<String>) -> RuleIdCheck {
    let declared_ids: IndexSet<&str> = registry
        .stages
        .iter()
        .flat_map(|stage| stage.rule_ids.iter().map(RuleId::as_str))
        .collect();
    let mut declared_in_order: Vec<&str> = declared_ids.iter().copied().collect();

    declared_in_order.sort_by(|left, right| cmp_utf16(left, right));

    let mut problems: Vec<String> = declared_in_order
        .iter()
        .filter(|rule_id| !coverage_keys.contains(**rule_id))
        .map(|rule_id| format!("rule id {rule_id} is no key of {RULE_COVERAGE_FILE}"))
        .collect();

    if registry.porting == StagePorting::Complete {
        problems.extend(
            coverage_keys
                .iter()
                .filter(|key| !declared_ids.contains(key.as_str()))
                .map(|key| {
                    format!("rule id {key} of {RULE_COVERAGE_FILE} is declared by no stage")
                }),
        );
    }

    let declared = declared_ids
        .iter()
        .filter(|rule_id| coverage_keys.contains(**rule_id))
        .count();

    RuleIdCheck {
        declared,
        total: coverage_keys.len(),
        porting: registry.porting,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOAD_RULES: &[RuleId] = &[
        RuleId::from_static("seampact/load/path-empty"),
        RuleId::from_static("seampact/load/path-escpe"),
    ];

    fn keys() -> IndexSet<String> {
        ["seampact/load/path-empty", "seampact/tree/default-value"]
            .map(str::to_owned)
            .into()
    }

    #[test]
    fn a_blessed_coverage_lists_every_declared_rule_with_the_fixtures_reporting_it() {
        let diagnostics: JsonValue = serde_json::from_str(
            r#"[{ "rule": "seampact/load/path-empty" }, { "rule": "seampact/tree/default-value" }]"#,
        )
        .unwrap();
        let registry = RuleIdRegistry {
            stages: vec![StageRuleIds {
                stage: "load",
                rule_ids: LOAD_RULES,
            }],
            porting: StagePorting::Complete,
        };
        let mut observed = ObservedRuleIds::default();

        observed.note("first", &diagnostics);
        observed.note("second", &diagnostics);
        let coverage = observed.coverage(&registry);

        assert_eq!(
            coverage.text,
            "{\n  \"seampact/load/path-empty\": [\n    \"first\",\n    \"second\"\n  ],\n  \"seampact/load/path-escpe\": []\n}\n"
        );
        assert_eq!(
            coverage.problems,
            ["rule id seampact/tree/default-value is reported but no stage declares it"]
        );
    }

    #[test]
    fn a_misspelt_id_fails_while_stages_are_missing() {
        let registry = RuleIdRegistry {
            stages: vec![StageRuleIds {
                stage: "load",
                rule_ids: LOAD_RULES,
            }],
            porting: StagePorting::Partial,
        };

        let check = rule_id_check(&registry, &keys());

        assert_eq!(check.declared, 1);
        assert_eq!(check.total, 2);
        assert_eq!(
            check.problems,
            vec![format!(
                "rule id seampact/load/path-escpe is no key of {RULE_COVERAGE_FILE}"
            )]
        );
    }

    #[test]
    fn once_every_stage_is_ported_a_key_no_stage_declares_fails() {
        let registry = RuleIdRegistry {
            stages: vec![StageRuleIds {
                stage: "load",
                rule_ids: LOAD_RULES.get(..1).unwrap(),
            }],
            porting: StagePorting::Complete,
        };

        let check = rule_id_check(&registry, &keys());

        assert_eq!(
            check.problems,
            vec![format!(
                "rule id seampact/tree/default-value of {RULE_COVERAGE_FILE} is declared by no stage"
            )]
        );
    }
}
