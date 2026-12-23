"""Starts the private binary copy with an argument list and no shell. The binary inherits the standard streams of this
process and gets the whole environment it is given."""

import subprocess
import sys
from collections.abc import Mapping, Sequence
from typing import Final

from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError
from seampact.compiler.binary.installed_binary import InstalledBinary

_EXIT_SIGNAL_BASE: Final = 128


def run_binary(
    binary: InstalledBinary, arguments: Sequence[str], directory: str, environment: Mapping[str, str]
) -> int:
    """The binary's exit code, or 128 plus the signal that stopped it, as a shell reports it. Raises
    `binary.cache-unsafe`, `binary.hash-mismatch` or `binary.start-failed`."""
    binary.refuse_unless_intact()

    # What Python has buffered comes before the output of the binary, which writes to the same files.
    sys.stdout.flush()
    sys.stderr.flush()

    try:
        process = subprocess.Popen([binary.path, *arguments], cwd=directory, env=dict(environment))
    except OSError as error:
        raise BinaryRefusedError(
            BinaryFailureCode.START_FAILED,
            f"The seampact binary '{binary.path}' did not start: {error.strerror}.",
            "Check that its directory is not mounted `noexec`, and that the binary is a seampact build for this "
            "system.",
        ) from error

    status = _wait_for_exit(process)

    return status if status >= 0 else _EXIT_SIGNAL_BASE - status


def _wait_for_exit(process: subprocess.Popen[bytes]) -> int:
    """No deadline: `seampact test` serves for as long as the command it runs."""
    while True:
        try:
            return process.wait()
        except KeyboardInterrupt:
            # The terminal interrupts the binary too, which stops what it started; its own exit ends the wait.
            continue
