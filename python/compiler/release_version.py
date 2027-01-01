"""The version check of a release build: `seampact-compiler` is at the release version. Prints the release version, or
outside a call the version the compiler's project carries.

    python3 release_version.py <repository root> [--release <the release version of a call>]
"""

import argparse
import sys
import tomllib
from pathlib import Path
from typing import Final

COMPILER_PROJECT: Final = Path("python", "compiler", "pyproject.toml")


class ReleaseVersionError(Exception):
    """A checkout the release cannot build from, with the fix in the message."""


def release_version(repository: Path, release: str | None) -> str:
    """The version of the build: the release's in a call, else the checkout's. Raises `ReleaseVersionError` when a
    call names no version, or when the compiler is at another version."""
    compiler_version = _compiler_version(repository / COMPILER_PROJECT)

    if release is None:
        return compiler_version

    if release == "":
        raise ReleaseVersionError(
            "The call's `version` input is empty: pass the release version, and check that the caller's expression "
            "names an output that exists."
        )

    if _python_spelling(release) != compiler_version:
        raise ReleaseVersionError(
            f"The release is {release}, but {COMPILER_PROJECT} is at {compiler_version}: call this workflow on the "
            "commit that stamps the release version."
        )

    return release


def _python_spelling(release: str) -> str:
    """`0.1.0rc1` for `0.1.0-rc.1`: the stamp writes a release candidate as PEP 440 spells it in a `pyproject.toml`."""
    return release.replace("-rc.", "rc")


def _compiler_version(pyproject: Path) -> str:
    with pyproject.open("rb") as file:
        version = tomllib.load(file)["project"].get("version")

    if not isinstance(version, str):
        raise ReleaseVersionError(f"{pyproject} has no `project.version` string: give seampact-compiler its version.")

    return version


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("--release")
    arguments = parser.parse_args()

    try:
        print(release_version(arguments.repository, arguments.release))
    except ReleaseVersionError as error:
        sys.exit(str(error))


if __name__ == "__main__":
    main()
