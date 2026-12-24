"""The `seampact` command of a Python project: finds the binary the root project pins, or the one of the installed
wheel, checks it and runs it from the project directory. The output and the exit code are the binary's own, and so are
the arguments, to which `generate` and `check` get the installed versions added; the launcher only writes its own
refusals, on standard error, with the exit code 1."""

import os
import sys
from collections.abc import Mapping, Sequence
from typing import Final

from seampact.compiler.binary import BinaryRefusedError, HostPlatform, install_compiler_binary, run_binary
from seampact.compiler.binary.cache_safety import CacheSafety
from seampact.compiler.binary.root_project import RootProject
from seampact.compiler.installed_distributions import with_installed_distributions

EXIT_REFUSED: Final = 1


def main() -> None:
    """The `seampact` console script."""
    raise SystemExit(run(sys.argv[1:], os.curdir, os.environ))


def run(
    arguments: Sequence[str],
    project_directory: str,
    environment: Mapping[str, str],
    safety: CacheSafety | None = None,
) -> int:
    """`arguments` follow the command name and reach the binary as `with_installed_distributions` completes them;
    `environment` reaches it unchanged. The binary runs in `project_directory`, the one of the root `pyproject.toml`.
    `safety` is the host's cache rule unless a test injects one."""
    try:
        root = RootProject.locate(project_directory)
        binary = install_compiler_binary(root, HostPlatform.current(), environment, safety)

        return run_binary(binary, with_installed_distributions(arguments), root.directory, environment)
    except BinaryRefusedError as refused:
        sys.stderr.write(f"{refused}\n")

        return EXIT_REFUSED
