//! The golden of `@seampact/pack-laravel`: a notes contract that binds nothing for a schema-invalid
//! input compiles, documents and generates for the Laravel target, so the pack's 422 body, whose
//! `errors` member is a map, is written. The files under `fixtures/pack-laravel-422/expected` are
//! the compiled IR, the OpenAPI document and the generated PHP; `UPDATE_PACK_LARAVEL_GOLDEN=1`
//! rewrites them.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};

mod common;

use common::{TestResult, empty_directory, run};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/pack-laravel-422"
);
const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/packs/pack-laravel"
);
const UPDATE_VARIABLE: &str = "UPDATE_PACK_LARAVEL_GOLDEN";
const INPUT_FILES: [&str; 2] = ["seampact.config.yaml", "composer.json"];
const COMPILED_DIRECTORIES: [&str; 2] = ["ir", "openapi"];
const GENERATED_DIRECTORY: &str = "Generated";
const VERSION_PLACEHOLDER: &str = "{version}";

type FileTexts = BTreeMap<String, String>;

fn copy_directory(from: &Utf8Path, to: &Utf8Path) -> TestResult {
    fs::create_dir_all(to)?;

    for entry in from.read_dir_utf8()? {
        let entry = entry?;
        let target = to.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_directory(entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }

    Ok(())
}

// Every file under `directory`, keyed by its path below `base`; the generator's version is a
// placeholder so a release stamp moves nothing, and the manifests (which hash the version) are left.
fn read_files(base: &Utf8Path, directory: &Utf8Path, files: &mut FileTexts) -> TestResult {
    if !directory.exists() {
        return Ok(());
    }

    for entry in directory.read_dir_utf8()? {
        let entry = entry?;

        if entry.file_type()?.is_dir() {
            read_files(base, entry.path(), files)?;

            continue;
        }

        if entry.file_name().ends_with("manifest.json") {
            continue;
        }

        let text = fs::read_to_string(entry.path())?
            .replace(env!("CARGO_PKG_VERSION"), VERSION_PLACEHOLDER);

        files.insert(entry.path().strip_prefix(base)?.to_string(), text);
    }

    Ok(())
}

fn produced_files(root: &Utf8Path) -> Result<FileTexts, Box<dyn std::error::Error>> {
    let mut files = FileTexts::new();

    for directory in COMPILED_DIRECTORIES.iter().chain(&[GENERATED_DIRECTORY]) {
        read_files(root, &root.join(directory), &mut files)?;
    }

    Ok(files)
}

fn write_expected(expected: &Utf8Path, produced: &FileTexts) -> TestResult {
    if expected.exists() {
        fs::remove_dir_all(expected)?;
    }

    for (path, text) in produced {
        let file = expected.join(path);

        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(file, text)?;
    }

    Ok(())
}

#[test]
fn the_laravel_pack_writes_its_422_body_with_a_map_for_the_errors() -> TestResult {
    let fixture = Utf8PathBuf::from(FIXTURE);
    let (_guard, root) = empty_directory()?;

    // Named apart from `api.yaml` so the oracle does not take the fixture for a contract of its own.
    fs::create_dir_all(root.join("notes"))?;
    fs::copy(fixture.join("notes.api.yaml"), root.join("notes/api.yaml"))?;
    copy_directory(
        Utf8Path::new(PACK),
        &root.join("node_modules/@seampact/pack-laravel"),
    )?;

    for name in INPUT_FILES {
        fs::copy(fixture.join(name), root.join(name))?;
    }

    let (compile_exit, compile_io) = run(&root, &["compile", "--out", "ir"])?;
    let (generate_exit, generate_io) = run(&root, &["generate"])?;

    assert_eq!(compile_exit, 0, "{}", compile_io.stderr);
    assert_eq!(generate_exit, 0, "{}", generate_io.stderr);

    let produced = produced_files(&root)?;
    let expected_directory = fixture.join("expected");

    if std::env::var_os(UPDATE_VARIABLE).is_some() {
        return write_expected(&expected_directory, &produced);
    }

    let mut expected = FileTexts::new();

    read_files(&expected_directory, &expected_directory, &mut expected)?;

    assert_eq!(
        produced.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "the files differ; rerun with {UPDATE_VARIABLE}=1 to rewrite them"
    );

    for (path, text) in &produced {
        let expected_text = expected
            .get(path)
            .ok_or("a produced file is not expected")?;

        assert!(
            same_content(path, text, expected_text)?,
            "{path} differs; rerun with {UPDATE_VARIABLE}=1 to rewrite it"
        );
    }

    Ok(())
}

// A JSON file compares as a value: the committed copy is formatted by the repository's formatter.
fn same_content(
    path: &str,
    produced: &str,
    expected: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    if !Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return Ok(produced == expected);
    }

    let produced_value: serde_json::Value = serde_json::from_str(produced)?;
    let expected_value: serde_json::Value = serde_json::from_str(expected)?;

    Ok(produced_value == expected_value)
}
