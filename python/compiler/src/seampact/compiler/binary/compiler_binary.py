"""The binary a Python project runs: the one the root project's `[tool.seampact.binary]` pins (a dependency's is
refused), else the one the installed `seampact-compiler` wheel holds. A `path` override and the wheel's file are
copied into the private content-addressed cache; a `version` override downloads the release asset of this host into it,
and a `url` override the asset of its mirror. Each is checked against its SHA-256 and run only from the cache. An
install from a checkout holds no binary: without an override it is refused by name (`binary.unpublished`)."""

from collections.abc import Callable, Mapping
from typing import Final

from seampact.compiler.binary.binary_format import refuse_other_platform
from seampact.compiler.binary.cache_root import locate_cache_root
from seampact.compiler.binary.cache_safety import CacheSafety
from seampact.compiler.binary.dependency_overrides import refuse_dependency_overrides
from seampact.compiler.binary.download import BinaryDownload
from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError
from seampact.compiler.binary.host_platform import HostPlatform
from seampact.compiler.binary.installed_binary import OVERRIDE_MISMATCH_FIX, InstalledBinary
from seampact.compiler.binary.installer import LocalBinary, install_binary, install_downloaded_binary
from seampact.compiler.binary.override import BinaryOverride, BinaryOverrideSource
from seampact.compiler.binary.posix_cache_safety import PosixCacheSafety
from seampact.compiler.binary.root_project import RootProject
from seampact.compiler.binary.wheel import REINSTALL_FIX, wheel_binary
from seampact.compiler.binary.windows_cache_safety import WindowsCacheSafety, locate_user_profile

_FILE_NAME: Final = "seampact"
_WINDOWS_FILE_NAME: Final = "seampact.exe"
# Installs the pinned binary into a cache root, under a file name and a cache rule.
_Install = Callable[[str, str, CacheSafety], InstalledBinary]


def install_compiler_binary(
    root: RootProject,
    host: HostPlatform,
    environment: Mapping[str, str],
    safety: CacheSafety | None = None,
    download: BinaryDownload | None = None,
) -> InstalledBinary:
    """`environment` holds the variables of this process. `safety` is the host's cache rule and `download` the
    GitHub releases unless a test injects its own. Raises `BinaryRefusedError`."""
    refuse_dependency_overrides(root)
    override = root.binary_override()

    # The pin is read before the cache is located.
    if override is None:
        install = _local_install(_wheel_source())
    elif override.sha256 is not None:
        install = _local_install(_path_source(override.value, override.sha256))
    else:
        install = _download_install(override, host, download if download is not None else BinaryDownload())

    cache_root = locate_cache_root(environment, windows=host.is_windows)
    cache_safety = safety if safety is not None else _host_cache_safety(host, environment)

    installed = install(cache_root, _WINDOWS_FILE_NAME if host.is_windows else _FILE_NAME, cache_safety)
    refuse_other_platform(installed.path, host)

    return installed


def _local_install(source: LocalBinary) -> _Install:
    return lambda cache_root, file_name, safety: install_binary(source, cache_root, file_name, safety)


def _path_source(path: str, sha256: str) -> LocalBinary:
    return LocalBinary(
        path, sha256, "Point `[tool.seampact.binary] path` at your build of the compiler.", OVERRIDE_MISMATCH_FIX
    )


def _wheel_source() -> LocalBinary:
    wheel = wheel_binary()

    if wheel is None:
        raise BinaryRefusedError(
            BinaryFailureCode.UNPUBLISHED,
            "This seampact-compiler is installed from a checkout, not from a platform wheel, so it holds no binary.",
            'Set [tool.seampact.binary] in your root pyproject.toml to path = "<your build of the compiler>" and '
            'sha256 = "<its SHA-256>".',
        )

    return LocalBinary(wheel.path, wheel.sha256, REINSTALL_FIX, REINSTALL_FIX)


def _download_install(override: BinaryOverride, host: HostPlatform, download: BinaryDownload) -> _Install:
    asset = host.asset_name()
    sha256 = override.sha256_by_asset[asset]
    url = (
        BinaryDownload.mirror_url(override.value, asset)
        if override.source is BinaryOverrideSource.URL
        else download.release_url(override.value, asset)
    )

    return lambda cache_root, file_name, safety: install_downloaded_binary(
        url, sha256, cache_root, file_name, safety, download
    )


def _host_cache_safety(host: HostPlatform, environment: Mapping[str, str]) -> CacheSafety:
    return WindowsCacheSafety(locate_user_profile(environment)) if host.is_windows else PosixCacheSafety()
