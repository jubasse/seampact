import { gzipSync } from "node:zlib";
import { afterEach, describe, expect, test, vi } from "vitest";
import { byteStreamOf, decodedStream, readCapped } from "./web-body-stream.js";

const PARTS = ['{"title":', '"sent in ', 'three members"}'];
const THREE_MEMBERS = Buffer.concat(PARTS.map((part) => gzipSync(part)));
const CAP_BYTES = 1024;

async function gunzippedText(body: Uint8Array): Promise<string> {
  const decoded = decodedStream(byteStreamOf(body), "gzip");

  if (decoded === undefined) throw new Error("gzip is not decoded by this runtime");

  const read = await readCapped(decoded, CAP_BYTES);

  if (read.kind !== "complete") throw new Error("the decoded body passed the cap");

  return new TextDecoder().decode(read.bytes);
}

describe("a gzip body on the Web-standard profile", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  test("is read whole when made of several members", async () => {
    await expect(gunzippedText(THREE_MEMBERS)).resolves.toBe(PARTS.join(""));
  });

  test.each([
    ["text that starts no member", Buffer.from("xx")],
    ["zero padding", Buffer.alloc(4)],
    ["zero padding, then text", Buffer.from("\0\0xx")],
    ["a member cut short", gzipSync("more").subarray(0, 8)],
  ])("is refused with %s after its last member", async (_name, trailingBytes) => {
    await expect(gunzippedText(Buffer.concat([THREE_MEMBERS, trailingBytes]))).rejects.toThrow();
  });

  test("of one member is decoded by a runtime without node:zlib", async () => {
    vi.spyOn(process, "getBuiltinModule").mockReturnValue(undefined);

    await expect(gunzippedText(gzipSync("one member"))).resolves.toBe("one member");
  });
});
