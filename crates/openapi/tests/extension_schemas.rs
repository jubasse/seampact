//! The `x-seampact-*` values of the recorded documents against the published extension schemas.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use jsonschema::Validator;
use seampact_openapi::ExtensionName;
use seampact_oracle::yaml_to_json;
use serde_json::Value;

const EXTENSION_PREFIX: &str = "x-seampact-";

const EXTENSION_SCHEMA_DIRECTORY: &str = "schemas/extensions";

/// One extension member of a recorded document.
struct ExtensionMember {
    document: PathBuf,
    pointer: String,
    name: String,
    value: Value,
}

#[test]
fn every_extension_value_of_the_recorded_documents_matches_its_schema() -> Result<(), Box<dyn Error>>
{
    let validators = validators_by_name()?;
    let mut failures = Vec::new();

    for member in recorded_extension_members()? {
        let location = format!("{}#{}", member.document.display(), member.pointer);

        let Some(validator) = validators.get(member.name.as_str()) else {
            failures.push(format!("{location}: no schema"));
            continue;
        };

        failures.extend(
            validator
                .iter_errors(&member.value)
                .map(|error| format!("{location}{}: {error}", error.instance_path())),
        );
    }

    assert_eq!(failures, Vec::<String>::new());

    Ok(())
}

#[test]
fn every_extension_schema_has_a_name_and_a_recorded_value() -> Result<(), Box<dyn Error>> {
    let named: BTreeSet<String> = ExtensionName::ALL
        .iter()
        .map(|name| name.schema_path())
        .collect();
    let mut published = BTreeSet::new();

    for entry in fs::read_dir(crate_directory().join(EXTENSION_SCHEMA_DIRECTORY))? {
        let file_name = entry?.file_name();

        published.insert(format!(
            "{EXTENSION_SCHEMA_DIRECTORY}/{}",
            file_name.to_string_lossy()
        ));
    }

    let recorded: BTreeSet<String> = recorded_extension_members()?
        .into_iter()
        .map(|member| member.name)
        .collect();
    let unused: Vec<&str> = ExtensionName::ALL
        .iter()
        .map(|name| name.as_str())
        .filter(|name| !recorded.contains(*name))
        .collect();

    assert_eq!(published, named);
    assert_eq!(unused, Vec::<&str>::new());

    Ok(())
}

fn validators_by_name() -> Result<BTreeMap<&'static str, Validator>, Box<dyn Error>> {
    let mut validators = BTreeMap::new();

    for name in ExtensionName::ALL {
        let text = fs::read_to_string(crate_directory().join(name.schema_path()))?;
        let schema: Value = serde_json::from_str(&text)?;

        validators.insert(name.as_str(), jsonschema::validator_for(&schema)?);
    }

    Ok(validators)
}

/// The extension members of every recorded YAML document.
fn recorded_extension_members() -> Result<Vec<ExtensionMember>, Box<dyn Error>> {
    let recorded_directory = crate_directory().join("../../fixtures/expected");
    let mut members = Vec::new();

    for path in yaml_files_below(&recorded_directory)? {
        let text = fs::read_to_string(&path)?;

        if !text.contains(EXTENSION_PREFIX) {
            continue;
        }

        let document =
            yaml_to_json(&text).map_err(|problem| format!("{}: {problem}", path.display()))?;

        collect_members(&path, "", &document, &mut members);
    }

    Ok(members)
}

fn collect_members(
    document: &Path,
    pointer: &str,
    value: &Value,
    members: &mut Vec<ExtensionMember>,
) {
    match value {
        Value::Object(object) => {
            for (key, member_value) in object {
                let member_pointer =
                    format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"));

                if let Some(name) = key.strip_prefix(EXTENSION_PREFIX) {
                    members.push(ExtensionMember {
                        document: document.to_owned(),
                        pointer: member_pointer.clone(),
                        name: name.to_owned(),
                        value: member_value.clone(),
                    });
                }

                collect_members(document, &member_pointer, member_value, members);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                collect_members(document, &format!("{pointer}/{index}"), item, members);
            }
        }
        _ => {}
    }
}

fn yaml_files_below(directory: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();

    for entry in fs::read_dir(directory)? {
        let path = entry?.path();

        if path.is_dir() {
            files.extend(yaml_files_below(&path)?);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "yaml")
        {
            files.push(path);
        }
    }

    files.sort();

    Ok(files)
}

fn crate_directory() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
