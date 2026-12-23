"""The binary a `version` or `url` override downloads over a local TLS server with its certificate verified: checked
against its pin and cached, or refused by name."""

import errno
import hashlib
import http.server
import os
import ssl
import stat
import subprocess
import threading
from collections.abc import Callable, Iterator
from pathlib import Path

import pytest

from seampact.compiler.binary import BinaryFailureCode, BinaryRefusedError, HostPlatform, install_compiler_binary
from seampact.compiler.binary.download import BinaryDownload
from seampact.compiler.binary.posix_cache_safety import PosixCacheSafety
from seampact.compiler.binary.root_project import RootProject

_ASSETS_PATH = "/assets/"
_TRUNCATED_PATH = "/truncated/"
_TRUNCATED_BYTES_SENT = 10
_TRUNCATED_BYTES_PROMISED = 100


class _TlsServer:
    """Serves each of `assets` by name under `/assets/`, by the last segment of the path, and answers that go wrong."""

    def __init__(self, directory: Path) -> None:
        self.certificate = directory / "server.pem"
        self.requests: list[str] = []
        self.assets: dict[str, bytes] = {}
        self._make_certificate(directory)
        server = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self) -> None:
                server.requests.append(self.path)
                self._answer()

            def log_message(self, format: str, *args: object) -> None:
                return

            def _answer(self) -> None:
                asset = server.assets.get(self.path.rsplit("/", 1)[-1])

                if self.path.startswith(_ASSETS_PATH) and asset is not None:
                    self._send(200, asset)
                elif self.path.startswith("/loop/"):
                    self._redirect(self.path)
                elif self.path.startswith("/downgrade/"):
                    self._redirect("http://127.0.0.1/asset")
                elif self.path.startswith(_TRUNCATED_PATH):
                    self._truncated()
                elif self.path.startswith("/two-locations/"):
                    self._redirect("/asset", "/elsewhere")
                elif self.path.startswith("/user-info/"):
                    self._redirect("https://user:secret@example.test/asset")
                elif self.path.startswith("/bad-port/"):
                    self._redirect("https://127.0.0.1:99999/asset")
                else:
                    self._send(404, b"no")

            def _truncated(self) -> None:
                self.send_response(200)
                self.send_header("Content-Length", str(_TRUNCATED_BYTES_PROMISED))
                self.end_headers()
                self.wfile.write(b"x" * _TRUNCATED_BYTES_SENT)

            def _redirect(self, *locations: str) -> None:
                self.send_response(302)

                for location in locations:
                    self.send_header("Location", location)

                self.send_header("Content-Length", "0")
                self.end_headers()

            def _send(self, status: int, body: bytes) -> None:
                self.send_response(status)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

        self._httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(self.certificate)
        self._httpd.socket = context.wrap_socket(self._httpd.socket, server_side=True)
        self.port = self._httpd.server_address[1]
        self._thread = threading.Thread(target=self._httpd.serve_forever, daemon=True)
        self._thread.start()

    def url(self, path: str) -> str:
        return f"https://127.0.0.1:{self.port}{path}"

    def stop(self) -> None:
        self._httpd.shutdown()
        self._httpd.server_close()

    def _make_certificate(self, directory: Path) -> None:
        subprocess.run(
            [
                "openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
                "-keyout", str(self.certificate), "-out", str(self.certificate), "-days", "1",
                "-subj", "/CN=127.0.0.1", "-addext", "subjectAltName=IP:127.0.0.1",
            ],
            check=True,
            capture_output=True,
            cwd=directory,
        )  # fmt: skip


@pytest.fixture
def server(tmp_path: Path) -> Iterator[_TlsServer]:
    tls = _TlsServer(tmp_path)
    yield tls
    tls.stop()


# The stub binary touches the file its first argument names, so a test sees that it ran.
_STUB = b'#!/bin/sh\ntouch "$1"\n'
_STUB_SHA256 = hashlib.sha256(_STUB).hexdigest()
_OTHER_SHA256 = "0" * 64
_HOST = HostPlatform("Linux", "x86_64")
_HOST_ASSET = "seampact-linux-x64"
_RELEASE_ASSETS = (
    "seampact-linux-x64",
    "seampact-linux-arm64",
    "seampact-darwin-x64",
    "seampact-darwin-arm64",
    "seampact-win32-x64.exe",
)

skip_on_windows = pytest.mark.skipif(os.name == "nt", reason="the stub binary is a shell script")


def _binary_override(tmp_path: Path, source: str, host_sha256: str) -> None:
    hashes = "".join(
        f'"{asset}" = "{host_sha256 if asset == _HOST_ASSET else _OTHER_SHA256}"\n' for asset in _RELEASE_ASSETS
    )
    (tmp_path / "pyproject.toml").write_text(
        f"[project]\nname = 'app'\n[tool.seampact.binary]\n{source}\n[tool.seampact.binary.sha256]\n{hashes}",
        encoding="utf-8",
    )


def _install_downloaded(
    tmp_path: Path, server: _TlsServer, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> str:
    # The release URL `<base>/v<version>/<asset>` is served by its last segment.
    download = BinaryDownload(server.url("/assets"), 10.0, str(server.certificate))
    cache = tmp_path / "cache"

    return install_compiler_binary(
        RootProject.locate(str(tmp_path)), _HOST, {"XDG_CACHE_HOME": str(cache)}, trusting_ancestors(cache), download
    ).path


def _download_refusal(
    tmp_path: Path, server: _TlsServer, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> BinaryRefusedError:
    with pytest.raises(BinaryRefusedError) as refused:
        _install_downloaded(tmp_path, server, trusting_ancestors)

    return refused.value


@skip_on_windows
@pytest.mark.parametrize("source", ['version = "1.2.3"', "url = 'MIRROR'"], ids=["version", "mirror url"])
def test_an_override_downloads_the_host_asset_and_runs_it(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety], source: str
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, source.replace("MIRROR", server.url(_ASSETS_PATH)), _STUB_SHA256)

    installed = _install_downloaded(tmp_path, server, trusting_ancestors)
    subprocess.run([installed, str(tmp_path / "started")], check=True)

    assert installed.startswith(str(tmp_path / "cache" / "seampact"))
    assert Path(installed).read_bytes() == _STUB
    assert (tmp_path / "started").exists()
    assert server.requests[-1].endswith(_HOST_ASSET)


@skip_on_windows
def test_a_downloaded_asset_whose_hash_is_not_the_pin_is_refused_and_nothing_installed(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, 'version = "1.2.3"', _OTHER_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.HASH_MISMATCH
    assert _STUB_SHA256 in failure.message
    assert list((tmp_path / "cache" / "seampact" / _OTHER_SHA256).iterdir()) == []


@skip_on_windows
def test_a_missing_asset_is_refused_by_its_url_and_status(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    _binary_override(tmp_path, f"url = '{server.url('/missing').replace('://', '://user:secret@')}'", _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert "answered HTTP 404" in failure.message
    assert "secret" not in failure.message
    assert list((tmp_path / "cache" / "seampact" / _STUB_SHA256).iterdir()) == []


@skip_on_windows
def test_an_http_mirror_is_refused_before_the_cache_is_touched(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    _binary_override(tmp_path, "url = 'http://127.0.0.1/assets'", _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert "not an absolute https: URL" in failure.message
    assert not (tmp_path / "cache").exists()


@skip_on_windows
def test_a_cached_download_is_reused_without_another_request(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, 'version = "1.2.3"', _STUB_SHA256)

    first = _install_downloaded(tmp_path, server, trusting_ancestors)
    del server.assets[_HOST_ASSET]
    second = _install_downloaded(tmp_path, server, trusting_ancestors)

    assert second == first
    assert len(server.requests) == 1


_REAL_FDOPEN = os.fdopen


class _CacheFile:
    """The file the installer streams a download into: records its mode at each write, and fails each write with
    `write_error` when one is given, as a full disk does."""

    def __init__(self, descriptor: int, write_error: OSError | None) -> None:
        self.modes: list[int] = []
        self._descriptor = descriptor
        self._file = _REAL_FDOPEN(descriptor, "wb")
        self._write_error = write_error

    def __enter__(self) -> "_CacheFile":
        return self

    def __exit__(self, *_: object) -> None:
        self._file.close()

    def write(self, chunk: bytes) -> int:
        self.modes.append(stat.S_IMODE(os.fstat(self._descriptor).st_mode))

        if self._write_error is not None:
            raise self._write_error

        return self._file.write(chunk)


def _watch_cache_files(monkeypatch: pytest.MonkeyPatch, write_error: OSError | None) -> list[_CacheFile]:
    opened: list[_CacheFile] = []

    def fdopen(descriptor: int, mode: str) -> _CacheFile:
        opened.append(_CacheFile(descriptor, write_error))

        return opened[-1]

    monkeypatch.setattr(os, "fdopen", fdopen)

    return opened


@skip_on_windows
def test_a_cache_that_cannot_be_written_is_refused_as_unsafe_and_keeps_no_temporary_file(
    server: _TlsServer,
    tmp_path: Path,
    trusting_ancestors: Callable[[Path], PosixCacheSafety],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, 'version = "1.2.3"', _STUB_SHA256)
    _watch_cache_files(monkeypatch, OSError(errno.ENOSPC, "No space left on device"))

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.CACHE_UNSAFE
    assert "No space left on device" in failure.message
    assert "free space" in failure.fix
    assert list((tmp_path / "cache" / "seampact" / _STUB_SHA256).iterdir()) == []


@skip_on_windows
def test_the_download_is_not_executable_before_its_hash_matches(
    server: _TlsServer,
    tmp_path: Path,
    trusting_ancestors: Callable[[Path], PosixCacheSafety],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, 'version = "1.2.3"', _STUB_SHA256)
    opened = _watch_cache_files(monkeypatch, None)

    installed = _install_downloaded(tmp_path, server, trusting_ancestors)

    assert [file.modes for file in opened] == [[0o600]]
    assert stat.S_IMODE(os.stat(installed).st_mode) == 0o700


@skip_on_windows
def test_a_body_cut_before_its_length_is_a_fetch_failure(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    _binary_override(tmp_path, f"url = '{server.url(_TRUNCATED_PATH)}'", _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert f"ended after {_TRUNCATED_BYTES_SENT} of {_TRUNCATED_BYTES_PROMISED} bytes" in failure.message
    assert list((tmp_path / "cache" / "seampact" / _STUB_SHA256).iterdir()) == []


@skip_on_windows
@pytest.mark.parametrize("character", ["\\u0000", " ", "\\n"], ids=["nul", "space", "newline"])
def test_a_url_holding_a_control_character_or_a_space_is_refused_before_the_cache_is_touched(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety], character: str
) -> None:
    _binary_override(tmp_path, f'url = "{server.url("/assets")}{character}x"', _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert "was not tried: it holds a control character or a space" in failure.message
    assert not (tmp_path / "cache").exists()


@skip_on_windows
def test_a_mirror_base_with_a_query_is_refused_before_the_cache_is_touched(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    _binary_override(tmp_path, f"url = '{server.url('/assets?token=secret')}'", _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert "has a query or a fragment" in failure.message
    assert "secret" not in failure.message
    assert not (tmp_path / "cache").exists()


@skip_on_windows
@pytest.mark.parametrize(
    ("path", "reason"),
    [
        ("/loop", "redirect"),
        ("/downgrade", "http://127.0.0.1/asset"),
        ("/two-locations", "answered a redirect with more than one Location header"),
        ("/user-info", "which holds a user name or password"),
        ("/bad-port", "99999"),
    ],
)
def test_an_unsafe_redirect_is_refused_by_name(
    server: _TlsServer,
    tmp_path: Path,
    trusting_ancestors: Callable[[Path], PosixCacheSafety],
    path: str,
    reason: str,
) -> None:
    _binary_override(tmp_path, f"url = '{server.url(path)}'", _STUB_SHA256)

    failure = _download_refusal(tmp_path, server, trusting_ancestors).failure

    assert failure.code is BinaryFailureCode.FETCH_FAILED
    assert reason in failure.message
    assert "secret" not in failure.message


@skip_on_windows
def test_a_certificate_the_system_does_not_trust_is_refused(
    server: _TlsServer, tmp_path: Path, trusting_ancestors: Callable[[Path], PosixCacheSafety]
) -> None:
    server.assets[_HOST_ASSET] = _STUB
    _binary_override(tmp_path, f"url = '{server.url('/assets')}'", _STUB_SHA256)
    cache = tmp_path / "cache"

    with pytest.raises(BinaryRefusedError) as refused:
        install_compiler_binary(
            RootProject.locate(str(tmp_path)), _HOST, {"XDG_CACHE_HOME": str(cache)}, trusting_ancestors(cache)
        )

    assert refused.value.failure.code is BinaryFailureCode.FETCH_FAILED
    assert "certificate" in refused.value.failure.message.lower()
    assert server.requests == []
