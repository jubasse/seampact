//! How a file path is named in a diagnostic: relative to the project root, with `/` separators.

use camino::{Utf8Path, Utf8PathBuf};
use seampact_paths::node_path;

/// The name of the current directory, shown for a directory that is the project root itself.
const PROJECT_ROOT_NAME: &str = ".";

/// The project root of an app config: the directory holding `config_file`.
#[must_use]
pub fn project_directory(config_file: &Utf8Path) -> Utf8PathBuf {
    node_path::dirname(config_file)
}

/// `file` relative to `base` with `/` separators when it lies below `base`, else `file` as given.
#[must_use]
pub fn display_path(base: &Utf8Path, file: &Utf8Path) -> String {
    let resolved_base = node_path::resolve(base, ".");
    let resolved_file = node_path::resolve(&resolved_base, file.as_str());

    match resolved_file.strip_prefix(&resolved_base) {
        Ok(inside) if !inside.as_str().is_empty() => {
            let segments: Vec<&str> = inside
                .components()
                .map(|component| component.as_str())
                .collect();

            segments.join("/")
        }
        Ok(_) | Err(_) => file.as_str().to_owned(),
    }
}

/// [`display_path`] of a directory, `.` when it is `base` itself.
#[must_use]
pub fn display_directory(base: &Utf8Path, directory: &Utf8Path) -> String {
    let resolved_base = node_path::resolve(base, ".");

    if node_path::resolve(&resolved_base, directory.as_str()) == resolved_base {
        return PROJECT_ROOT_NAME.to_owned();
    }

    display_path(base, directory)
}

/// `file`, a path inside the directory named `directory_name` by [`display_directory`], named
/// from the project root.
#[must_use]
pub fn display_file_in(directory_name: &str, file: &str) -> String {
    node_path::join(Utf8Path::new(directory_name), Utf8Path::new(file)).into_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_below_the_directory_shows_relative_and_any_other_shows_whole() {
        let cwd = Utf8Path::new("/work/app");
        let cases = [
            ("/work/app/seampact.config.yaml", "seampact.config.yaml"),
            ("/work/app/a/b.yaml", "a/b.yaml"),
            ("/work/app", "/work/app"),
            ("/work/other/b.yaml", "/work/other/b.yaml"),
            ("/work/app2/b.yaml", "/work/app2/b.yaml"),
            ("/work/app/../x.yaml", "/work/app/../x.yaml"),
        ];

        for (file, expected) in cases {
            assert_eq!(display_path(cwd, Utf8Path::new(file)), expected, "{file}");
        }
    }

    #[test]
    fn a_directory_shows_dot_for_the_root_and_its_files_follow_it() {
        let root = Utf8Path::new("/work/app");

        assert_eq!(display_directory(root, Utf8Path::new("/work/app")), ".");
        assert_eq!(
            display_directory(root, Utf8Path::new("/work/app/./contract")),
            "contract"
        );
        assert_eq!(display_file_in(".", "api.yaml"), "api.yaml");
        assert_eq!(display_file_in("contract", "api.yaml"), "contract/api.yaml");
        assert_eq!(display_file_in("contract", "../x.yaml"), "x.yaml");
    }
}
