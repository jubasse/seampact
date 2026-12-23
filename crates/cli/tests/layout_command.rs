//! `seampact layout` on an app with two Spring Boot entries, a `path` and a `maven` source and
//! listed documents, read from its file and from a JSON tree a build plugin hands over.

use std::fs;

use camino::Utf8Path;
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS, EXIT_USAGE};

mod common;

use common::{TestResult, empty_directory, run};

const APP_CONFIG: &str = r#"outDir: build/generated/seampact
sources:
  tasks:
    path: ./contract
  billing:
    maven: com.acme:billing-contract:1.4.0
  unused:
    path: ./other
targets:
  - id: tasks-server
    use: spring-boot
    apis: [tasks]
  - id: billing-server
    use: spring-boot
    out: billing
    apis: [billing]
openapi:
  tasks: docs/tasks.yaml
  billing:
    path: docs/billing.yaml
"#;

const DSL_TREE: &str = r#"{
  "outDir": "build/generated/seampact",
  "sources": {
    "tasks": { "path": "./contract" },
    "billing": { "maven": "com.acme:billing-contract:1.4.0" },
    "unused": { "path": "./other" }
  },
  "targets": [
    { "id": "tasks-server", "use": "spring-boot", "apis": ["tasks"] },
    { "id": "billing-server", "use": "spring-boot", "out": "billing", "apis": ["billing"] }
  ],
  "openapi": {
    "tasks": "docs/tasks.yaml",
    "billing": { "path": "docs/billing.yaml" }
  }
}"#;

const DSL_NAME: &str = "build.gradle.kts seampact { }";

/// The contract folders of the two `path` sources, each naming its api: only the first is read.
fn write_contracts(app: &Utf8Path) -> TestResult {
    for (folder, api) in [("contract", "tasks"), ("other", "other")] {
        fs::create_dir_all(app.join(folder))?;
        fs::write(
            app.join(folder).join("api.yaml"),
            format!("api:\n  name: {api}\n"),
        )?;
    }

    Ok(())
}

fn expected_layout(app: &Utf8Path) -> String {
    let template = r#"{"format":"seampact-layout/1","outDir":"APP/build/generated/seampact","allowLocal":true,"entries":[{"id":"tasks-server","use":"spring-boot","root":"APP/build/generated/seampact/tasks-server"},{"id":"billing-server","use":"spring-boot","root":"APP/build/generated/seampact/billing"}],"sources":[{"name":"tasks","path":"APP/contract"},{"name":"billing","maven":"com.acme:billing-contract:1.4.0"}],"documents":{"files":["APP/docs/.seampact-manifest.json","APP/docs/billing.yaml","APP/docs/tasks.yaml"],"directories":[]}}"#;

    format!("{}\n", template.replace("APP", app.as_str()))
}

#[test]
fn the_layout_of_a_config_file_names_what_the_run_reads_and_writes() -> TestResult {
    let (_guard, app) = empty_directory()?;

    write_contracts(&app)?;
    fs::write(app.join("seampact.config.yaml"), APP_CONFIG)?;

    let (exit, io) = run(&app, &["layout"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert_eq!(io.stdout, expected_layout(&app));

    Ok(())
}

#[test]
fn a_tree_handed_over_has_the_layout_of_the_same_file() -> TestResult {
    let (_guard, root) = empty_directory()?;
    let app = root.join("app");

    write_contracts(&app)?;
    fs::write(root.join("dsl.json"), DSL_TREE)?;

    let (exit, io) = run(
        &root,
        &[
            "layout",
            "--config",
            "dsl.json",
            "--app-directory",
            "app",
            "--config-name",
            DSL_NAME,
        ],
    )?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert_eq!(io.stdout, expected_layout(&app));

    Ok(())
}

#[test]
fn an_app_without_openapi_writes_its_documents_in_the_default_directory() -> TestResult {
    let (_guard, app) = empty_directory()?;
    let (without_openapi, _) = APP_CONFIG
        .split_once("openapi:")
        .ok_or("the config lists documents")?;

    fs::write(
        app.join("seampact.config.yaml"),
        format!("allowLocal: false\n{without_openapi}"),
    )?;

    let (exit, io) = run(&app, &["layout"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert!(
        io.stdout.contains(&format!(
            r#""documents":{{"files":[],"directories":["{app}/openapi"]}}"#
        )),
        "{}",
        io.stdout
    );
    assert!(io.stdout.contains(r#""allowLocal":false"#), "{}", io.stdout);

    Ok(())
}

#[test]
fn a_config_problem_is_printed_with_the_name_of_the_tree_and_no_layout() -> TestResult {
    let (_guard, root) = empty_directory()?;

    fs::write(root.join("dsl.json"), r#"{"sources": 5}"#)?;

    let (exit, io) = run(
        &root,
        &[
            "layout",
            "--config",
            "dsl.json",
            "--app-directory",
            "app",
            "--config-name",
            DSL_NAME,
        ],
    )?;

    assert_eq!(exit, EXIT_REFUSED);
    assert_eq!(io.stdout, "");
    assert!(io.stderr.contains(DSL_NAME), "{}", io.stderr);

    Ok(())
}

#[test]
fn a_root_config_and_an_option_of_generate_are_refused() -> TestResult {
    let (_guard, root) = empty_directory()?;

    fs::create_dir(root.join("app"))?;
    fs::write(root.join("app/seampact.config.yaml"), APP_CONFIG)?;
    fs::write(root.join("seampact.config.yaml"), "apps: [app]\n")?;

    let (root_exit, root_io) = run(&root, &["layout"])?;

    assert_eq!(root_exit, EXIT_REFUSED, "{}", root_io.stdout);
    assert!(
        root_io.stderr.contains("cli.layout.root"),
        "{}",
        root_io.stderr
    );

    let (usage_exit, _) = run(&root, &["layout", "--bundle-directory", "billing=x"])?;

    assert_eq!(usage_exit, EXIT_USAGE);

    Ok(())
}
