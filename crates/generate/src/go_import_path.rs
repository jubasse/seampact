//! The import path of a Go output directory, read from the `go.mod` that covers it.

use camino::Utf8Path;
use seampact_cli_config::{CliProblem, GoModule, GoModuleError, located_problem};

use crate::psr4_namespaces::segments_below;

const MODULE_MISSING_CODE: &str = "config.go.module-missing";

const MODULE_UNREADABLE_CODE: &str = "config.go.module-unreadable";

const IMPORT_PATH_INVALID_CODE: &str = "config.go.import-path-invalid";

const OUTPUT_IGNORED_CODE: &str = "config.go.output-ignored";

/// The punctuation go accepts in an element of an import path, beside ASCII letters and digits.
const IMPORT_PATH_PUNCTUATION: &str = "-._~+";

/// What a package directory cannot start with, though an element above it can.
const REFUSED_DIRECTORY_STARTS: [char; 3] = ['-', '~', '+'];

/// The names Windows keeps for devices, which go refuses on every system, whatever the extension.
const WINDOWS_DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Where an output directory sits in its Go module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoPlace {
    /// The path a Go file imports the directory by.
    pub(crate) import_path: String,
    /// The directory below the one of `go.mod`, written with `/`; empty for that one.
    pub(crate) path_below_module: String,
}

/// The place of `directory`, which need not exist, in its Go module.
///
/// # Errors
///
/// The boxed [`CliProblem`] that refuses the directory, located at `location`: no `go.mod` covers
/// it, that file cannot be read or has an `ignore` line for it, or go does not accept its import
/// path.
pub(crate) fn go_place_of(
    directory: &Utf8Path,
    location: &str,
) -> Result<GoPlace, Box<CliProblem>> {
    let module = match GoModule::covering(directory) {
        Ok(Some(module)) => module,
        Ok(None) => return Err(Box::new(module_missing_problem(directory, location))),
        Err(error) => {
            return Err(Box::new(module_unreadable_problem(
                directory, &error, location,
            )));
        }
    };

    let elements = segments_below(module.directory(), directory);

    if let Some(element) = refused_element(&elements) {
        return Err(Box::new(import_path_problem(directory, element, location)));
    }

    let path_below_module = elements.join("/");

    if let Some(line) = module.ignore_line_of(&path_below_module) {
        return Err(Box::new(output_ignored_problem(directory, line, location)));
    }

    let import_path = if elements.is_empty() {
        module.path().to_owned()
    } else {
        format!("{}/{path_below_module}", module.path())
    };

    Ok(GoPlace {
        import_path,
        path_below_module,
    })
}

/// The element for which go refuses the import path made of `elements`.
fn refused_element<'path>(elements: &[&'path str]) -> Option<&'path str> {
    let package_directory = || {
        elements
            .last()
            .copied()
            .filter(|last| last.starts_with(REFUSED_DIRECTORY_STARTS))
    };

    elements
        .iter()
        .copied()
        .find(|element| !is_import_path_element(element))
        .or_else(package_directory)
}

fn is_import_path_element(element: &str) -> bool {
    let is_accepted = |character: char| {
        character.is_ascii_alphanumeric() || IMPORT_PATH_PUNCTUATION.contains(character)
    };
    let stem = element.split_once('.').map_or(element, |(stem, _)| stem);
    let is_device = WINDOWS_DEVICE_NAMES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(stem));
    // Windows writes a long name as `stem~1`, so go keeps that form out.
    let is_short_name = stem.rsplit_once('~').is_some_and(|(_, digits)| {
        !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_digit())
    });

    element.chars().all(is_accepted) && !element.ends_with('.') && !is_device && !is_short_name
}

fn module_missing_problem(directory: &Utf8Path, location: &str) -> CliProblem {
    located_problem(
        MODULE_MISSING_CODE,
        format!(
            "No go.mod is at or above {directory}, so the generated package has no import path."
        ),
        "Run `go mod init <module path>` in the app, or set `outDir` below the directory of its go.mod.",
        location.to_owned(),
    )
}

fn module_unreadable_problem(
    directory: &Utf8Path,
    error: &GoModuleError,
    location: &str,
) -> CliProblem {
    located_problem(
        MODULE_UNREADABLE_CODE,
        format!("The Go module of {directory} cannot be read: {error}."),
        "Repair the file the message names, until `go list -m` reads the module.",
        location.to_owned(),
    )
}

fn output_ignored_problem(directory: &Utf8Path, line: &str, location: &str) -> CliProblem {
    located_problem(
        OUTPUT_IGNORED_CODE,
        format!(
            "The line `ignore {line}` of go.mod covers {directory}, so `go vet ./...` and `go test ./...` skip the generated package."
        ),
        "Set `outDir` to a directory that no `ignore` line of go.mod covers, or remove that line.",
        location.to_owned(),
    )
}

fn import_path_problem(directory: &Utf8Path, element: &str, location: &str) -> CliProblem {
    located_problem(
        IMPORT_PATH_INVALID_CODE,
        format!(
            "The output directory {directory} holds '{element}', which go does not accept in an import path."
        ),
        "Name `outDir`, the entry's `out`, its id and its api with ASCII letters, digits and '-', '.', '_', '~' or '+': no trailing dot, no Windows device name such as 'con', no '~' before digits, and no '-', '~' or '+' first in the last one.",
        location.to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use camino::Utf8PathBuf;
    use tempfile::TempDir;

    use super::*;

    const LOCATION: &str = "entry 'server', api 'tasks'";

    struct App {
        _directory: TempDir,
        root: Utf8PathBuf,
    }

    fn app_of(files: &[(&str, &str)]) -> App {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf()).unwrap();

        for (path, text) in files {
            let file = root.join(path);

            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }

        App {
            _directory: directory,
            root,
        }
    }

    fn app() -> App {
        app_of(&[("go.mod", "module example.com/app\n")])
    }

    fn place(import_path: &str, path_below_module: &str) -> GoPlace {
        GoPlace {
            import_path: import_path.to_owned(),
            path_below_module: path_below_module.to_owned(),
        }
    }

    fn refusal_of(app: &App, directory: &str) -> CliProblem {
        *go_place_of(&app.root.join(directory), LOCATION).unwrap_err()
    }

    #[test]
    fn a_nested_module_gives_its_own_import_path() {
        let app = app_of(&[
            ("go.mod", "module example.com/app\n"),
            ("services/api/go.mod", "module example.com/api\n"),
        ]);
        let directory = app.root.join("services/api/internal/generated");

        assert_eq!(
            go_place_of(&directory, LOCATION).unwrap(),
            place("example.com/api/internal/generated", "internal/generated")
        );
    }

    #[test]
    fn the_module_directory_has_the_module_path() {
        let app = app();

        assert_eq!(
            go_place_of(&app.root, LOCATION).unwrap(),
            place("example.com/app", "")
        );
    }

    #[test]
    fn a_directory_without_a_go_mod_above_is_refused() {
        let app = app_of(&[]);
        let problem = refusal_of(&app, "generated");

        assert_eq!(problem.code, "config.go.module-missing");
        assert!(
            problem
                .message
                .contains(app.root.join("generated").as_str())
        );
        assert!(problem.fix.contains("go mod init"), "{}", problem.fix);
        assert_eq!(problem.location.as_deref(), Some(LOCATION));
    }

    #[test]
    fn a_go_mod_that_cannot_be_read_is_refused() {
        let app = app_of(&[("go.mod", "go 1.25\n")]);
        let problem = refusal_of(&app, "generated");

        assert_eq!(problem.code, "config.go.module-unreadable");
        assert!(problem.message.contains(app.root.join("go.mod").as_str()));
        assert!(problem.fix.contains("go list -m"), "{}", problem.fix);
    }

    #[test]
    fn an_element_go_refuses_in_an_import_path_is_refused() {
        let app = app();

        // Each is refused by `go build` 1.27.2, the last three only as the last element.
        for (directory, element) in [
            ("my api/tasks", "my api"),
            ("génér/tasks", "génér"),
            ("v1./tasks", "v1."),
            ("a@b", "a@b"),
            ("Con/tasks", "Con"),
            ("nul.v1/tasks", "nul.v1"),
            ("a~1.x/tasks", "a~1.x"),
            ("generated/-tasks", "-tasks"),
            ("generated/~tasks", "~tasks"),
            ("generated/+tasks", "+tasks"),
        ] {
            let problem = refusal_of(&app, directory);

            assert_eq!(
                problem.code, "config.go.import-path-invalid",
                "{directory:?}"
            );
            assert!(
                problem.message.contains(&format!("'{element}'")),
                "{directory:?}: {}",
                problem.message
            );
        }
    }

    #[test]
    fn a_directory_an_ignore_line_of_go_mod_lists_is_refused() {
        // `./` is the module directory alone, any other path a directory at any depth.
        let app = app_of(&[(
            "go.mod",
            "module example.com/app\nignore ./web/generated\nignore(\n\tnode_modules/seampact/\n)\n",
        )]);

        for (directory, line) in [
            ("web/generated", "./web/generated"),
            ("web/generated/tasks", "./web/generated"),
            ("node_modules/seampact", "node_modules/seampact/"),
            ("web/node_modules/seampact/tasks", "node_modules/seampact/"),
        ] {
            let problem = refusal_of(&app, directory);

            assert_eq!(problem.code, "config.go.output-ignored", "{directory}");
            assert!(
                problem.message.contains(&format!("`ignore {line}`")),
                "{directory}: {}",
                problem.message
            );
            assert!(problem.fix.contains("outDir"), "{}", problem.fix);
        }

        for directory in ["internal/web/generated", "web/generated2", "node_modules"] {
            let place = go_place_of(&app.root.join(directory), LOCATION).unwrap();

            assert_eq!(place.path_below_module, directory);
        }
    }

    #[test]
    fn an_element_go_accepts_is_kept() {
        let app = app();

        for directory in ["a+b~c.d-e", "-x/tasks", "a~1x/a.b~1", "console/com0"] {
            let place = go_place_of(&app.root.join(directory), LOCATION).unwrap();

            assert_eq!(place.import_path, format!("example.com/app/{directory}"));
        }
    }
}
