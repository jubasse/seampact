//! The class-validator runtime, copied as is at the root of the generated tree: the contract
//! constraints the decorators lack, the strict validation options and the Standard Schema adapter
//! over a decorated DTO class.

use seampact_family_typescript::copied_module_source;
use seampact_target::GeneratedFile;
use seampact_target::ImportSpecifierStyle;

/// The runtime modules, by file name in name order, as the package keeps them.
const RUNTIME_SOURCES: [(&str, &str); 3] = [
    (
        "class-validator-schema.ts",
        include_str!(
            "../../../packages/targets/codegen-class-validator/validator-runtime/class-validator-schema.ts"
        ),
    ),
    (
        "constraints.ts",
        include_str!(
            "../../../packages/targets/codegen-class-validator/validator-runtime/constraints.ts"
        ),
    ),
    (
        "validation-options.ts",
        include_str!(
            "../../../packages/targets/codegen-class-validator/validator-runtime/validation-options.ts"
        ),
    ),
];

/// The files of the copied runtime.
#[must_use]
pub fn validator_runtime_files(style: ImportSpecifierStyle) -> Vec<GeneratedFile> {
    RUNTIME_SOURCES
        .iter()
        .map(|(name, contents)| GeneratedFile {
            path: (*name).to_owned(),
            contents: copied_module_source(contents, style),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNTIME_DIRECTORY: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/targets/codegen-class-validator/validator-runtime"
    );

    #[test]
    fn the_runtime_is_every_ts_module_of_the_package_in_name_order() {
        let copied: Vec<String> = validator_runtime_files(ImportSpecifierStyle::Js)
            .into_iter()
            .map(|file| file.path)
            .collect();
        let mut on_disk: Vec<String> = std::fs::read_dir(RUNTIME_DIRECTORY)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| {
                std::path::Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension == "ts")
            })
            .collect();

        on_disk.sort();

        assert_eq!(copied, on_disk);
    }
}
