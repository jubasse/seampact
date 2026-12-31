//! The binary writes the same bytes for every PHP, Java and Python target whatever the time zone and
//! the locale of the machine.

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;

use camino::Utf8Path;
use seampact_oracle::install_php_packages;

mod common;

use common::{TestResult, copy_directory, empty_directory, read_file_bytes};

const REFERENCE_CONTRACT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/reference");
const OUT_DIRECTORY: &str = "app/Generated";

const APP_CONFIG: &str = r"outDir: app/Generated
openapi: none
sources:
  contract: { path: ./contract }
targets:
  - { id: laravel, use: laravel, out: laravel, api: tasks }
  - { id: symfony, use: symfony, out: symfony, api: tasks }
  - { id: api-platform, use: api-platform, out: platform, api: tasks }
  - { id: spring-boot, use: spring-boot, out: spring-boot, api: tasks, options: { package: com.example.api } }
  - { id: fastapi, use: fastapi, out: fastapi, api: tasks }
  - { id: drf, use: drf, out: drf, api: tasks }
  - { id: ninja, use: ninja, out: ninja, api: tasks }
";

/// Each entry's output directory and the extension of its sources.
const ENTRY_SOURCES: [(&str, &str); 7] = [
    ("laravel/", ".php"),
    ("symfony/", ".php"),
    ("platform/", ".php"),
    ("spring-boot/", ".java"),
    ("fastapi/", ".py"),
    ("drf/", ".py"),
    ("ninja/", ".py"),
];

const FIRST_ENVIRONMENT: [(&str, &str); 3] = [("TZ", "UTC"), ("LANG", "C"), ("LC_ALL", "C")];
const SECOND_ENVIRONMENT: [(&str, &str); 3] = [
    ("TZ", "Pacific/Kiritimati"),
    ("LANG", "tr_TR.UTF-8"),
    ("LC_ALL", "tr_TR.UTF-8"),
];

/// Every file a `generate` of a fresh app writes under `environment`.
fn generate_under(
    environment: &[(&str, &str)],
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
    let (_guard, app) = empty_directory()?;

    copy_directory(Utf8Path::new(REFERENCE_CONTRACT), &app.join("contract"))?;
    fs::write(app.join("seampact.config.yaml"), APP_CONFIG)?;
    install_php_packages(&app)?;

    let output = Command::new(env!("CARGO_BIN_EXE_seampact"))
        .arg("generate")
        .current_dir(&app)
        .envs(environment.iter().copied())
        .output()?;

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut files = BTreeMap::new();

    read_file_bytes(
        &app.join(OUT_DIRECTORY),
        &app.join(OUT_DIRECTORY),
        &mut files,
    )?;

    Ok(files)
}

#[test]
fn another_time_zone_and_locale_give_the_same_bytes() -> TestResult {
    let first = generate_under(&FIRST_ENVIRONMENT)?;
    let second = generate_under(&SECOND_ENVIRONMENT)?;

    for (directory, extension) in ENTRY_SOURCES {
        assert!(
            first
                .keys()
                .any(|path| path.starts_with(directory) && path.ends_with(extension)),
            "no {extension} file below {directory}: {:?}",
            first.keys().collect::<Vec<_>>()
        );
    }

    assert_eq!(
        first.keys().collect::<Vec<_>>(),
        second.keys().collect::<Vec<_>>()
    );

    for (path, bytes) in &first {
        assert!(second.get(path) == Some(bytes), "{path} differs");
    }

    Ok(())
}
