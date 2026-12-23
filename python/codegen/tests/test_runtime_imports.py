"""The runtimes generated code imports load in an app installed without the generator, so without `seampact.ir`."""

import subprocess
import sys
from typing import Final

import pytest

_IMPORT_EVERY_MODULE_WITHOUT_THE_IR: Final = """
import importlib
import pkgutil
import sys


class _WithoutTheIr:
    def find_spec(self, name, path=None, target=None):
        if name == "seampact.ir" or name.startswith("seampact.ir."):
            raise ModuleNotFoundError(f"No module named {name!r}", name=name)

        return None


sys.meta_path.insert(0, _WithoutTheIr())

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
def test_every_runtime_module_imports_without_the_ir(runtime_package: str) -> None:
    run = subprocess.run(
        [sys.executable, "-c", _IMPORT_EVERY_MODULE_WITHOUT_THE_IR, runtime_package],
        capture_output=True,
        text=True,
        check=False,
    )

    assert run.returncode == 0, run.stderr
