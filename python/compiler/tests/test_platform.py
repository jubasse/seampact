"""The platform table: every OS and arch to a release asset, or the refusal that names them; and the platform each
executable header names."""

import pytest

from seampact.compiler.binary import BinaryFailureCode, BinaryRefusedError, HostPlatform
from seampact.compiler.binary.binary_format import platform_of_header

_ELF = b"\x7fELF" + bytes(14)
_MACH_O = b"\xcf\xfa\xed\xfe"
_PE = b"MZ" + bytes(58) + b"\x40\x00\x00\x00" + b"PE\0\0"


@pytest.mark.parametrize(
    ("system", "machine", "asset"),
    [
        ("Linux", "x86_64", "seampact-linux-x64"),
        ("Linux", "aarch64", "seampact-linux-arm64"),
        ("Darwin", "x86_64", "seampact-darwin-x64"),
        ("Darwin", "arm64", "seampact-darwin-arm64"),
        ("Windows", "AMD64", "seampact-win32-x64.exe"),
    ],
)
def test_maps_a_supported_host_to_its_asset(system: str, machine: str, asset: str) -> None:
    assert HostPlatform(system, machine).asset_name() == asset


@pytest.mark.parametrize(
    ("system", "machine"), [("Linux", "riscv64"), ("Linux", "i686"), ("Windows", "ARM64"), ("FreeBSD", "amd64")]
)
def test_refuses_any_other_host_by_name(system: str, machine: str) -> None:
    with pytest.raises(BinaryRefusedError) as refused:
        HostPlatform(system, machine).asset_name()

    assert refused.value.failure.code is BinaryFailureCode.PLATFORM_UNSUPPORTED
    assert f"this host, {system} {machine};" in refused.value.failure.message


@pytest.mark.parametrize(
    ("header", "platform"),
    [
        (_ELF + b"\x3e\x00", "Linux x86_64"),
        (_ELF + b"\xb7\x00", "Linux aarch64"),
        (_ELF + b"\xf3\x00", None),
        (_ELF[:4], None),
        (_MACH_O + b"\x07\x00\x00\x01", "Darwin x86_64"),
        (_MACH_O + b"\x0c\x00\x00\x01", "Darwin arm64"),
        (_PE + b"\x64\x86", "Windows AMD64"),
        (_PE + b"\x64\xaa", "Windows ARM64"),
        (b"MZ", None),
        (b"#!/bin/sh\n", None),
        (b"", None),
    ],
)
def test_reads_the_platform_an_executable_header_names(header: bytes, platform: str | None) -> None:
    assert platform_of_header(header) == platform
