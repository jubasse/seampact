//! How the side table names the files of a pack package, wherever the package manager put it.

use std::error::Error;

use indexmap::IndexMap;
use seampact_compiler::{PipelineOptions, compile_workspace};
use seampact_load::{LoadOptions, MemoryReader};

const WORKSPACE_PACKAGE: (&str, &str) = (
    "package.json",
    r#"{"name":"@acme/contract","version":"3.1.0"}"#,
);
const API: (&str, &str) = (
    "api.yaml",
    "api: { name: t, version: 1 }\npacks: ['@acme/pack-a']\n",
);
const PACK_PACKAGE: (&str, &str) = (
    "node_modules/@acme/pack-a/package.json",
    r#"{"name":"@acme/pack-a","version":"1.2.0","seampact":{"role":"pack","pack":"lib/pack.yaml"}}"#,
);
const PACK: (&str, &str) = (
    "node_modules/@acme/pack-a/lib/pack.yaml",
    "pack: { name: '@acme/pack-a', version: 1.2.0 }\nrights:\n  r.one: {}\nconventions:\n  paging: { default: cursor }\n",
);
const EXTENDING_PACK: (&str, &str) = (
    "node_modules/@acme/pack-a/lib/pack.yaml",
    "pack: { name: '@acme/pack-a', version: 1.2.0, extends: ['./base.yaml'] }\n",
);
const BASE_PACK: (&str, &str) = (
    "node_modules/@acme/pack-a/lib/base.yaml",
    "pack: { name: 'house:base', version: 0.1.0 }\nconventions:\n  paging: { default: cursor }\n",
);

/// Where the package manager installed the pack: in the workspace, or hoisted above it.
const INSTALL_ROOTS: [&str; 2] = ["", "../"];

/// The sorted side table files of the origins of `layer`, the pack files moved below `install_root`.
fn side_table_files(
    files: &[(&str, &str)],
    install_root: &str,
    layer: &str,
) -> Result<Vec<String>, Box<dyn Error>> {
    let reader = MemoryReader::new(files.iter().map(|(file, text)| {
        let root = if file.starts_with("node_modules/") {
            install_root
        } else {
            ""
        };

        (format!("{root}{file}"), (*text).to_owned())
    }));
    let no_imports = IndexMap::new();
    let result = compile_workspace(&PipelineOptions {
        load: LoadOptions {
            reader: &reader,
            entry: "api.yaml",
        },
        imports: &no_imports,
    })?;

    assert_eq!(result.diagnostics, Vec::new(), "root {install_root:?}");

    let side_table = result
        .apis
        .first()
        .and_then(|api| api.source_map.as_ref())
        .ok_or("no side table")?;
    let head = format!("{layer}#");
    let mut files: Vec<String> = side_table
        .locations
        .iter()
        .filter(|(key, _)| key.starts_with(&head))
        .map(|(_, location)| location.file.clone())
        .collect();

    files.sort();

    Ok(files)
}

#[test]
fn a_pack_installed_in_the_workspace_and_one_hoisted_above_it_give_the_same_side_table()
-> Result<(), Box<dyn Error>> {
    let contract = [WORKSPACE_PACKAGE, API, PACK_PACKAGE, PACK];
    let [inside, above] =
        INSTALL_ROOTS.map(|root| side_table_files(&contract, root, "pack:@acme/pack-a"));
    let (inside, above) = (inside?, above?);

    assert_ne!(inside.len(), 0);
    assert!(
        inside
            .iter()
            .all(|file| file == ".packs/@acme/pack-a@1.2.0/lib/pack.yaml"),
        "{inside:?}"
    );
    assert_eq!(above, inside);

    Ok(())
}

#[test]
fn a_path_pack_inside_a_package_pack_is_named_in_its_package() -> Result<(), Box<dyn Error>> {
    let contract = [
        WORKSPACE_PACKAGE,
        API,
        PACK_PACKAGE,
        EXTENDING_PACK,
        BASE_PACK,
    ];

    for root in INSTALL_ROOTS {
        let files = side_table_files(&contract, root, "pack:house:base")?;

        assert!(
            files
                .iter()
                .any(|file| file == ".packs/@acme/pack-a@1.2.0/lib/base.yaml"),
            "root {root:?}: {files:?}"
        );
    }

    Ok(())
}
