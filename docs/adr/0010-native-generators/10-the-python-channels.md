### The Python channels

pip installs platform wheels and picks the one that matches the machine, so the binary travels as a wheel, `seampact-compiler`, and a Python build machine needs no Node.js ([A48](../../decisions.md#a48)).

- **Launcher.** `seampact-compiler` holds no generation logic. Its `seampact` command (also `python -m seampact.compiler`) installs the pinned binary and runs it from the project directory with every argument, the standard streams and the whole environment unchanged, on an argument list with no shell and no deadline, except that it adds one `--installed pypi:<name>=<version>` per installed distribution to `generate` and `check`. The exit code is the binary's, `128 + n` for signal `n`; the launcher's own refusals are one line on standard error with exit 1, and a file the system cannot execute is `binary.start-failed`.
- **Django command.** `manage.py seampact_generate` runs the launcher with `generate`, `--force` and `--config`; without `seampact-compiler` installed it answers `binary.package-missing`.
- **Wheels.** `seampact-compiler` ships one platform wheel per release asset, holding that asset unchanged and its SHA-256: x86_64 and aarch64 Linux, x86_64 and arm64 macOS, and win_amd64. The Linux binaries are static, so each Linux wheel carries a `manylinux_2_17` and a `musllinux_1_2` tag; the macOS wheels carry `macosx_13_0`. It has no sdist, so pip never builds the binary. It is a development dependency: a production install of an app leaves it out.
- **Pin.** The wheel's own binary is checked against the SHA-256 recorded in the wheel. The root project's `pyproject.toml` overrides it under `[tool.seampact.binary]` with one of: a version with all its hashes, a mirror `url` with all its hashes, or a local `path` with its hash, with the PHP rules for a mirror `url` and a relative `path`. A table set by a dependency is refused.
- **Pin refusals.** They are PHP's: an override with no hash (`binary.pin-missing`); a malformed hash or an unknown asset (`binary.pin-invalid`); a file whose hash differs from the pin (`binary.hash-mismatch`, naming both values); a `[tool.seampact.binary]` table outside the root project's `pyproject.toml` (`binary.override-not-root`, naming the file).
- **Cache.** The cache root is `$XDG_CACHE_HOME/seampact`, else `$HOME/.cache/seampact`; on Windows it is `%LOCALAPPDATA%\seampact`. The binary, from the wheel or a `path` override, is copied owner-only into `<cache root>/<sha256>/` and only that copy runs. The cache, install and check rules are PHP's, with their codes (`binary.cache-unavailable`, `binary.cache-unsafe`); the primary group is read with `os.getgid()` on POSIX; on Windows the per-user ACL of `%LOCALAPPDATA%` stands in for the owner and group checks, as for PHP.
- **Platforms.** `sys.platform` gives the OS and `platform.machine()` the arch. The C library of a Linux host does not matter.

  | `sys.platform` | `platform.machine()` | Release asset |
  |---|---|---|
  | `linux` | `x86_64` | `seampact-linux-x64` |
  | `linux` | `aarch64` | `seampact-linux-arm64` |
  | `darwin` | `x86_64` | `seampact-darwin-x64` |
  | `darwin` | `arm64` | `seampact-darwin-arm64` |
  | `win32` | `AMD64` | `seampact-win32-x64.exe` |

  The platform unit tests of `seampact-compiler` pin these values. Any other host is refused (`binary.platform-unsupported`, naming the OS and arch), and a binary built for another platform is refused before it starts (`binary.platform-mismatch`).
- **What the binary does.** Everything else is its own, as for PHP. It reads no installed Python version yet, so the framework version and the runtime version of a Python entry are not checked.
- **`use` form.** An app config names a Python target by its short id (`use: fastapi`), as for every first-party target ([ADR 0031](../0031-rust-core.md)).
- **Until publication.** The compiler and the pip packages are published once, at v1: until then there is no `seampact-compiler` wheel on an index. A checkout install holds no binary and is refused by name (`binary.unpublished`) without an override. The `version` and `url` overrides download as PHP's do; a `path` override with its hash, or a `url` override on a mirror of your own builds, is the way to the binary until then.
