//! The specifier style of the class-validator files' relative imports, the copied runtime's
//! included.

use seampact_gen_class_validator::CLASS_VALIDATOR;
use seampact_target::{ArtefactSet, GenerateRequest, Generator, ImportSpecifierStyle};
use seampact_target_testing::{TestResult, reference_ir};

#[test]
fn every_relative_import_is_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir("tasks")?;
    let artefacts = ArtefactSet::new(["validators".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_artefacts(&artefacts)
        .with_import_specifiers(Some(ImportSpecifierStyle::Extensionless));
    let generated =
        Generator::generate(&CLASS_VALIDATOR, &request).map_err(|failure| failure.to_string())?;

    assert_ne!(generated.files, []);

    for file in &generated.files {
        assert!(!file.contents.contains(".js\""), "{}", file.path);
    }

    Ok(())
}
