//! The specifier style of the msw mocks' relative imports.

use seampact_gen_msw::MSW;
use seampact_target::{
    ArtefactSet, GenerateRequest, Generator, ImportSpecifierStyle, LinkKind, LinkSet,
};
use seampact_target_testing::{TestResult, reference_ir, types_link};

#[test]
fn every_relative_import_is_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, types_link(&ir, None)?);

    let artefacts = ArtefactSet::new(["handlers".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_links(&links)
        .with_artefacts(&artefacts)
        .with_import_specifiers(Some(ImportSpecifierStyle::Extensionless));
    let generated = Generator::generate(&MSW, &request).map_err(|failure| failure.to_string())?;

    assert_ne!(generated.files, []);

    for file in &generated.files {
        assert!(!file.contents.contains(".js\""), "{}", file.path);
    }

    Ok(())
}
