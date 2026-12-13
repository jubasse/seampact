//! How the file of a bundle or source failure is named from the project root.

use camino::Utf8Path;
use seampact_cli_config::{display_file_in, display_path};

/// Where the relative files of a group of failures live, for naming them from the project root.
#[derive(Debug, Clone, Copy)]
pub struct FailureFiles<'paths> {
    project_directory: &'paths Utf8Path,
    inner_directory_name: &'paths str,
}

impl<'paths> FailureFiles<'paths> {
    /// Files inside a fetched bundle: a relative file shows as `<bundle_name>/<file>`.
    #[must_use]
    pub fn in_bundle(project_directory: &'paths Utf8Path, bundle_name: &'paths str) -> Self {
        Self {
            project_directory,
            inner_directory_name: bundle_name,
        }
    }

    /// Files inside a source directory, shown by `directory_name` from the project root.
    #[must_use]
    pub fn in_source(project_directory: &'paths Utf8Path, directory_name: &'paths str) -> Self {
        Self {
            project_directory,
            inner_directory_name: directory_name,
        }
    }

    /// `file` named from the project root: a relative file from its group's directory, an
    /// absolute one from the project directory when it lies below it, else as given.
    #[must_use]
    pub fn name_of(&self, file: &str) -> String {
        let path = Utf8Path::new(file);

        if path.is_absolute() {
            return display_path(self.project_directory, path);
        }

        display_file_in(self.inner_directory_name, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_file_shows_under_the_bundle_name_and_an_absolute_one_from_the_project() {
        let project = Utf8Path::new("/work/app");
        let files = FailureFiles::in_bundle(project, "shop");

        assert_eq!(files.name_of("sources/api.yaml"), "shop/sources/api.yaml");
        assert_eq!(
            files.name_of("/work/app/node_modules/shop/package.json"),
            "node_modules/shop/package.json"
        );
        assert_eq!(files.name_of("/cache/a/b.json"), "/cache/a/b.json");
    }

    #[test]
    fn a_file_of_the_project_root_source_shows_as_it_is() {
        let files = FailureFiles::in_source(Utf8Path::new("/work/app"), ".");

        assert_eq!(files.name_of("api.yaml"), "api.yaml");
    }
}
