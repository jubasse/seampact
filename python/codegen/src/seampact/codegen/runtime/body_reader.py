"""Step 1's bounded body read: a declared `Content-Length` above the route's limit is refused before reading; the
chunks are read as they arrive, `gzip` and `deflate` decoded with `zlib`, and refused as soon as the encoded or the
decoded bytes pass the limit; another content coding is refused, and a corrupt compressed body is the client's."""

import zlib
from collections.abc import AsyncIterator
from dataclasses import dataclass
from typing import Final

PAYLOAD_TOO_LARGE_ROLE: Final = "payloadTooLarge"
UNSUPPORTED_MEDIA_TYPE_ROLE: Final = "unsupportedMediaType"
SCHEMA_INVALID_ROLE: Final = "schemaInvalid"

_IDENTITY_CODINGS: Final = frozenset({"", "identity"})
_GZIP_WINDOW: Final = 16 + zlib.MAX_WBITS
_WINDOWS: Final = {"gzip": _GZIP_WINDOW, "x-gzip": _GZIP_WINDOW, "deflate": zlib.MAX_WBITS}


@dataclass(frozen=True, slots=True, repr=False)
class BodyRead:
    """The decoded bytes, or the role of the refusal; `repr` never shows the bytes."""

    data: bytes
    refused_role: str | None = None

    def __repr__(self) -> str:
        return f"BodyRead(data=[redacted], refused_role={self.refused_role!r})"


def _inflate(
    inflater: "zlib._Decompress", window: int, chunk: bytes, max_length: int
) -> "tuple[zlib._Decompress, bytes]":
    """Inflates `chunk`, a `gzip` body made of several members read member after member as on Node; bytes that
    start no member, and any byte after a `deflate` stream, raise `zlib.error`. Returns the inflater to go on with."""
    decoded = bytearray()
    pending = chunk

    while pending and len(decoded) < max_length:
        if inflater.eof:
            if window != _GZIP_WINDOW:
                raise zlib.error("data after the end of the deflate stream")

            inflater = zlib.decompressobj(window)

        decoded.extend(inflater.decompress(pending, max_length - len(decoded)))
        pending = inflater.unused_data

    return inflater, bytes(decoded)


async def read_body(
    chunks: AsyncIterator[bytes], declared_length: str | None, content_encoding: str | None, limit_bytes: int
) -> BodyRead:
    if declared_length is not None and declared_length.isdigit() and int(declared_length) > limit_bytes:
        return BodyRead(b"", PAYLOAD_TOO_LARGE_ROLE)

    coding = (content_encoding or "").strip().lower()

    if coding not in _IDENTITY_CODINGS and coding not in _WINDOWS:
        return BodyRead(b"", UNSUPPORTED_MEDIA_TYPE_ROLE)

    window = _WINDOWS.get(coding)
    inflater = zlib.decompressobj(window) if window is not None else None
    received = 0
    data = bytearray()

    async for chunk in chunks:
        received += len(chunk)

        if received > limit_bytes:
            return BodyRead(b"", PAYLOAD_TOO_LARGE_ROLE)

        try:
            if inflater is None or window is None:
                decoded = chunk
            else:
                # One byte past the limit is enough to refuse, so a small bomb never inflates in full.
                inflater, decoded = _inflate(inflater, window, chunk, limit_bytes - len(data) + 1)
        except zlib.error:
            return BodyRead(b"", SCHEMA_INVALID_ROLE)

        data.extend(decoded)

        if len(data) > limit_bytes:
            return BodyRead(b"", PAYLOAD_TOO_LARGE_ROLE)

    if inflater is not None and not inflater.eof and received > 0:
        return BodyRead(b"", SCHEMA_INVALID_ROLE)

    return BodyRead(bytes(data))
