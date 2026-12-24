//! Which apis keep their IR when the link pass or finalize reports an error.

use std::error::Error;

use camino::Utf8PathBuf;
use indexmap::IndexMap;
use seampact_compiler::{PipelineOptions, PipelineResult, compile_workspace};
use seampact_load::{FsReader, LoadOptions, LoadReader, MemoryReader};

fn compile(reader: &dyn LoadReader) -> Result<PipelineResult, Box<dyn Error>> {
    let no_imports = IndexMap::new();
    let result = compile_workspace(&PipelineOptions {
        load: LoadOptions {
            reader,
            entry: "workspace.yaml",
        },
        imports: &no_imports,
    })?;

    Ok(result)
}

/// Each api with the rules it reported and whether it kept its IR.
fn outcomes(result: &PipelineResult) -> Vec<(&str, Vec<String>, bool)> {
    result
        .apis
        .iter()
        .map(|api| {
            let rules = api
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.rule.to_string())
                .collect();

            (api.api.as_str(), rules, api.ir.is_some())
        })
        .collect()
}

#[test]
fn a_link_error_stops_finalize_for_every_api() -> Result<(), Box<dyn Error>> {
    let directory = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/rules/link-relay-superset");
    let result = compile(&FsReader::new(&directory)?)?;

    assert_eq!(
        outcomes(&result),
        [
            ("tasks", vec![], false),
            (
                "svc",
                vec!["seampact/link/relay-superset".to_owned()],
                false
            ),
        ]
    );

    Ok(())
}

const WORKSPACE: &str =
    "workspace:\n  apis:\n    clean: ./clean.yaml\n    colliding: ./colliding.yaml\n";
const CLEAN: &str = "api: { name: clean, version: 1 }\n";
const COLLIDING: &str = "api: { name: colliding, version: 1 }
conventions:
  errors:
    every: [Note]
errors:
  Note: { status: 409, title: Taken }
schemas:
  Note: { type: object, required: [noteId], properties: { noteId: { type: string } } }
surfaces:
  app:
    prefix: /notes
    access: { public: \"Anyone gets a note.\" }
    routes:
      notes:
        kind: collection
        id: { noteId: { type: string } }
        item: Note
        ops:
          get: {}
";

#[test]
fn a_finalize_error_drops_the_ir_of_its_api_only() -> Result<(), Box<dyn Error>> {
    let reader = MemoryReader::new(
        [
            ("workspace.yaml", WORKSPACE),
            ("clean.yaml", CLEAN),
            ("colliding.yaml", COLLIDING),
        ]
        .map(|(file, text)| (file.to_owned(), text.to_owned())),
    );
    let result = compile(&reader)?;

    assert_eq!(
        outcomes(&result),
        [
            ("clean", vec![], true),
            (
                "colliding",
                vec!["seampact/finalize/id-collision".to_owned()],
                false
            ),
        ]
    );

    Ok(())
}
