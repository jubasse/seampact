// Gzip bodies of several members on the Web-standard profile: decoded with `node:zlib`, which reads every member,
// where the runtime provides it, since a `DecompressionStream` may refuse all but the first. The modules are asked of
// the running process, never imported, so a runtime without them still loads the profile.

import type { ByteStream } from "./web-body-stream.js";

/** The source gunzipped with every member read, or undefined where the runtime provides no `node:zlib`. */
export function zlibGunzipped(source: ByteStream): ByteStream | undefined {
  const zlib = globalThis.process?.getBuiltinModule?.("node:zlib");
  const stream = globalThis.process?.getBuiltinModule?.("node:stream");

  if (zlib === undefined || stream === undefined) return undefined;

  const gunzip = zlib.createGunzip();
  let receivedBytes = 0;

  const received = new TransformStream<Uint8Array, Uint8Array>({
    transform(chunk, controller) {
      receivedBytes += chunk.byteLength;
      controller.enqueue(chunk);
    },
  });

  // `node:zlib` ends without an error on zero padding after a member, and on anything behind that padding.
  const wholeInputRead = new TransformStream<Uint8Array, Uint8Array>({
    flush() {
      if (gunzip.bytesWritten !== receivedBytes)
        throw new Error("the gzip body holds bytes after its last member");
    },
  });

  const gunzipPair: object = stream.Duplex.toWeb(gunzip);

  if (!isByteStreamPair(gunzipPair))
    throw new Error(
      "seampact: the runtime's Duplex.toWeb gives no web stream pair to read gzip with",
    );

  return source.pipeThrough(received).pipeThrough(gunzipPair).pipeThrough(wholeInputRead);
}

// Node types `Duplex.toWeb` with `stream/web`, which a program built with the DOM library holds to be other streams.
function isByteStreamPair(pair: object): pair is TransformStream<Uint8Array, Uint8Array> {
  return (
    "readable" in pair &&
    pair.readable instanceof ReadableStream &&
    "writable" in pair &&
    pair.writable instanceof WritableStream
  );
}
