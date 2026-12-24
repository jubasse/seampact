"""The `seampact` command end to end over a stub binary: what passes through, the installed versions added to it, and
each refusal with its code and fix. A refused stub never starts, proved by a marker file it would have touched."""

import hashlib
import json
import stat
import subprocess
import sys
from importlib import metadata
from pathlib import Path
from typing import Final, Protocol

import pytest

from seampact.codegen.runtime import version as runtime_version
from seampact.compiler.binary.posix_cache_safety import PosixCacheSafety
from seampact.compiler.installed_distributions import ENVIRONMENT_DISTRIBUTIONS, RUNTIME_DISTRIBUTION
from seampact.compiler.launcher import run

pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="the stubs are shell scripts")

_WRONG_HASH = "0" * 64
_REFUSED = 1
# The start of an ELF header for riscv64 (0xf3) is unknown to the launcher; 0xb7 is aarch64, 0x3e x86_64.
_ELF_HEADER = b"\x7fELF" + bytes(14)
_PYTHON_TARGETS: Final = (
    Path(__file__).resolve().parents[3] / "packages" / "core" / "spec" / "compatibility" / "python-targets.json"
)


class _Project(Protocol):
    directory: Path
    stub: Path
    cache: Path
    marker: Path
    environment: dict[str, str]
    safety: PosixCacheSafety

    def pyproject(self, tables: str) -> None: ...

    def write_stub(self, body: str) -> str: ...

    def pin(self, sha256: str) -> None: ...

    def pin_stub(self, body: str) -> str: ...


def _run(project: _Project, *arguments: str) -> int:
    return run(arguments, str(project.directory), project.environment, project.safety)


def _refusal(project: _Project, capfd: pytest.CaptureFixture[str]) -> str:
    assert _run(project, "generate") == _REFUSED

    output = capfd.readouterr()
    assert output.out == ""
    assert output.err.count("\n") == 1
    assert " Fix: " in output.err

    return output.err


def test_passes_arguments_output_and_exit_code_through_unchanged(
    project: _Project, capfd: pytest.CaptureFixture[str]
) -> None:
    project.pin_stub("printf '<%s>' \"$@\"; echo problem >&2; exit 7")

    assert _run(project, "lint", "--config", "a b.yaml", "$HOME;*", "") == 7
    assert capfd.readouterr() == ("<lint><--config><a b.yaml><$HOME;*><>", "problem\n")


def _install(monkeypatch: pytest.MonkeyPatch, distributions: dict[str, str]) -> None:
    """Makes the environment hold `distributions` and no other."""

    def version(name: str) -> str:
        if name not in distributions:
            raise metadata.PackageNotFoundError(name)

        return distributions[name]

    monkeypatch.setattr(metadata, "version", version)


@pytest.mark.parametrize("command", ["generate", "check"])
def test_hands_the_installed_versions_to_the_commands_that_read_them(
    project: _Project, capfd: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch, command: str
) -> None:
    project.pin_stub("printf '<%s>' \"$@\"")
    # The runtime's version is its constant, whatever its metadata says.
    _install(monkeypatch, {"fastapi": "0.162.1", "seampact-fastapi": "2.0.0a1", "seampact-codegen": "0.0.1"})
    monkeypatch.setattr(runtime_version, "RUNTIME_VERSION", "2.0.0-alpha.1")

    assert _run(project, command, "--config", "api.yaml") == 0
    assert capfd.readouterr().out == (
        f"<{command}>"
        "<--installed><pypi:fastapi=0.162.1>"
        "<--installed><pypi:seampact-fastapi=2.0.0a1>"
        "<--installed><pypi:seampact-codegen=2.0.0-alpha.1>"
        "<--config><api.yaml>"
    )


def test_hands_over_no_version_of_what_is_not_installed(
    project: _Project, capfd: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    project.pin_stub("printf '<%s>' \"$@\"")
    _install(monkeypatch, {})
    monkeypatch.setitem(sys.modules, "seampact.codegen.runtime.version", None)

    assert _run(project, "generate") == 0
    assert capfd.readouterr().out == "<generate>"


def test_asks_for_every_package_the_python_targets_are_tested_with() -> None:
    targets = json.loads(_PYTHON_TARGETS.read_text(encoding="utf-8"))["pythonTargets"]
    packages = {target["package"].removeprefix("pypi:") for target in targets}
    frameworks = {unit["package"] for target in targets for unit in (target["framework"], *target["companions"])}

    assert {*ENVIRONMENT_DISTRIBUTIONS} == packages | frameworks
    assert RUNTIME_DISTRIBUTION == "seampact-codegen"


def test_runs_from_the_project_directory_with_the_whole_environment(
    project: _Project, capfd: pytest.CaptureFixture[str]
) -> None:
    project.pin_stub('pwd -P; echo "$APP_TOKEN"')
    project.environment["APP_TOKEN"] = "kept"

    assert _run(project, "check") == 0
    assert capfd.readouterr().out == f"{project.directory.resolve()}\nkept\n"


def test_runs_a_private_copy_and_not_the_source(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    sha256 = project.pin_stub('echo "$0"')

    assert _run(project) == 0

    copy = project.cache.resolve() / "seampact" / sha256 / "seampact"
    assert capfd.readouterr().out == f"{copy}\n"
    assert stat.S_IMODE(copy.stat().st_mode) == 0o700
    assert stat.S_IMODE(copy.parent.stat().st_mode) == 0o700


def test_reports_the_signal_that_stopped_the_binary_as_a_shell_does(
    project: _Project, capfd: pytest.CaptureFixture[str]
) -> None:
    project.pin_stub("kill -TERM $$")

    assert _run(project) == 128 + 15
    assert capfd.readouterr().err == ""


def test_waits_for_the_binary_to_stop_after_an_interrupt(project: _Project, monkeypatch: pytest.MonkeyPatch) -> None:
    project.pin_stub("exit 5")
    wait = subprocess.Popen.wait
    interrupts = [KeyboardInterrupt()]

    def interrupted_once(process: subprocess.Popen[bytes], timeout: float | None = None) -> int:
        if interrupts:
            raise interrupts.pop()

        return wait(process, timeout)

    monkeypatch.setattr(subprocess.Popen, "wait", interrupted_once)

    assert _run(project) == 5


def test_refuses_a_wrong_hash_and_never_starts_the_file(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    project.write_stub("")
    project.pin(_WRONG_HASH)

    refusal = _refusal(project, capfd)

    assert refusal.startswith("binary.hash-mismatch: ")
    assert _WRONG_HASH in refusal
    assert not project.marker.exists()
    assert not project.cache.exists()


def test_refuses_a_source_changed_behind_a_warm_cache(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    project.pin_stub("")
    assert _run(project) == 0
    project.write_stub("echo changed")

    assert _refusal(project, capfd).startswith("binary.hash-mismatch: ")


def test_replaces_a_cached_copy_changed_after_its_install(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    sha256 = project.pin_stub("echo pinned")
    assert _run(project) == 0
    capfd.readouterr()
    (project.cache / "seampact" / sha256 / "seampact").write_text("#!/bin/sh\necho changed\n", encoding="utf-8")

    assert _run(project) == 0
    assert capfd.readouterr().out == "pinned\n"


def test_refuses_a_cache_others_can_write(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    project.pin_stub("")
    assert _run(project) == 0
    project.marker.unlink()
    (project.cache / "seampact").chmod(0o777)

    assert _refusal(project, capfd).startswith("binary.cache-unsafe: ")
    assert not project.marker.exists()


def test_refuses_an_environment_with_no_cache_directory(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    project.pin_stub("")
    project.environment.clear()

    assert _refusal(project, capfd).startswith("binary.cache-unavailable: ")


def test_refuses_a_checkout_install_that_no_override_completes(
    project: _Project, capfd: pytest.CaptureFixture[str]
) -> None:
    refusal = _refusal(project, capfd)

    assert refusal.startswith("binary.unpublished: ")
    assert "[tool.seampact.binary]" in refusal


def test_refuses_a_binary_of_another_platform(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    # A Mach-O header on Linux, an ELF one on macOS.
    header = b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" if sys.platform == "linux" else _ELF_HEADER + b"\xb7\x00"
    built_for = "Darwin arm64" if sys.platform == "linux" else "Linux aarch64"
    project.stub.write_bytes(header)
    project.pin(hashlib.sha256(header).hexdigest())

    refusal = _refusal(project, capfd)

    assert refusal.startswith("binary.platform-mismatch: ")
    assert f"is built for {built_for}; this host is " in refusal


def test_refuses_a_file_the_system_cannot_execute(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    project.stub.write_bytes(b"\x00not an executable")
    project.pin(hashlib.sha256(project.stub.read_bytes()).hexdigest())

    refusal = _refusal(project, capfd)

    assert refusal.startswith("binary.start-failed: ")
    assert "noexec" in refusal


@pytest.mark.parametrize(
    ("table", "code", "fragment"),
    [
        ('path = "stub"\n', "binary.pin-missing", "no `sha256`"),
        (f'path = "stub"\nsha256 = "{"A" * 64}"\n', "binary.pin-invalid", "64 lowercase hexadecimal"),
        (f'path = "stub"\nsha256 = "{_WRONG_HASH}"\nextra = 1\n', "binary.pin-invalid", "unknown key"),
        (f'path = "absent"\nsha256 = "{_WRONG_HASH}"\n', "binary.pin-invalid", "not a readable file"),
        (f'path = "a"\nurl = "https://x"\nsha256 = "{_WRONG_HASH}"\n', "binary.pin-invalid", "exactly one"),
        ('version = "1.0.0"\nsha256 = {}\n', "binary.pin-missing", "no hash for"),
        (f'version = "1.0.0"\nsha256 = {{ mystery = "{_WRONG_HASH}" }}\n', "binary.pin-invalid", "no release binary"),
    ],
)
def test_refuses_an_override_without_a_valid_pin(
    project: _Project, capfd: pytest.CaptureFixture[str], table: str, code: str, fragment: str
) -> None:
    project.write_stub("")
    project.pyproject(f"[tool.seampact.binary]\n{table}")

    refusal = _refusal(project, capfd)

    assert refusal.startswith(f"{code}: ")
    assert fragment in refusal
    assert not project.marker.exists()


def test_refuses_an_override_set_by_a_workspace_member(project: _Project, capfd: pytest.CaptureFixture[str]) -> None:
    member = project.directory / "libs" / "plugin"
    member.mkdir(parents=True)
    (member / "pyproject.toml").write_text(
        f'[tool.seampact.binary]\npath = "x"\nsha256 = "{_WRONG_HASH}"\n', encoding="utf-8"
    )
    project.pyproject('[tool.uv.workspace]\nmembers = ["libs/*"]\n')

    refusal = _refusal(project, capfd)

    assert refusal.startswith("binary.override-not-root: ")
    assert str(member / "pyproject.toml") in refusal


def test_the_module_runs_the_same_launcher_from_the_working_directory(project: _Project) -> None:
    project.write_stub("")
    project.pin(_WRONG_HASH)

    answer = subprocess.run(
        [sys.executable, "-I", "-m", "seampact.compiler", "generate"],
        cwd=project.directory,
        env=project.environment,
        capture_output=True,
        text=True,
        check=False,
    )

    assert answer.returncode == _REFUSED
    assert answer.stderr.startswith(f"binary.hash-mismatch: The compiler binary '{project.stub.resolve()}'")
