"""`manage.py seampact_generate`: what it hands to the launcher of `seampact-compiler`, and its refusals."""

import os
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

import django
import pytest
from django.conf import settings
from django.core.management import call_command
from django.core.management.base import CommandError

from seampact.compiler import launcher

if not settings.configured:
    settings.configure(INSTALLED_APPS=["seampact.django"])
    django.setup()


def _answer_with(status: int, monkeypatch: pytest.MonkeyPatch) -> list[tuple[list[str], str, Mapping[str, str]]]:
    """Replaces the launcher by one that exits with `status`; returns the runs it is asked for."""
    runs: list[tuple[list[str], str, Mapping[str, str]]] = []

    def run(arguments: Sequence[str], project_directory: str, environment: Mapping[str, str]) -> int:
        runs.append((list(arguments), project_directory, environment))

        return status

    monkeypatch.setattr(launcher, "run", run)

    return runs


def test_runs_generate_from_the_working_directory_with_the_arguments_passed_on(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    runs = _answer_with(0, monkeypatch)
    monkeypatch.chdir(tmp_path)

    call_command("seampact_generate", "--", "--force", "--config", "app.yaml")

    assert runs == [(["generate", "--force", "--config", "app.yaml"], os.getcwd(), os.environ)]


def test_fails_with_the_status_of_the_binary(monkeypatch: pytest.MonkeyPatch) -> None:
    _answer_with(3, monkeypatch)

    with pytest.raises(CommandError, match=r"^seampact generate exited with status 3\.$"):
        call_command("seampact_generate")


def test_names_the_install_command_without_the_package_and_loads_no_generator(monkeypatch: pytest.MonkeyPatch) -> None:
    for module in [name for name in sys.modules if name.startswith(("seampact.compiler", "seampact.ir"))]:
        monkeypatch.delitem(sys.modules, module)

    monkeypatch.setitem(sys.modules, "seampact.compiler", None)

    with pytest.raises(CommandError) as refused:
        call_command("seampact_generate")

    assert str(refused.value).startswith("binary.package-missing: ")
    assert 'pip install "seampact-django[generate]"' in str(refused.value)
    assert not [name for name in sys.modules if name.startswith("seampact.ir")]
