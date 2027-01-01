"""The version check of a release build: a call names its release version, and the compiler is at it."""

import re
from pathlib import Path

import pytest

from release_version import ReleaseVersionError, release_version


def _checkout(root: Path, compiler_version: str) -> Path:
    (root / "python" / "compiler").mkdir(parents=True)
    (root / "python" / "compiler" / "pyproject.toml").write_text(
        f'[project]\nname = "seampact-compiler"\nversion = "{compiler_version}"\n', encoding="utf-8"
    )

    return root


def test_a_build_outside_a_call_carries_the_checkout_version(tmp_path: Path) -> None:
    assert release_version(_checkout(tmp_path, "0.0.0"), None) == "0.0.0"


def test_a_call_at_the_stamped_version_carries_it(tmp_path: Path) -> None:
    assert release_version(_checkout(tmp_path, "1.2.0"), "1.2.0") == "1.2.0"


def test_a_call_at_a_release_candidate_finds_the_compiler_in_its_pep_440_spelling(tmp_path: Path) -> None:
    assert release_version(_checkout(tmp_path, "0.1.0rc1"), "0.1.0-rc.1") == "0.1.0-rc.1"


def test_a_call_at_another_release_candidate_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ReleaseVersionError, match=re.escape("is at 0.1.0rc1")):
        release_version(_checkout(tmp_path, "0.1.0rc1"), "0.1.0-rc.2")


def test_a_call_on_an_unstamped_compiler_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ReleaseVersionError, match=re.escape("is at 0.0.0")):
        release_version(_checkout(tmp_path, "0.0.0"), "1.2.0")


def test_a_call_with_an_empty_version_is_refused_by_name(tmp_path: Path) -> None:
    with pytest.raises(ReleaseVersionError, match="`version` input is empty"):
        release_version(_checkout(tmp_path, "0.0.0"), "")
