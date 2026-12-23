"""The platform an executable is built for, read from the header of the ELF, Mach-O or PE format and named as Python
names a host (`platform.system()`, then `platform.machine()`), so a binary of another platform is refused by name
before it starts."""

from typing import Final

from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError
from seampact.compiler.binary.host_platform import HostPlatform

_HEADER_BYTES: Final = 4096
_MACHINE_BYTES: Final = 2

_ELF_MAGIC: Final = b"\x7fELF"
_ELF_MACHINE_OFFSET: Final = 18
_ELF_PLATFORMS: Final = {b"\x3e\x00": "Linux x86_64", b"\xb7\x00": "Linux aarch64"}

_MACH_O_64_MAGIC: Final = b"\xcf\xfa\xed\xfe"
_MACH_O_CPU_OFFSET: Final = 4
_MACH_O_CPU_BYTES: Final = 4
_MACH_O_PLATFORMS: Final = {b"\x07\x00\x00\x01": "Darwin x86_64", b"\x0c\x00\x00\x01": "Darwin arm64"}

_DOS_MAGIC: Final = b"MZ"
_PE_OFFSET_OFFSET: Final = 0x3C
_PE_OFFSET_BYTES: Final = 4
_PE_MAGIC: Final = b"PE\0\0"
_PE_PLATFORMS: Final = {b"\x64\x86": "Windows AMD64", b"\x64\xaa": "Windows ARM64"}


def refuse_other_platform(file: str, host: HostPlatform) -> None:
    """Raises `binary.platform-mismatch` when the header of `file` names another platform than `host`."""
    with open(file, "rb") as handle:
        built_for = platform_of_header(handle.read(_HEADER_BYTES))

    if built_for is None or built_for == host.name:
        return

    raise BinaryRefusedError(
        BinaryFailureCode.PLATFORM_MISMATCH,
        f"The seampact binary '{file}' is built for {built_for}; this host is {host.name}. It is never run.",
        "Point `[tool.seampact.binary] path` at the build for this host, with its `sha256`.",
    )


def platform_of_header(header: bytes) -> str | None:
    """The platform the header names, or `None` for a format or a machine it does not know, which the system judges."""
    if header.startswith(_ELF_MAGIC):
        return _ELF_PLATFORMS.get(_bytes_at(header, _ELF_MACHINE_OFFSET, _MACHINE_BYTES))

    if header.startswith(_MACH_O_64_MAGIC):
        return _MACH_O_PLATFORMS.get(_bytes_at(header, _MACH_O_CPU_OFFSET, _MACH_O_CPU_BYTES))

    if header.startswith(_DOS_MAGIC):
        return _pe_platform(header)

    return None


def _pe_platform(header: bytes) -> str | None:
    offset = int.from_bytes(_bytes_at(header, _PE_OFFSET_OFFSET, _PE_OFFSET_BYTES), "little")

    if _bytes_at(header, offset, len(_PE_MAGIC)) != _PE_MAGIC:
        return None

    return _PE_PLATFORMS.get(_bytes_at(header, offset + len(_PE_MAGIC), _MACHINE_BYTES))


def _bytes_at(header: bytes, offset: int, count: int) -> bytes:
    return header[offset : offset + count]
