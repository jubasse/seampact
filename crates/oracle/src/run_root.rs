//! The run root of a CLI case: a fresh copy of its `tree/` in a temporary directory, with the
//! bare repository of its `git-source/` beside the tree's content, as `scripts/oracle/tool-cli.ts`
//! and `git-source.ts` build it.

use std::fs;
use std::process::Command;

use camino::{Utf8Path, Utf8PathBuf};
use serde_json::Value;
use tempfile::TempDir;

use crate::php_install::install_php_packages;

use crate::CliCase;
use crate::fixtures::{child_directories, child_entries, file_name_of};
use crate::generator_version::{RECORDED_TYPESCRIPT_VERSION, RUST_VERSION};

/// How every expected text of a CLI case writes the run root.
pub const ROOT_TOKEN: &str = "<root>";

/// The bare repository the harness builds from `git-source/`, relative to the run root.
pub const GIT_SOURCE_REPOSITORY: &str = "git-source.git";

const COMPOSER_FILE: &str = "composer.json";

const TREE_DIRECTORY: &str = "tree";

const GIT_SOURCE_DIRECTORY: &str = "git-source";

const RUN_ROOT_PREFIX: &str = "seampact-oracle-cli-";

const MAIN_BRANCH: &str = "main";

/// The directory of the first-party packages a case tree installs as stubs, relative to the root.
const SEAMPACT_SCOPE_DIRECTORY: &str = "node_modules/@seampact";

const PACKAGE_MANIFEST: &str = "package.json";

const VERSION_MEMBER: &str = "version";

/// The author, committer and dates of `git-source.ts`: the same case gives the same repository
/// on every machine.
const GIT_ENVIRONMENT: [(&str, &str); 8] = [
    ("GIT_AUTHOR_NAME", "oracle"),
    ("GIT_AUTHOR_EMAIL", "oracle@example.invalid"),
    ("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z"),
    ("GIT_COMMITTER_NAME", "oracle"),
    ("GIT_COMMITTER_EMAIL", "oracle@example.invalid"),
    ("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_SYSTEM", "/dev/null"),
];

/// A prepared run root, removed when dropped.
#[derive(Debug)]
pub struct RunRoot {
    /// Removes the root on drop.
    _directory: TempDir,
    path: Utf8PathBuf,
}

impl RunRoot {
    /// The root's canonical path, the text every expected file writes [`ROOT_TOKEN`].
    #[must_use]
    pub fn path(&self) -> &Utf8Path {
        &self.path
    }
}

/// A fresh run root for `case`: its tree copied, its git source built when it has one.
///
/// # Errors
///
/// When the temporary directory, the copy or a git command fails; the message names the fix.
pub fn prepared_run_root(case: &CliCase) -> Result<RunRoot, String> {
    let temporary = fs::canonicalize(std::env::temp_dir())
        .map_err(|error| format!("cannot resolve the temporary directory: {error}"))?;
    let directory = tempfile::Builder::new()
        .prefix(RUN_ROOT_PREFIX)
        .tempdir_in(temporary)
        .map_err(|error| format!("cannot create a temporary directory: {error}"))?;
    let path = Utf8PathBuf::from_path_buf(directory.path().to_path_buf()).map_err(|path| {
        format!(
            "the temporary directory {} is no UTF-8 path",
            path.display()
        )
    })?;

    let root = RunRoot {
        _directory: directory,
        path,
    };

    copy_tree(&case.directory.join(TREE_DIRECTORY), root.path())?;
    restamp_stub_package_versions(root.path())?;
    install_packages_of_php_project(root.path())?;

    let git_source = case.directory.join(GIT_SOURCE_DIRECTORY);

    if git_source.is_dir() {
        build_git_source(&git_source, root.path())?;
    }

    Ok(root)
}

/// A PHP case writes its `composer.json` alone: what Composer would install goes beside it.
fn install_packages_of_php_project(root: &Utf8Path) -> Result<(), String> {
    if !root.join(COMPOSER_FILE).is_file() {
        return Ok(());
    }

    install_php_packages(root)
}

/// Copies every file and directory below `source` into `target`; a symbolic link is refused, since
/// no case holds one and a copy would follow it.
fn copy_tree(source: &Utf8Path, target: &Utf8Path) -> Result<(), String> {
    let entries = child_entries(source).map_err(|error| error.to_string())?;

    for entry in entries {
        let name = file_name_of(&entry).map_err(|error| error.to_string())?;
        let copied = target.join(name);
        let kind = fs::symlink_metadata(&entry)
            .map_err(|error| format!("cannot read {entry}: {error}"))?
            .file_type();

        if kind.is_symlink() {
            return Err(format!(
                "{entry} is a symbolic link: replace it by the file or directory it names"
            ));
        }

        if kind.is_dir() {
            fs::create_dir(&copied).map_err(|error| format!("cannot create {copied}: {error}"))?;
            copy_tree(&entry, &copied)?;

            continue;
        }

        fs::copy(&entry, &copied).map_err(|error| format!("cannot copy {entry}: {error}"))?;
    }

    Ok(())
}

/// Gives the Rust version to each stub `@seampact/*` package of the tree whose `version` is the
/// recorded TypeScript one, as the Rust build checks the runtime it finds against its own
/// version; a stub at any other version is left as written, since a case may test a mismatch.
fn restamp_stub_package_versions(root: &Utf8Path) -> Result<(), String> {
    let scope = root.join(SEAMPACT_SCOPE_DIRECTORY);

    if !scope.is_dir() {
        return Ok(());
    }

    for package_directory in child_directories(&scope).map_err(|error| error.to_string())? {
        let manifest = package_directory.join(PACKAGE_MANIFEST);

        if !manifest.is_file() {
            continue;
        }

        let text = fs::read_to_string(&manifest)
            .map_err(|error| format!("cannot read {manifest}: {error}"))?;

        if let Some(restamped) = restamped_manifest(&text) {
            fs::write(&manifest, restamped)
                .map_err(|error| format!("cannot write {manifest}: {error}"))?;
        }
    }

    Ok(())
}

/// The text of a `package.json` whose `version` is the recorded TypeScript version, written with
/// the Rust version; `None` for any other manifest, one that is no JSON object included.
fn restamped_manifest(text: &str) -> Option<String> {
    let mut manifest: Value = serde_json::from_str(text).ok()?;
    let version = manifest.as_object_mut()?.get_mut(VERSION_MEMBER)?;

    if version.as_str() != Some(RECORDED_TYPESCRIPT_VERSION) {
        return None;
    }

    *version = Value::from(RUST_VERSION);

    serde_json::to_string_pretty(&manifest)
        .ok()
        .map(|restamped| format!("{restamped}\n"))
}

/// Builds `<root>/git-source.git`: one commit per tag directory in name order, whose tree is that
/// directory alone, tagged with its name.
fn build_git_source(source: &Utf8Path, root: &Utf8Path) -> Result<(), String> {
    let repository = root.join(GIT_SOURCE_REPOSITORY);
    let work_directory = tempfile::Builder::new()
        .prefix("seampact-oracle-git-")
        .tempdir()
        .map_err(|error| format!("cannot create the git work tree: {error}"))?;
    let work = Utf8Path::from_path(work_directory.path()).ok_or_else(|| {
        format!(
            "the git work tree {} is no UTF-8 path",
            work_directory.path().display()
        )
    })?;

    commit_tags(source, root, &repository, work)
}

fn commit_tags(
    source: &Utf8Path,
    root: &Utf8Path,
    repository: &Utf8Path,
    work: &Utf8Path,
) -> Result<(), String> {
    git(
        root,
        &[
            "init",
            "--bare",
            "-q",
            "-b",
            MAIN_BRANCH,
            repository.as_str(),
        ],
    )?;
    git(work, &["init", "-q", "-b", MAIN_BRANCH])?;

    let mut tags = child_directories(source).map_err(|error| error.to_string())?;

    tags.sort();

    for tag_directory in tags {
        let tag = file_name_of(&tag_directory).map_err(|error| error.to_string())?;

        empty_work_tree(work)?;
        copy_tree(&tag_directory, work)?;
        git(work, &["add", "-A", "-f"])?;
        git(work, &["commit", "-q", "--allow-empty", "-m", tag])?;
        git(work, &["tag", tag])?;
    }

    let main_ref = format!("HEAD:refs/heads/{MAIN_BRANCH}");

    git(
        work,
        &["push", "-q", repository.as_str(), &main_ref, "--tags"],
    )
}

fn empty_work_tree(work: &Utf8Path) -> Result<(), String> {
    for entry in child_entries(work).map_err(|error| error.to_string())? {
        if entry.file_name() == Some(".git") {
            continue;
        }

        let removed = if entry.is_dir() {
            fs::remove_dir_all(&entry)
        } else {
            fs::remove_file(&entry)
        };

        removed.map_err(|error| format!("cannot empty the git work tree at {entry}: {error}"))?;
    }

    Ok(())
}

fn git(directory: &Utf8Path, arguments: &[&str]) -> Result<(), String> {
    let output = Command::new("git")
        .arg("-c")
        .arg("commit.gpgsign=false")
        .args(arguments)
        .current_dir(directory)
        .envs(GIT_ENVIRONMENT)
        .output()
        .map_err(|error| format!("cannot run git (it must be on the PATH): {error}"))?;

    if output.status.success() {
        return Ok(());
    }

    Err(format!(
        "git {} failed in {directory}: {}",
        arguments.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_text(version: &str) -> String {
        format!(
            "{{\n  \"name\": \"@seampact/server-runtime\",\n  \"version\": \"{version}\",\n  \"exports\": {{}}\n}}\n"
        )
    }

    #[test]
    fn the_recorded_version_becomes_the_rust_version_and_the_rest_is_kept() {
        let restamped = restamped_manifest(&manifest_text(RECORDED_TYPESCRIPT_VERSION));

        assert_eq!(
            restamped,
            Some(
                "{\n  \"name\": \"@seampact/server-runtime\",\n  \"version\": \"RUST\",\n  \"exports\": {}\n}\n"
                    .replace("RUST", RUST_VERSION)
            )
        );
    }

    #[test]
    fn another_version_or_a_manifest_without_one_is_left_as_written() {
        assert_eq!(restamped_manifest(&manifest_text("1.4.0")), None);
        assert_eq!(restamped_manifest(&manifest_text(RUST_VERSION)), None);
        assert_eq!(restamped_manifest("{ \"name\": \"x\" }"), None);
        assert_eq!(restamped_manifest("{ \"version\": 1 }"), None);
        assert_eq!(restamped_manifest("[]"), None);
        assert_eq!(restamped_manifest("not json"), None);
    }

    #[test]
    fn only_the_stub_packages_of_the_seampact_scope_are_restamped() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let root = Utf8Path::from_path(directory.path()).expect("a UTF-8 temporary path");
        let write_package = |relative: &str, version: &str| {
            let package = root.join(relative);

            fs::create_dir_all(&package).expect("a package directory");
            fs::write(package.join(PACKAGE_MANIFEST), manifest_text(version))
                .expect("a package manifest");
        };

        write_package(
            "node_modules/@seampact/server-runtime",
            RECORDED_TYPESCRIPT_VERSION,
        );
        write_package("node_modules/@seampact/old-runtime", "0.9.0");
        write_package("node_modules/hono", RECORDED_TYPESCRIPT_VERSION);

        restamp_stub_package_versions(root).expect("the stubs are restamped");

        let version_of = |relative: &str| {
            fs::read_to_string(root.join(relative).join(PACKAGE_MANIFEST)).expect("a manifest")
        };

        assert_eq!(
            version_of("node_modules/@seampact/server-runtime"),
            manifest_text(RUST_VERSION)
        );
        assert_eq!(
            version_of("node_modules/@seampact/old-runtime"),
            manifest_text("0.9.0")
        );
        assert_eq!(
            version_of("node_modules/hono"),
            manifest_text(RECORDED_TYPESCRIPT_VERSION)
        );
    }

    #[test]
    fn a_tree_without_stub_packages_is_left_alone() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let root = Utf8Path::from_path(directory.path()).expect("a UTF-8 temporary path");

        assert_eq!(restamp_stub_package_versions(root), Ok(()));
    }
}
