//! What each app of a root contributes to a merged document.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use seampact_cli_config::{
    MergedApp, MergedContribution, OperationsFilter, ReadRootConfigOutcome, plan_merged_documents,
    read_root_config,
};
use support::{read_config, read_tree_app, write_tree};

const ROOT: &str = "apps: [api, billing, web]
openapi:
  platform: { path: openapi/platform.yaml }
";

const SERVER_AND_CLIENT_APP: &str = "sources:
  own: { path: ./contracts }
targets:
  - id: server
    use: server-target
    api: tasks
    document: public
    operations: { exclude: [admin] }
  - id: client
    use: client-target
    api: tasks
";

const OPENAPI_ONLY_APP: &str = "openapi:
  billing: openapi/billing.yaml
  tasks: { full: openapi/tasks.yaml }
";

const CLIENT_APP: &str = "sources:
  own: { path: ./contracts }
targets:
  - id: client
    use: client-target
    api: tasks
openapi:
  tasks: { public: openapi/tasks.yaml }
";

#[test]
fn a_merged_document_takes_server_entries_and_openapi_only_apps_and_no_client_app() {
    let (_directory, root) = write_tree(&[
        ("seampact.config.yaml", ROOT),
        ("api/seampact.config.yaml", SERVER_AND_CLIENT_APP),
        ("billing/seampact.config.yaml", OPENAPI_ONLY_APP),
        ("web/seampact.config.yaml", CLIENT_APP),
    ]);
    let ReadRootConfigOutcome::Read(root_config) =
        read_root_config(&root.join("seampact.config.yaml"), "seampact.config.yaml")
            .expect("a readable tree")
    else {
        panic!("a valid root");
    };

    let configs =
        ["api", "billing", "web"].map(|name| (name, read_config(read_tree_app(&root, name))));
    let apps: Vec<MergedApp<'_>> = configs
        .iter()
        .map(|(name, config)| MergedApp {
            name,
            config,
            // `generate` passes the entries whose target serves an api.
            server_entries: config
                .entries
                .iter()
                .map(|entry| &entry.settings)
                .filter(|settings| settings.use_name == "server-target")
                .collect(),
        })
        .collect();

    let documents = plan_merged_documents(&root_config, &apps).expect("a plan");

    let server_contribution = MergedContribution {
        app: "api".to_owned(),
        api: "tasks".to_owned(),
        entry: Some("server".to_owned()),
        document: Some("public".to_owned()),
        operations: Some(OperationsFilter {
            include: None,
            exclude: Some(vec!["admin".to_owned()]),
        }),
    };
    let listed_contribution = |api: &str, document: Option<&str>| MergedContribution {
        app: "billing".to_owned(),
        api: api.to_owned(),
        entry: None,
        document: document.map(str::to_owned),
        operations: None,
    };

    assert_eq!(documents.len(), 1);
    assert_eq!(
        documents[0].contributions,
        [
            server_contribution,
            listed_contribution("billing", None),
            listed_contribution("tasks", Some("full")),
        ]
    );
}
