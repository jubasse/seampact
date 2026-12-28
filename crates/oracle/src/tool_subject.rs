//! The tool side of the oracle: what a subject answers for each tool case of layer 3.2.

use std::collections::BTreeMap;

use camino::Utf8Path;
use indexmap::IndexMap;
use seampact_json::JsonValue;

use crate::{
    BundleCase, CliCase, CliCommand, DiffCase, Fixture, MergeCase, RuleIdRegistry, SubjectAnswer,
};

/// The name prefix of the cases that run a generator family.
const FAMILY_CASE_PREFIX: &str = "family-";

/// The name prefix of the cases that run a native generator, whose 1.x output the oracle records.
const NATIVE_CASE_PREFIX: &str = "native-";

impl CliCase {
    /// Whether this case runs a generator family (`family-<id>-<variant>`), whose config names the
    /// 1.x package the TypeScript side links.
    #[must_use]
    pub fn is_family(&self) -> bool {
        self.path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with(FAMILY_CASE_PREFIX))
    }

    /// Whether this case runs a native generator (`native-<id>-<variant>`): the TypeScript CLI
    /// refuses a native target, so the 1.x runtime's recorded tree is the expected side.
    #[must_use]
    pub fn is_native(&self) -> bool {
        self.path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with(NATIVE_CASE_PREFIX))
    }

    /// Whether this case's config names the 1.x package of a first-party target, which the Rust
    /// harness writes as its short id: a family case or a native case.
    #[must_use]
    pub fn names_first_party_target(&self) -> bool {
        self.is_family() || self.is_native()
    }
}

/// What emitting OpenAPI documents gave: the documents, or the refusals.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenApiAnswer {
    /// Each document's name (`default` for the one document of an api that declares none) and
    /// its YAML text, in emit order.
    Documents(Vec<(String, String)>),
    /// The refusals, `[{ "code", "message", "fix", "operation"?, "member"?, "docs"? }]`.
    Refusals(JsonValue),
}

/// What a diff case gave: the result as `JSON.stringify` writes it and the report text.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffAnswer {
    /// The value of `diff/result.json`.
    pub result: JsonValue,
    /// The text of `diff/report.txt`.
    pub report: String,
}

/// What a bundle case gave: the bundle's files, or the failures.
#[derive(Debug, Clone, PartialEq)]
pub enum BundleAnswer {
    /// The bundle was built.
    Built {
        /// The value of `bundle/files.json`.
        files: JsonValue,
        /// The manifest's text, `bundle/manifest.json`.
        manifest: String,
        /// The integrity, without the newline of `bundle/integrity.txt`.
        integrity: String,
        /// The value of `bundle/ustar.json`.
        ustar: JsonValue,
    },
    /// The value of `bundle/refusals.json`: the failures as the build returns them.
    Refused(JsonValue),
}

/// The library a recorded call of a CLI case belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordedUnit {
    /// The config readers.
    CliConfig,
    /// The editor schemas.
    EditorSchemas,
    /// The bundle fetch and the workspace imports.
    BundleFetch,
}

impl RecordedUnit {
    /// Every unit, in the order the verdict lists them.
    pub const ALL: [Self; 3] = [Self::CliConfig, Self::EditorSchemas, Self::BundleFetch];

    /// The unit's directory below a CLI case's expected directory, and its `--tool` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CliConfig => "cli-config",
            Self::EditorSchemas => "editor-schemas",
            Self::BundleFetch => "bundle-fetch",
        }
    }
}

/// One recorded call: the TypeScript function name and its arguments as `JSON.stringify` wrote
/// them, every absolute path written `<root>/...`.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedToolCall {
    /// The `function` member.
    pub function: String,
    /// The `args` member.
    pub args: Vec<JsonValue>,
}

/// What replaying a recorded call gave.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedAnswer {
    /// The answer as `JSON.stringify` writes it.
    pub result: JsonValue,
    /// The bytes of each file the call created or changed, by path relative to the run root.
    pub written: IndexMap<String, Vec<u8>>,
}

/// What running a CLI case gave, paths relative to the run root; the harness writes the run root
/// `<root>` in both streams before it compares them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    /// The exit code.
    pub exit: i32,
    /// Everything printed on stdout.
    pub stdout: String,
    /// Everything printed on stderr.
    pub stderr: String,
    /// The bytes of each file the command created or changed; the harness hashes them.
    pub written: IndexMap<String, Vec<u8>>,
    /// Each file the command removed.
    pub removed: Vec<String>,
}

/// The tools of layer 3.2 the oracle checks beside the compiler.
///
/// Every answer may be [`SubjectAnswer::NotPorted`] while the entry it calls is a stub.
pub trait ToolSubject: Sync {
    /// Emits the documents of the IR `ir` under the raw emitter options `options` (the defaults
    /// when absent).
    fn openapi(&self, ir: &JsonValue, options: Option<&JsonValue>) -> SubjectAnswer<OpenApiAnswer>;

    /// Merges the documents of a merge case; the answer holds one document named `merged`.
    fn openapi_merge(&self, case: &MergeCase) -> SubjectAnswer<OpenApiAnswer>;

    /// Lints `api` of `fixture`, compiled by the subject; the diagnostics as a JSON array in the
    /// shape and order of `diagnostics.json` entries.
    fn lint(&self, fixture: &Fixture, api: &str) -> SubjectAnswer<JsonValue>;

    /// The text of the IR of each api of `fixture` that compiles to one, by api name. A bless
    /// plans lint and openapi from it: the expected IR may be about to change.
    fn compiled_irs(&self, fixture: &Fixture) -> SubjectAnswer<BTreeMap<String, String>>;

    /// The diff codes and table, `{ "codes", "table" }`.
    fn diff_table(&self) -> SubjectAnswer<JsonValue>;

    /// Compiles both sides of a diff case and diffs them.
    fn diff(&self, case: &DiffCase) -> SubjectAnswer<DiffAnswer>;

    /// Builds the bundle of a bundle case.
    fn bundle(&self, case: &BundleCase) -> SubjectAnswer<BundleAnswer>;

    /// Replays one recorded call on `root`, a fresh copy of the case's tree as it was before the
    /// command.
    fn recorded_call(
        &self,
        unit: RecordedUnit,
        call: &RecordedToolCall,
        root: &Utf8Path,
    ) -> SubjectAnswer<RecordedAnswer>;

    /// Runs `command`, one command of a CLI case, in `root`: a copy of the case's tree the harness
    /// owns, as the case's earlier steps left it.
    fn cli(
        &self,
        case: &CliCase,
        command: &CliCommand,
        root: &Utf8Path,
    ) -> SubjectAnswer<Transcript>;

    /// The short id of the target a 1.x package name names (listed in `FIRST_PARTY_TARGETS`),
    /// `None` for any other name.
    fn target_short_id(&self, package_name: &str) -> Option<String>;

    /// Every 1.x first-party package name with the short id that stands for it, as
    /// `FIRST_PARTY_TARGETS` lists them.
    fn first_party_packages(&self) -> Vec<(String, String)>;

    /// The rule ids each tool crate declares.
    fn rule_id_registry(&self) -> RuleIdRegistry;
}

/// `text` with each 1.x first-party package name written as its short id, as the generated header
/// is: the TypeScript names the package in its messages, the Rust the short id.
///
/// A name inside a longer name or word is left alone.
pub(crate) fn with_short_ids(text: &str, packages: &[(String, String)]) -> String {
    let mut rewritten = String::with_capacity(text.len());
    let mut cursor = 0;

    while let Some(rest) = text.get(cursor..).filter(|rest| !rest.is_empty()) {
        let before = text.get(..cursor).and_then(|head| head.chars().next_back());
        let named = packages
            .iter()
            .filter(|(name, _)| rest.starts_with(name.as_str()))
            .filter(|(name, _)| is_standalone(before, rest.get(name.len()..)))
            .max_by_key(|(name, _)| name.len());

        if let Some((name, short_id)) = named {
            rewritten.push_str(short_id);
            cursor += name.len();

            continue;
        }

        let Some(character) = rest.chars().next() else {
            break;
        };

        rewritten.push(character);
        cursor += character.len_utf8();
    }

    rewritten
}

/// `value` with each string that is exactly a 1.x first-party package name written as its short
/// id, as the Rust harness writes a family case's config; any other string is left alone.
pub(crate) fn with_short_ids_in_value(
    value: &serde_json::Value,
    packages: &[(String, String)],
) -> serde_json::Value {
    use serde_json::Value;

    match value {
        Value::String(text) => packages.iter().find(|(name, _)| name == text).map_or_else(
            || value.clone(),
            |(_, short_id)| Value::String(short_id.clone()),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| with_short_ids_in_value(item, packages))
                .collect(),
        ),
        Value::Object(members) => Value::Object(
            members
                .iter()
                .map(|(key, member)| (key.clone(), with_short_ids_in_value(member, packages)))
                .collect(),
        ),
        Value::Null | Value::Bool(_) | Value::Number(_) => value.clone(),
    }
}

/// Whether a name between `before` and `after` stands alone rather than inside a longer name.
fn is_standalone(before: Option<char>, after: Option<&str>) -> bool {
    let continues_before = before.is_some_and(|character| {
        character.is_alphanumeric() || matches!(character, '_' | '-' | '@' | '/' | '.' | ':')
    });
    let continues_after = after
        .and_then(|tail| tail.chars().next())
        .is_some_and(|character| {
            character.is_alphanumeric() || matches!(character, '_' | '-' | '/')
        });

    !continues_before && !continues_after
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packages() -> Vec<(String, String)> {
        [
            ("@seampact/codegen-zod", "zod"),
            ("@seampact/codegen-ts", "ts"),
            ("pypi:seampact-fastapi", "fastapi"),
        ]
        .into_iter()
        .map(|(name, id)| (name.to_owned(), id.to_owned()))
        .collect()
    }

    #[test]
    fn a_package_name_in_a_message_becomes_its_short_id() {
        let text =
            "the target '@seampact/codegen-zod' and @seampact/codegen-ts, pypi:seampact-fastapi.";

        assert_eq!(
            with_short_ids(text, &packages()),
            "the target 'zod' and ts, fastapi."
        );
    }

    #[test]
    fn a_json_string_that_is_exactly_a_package_name_becomes_its_short_id() {
        let value = serde_json::json!({
            "use": "@seampact/codegen-ts",
            "uses": ["@seampact/codegen-zod", "@seampact/codegen-zod-extra", "other"],
            "note": "see @seampact/codegen-ts",
            "count": 1,
        });

        assert_eq!(
            with_short_ids_in_value(&value, &packages()),
            serde_json::json!({
                "use": "ts",
                "uses": ["zod", "@seampact/codegen-zod-extra", "other"],
                "note": "see @seampact/codegen-ts",
                "count": 1,
            })
        );
    }

    #[test]
    fn a_name_inside_a_longer_name_stays() {
        let text = "@seampact/codegen-zod-extra x@seampact/codegen-ts @seampact/codegen-zod/dist";

        assert_eq!(with_short_ids(text, &packages()), text);
    }

    #[test]
    fn a_short_id_text_is_unchanged() {
        let text = "the target 'zod' is not built";

        assert_eq!(with_short_ids(text, &packages()), text);
    }

    #[test]
    fn multibyte_text_around_a_name_is_kept() {
        let text = "é « @seampact/codegen-ts » ü";

        assert_eq!(with_short_ids(text, &packages()), "é « ts » ü");
    }

    #[test]
    fn a_case_is_a_family_case_by_the_name_of_its_directory() {
        let case = |path: &str| CliCase {
            path: path.to_owned(),
            directory: Utf8Path::new("x").to_owned(),
            steps: Vec::new(),
            form: crate::CliCaseForm::Steps,
            cache_directory: ".cache".to_owned(),
            allow_local: None,
        };

        assert!(case("cli/family-zod-tasks").is_family());
        assert!(!case("cli/generate-documents-app").is_family());
        assert!(!case("cli/not-family-zod").is_family());
    }

    #[test]
    fn a_case_is_a_native_case_by_the_name_of_its_directory() {
        let case = |path: &str| CliCase {
            path: path.to_owned(),
            directory: Utf8Path::new("x").to_owned(),
            steps: Vec::new(),
            form: crate::CliCaseForm::Steps,
            cache_directory: ".cache".to_owned(),
            allow_local: None,
        };

        assert!(case("cli/native-laravel-tasks").is_native());
        assert!(case("cli/native-laravel-tasks").names_first_party_target());
        assert!(case("cli/family-zod-tasks").names_first_party_target());
        assert!(!case("cli/family-zod-tasks").is_native());
        assert!(!case("cli/generate-documents-app").names_first_party_target());
        assert!(!case("cli/not-native-laravel").is_native());
    }
}
