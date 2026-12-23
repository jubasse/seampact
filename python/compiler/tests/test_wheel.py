"""The platform wheel the build hook makes: its tags, the binary with its recorded hash, and the launcher running it."""

import hashlib
import json
import sys
import zipfile
from pathlib import Path
from typing import Protocol

import pytest
from hatchling.builders.wheel import WheelBuilder

from seampact.compiler.binary import HostPlatform, compiler_binary
from seampact.compiler.binary.posix_cache_safety import PosixCacheSafety
from seampact.compiler.binary.wheel import WheelBinary, wheel_binary
from seampact.compiler.launcher import run

pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="the stub binary is a shell script")

_PACKAGE_ROOT = Path(__file__).resolve().parents[1]
_STUB = b'#!/bin/sh\necho "from the wheel: $1"\n'
_STUB_SHA256 = hashlib.sha256(_STUB).hexdigest()


class _Project(Protocol):
    directory: Path
    environment: dict[str, str]
    safety: PosixCacheSafety


def _installed_wheel(directory: Path, asset: str, monkeypatch: pytest.MonkeyPatch) -> tuple[str, Path]:
    """The file name of the wheel built for `asset`, and the package directory it unpacks to."""
    assets = directory / "assets"
    assets.mkdir()
    (assets / asset).write_bytes(_STUB)
    (assets / asset).chmod(0o755)
    (assets / "SHA256SUMS").write_text(f"{_STUB_SHA256}  {asset}\n", encoding="utf-8")
    monkeypatch.setenv("SEAMPACT_COMPILER_ASSETS", str(assets))
    monkeypatch.setenv("SEAMPACT_COMPILER_ASSET", asset)

    [wheel] = WheelBuilder(str(_PACKAGE_ROOT)).build(directory=str(directory / "dist"), versions=["standard"])

    with zipfile.ZipFile(wheel) as archive:
        archive.extractall(directory / "site")

    return Path(wheel).name, directory / "site" / "seampact" / "compiler"


@pytest.mark.parametrize(
    ("asset", "platforms"),
    [
        ("seampact-linux-x64", "manylinux_2_17_x86_64.musllinux_1_2_x86_64"),
        ("seampact-linux-arm64", "manylinux_2_17_aarch64.musllinux_1_2_aarch64"),
        ("seampact-darwin-arm64", "macosx_13_0_arm64"),
    ],
)
def test_a_wheel_carries_the_platforms_of_its_binary(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, asset: str, platforms: str
) -> None:
    name, package = _installed_wheel(tmp_path, asset, monkeypatch)

    assert name.endswith(f"-py3-none-{platforms}.whl")
    assert wheel_binary(str(package)) == WheelBinary(str(package / "bin" / asset), _STUB_SHA256)

    [metadata] = (tmp_path / "site").glob("*.dist-info/WHEEL")
    tags = {line for line in metadata.read_text("utf-8").splitlines() if line.startswith("Tag: ")}
    assert tags == {f"Tag: py3-none-{platform}" for platform in platforms.split(".")}


def test_the_launcher_runs_the_binary_of_the_wheel_and_refuses_it_once_changed(
    tmp_path: Path, project: _Project, monkeypatch: pytest.MonkeyPatch, capfd: pytest.CaptureFixture[str]
) -> None:
    asset = HostPlatform.current().asset_name()
    _, package = _installed_wheel(tmp_path, asset, monkeypatch)
    monkeypatch.setattr(compiler_binary, "wheel_binary", lambda: wheel_binary(str(package)))
    capfd.readouterr()

    assert run(["check"], str(project.directory), project.environment, project.safety) == 0
    assert capfd.readouterr().out == "from the wheel: check\n"

    (package / "bin" / asset).write_bytes(b"#!/bin/sh\necho changed\n")

    assert run(["check"], str(project.directory), project.environment, project.safety) == 1
    refusal = capfd.readouterr()
    assert refusal.out == ""
    assert refusal.err.startswith("binary.hash-mismatch: ")
    assert "Reinstall seampact-compiler" in refusal.err


@pytest.mark.parametrize(
    "record",
    [
        "{",
        "[]",
        json.dumps({"asset": "../seampact", "sha256": _STUB_SHA256}),
        json.dumps({"asset": "seampact-linux-x64", "sha256": "short"}),
    ],
)
def test_a_record_that_names_no_release_binary_and_hash_is_refused(
    tmp_path: Path, project: _Project, monkeypatch: pytest.MonkeyPatch, capfd: pytest.CaptureFixture[str], record: str
) -> None:
    (tmp_path / "wheel-binary.json").write_text(record, encoding="utf-8")
    monkeypatch.setattr(compiler_binary, "wheel_binary", lambda: wheel_binary(str(tmp_path)))

    assert run(["check"], str(project.directory), project.environment, project.safety) == 1
    assert capfd.readouterr().err.startswith("binary.pin-invalid: ")
