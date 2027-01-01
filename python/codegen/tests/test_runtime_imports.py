"""Every module of the runtimes generated code imports loads."""

import subprocess
import sys
from typing import Final

import pytest

_IMPORT_EVERY_MODULE: Final = """
import importlib
import pkgutil
import sys

import django
from django.conf import settings

settings.configure(
    INSTALLED_APPS=["django.contrib.contenttypes", "django.contrib.auth", "rest_framework", "seampact.django"]
)
django.setup()

package = importlib.import_module(sys.argv[1])

for module in pkgutil.walk_packages(package.__path__, f"{package.__name__}."):
    importlib.import_module(module.name)
"""


@pytest.mark.parametrize(
    "runtime_package",
    [
        "seampact.codegen.runtime",
        "seampact.hooks",
        "seampact.django.runtime",
        "seampact.drf.runtime",
        "seampact.ninja.runtime",
        "seampact.fastapi.runtime",
    ],
)
def test_every_runtime_module_imports(runtime_package: str) -> None:
    run = subprocess.run(
        [sys.executable, "-c", _IMPORT_EVERY_MODULE, runtime_package],
        capture_output=True,
        text=True,
        check=False,
    )

    assert run.returncode == 0, run.stderr
