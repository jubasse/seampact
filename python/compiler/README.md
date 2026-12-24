# seampact-compiler

The `seampact` command for Python projects: the wheel holds the seampact binary of your platform, which the command checks against its SHA-256 and runs.

```sh
uv add --dev seampact-compiler
uv run seampact generate
```

With pip, `pip install seampact-compiler`, then `seampact generate`, or `python -m seampact.compiler generate`. Every argument goes to the binary unchanged, and `generate` and `check` also get the versions installed in the environment (`--installed pypi:<name>=<version>`), which the binary checks; so install the launcher in the application's environment. `seampact help` lists the commands. To run your own build, set it in your root `pyproject.toml`:

```toml
[tool.seampact.binary]
path = "<file>"
sha256 = "<its SHA-256>"
```

The macOS binaries are signed ad hoc only, which a pip install does not need.

Guide: https://jubasse.github.io/seampact/concepts/packages/

Part of [seampact](https://github.com/jubasse/seampact). Documentation: https://jubasse.github.io/seampact/
