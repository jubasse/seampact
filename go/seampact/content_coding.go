package seampact

import (
	"bytes"
	"compress/gzip"
	"compress/zlib"
	"errors"
	"io"
	"math"
	"strings"
)

// maxGzipMembers bounds the members of one gzip body: each costs a new decoder, and twenty bytes are enough to send
// one. The tools that write several put 64 KiB of the body in each.
const maxGzipMembers = 1024

var gzipMagic = []byte{0x1f, 0x8b}

var (
	errOverLimit      = errors.New("the body is over its limit")
	errTrailingBytes  = errors.New("the compressed body holds bytes after its end")
	errTooManyMembers = errors.New("the gzip body holds too many members")
	errNotGzip        = errors.New("the body is declared gzip and is not: the client sent it so, or a decompression " +
		"middleware of the app decoded it first; keep such a middleware off the contract's routes")
)

// contentCoding is a Content-Encoding the boundary reads.
type contentCoding int

const (
	codingIdentity contentCoding = iota
	codingGzip
	// codingDeflate is a zlib stream, what HTTP names deflate.
	codingDeflate
)

// parseContentCoding is false for a coding, or a list of them, that the boundary does not read.
func parseContentCoding(value string) (contentCoding, bool) {
	switch strings.ToLower(strings.TrimSpace(value)) {
	case "identity":
		return codingIdentity, true
	case "gzip":
		return codingGzip, true
	case "deflate":
		return codingDeflate, true
	default:
		return codingIdentity, false
	}
}

// decode undoes the coding. It stops at the limit, so that a small body cannot fill the memory.
func (c contentCoding) decode(encoded []byte, limitBytes int64) ([]byte, error) {
	switch c {
	case codingGzip:
		return gunzip(encoded, limitBytes)
	case codingDeflate:
		return inflate(encoded, limitBytes)
	default:
		return encoded, nil
	}
}

func gunzip(encoded []byte, limitBytes int64) ([]byte, error) {
	if !bytes.HasPrefix(encoded, gzipMagic) {
		return nil, errNotGzip
	}

	source := bytes.NewReader(encoded)

	reader, err := gzip.NewReader(source)
	if err != nil {
		return nil, err
	}

	var decoded []byte

	for range maxGzipMembers {
		reader.Multistream(false)

		content, err := readAtMost(reader, limitBytes-int64(len(decoded)))
		if err != nil {
			return nil, err
		}

		decoded = append(decoded, content...)

		if source.Len() == 0 {
			return decoded, nil
		}

		if err := reader.Reset(source); err != nil {
			return nil, err
		}
	}

	return nil, errTooManyMembers
}

func inflate(encoded []byte, limitBytes int64) ([]byte, error) {
	source := bytes.NewReader(encoded)

	reader, err := zlib.NewReader(source)
	if err != nil {
		return nil, err
	}

	decoded, err := readAtMost(reader, limitBytes)
	if err != nil {
		return nil, err
	}

	if source.Len() > 0 {
		return nil, errTrailingBytes
	}

	return decoded, nil
}

// readAtMost reads to the end, or fails past the limit, where io.LimitReader alone would cut in silence.
func readAtMost(source io.Reader, limitBytes int64) ([]byte, error) {
	// One byte more tells a longer source, unless no larger limit exists.
	content, err := io.ReadAll(io.LimitReader(source, min(limitBytes, math.MaxInt64-1)+1))
	if int64(len(content)) > limitBytes {
		return nil, errOverLimit
	}

	return content, err
}
