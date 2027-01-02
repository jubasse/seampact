//! What a blessed expected file holds in place of what changes between runs and releases: the run
//! root and the version of this workspace. The comparison applies the same to an actual output.
//! An expected file that names a first-party pack is read at the version of this workspace.

use std::ops::Range;

use camino::Utf8Path;
use indexmap::IndexMap;
use serde_json::Value;

use crate::generated_manifest::manifest_directory;
use crate::generator_version::{RECORDED_TYPESCRIPT_VERSION, RUST_VERSION};
use crate::source_tokens::{file_tokens, has_tokens};
use crate::{ROOT_TOKEN, sha256_hex};

/// What the version of this workspace is written as.
pub(crate) const VERSION_TOKEN: &str = "<version>";

/// The name the build writes its version after: in a generated header and in the CLI's texts.
const NAMED_VERSION_PREFIX: &str = "seampact ";

/// The token sequences that lead to the version literal of a generated file: a TypeScript route
/// table's `generatorVersion:`, the `GENERATED_BY =` constant of a PHP contract class, a Java
/// binding's `generatorVersion() { return`, and the `generated_by=` argument and
/// `GENERATED_BY: _typing.Final =` constant of the Python targets.
const VERSION_LITERAL_PREFIXES: [&[&str]; 5] = [
    &["generatorVersion", ":"],
    &["GENERATED_BY", "="],
    &["generatorVersion", "(", ")", "{", "return"],
    &["generated_by", "="],
    &["GENERATED_BY", ":", "_typing", ".", "Final", "="],
];

/// The tokens before the name of the `compiler` member of a bundle manifest and of a pack the IR
/// lists, and those between either name and the version written after it.
const COMPILER_NAME_PREFIX: [&str; 5] = ["\"compiler\"", ":", "{", "\"name\"", ":"];
const PACK_NAME_PREFIX: [&str; 2] = ["\"name\"", ":"];
const VERSION_AFTER_NAME_PREFIX: [&str; 3] = [",", "\"version\"", ":"];

/// What the name of a first-party convention pack starts with.
const FIRST_PARTY_PACK_PREFIX: &str = "@seampact/pack-";

/// What a quoted path of a source map starts with before the `<name>@<version>` of a vendored pack.
const VENDORED_PACK_PATH_PREFIX: &str = "\".packs/";

/// Where a fixture keeps the packages it carries.
const FIXTURE_PACKAGES_DIRECTORY: &str = "node_modules";

/// `text`, the output written at `path`, with the run root written `<root>` and the version of
/// this workspace written `<version>` where the build writes it: after its name, as a version
/// literal of a generated file and as the compiler of a bundle manifest. Another version is kept.
#[must_use]
pub(crate) fn stabilized_text(path: &str, text: &str, root: Option<&Utf8Path>) -> String {
    let rooted = match root {
        Some(root) => text.replace(root.as_str(), ROOT_TOKEN),
        None => text.to_owned(),
    };
    let named = with_named_version_token(&rooted);

    if !has_tokens(path) {
        return named;
    }

    let tokens = file_tokens(path, &named);
    let compiler_versions =
        named_version_positions(&tokens, &COMPILER_NAME_PREFIX, RUST_VERSION, |_| true);
    let literals: Vec<usize> = version_literal_positions(&tokens, &[RUST_VERSION])
        .into_iter()
        .chain(compiler_versions)
        .collect();

    with_literals_replaced(&named, &tokens, literals, VERSION_TOKEN)
}

/// [`stabilized_text`] for the bytes of a written file; bytes that are no text are kept.
#[must_use]
pub(crate) fn stabilized_bytes(path: &str, bytes: &[u8], root: Option<&Utf8Path>) -> Vec<u8> {
    match std::str::from_utf8(bytes) {
        Ok(text) => stabilized_text(path, text, root).into_bytes(),
        Err(_) => bytes.to_vec(),
    }
}

/// [`stabilized_bytes`] for every file a step wrote, by path.
#[must_use]
pub(crate) fn stabilized_files(
    files: &IndexMap<String, Vec<u8>>,
    root: Option<&Utf8Path>,
) -> IndexMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(path, bytes)| (path.clone(), stabilized_bytes(path, bytes, root)))
        .collect()
}

/// [`stabilized_files`] for the files a command or a call wrote under `root`, each hash of a
/// written manifest taken over the stable bytes of the file it lists.
#[must_use]
pub(crate) fn stabilized_written_files(
    files: &IndexMap<String, Vec<u8>>,
    root: &Utf8Path,
) -> IndexMap<String, Vec<u8>> {
    stabilized_files(files, Some(root))
        .into_iter()
        .map(|(path, bytes)| {
            let Some(directory) = manifest_directory(&path) else {
                return (path, bytes);
            };
            let Ok(text) = std::str::from_utf8(&bytes) else {
                return (path, bytes);
            };

            let manifest_root = root.join(directory);
            let stable = stabilized_manifest(text, Some(root), &|listed| {
                std::fs::read(manifest_root.join(listed)).ok()
            });

            (path, stable.into_bytes())
        })
        .collect()
}

/// The manifest of a generated directory with the hash of each listed file taken over its stable
/// bytes. `bytes_of` reads a listed file as it is on disk; a hash that is not the one of those
/// bytes is kept, and so is a text that is no manifest.
#[must_use]
fn stabilized_manifest(
    manifest_text: &str,
    root: Option<&Utf8Path>,
    bytes_of: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> String {
    let Ok(manifest) = serde_json::from_str::<Value>(manifest_text) else {
        return manifest_text.to_owned();
    };
    let listed_paths = manifest
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| file.get("path").and_then(Value::as_str));
    let mut stable = manifest_text.to_owned();

    for path in listed_paths {
        let Some(bytes) = bytes_of(path) else {
            continue;
        };
        let disk_hash = sha256_hex(&bytes);
        let stable_hash = sha256_hex(&stabilized_bytes(path, &bytes, root));

        stable = stable.replace(&disk_hash, &stable_hash);
    }

    stable
}

/// `text`, the JSON expected file `name` of the fixture at `fixture_directory`, with each
/// first-party pack recorded at the TypeScript version at the version of this workspace, which the
/// packs move with: where the IR lists it and where a source map names its vendored files. A pack
/// the fixture carries itself keeps what it was recorded with.
#[must_use]
pub fn with_built_pack_versions(name: &str, text: &str, fixture_directory: &Utf8Path) -> String {
    let tokens = file_tokens(name, text);
    let packages = fixture_directory.join(FIXTURE_PACKAGES_DIRECTORY);
    let of_workspace =
        |pack: &str| pack.starts_with(FIRST_PARTY_PACK_PREFIX) && !packages.join(pack).is_dir();
    let listed = named_version_positions(
        &tokens,
        &PACK_NAME_PREFIX,
        RECORDED_TYPESCRIPT_VERSION,
        |literal| of_workspace(literal.trim_matches('"')),
    );
    let mut recorded: Vec<Range<usize>> = listed
        .into_iter()
        .filter_map(|position| tokens.get(position))
        .map(|token| quoted_content(text, token))
        .chain(
            tokens
                .iter()
                .filter_map(|token| vendored_version(text, token, of_workspace)),
        )
        .collect();

    recorded.sort_unstable_by_key(|range| range.start);

    with_ranges_replaced(text, recorded, RUST_VERSION)
}

/// Where `text` holds the TypeScript version in `token`, a quoted path of a vendored file of a
/// pack `is_wanted` accepts.
fn vendored_version(
    text: &str,
    token: &str,
    is_wanted: impl Fn(&str) -> bool,
) -> Option<Range<usize>> {
    let path = token.strip_prefix(VENDORED_PACK_PATH_PREFIX)?;
    let (name, after_name) = path.rsplit_once('@')?;

    after_name
        .strip_prefix(RECORDED_TYPESCRIPT_VERSION)?
        .strip_prefix('/')?;

    let start = offset_in(text, after_name);

    is_wanted(name).then(|| start..start + RECORDED_TYPESCRIPT_VERSION.len())
}

/// The positions of the string tokens that follow a version property and hold exactly one of
/// `versions`; another string, key or text that merely holds a version is not one.
#[must_use]
pub(crate) fn version_literal_positions(tokens: &[&str], versions: &[&str]) -> Vec<usize> {
    VERSION_LITERAL_PREFIXES
        .iter()
        .flat_map(|prefix| {
            tokens
                .windows(prefix.len() + 1)
                .enumerate()
                .filter(|(_, window)| {
                    window.starts_with(prefix)
                        && window.last().is_some_and(|literal| {
                            versions
                                .iter()
                                .any(|version| is_string_of(literal, version))
                        })
                })
                .map(move |(start, _)| start + prefix.len())
        })
        .collect()
}

/// The positions of the versions that are `version` and follow a name: one that `before_name`
/// leads to and `is_wanted` accepts, quotes included.
fn named_version_positions(
    tokens: &[&str],
    before_name: &[&str],
    version: &str,
    is_wanted: impl Fn(&str) -> bool,
) -> Vec<usize> {
    let name_position = before_name.len();
    let version_position = name_position + 1 + VERSION_AFTER_NAME_PREFIX.len();

    tokens
        .windows(version_position + 1)
        .enumerate()
        .filter(|(_, window)| {
            window.starts_with(before_name)
                && window
                    .get(name_position)
                    .is_some_and(|name| is_wanted(name))
                && window
                    .get(name_position + 1..version_position)
                    .is_some_and(|between| between == VERSION_AFTER_NAME_PREFIX)
                && window
                    .last()
                    .is_some_and(|literal| is_string_of(literal, version))
        })
        .map(|(start, _)| start + version_position)
        .collect()
}

/// Whether `token` is a single or double quoted string whose content is exactly `text`.
fn is_string_of(token: &str, text: &str) -> bool {
    ['"', '\''].into_iter().any(|quote| {
        token
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            == Some(text)
    })
}

/// `seampact <version of this workspace>` written `seampact <version>`, unless the version goes
/// on, as in `-alpha.10` after `-alpha.1`.
fn with_named_version_token(text: &str) -> String {
    let named = format!("{NAMED_VERSION_PREFIX}{RUST_VERSION}");
    let versions = text
        .match_indices(&named)
        .map(|(start, _)| start + NAMED_VERSION_PREFIX.len()..start + named.len())
        .filter(|version| !goes_on(text.get(version.end..).unwrap_or_default()))
        .collect();

    with_ranges_replaced(text, versions, VERSION_TOKEN)
}

/// Whether `rest` continues the version before it: a full stop ending a sentence does not.
fn goes_on(rest: &str) -> bool {
    let mut characters = rest.chars();

    match characters.next() {
        Some('.') => characters
            .next()
            .is_some_and(|next| next.is_ascii_alphanumeric()),
        Some(next) => next.is_ascii_alphanumeric() || next == '-' || next == '+',
        None => false,
    }
}

/// `text` with the content of the quoted tokens at `positions` written `replacement`; the tokens
/// are slices of `text`.
fn with_literals_replaced(
    text: &str,
    tokens: &[&str],
    mut positions: Vec<usize>,
    replacement: &str,
) -> String {
    positions.sort_unstable();

    let contents = positions
        .into_iter()
        .filter_map(|position| tokens.get(position))
        .map(|token| quoted_content(text, token))
        .collect();

    with_ranges_replaced(text, contents, replacement)
}

/// Where `text` holds what the quoted `token`, one of its slices, has between its quotes.
fn quoted_content(text: &str, token: &str) -> Range<usize> {
    let start = offset_in(text, token);

    start + 1..start + token.len() - 1
}

/// Where `slice`, a slice of `text`, starts in it.
fn offset_in(text: &str, slice: &str) -> usize {
    slice.as_ptr().addr() - text.as_ptr().addr()
}

/// `text` with each of the ascending, separate `ranges` written `replacement`.
fn with_ranges_replaced(text: &str, ranges: Vec<Range<usize>>, replacement: &str) -> String {
    let mut replaced = String::with_capacity(text.len());
    let mut copied = 0;

    for range in ranges {
        replaced.push_str(text.get(copied..range.start).unwrap_or_default());
        replaced.push_str(replacement);
        copied = range.end;
    }

    replaced.push_str(text.get(copied..).unwrap_or_default());

    replaced
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stable(path: &str, text: &str) -> String {
        stabilized_text(path, text, None)
    }

    /// A pack as an expected file names it: listed by the IR, and in a path of a source map.
    fn expected_pack(name: &str, version: &str) -> String {
        format!(
            "{{\n  \"packs\": [\n    {{\n      \"name\": \"{name}\",\n      \"version\": \"{version}\"\n    }}\n  ],\n  \
             \"file\": \".packs/{name}@{version}/pack.yaml\"\n}}\n"
        )
    }

    /// The expected text of a fixture that carries no package of its own.
    fn expected_of_build(text: &str) -> String {
        let fixture = tempfile::tempdir().unwrap();
        let directory = Utf8Path::from_path(fixture.path()).unwrap();

        with_built_pack_versions("ir/tasks.json", text, directory)
    }

    #[test]
    fn a_first_party_pack_recorded_at_the_typescript_version_is_expected_at_the_build_version() {
        let recorded = expected_pack("@seampact/pack-hal", RECORDED_TYPESCRIPT_VERSION);

        assert_eq!(
            expected_of_build(&recorded),
            expected_pack("@seampact/pack-hal", RUST_VERSION)
        );
    }

    #[test]
    fn a_first_party_pack_at_another_version_is_expected_as_written() {
        for version in ["1.2.0", "1.1.0-rc.1", "11.1.0"] {
            let recorded = expected_pack("@seampact/pack-hal", version);

            assert_eq!(expected_of_build(&recorded), recorded);
        }
    }

    #[test]
    fn another_pack_or_package_is_expected_as_written() {
        for name in ["@acme/pack-hal", "acme-pack", "@seampact/runtime"] {
            let recorded = expected_pack(name, RECORDED_TYPESCRIPT_VERSION);

            assert_eq!(expected_of_build(&recorded), recorded);
        }
    }

    #[test]
    fn a_pack_the_fixture_carries_is_expected_as_written() {
        let fixture = tempfile::tempdir().unwrap();
        let directory = Utf8Path::from_path(fixture.path()).unwrap();
        let recorded = expected_pack("@seampact/pack-laravel", RECORDED_TYPESCRIPT_VERSION);

        std::fs::create_dir_all(directory.join("node_modules/@seampact/pack-laravel")).unwrap();

        assert_eq!(
            with_built_pack_versions("ir/tasks.json", &recorded, directory),
            recorded
        );
    }

    #[test]
    fn the_version_is_written_as_a_token_wherever_the_build_writes_it() {
        let cases = [
            ("a.ts", "// Generated by seampact @ (ts) from api \"a\".\n"),
            ("a.ts", "const t = {\n  generatorVersion: \"@\",\n};\n"),
            ("A.php", "const GENERATED_BY = '@';\n"),
            (
                "A.java",
                "String generatorVersion() {\n  return \"@\";\n}\n",
            ),
            ("a.py", "call(generated_by=\"@\")\n"),
            ("a.py", "GENERATED_BY: _typing.Final = \"@\"\n"),
            (
                "seampact-bundle.json",
                "{\n  \"compiler\": {\n    \"name\": \"seampact\",\n    \"version\": \"@\"\n  }\n}\n",
            ),
            ("cli/stderr", "written by seampact @."),
        ];

        for (path, text) in cases {
            assert_eq!(
                stable(path, &text.replace('@', RUST_VERSION)),
                text.replace('@', VERSION_TOKEN),
                "{path}"
            );
        }
    }

    #[test]
    fn another_version_stays_and_so_does_the_version_elsewhere() {
        let longer = format!("{RUST_VERSION}0");
        let cases = [
            ("a.ts", format!("// Generated by seampact {longer} (ts)\n")),
            (
                "a.ts",
                format!("// Generated by seampact {RUST_VERSION}.1 (ts)\n"),
            ),
            (
                "a.ts",
                format!("const t = {{ generatorVersion: \"{longer}\" }};\n"),
            ),
            ("A.php", "const GENERATED_BY = '1.1.0';\n".to_owned()),
            ("a.ts", format!("const release = \"{RUST_VERSION}\";\n")),
            ("a.json", format!("{{ \"version\": \"{RUST_VERSION}\" }}\n")),
            ("notes.txt", format!("release {RUST_VERSION}\n")),
        ];

        for (path, text) in cases {
            assert_eq!(stable(path, &text), text, "{path}");
        }
    }

    #[test]
    fn a_manifest_hash_is_taken_over_the_stable_bytes_of_its_file() {
        let header = format!("// Generated by seampact {RUST_VERSION} (ts)\n");
        let stable_header = format!("// Generated by seampact {VERSION_TOKEN} (ts)\n");
        let manifest = |hash: &str, other: &str| {
            format!(
                "{{\"files\": [{{\"path\": \"a.ts\", \"sha256\": \"{hash}\"}}, {{\"path\": \"b.ts\", \"sha256\": \"{other}\"}}]}}"
            )
        };
        let other_hash = sha256_hex(b"something else");
        let text = manifest(&sha256_hex(header.as_bytes()), &other_hash);

        let stable = stabilized_manifest(&text, None, &|path| {
            (path == "a.ts").then(|| header.clone().into_bytes())
        });

        assert_eq!(
            stable,
            manifest(&sha256_hex(stable_header.as_bytes()), &other_hash)
        );
    }

    #[test]
    fn the_run_root_is_written_as_a_token() {
        let root = Utf8Path::new("/tmp/run-1");

        assert_eq!(
            stabilized_text("cli/stdout", "read /tmp/run-1/a.yaml", Some(root)),
            "read <root>/a.yaml"
        );
    }
}
