//! A bless never records a pack that is not installed: without its package the fixture does not
//! compile as it should, and its expected files would be rewritten or removed to say so.

use camino::Utf8Path;
use seampact_json::JsonValue;
use seampact_load::LoadRule;

use crate::OracleError;
use crate::rule_ids::ObservedRuleIds;

/// Why the fixture at `fixture` cannot be blessed, when `diagnostics`, those of this run, report a
/// pack that is not found and its expected ones at `expected_path` do not.
pub(crate) fn missing_pack_problem(
    fixture: &str,
    diagnostics: &JsonValue,
    expected_path: &Utf8Path,
) -> Result<Option<String>, OracleError> {
    let pack_not_found = LoadRule::PackNotFound.rule_id();

    if !reports(diagnostics, pack_not_found.as_str()) {
        return Ok(None);
    }

    if expected_path.exists() {
        let text = std::fs::read_to_string(expected_path).map_err(|source| OracleError::Read {
            path: expected_path.to_owned(),
            source,
        })?;
        let expected = serde_json::from_str(&text).map_err(|source| OracleError::Json {
            path: expected_path.to_owned(),
            source,
        })?;

        if reports(&expected, pack_not_found.as_str()) {
            return Ok(None);
        }
    }

    Ok(Some(format!(
        "cannot bless {fixture}: a pack it names is not installed ({}). Run `pnpm install`, then \
         bless again; a fixture that means to report it holds it in its diagnostics.json first",
        pack_not_found.as_str()
    )))
}

fn reports(diagnostics: &JsonValue, rule_id: &str) -> bool {
    let mut reported = ObservedRuleIds::default();

    reported.note("", diagnostics);

    reported.holds(rule_id)
}
