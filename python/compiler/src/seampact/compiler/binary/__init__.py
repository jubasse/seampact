"""The seampact binary of a Python project: found, checked against its SHA-256, copied into a private cache and run."""

from seampact.compiler.binary.compiler_binary import install_compiler_binary
from seampact.compiler.binary.failure import BinaryFailureCode, BinaryRefusedError
from seampact.compiler.binary.host_platform import HostPlatform
from seampact.compiler.binary.installed_binary import InstalledBinary
from seampact.compiler.binary.runner import run_binary

__all__ = [
    "BinaryFailureCode",
    "BinaryRefusedError",
    "HostPlatform",
    "InstalledBinary",
    "install_compiler_binary",
    "run_binary",
]
