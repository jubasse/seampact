"""The `--installed` options of `generate` and `check`: the versions of this interpreter's environment, which the binary
cannot read itself."""

from collections.abc import Sequence
from importlib import metadata
from typing import Final

# With the runtime below, the names `PythonDistribution::coordinates` of crates/cli-config reads.
ENVIRONMENT_DISTRIBUTIONS: Final = (
    "django",
    "django-ninja",
    "djangorestframework",
    "fastapi",
    "starlette",
    "seampact-drf",
    "seampact-fastapi",
    "seampact-ninja",
)
RUNTIME_DISTRIBUTION: Final = "seampact-codegen"

_COMMANDS_READING_VERSIONS: Final = ("generate", "check")
_RUNTIME_VERSION_MODULES: Final = (
    "seampact.codegen",
    "seampact.codegen.runtime",
    "seampact.codegen.runtime.version",
)


def with_installed_distributions(arguments: Sequence[str]) -> list[str]:
    """`arguments` with one `--installed pypi:<name>=<version>` per distribution found, after the command word of
    `generate` or `check`; any other command line is returned as it is."""
    if not arguments or arguments[0] not in _COMMANDS_READING_VERSIONS:
        return list(arguments)

    command, *options = arguments
    installed = [
        option for name, version in _installed_versions() for option in ("--installed", f"pypi:{name}={version}")
    ]

    return [command, *installed, *options]


def _installed_versions() -> list[tuple[str, str]]:
    installed: list[tuple[str, str]] = []

    for name in ENVIRONMENT_DISTRIBUTIONS:
        try:
            installed.append((name, metadata.version(name)))
        except metadata.PackageNotFoundError:
            continue

    runtime_version = _runtime_version()

    if runtime_version is not None:
        installed.append((RUNTIME_DISTRIBUTION, runtime_version))

    return installed


def _runtime_version() -> str | None:
    """The runtime's constant, which its boot check compares; never its metadata (ADR 0025). None without a runtime:
    `seampact-compiler` does not depend on it."""
    try:
        from seampact.codegen.runtime.version import RUNTIME_VERSION
    except ModuleNotFoundError as missing:
        if missing.name not in _RUNTIME_VERSION_MODULES:
            raise

        return None

    return RUNTIME_VERSION
