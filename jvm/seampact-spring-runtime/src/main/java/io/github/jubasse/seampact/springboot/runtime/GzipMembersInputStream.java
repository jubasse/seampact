package io.github.jubasse.seampact.springboot.runtime;

import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.util.zip.CRC32;
import java.util.zip.DataFormatException;
import java.util.zip.Inflater;

/**
 * A `gzip` body read member after member, as the Node targets read it: every member is decoded and checked against
 * its trailer, and bytes after a member that start no member are an {@link IOException}, where the JDK's
 * `GZIPInputStream` drops them without a word. Any failure is an {@link IOException}.
 */
final class GzipMembersInputStream extends InputStream {
    private static final int FIRST_MAGIC_BYTE = 0x1f;
    private static final int SECOND_MAGIC_BYTE = 0x8b;
    private static final int DEFLATE_METHOD = 8;
    private static final int FIXED_HEADER_BYTES = 10;
    private static final int TRAILER_BYTES = 8;
    private static final int FLAG_HEADER_CRC = 2;
    private static final int FLAG_EXTRA = 4;
    private static final int FLAG_NAME = 8;
    private static final int FLAG_COMMENT = 16;
    private static final int BYTE_MASK = 0xff;
    private static final long INT_MASK = 0xffffffffL;

    private final byte[] sent;
    private final CRC32 checksum = new CRC32();
    private int offset;
    private boolean anyMemberRead;
    private Inflater inflater;
    private long memberBytes;

    GzipMembersInputStream(byte[] sent) {
        this.sent = sent;
    }

    @Override
    public int read() throws IOException {
        byte[] one = new byte[1];
        int read = read(one, 0, 1);

        return read == -1 ? -1 : one[0] & BYTE_MASK;
    }

    @Override
    public int read(byte[] target, int from, int length) throws IOException {
        if (length == 0) return 0;

        while (true) {
            if (inflater == null) {
                if (anyMemberRead && offset == sent.length) return -1;

                startMember();
            }

            int inflated = inflate(target, from, length);
            if (inflated > 0) {
                checksum.update(target, from, inflated);
                memberBytes += inflated;

                return inflated;
            }

            if (inflater.finished()) {
                endMember();
            } else if (inflater.needsInput() || inflater.needsDictionary()) {
                throw new EOFException("the gzip member is cut before its end");
            }
        }
    }

    @Override
    public void close() {
        if (inflater != null) inflater.end();
        inflater = null;
    }

    private int inflate(byte[] target, int from, int length) throws IOException {
        try {
            return inflater.inflate(target, from, length);
        } catch (DataFormatException corrupt) {
            throw new IOException("the gzip member is corrupt", corrupt);
        }
    }

    private void startMember() throws IOException {
        offset = afterHeader();
        inflater = new Inflater(true);
        inflater.setInput(sent, offset, sent.length - offset);
        checksum.reset();
        memberBytes = 0;
        anyMemberRead = true;
    }

    private void endMember() throws IOException {
        int trailerStart = sent.length - inflater.getRemaining();
        if (sent.length - trailerStart < TRAILER_BYTES) throw new EOFException("the gzip trailer is cut");

        long expectedChecksum = littleEndianInt(trailerStart);
        long expectedSize = littleEndianInt(trailerStart + 4);
        if (expectedChecksum != checksum.getValue() || expectedSize != (memberBytes & INT_MASK)) {
            throw new IOException("the gzip trailer does not match the member");
        }

        offset = trailerStart + TRAILER_BYTES;
        inflater.end();
        inflater = null;
    }

    private int afterHeader() throws IOException {
        if (sent.length - offset < FIXED_HEADER_BYTES) throw new EOFException("the gzip header is cut");
        if (unsigned(offset) != FIRST_MAGIC_BYTE || unsigned(offset + 1) != SECOND_MAGIC_BYTE) {
            throw new IOException("not in gzip format");
        }
        if (unsigned(offset + 2) != DEFLATE_METHOD) throw new IOException("unsupported gzip compression method");

        int flags = unsigned(offset + 3);
        int position = offset + FIXED_HEADER_BYTES;
        if ((flags & FLAG_EXTRA) != 0) position += 2 + littleEndianShort(position);
        if ((flags & FLAG_NAME) != 0) position = afterZeroTerminated(position);
        if ((flags & FLAG_COMMENT) != 0) position = afterZeroTerminated(position);
        if ((flags & FLAG_HEADER_CRC) != 0) position += 2;
        if (position > sent.length) throw new EOFException("the gzip header is cut");

        return position;
    }

    private int afterZeroTerminated(int start) throws IOException {
        for (int position = start; position < sent.length; position++) {
            if (sent[position] == 0) return position + 1;
        }

        throw new EOFException("the gzip header is cut");
    }

    private int littleEndianShort(int position) throws IOException {
        if (position + 2 > sent.length) throw new EOFException("the gzip header is cut");

        return unsigned(position) | unsigned(position + 1) << 8;
    }

    private long littleEndianInt(int position) {
        return (unsigned(position) | unsigned(position + 1) << 8 | unsigned(position + 2) << 16
                        | (long) unsigned(position + 3) << 24)
                & INT_MASK;
    }

    private int unsigned(int position) {
        return sent[position] & BYTE_MASK;
    }
}
