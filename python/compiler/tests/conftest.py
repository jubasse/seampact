"""Fixtures shared by the tests of `seampact-compiler`: a project whose binary is a shell script, and its cache rule."""

import hashlib
import os
from collections.abc import Callable
from pathlib import Path

import pytest

from seampact.compiler.binary.posix_cache_safety import PathFact, PathFacts, PosixCacheSafety, PosixPathFacts

_ROOT_UID = 0
_WORLD_READABLE_DIRECTORY = 0o755


class _TrustedAncestorFacts:
    """The real facts below the cache root; above it a root-owned `0755` directory, since a test's temporary
    directory sits under the world-writable `/tmp`."""

    def __init__(self, cache_root: Path) -> None:
        self._cache_root = os.path.realpath(cache_root)
        self._real: PathFacts = PosixPathFacts()

    def of(self, path: str) -> PathFact | None:
        if path == self._cache_root or path.startswith(self._cache_root + os.sep):
            return self._real.of(path)

        return PathFact(False, _ROOT_UID, self.current_gid(), _WORLD_READABLE_DIRECTORY)

    def current_uid(self) -> int:
        return self._real.current_uid()

    def current_gid(self) -> int:
        return self._real.current_gid()


@pytest.fixture
def trusting_ancestors() -> Callable[[Path], PosixCacheSafety]:
    """The POSIX cache rule of a test's cache root: its own facts below the root, trusted ones above it."""
    return lambda cache_root: PosixCacheSafety(_TrustedAncestorFacts(cache_root))


class StubProject:
    """A project directory whose `[tool.seampact.binary]` names a stub binary, a shell script beside it."""

    def __init__(self, directory: Path) -> None:
        self.directory = directory
        self.stub = directory / "stub"
        self.cache = directory / "cache"
        self.marker = directory / "started"
        self.environment = {"XDG_CACHE_HOME": str(self.cache), "PATH": os.environ["PATH"]}
        self.safety = PosixCacheSafety(_TrustedAncestorFacts(self.cache))

    def pyproject(self, tables: str) -> None:
        (self.directory / "pyproject.toml").write_text(f'[project]\nname = "app"\n{tables}', encoding="utf-8")

    def write_stub(self, body: str) -> str:
        """Writes a script that touches `marker` before `body`, and returns its SHA-256."""
        self.stub.write_text(f'#!/bin/sh\ntouch "{self.marker}"\n{body}\n', encoding="utf-8")

        return hashlib.sha256(self.stub.read_bytes()).hexdigest()

    def pin(self, sha256: str) -> None:
        self.pyproject(f'[tool.seampact.binary]\npath = "stub"\nsha256 = "{sha256}"\n')

    def pin_stub(self, body: str) -> str:
        sha256 = self.write_stub(body)
        self.pin(sha256)

        return sha256


@pytest.fixture
def project(tmp_path: Path) -> StubProject:
    return StubProject(tmp_path)
