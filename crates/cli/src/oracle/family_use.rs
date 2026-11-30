//! The `use` rewrite of a family case: its config names the 1.x package the TypeScript CLI links,
//! and the Rust CLI knows a first-party target by its short id.

use camino::Utf8Path;
use seampact_target::FIRST_PARTY_TARGETS;

use crate::oracle::cli_case::files_under;

/// The name of the config file the rewrite reads, at the root and in each app below it.
const CONFIG_FILE_NAME: &str = "seampact.config.yaml";

/// The directory no config file of the case is read in.
const INSTALLED_PACKAGES_DIRECTORY: &str = "node_modules";

/// Rewrites every exact 1.x first-party string of the config files below `root` to its short id.
///
/// The rewrite moves the columns after the value on a `use` line, so a diagnostic past it needs an
/// entry of `differences.yaml`.
///
/// # Errors
///
/// A message naming the file the rewrite could not list, read or write.
pub(crate) fn rewrite_first_party_uses(root: &Utf8Path) -> Result<(), String> {
    for (path, bytes) in files_under(root)? {
        if !is_config_file(&path) {
            continue;
        }

        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let rewritten = with_short_ids(&text);

        if rewritten == text {
            continue;
        }

        let file = root.join(&path);

        std::fs::write(&file, rewritten)
            .map_err(|error| format!("cannot write {file}: {error}"))?;
    }

    Ok(())
}

fn is_config_file(path: &str) -> bool {
    let is_named = path == CONFIG_FILE_NAME || path.ends_with(&format!("/{CONFIG_FILE_NAME}"));
    let is_installed = path
        .split('/')
        .any(|segment| segment == INSTALLED_PACKAGES_DIRECTORY);

    is_named && !is_installed
}

/// `text` with each 1.x first-party string that stands alone as a YAML scalar written as its short id.
fn with_short_ids(text: &str) -> String {
    FIRST_PARTY_TARGETS
        .iter()
        .fold(text.to_owned(), |current, target| {
            target
                .legacy_names
                .iter()
                .fold(current, |named, legacy_name| {
                    replaced_scalar(&named, legacy_name, target.id.as_str())
                })
        })
}

fn replaced_scalar(text: &str, name: &str, replacement: &str) -> String {
    let mut rewritten = String::with_capacity(text.len());
    let mut copied_up_to = 0;

    for (start, _) in text.match_indices(name) {
        let end = start + name.len();
        let before = text.get(..start).and_then(|head| head.chars().next_back());
        let after = text.get(end..).and_then(|tail| tail.chars().next());

        if !starts_scalar(before) || !ends_scalar(after) {
            continue;
        }

        rewritten.push_str(text.get(copied_up_to..start).unwrap_or_default());
        rewritten.push_str(replacement);
        copied_up_to = end;
    }

    rewritten.push_str(text.get(copied_up_to..).unwrap_or_default());

    rewritten
}

fn starts_scalar(before: Option<char>) -> bool {
    before.is_none_or(|character| {
        character.is_whitespace() || matches!(character, '"' | '\'' | '[' | '{' | ',')
    })
}

fn ends_scalar(after: Option<char>) -> bool {
    after.is_none_or(|character| {
        character.is_whitespace() || matches!(character, '"' | '\'' | ']' | '}' | ',')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_1x_string_becomes_its_short_id() {
        let text = "targets:\n  - { id: types, use: \"@seampact/codegen-ts\", apis: [tasks] }\n";

        assert_eq!(
            with_short_ids(text),
            "targets:\n  - { id: types, use: \"ts\", apis: [tasks] }\n"
        );
    }

    #[test]
    fn a_plain_and_a_single_quoted_string_become_short_ids() {
        let text = "use: seampact/laravel\nuse: 'pypi:seampact-fastapi'\n";

        assert_eq!(with_short_ids(text), "use: laravel\nuse: 'fastapi'\n");
    }

    #[test]
    fn a_string_that_is_not_first_party_stays() {
        let text = "use: \"@acme/codegen-zod\"\nuse: probe-server\nuse: exec\n";

        assert_eq!(with_short_ids(text), text);
    }

    #[test]
    fn only_an_exact_string_is_rewritten() {
        let text = "use: \"@seampact/codegen-zod-extra\"\nuse: \"x@seampact/codegen-zod\"\nnote: \"see @seampact/codegen-zodx\"\n";

        assert_eq!(with_short_ids(text), text);
    }

    #[test]
    fn the_columns_after_the_value_move_on_the_use_line_only() {
        let text = "a: 1\nuse: \"@seampact/codegen-zod\" # tail\nb: 2\n";
        let rewritten = with_short_ids(text);

        assert_eq!(rewritten, "a: 1\nuse: \"zod\" # tail\nb: 2\n");
        assert_eq!(
            text.lines().nth(1).and_then(|line| line.find('#')),
            Some(29)
        );
        assert_eq!(
            rewritten.lines().nth(1).and_then(|line| line.find('#')),
            Some(11)
        );
    }

    #[test]
    fn a_config_file_is_found_at_the_root_and_below_but_not_in_installed_packages() {
        assert!(is_config_file("seampact.config.yaml"));
        assert!(is_config_file("apps/notes/seampact.config.yaml"));
        assert!(!is_config_file("node_modules/pack/seampact.config.yaml"));
        assert!(!is_config_file("seampact.config.yaml.bak"));
        assert!(!is_config_file("notseampact.config.yaml"));
    }
}
