"""The host as Python reports it: `platform.system()` and `platform.machine()`. The table maps it to a release asset;
any other host is refused by name. The Linux builds are static, so the C library of the host does not matter."""

import platform
from dataclasses import dataclass
from typing import Final

from seampact.compiler.binary import release_assets
from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError

_WINDOWS: Final = "Windows"

_ASSETS: Final = {
    "Linux x86_64": release_assets.LINUX_X64,
    "Linux aarch64": release_assets.LINUX_ARM64,
    "Darwin x86_64": release_assets.DARWIN_X64,
    "Darwin arm64": release_assets.DARWIN_ARM64,
    "Windows AMD64": release_assets.WIN32_X64,
}


@dataclass(frozen=True, slots=True)
class HostPlatform:
    system: str
    machine: str

    @staticmethod
    def current() -> "HostPlatform":
        return HostPlatform(platform.system(), platform.machine())

    @property
    def is_windows(self) -> bool:
        return self.system == _WINDOWS

    @property
    def name(self) -> str:
        return f"{self.system} {self.machine}"

    def asset_name(self) -> str:
        """Raises `binary.platform-unsupported`, naming the OS and the arch."""
        asset = _ASSETS.get(self.name)

        if asset is None:
            raise BinaryRefusedError(
                BinaryFailureCode.PLATFORM_UNSUPPORTED,
                f"The seampact binary has no build for this host, {self.name}; it is built for {', '.join(_ASSETS)}.",
                "Run seampact on one of these platforms, or point `[tool.seampact.binary] path` at your own build of "
                "the binary, with its `sha256`.",
            )

        return asset
