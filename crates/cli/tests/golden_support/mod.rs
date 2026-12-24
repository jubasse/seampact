//! The flow every pack golden shares: a contract named `<api>.api.yaml` (so the oracle does not take
//! the fixture for a contract of its own), its config and its pack are copied into a scratch
//! directory, compiled and generated, and the IR, the OpenAPI documents and the generated tree are
//! compared with the `expected` directory of the fixture, which a golden's update variable rewrites.

use seampact_oracle::install_php_packages;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};

use crate::common::{TestResult, empty_directory, run};

const PACKS_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/packs");
const OWN_PACK_DIRECTORY: &str = "pack";
const INPUT_FILES: [&str; 2] = ["seampact.config.yaml", "composer.json"];
const COMPILED_DIRECTORIES: [&str; 2] = ["ir", "openapi"];
const GENERATED_DIRECTORY: &str = "Generated";
const VERSION_PLACEHOLDER: &str = "{version}";

type FileTexts = BTreeMap<String, String>;

pub struct PackGolden {
    /// The fixture directory: the contract, the inputs and `expected`.
    pub fixture: &'static str,
    /// The pack's directory name under `packages/packs`, installed as `@seampact/<pack>`; a `pack` directory of the
    /// fixture replaces it.
    pub pack: &'static str,
    /// The api name: the fixture holds `<api>.api.yaml`, compiled as `<api>/api.yaml`.
    pub api: &'static str,
    /// The environment variable that rewrites `expected` instead of comparing with it.
    pub update_variable: &'static str,
}

impl PackGolden {
    pub fn check(&self) -> TestResult {
        let fixture = Utf8PathBuf::from(self.fixture);
        let (_guard, root) = empty_directory()?;

        fs::create_dir_all(root.join(self.api))?;
        fs::copy(
            fixture.join(format!("{}.api.yaml", self.api)),
            root.join(self.api).join("api.yaml"),
        )?;
        copy_directory(
            &self.pack_source(&fixture),
            &root.join("node_modules/@seampact").join(self.pack),
        )?;

        for name in INPUT_FILES {
            fs::copy(fixture.join(name), root.join(name))?;
        }

        install_php_packages(&root)?;

        let (compile_exit, compile_io) = run(&root, &["compile", "--out", "ir"])?;
        let (generate_exit, generate_io) = run(&root, &["generate"])?;

        assert_eq!(compile_exit, 0, "{}", compile_io.stderr);
        assert_eq!(generate_exit, 0, "{}", generate_io.stderr);

        let produced = produced_files(&root)?;
        let expected_directory = fixture.join("expected");

        if std::env::var_os(self.update_variable).is_some() {
            return write_expected(&expected_directory, &produced);
        }

        self.assert_matches(&expected_directory, &produced)
    }

    // The pack of the fixture's own `pack` directory when it has one (a pack version ahead of the published
    // one), else the published pack.
    fn pack_source(&self, fixture: &Utf8Path) -> Utf8PathBuf {
        let own = fixture.join(OWN_PACK_DIRECTORY);

        if own.exists() {
            return own;
        }

        Utf8PathBuf::from(PACKS_DIRECTORY).join(self.pack)
    }

    fn assert_matches(&self, expected_directory: &Utf8Path, produced: &FileTexts) -> TestResult {
        let update_variable = self.update_variable;
        let mut expected = FileTexts::new();

        read_files(expected_directory, expected_directory, &mut expected)?;

        assert_eq!(
            produced.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "the files differ; rerun with {update_variable}=1 to rewrite them"
        );

        for (path, text) in produced {
            let expected_text = expected
                .get(path)
                .ok_or("a produced file is not expected")?;

            assert!(
                same_content(path, text, expected_text)?,
                "{path} differs; rerun with {update_variable}=1 to rewrite it"
            );
        }

        Ok(())
    }
}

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
