"""The refusals of the Python launcher: the codes are those of the PHP and JVM launchers."""

from dataclasses import dataclass
from enum import StrEnum


class BinaryFailureCode(StrEnum):
    UNPUBLISHED = "binary.unpublished"
    PIN_MISSING = "binary.pin-missing"
    PIN_INVALID = "binary.pin-invalid"
    HASH_MISMATCH = "binary.hash-mismatch"
    FETCH_FAILED = "binary.fetch-failed"
    OVERRIDE_NOT_ROOT = "binary.override-not-root"
    PLATFORM_UNSUPPORTED = "binary.platform-unsupported"
    PLATFORM_MISMATCH = "binary.platform-mismatch"
    CACHE_UNAVAILABLE = "binary.cache-unavailable"
    CACHE_UNSAFE = "binary.cache-unsafe"
    START_FAILED = "binary.start-failed"


@dataclass(frozen=True, slots=True)
class BinaryFailure:
    """Why the seampact binary is not run: the code, what was found, and the fix."""

    code: BinaryFailureCode
    message: str
    fix: str


class BinaryRefusedError(Exception):
    """The seampact binary is refused before it runs. The text is one line in the format of the binary's own."""

    def __init__(self, code: BinaryFailureCode, message: str, fix: str) -> None:
        super().__init__(f"{code.value}: {message} Fix: {fix}")
        self.failure = BinaryFailure(code, message, fix)
