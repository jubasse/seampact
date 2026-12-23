"""The binary a `seampact-compiler` platform wheel holds: the release asset, unchanged, under `bin/` of this package,
and the SHA-256 the wheel build recorded beside it. The file is only a source: `install_binary` hashes it against the
record and runs a private copy, never this file."""

import json
import os
from dataclasses import dataclass
from typing import Final

from seampact.compiler.binary import release_assets
from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError

# Both names are written by `hatch_build.py`.
_RECORD_FILE: Final = "wheel-binary.json"
_BINARY_DIRECTORY: Final = "bin"

_PACKAGE_DIRECTORY: Final = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

REINSTALL_FIX: Final = "Reinstall seampact-compiler; its wheel holds the binary and the SHA-256 of its build."


@dataclass(frozen=True, slots=True)
class WheelBinary:
    path: str
    sha256: str


def wheel_binary(package_directory: str = _PACKAGE_DIRECTORY) -> WheelBinary | None:
    """The binary of the installed wheel, or `None` for an install from a checkout, which holds none. Raises
    `binary.pin-invalid` when the record does not name a release asset and its hash."""
    record_file = os.path.join(package_directory, _RECORD_FILE)

    try:
        with open(record_file, encoding="utf-8") as handle:
            record = json.load(handle)
    except FileNotFoundError:
        return None
    except (OSError, ValueError) as error:
        raise _invalid(f"'{record_file}' cannot be read as JSON ({error})") from error

    asset = record.get("asset") if isinstance(record, dict) else None
    sha256 = record.get("sha256") if isinstance(record, dict) else None

    if asset not in release_assets.BINARIES or not release_assets.is_sha256(sha256):
        raise _invalid(f"'{record_file}' does not name a release binary and its SHA-256")

    return WheelBinary(os.path.join(package_directory, _BINARY_DIRECTORY, asset), sha256)


def _invalid(problem: str) -> BinaryRefusedError:
    return BinaryRefusedError(
        BinaryFailureCode.PIN_INVALID, f"The binary pin of seampact-compiler is invalid: {problem}.", REINSTALL_FIX
    )
