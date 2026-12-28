package seampact

import (
	"bytes"
	"compress/flate"
	"compress/gzip"
	"compress/zlib"
	"errors"
	"io"
	"math"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"testing/iotest"
)

var jsonBody = BodyContract{Media: "application/json", LimitBytes: testLimitBytes}

func compressed(t testing.TB, content string, open func(io.Writer) io.WriteCloser) string {
	t.Helper()

	var encoded bytes.Buffer

	writer := open(&encoded)
	if _, err := io.WriteString(writer, content); err != nil {
		t.Fatal(err)
	}

	if err := writer.Close(); err != nil {
		t.Fatal(err)
	}

	return encoded.String()
}

func gzipped(t testing.TB, content string) string {
	t.Helper()

	return compressed(t, content, func(to io.Writer) io.WriteCloser { return gzip.NewWriter(to) })
}

func deflated(t testing.TB, content string) string {
	t.Helper()

	return compressed(t, content, func(to io.Writer) io.WriteCloser { return zlib.NewWriter(to) })
}

func TestBodyContract_AnnouncedBodyIsRefusedOnItsHeaders(t *testing.T) {
	tests := []struct {
		name     string
		header   http.Header
		length   int64
		transfer []string
		want     error
	}{
		{name: "no content type", length: 2, want: errUnsupportedMedia},
		{name: "chunked without content type", length: -1, transfer: []string{"chunked"}, want: errUnsupportedMedia},
		{name: "another type", header: http.Header{"Content-Type": {"application/merge-patch+json"}}, length: 2, want: errUnsupportedMedia},
		{name: "two types", header: jsonHeader("Content-Type", "application/json"), length: 2, want: errUnsupportedMedia},
		{name: "latin1", header: http.Header{"Content-Type": {"application/json; charset=latin1"}}, length: 2, want: errUnsupportedMedia},
		{name: "br", header: jsonHeader("Content-Encoding", "br"), length: 2, want: errUnsupportedMedia},
		{name: "x-gzip", header: jsonHeader("Content-Encoding", "x-gzip"), length: 2, want: errUnsupportedMedia},
		{name: "empty coding", header: jsonHeader("Content-Encoding", ""), length: 2, want: errUnsupportedMedia},
		{name: "gzip twice", header: jsonHeader("Content-Encoding", "gzip", "Content-Encoding", "gzip"), length: 2, want: errUnsupportedMedia},
		{name: "over the limit", header: jsonHeader(), length: 65, want: payloadTooLargeError{limitBytes: 64}},
		{name: "another type, over the limit", header: http.Header{"Content-Type": {"text/plain"}}, length: 65, want: errUnsupportedMedia},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			body := &countingReader{from: strings.NewReader("{}")}

			_, err := jsonBody.decode(Request{
				Header: test.header, ContentLength: test.length, TransferEncoding: test.transfer, Body: body,
			})
			if !errors.Is(err, test.want) {
				t.Errorf("got %v, want %v", err, test.want)
			}

			if body.reads > 0 {
				t.Error("the body was read")
			}
		})
	}
}

func TestBodyContract_Reads(t *testing.T) {
	limit := `"` + strings.Repeat("a", testLimitBytes-2) + `"`
	tests := []struct {
		name   string
		header http.Header
		body   string
		want   string // empty for no body
	}{
		{name: "nothing", header: http.Header{}},
		{name: "null", header: jsonHeader(), body: "null", want: "null"},
		{name: "case and parameters", header: http.Header{"Content-Type": {" Application/JSON ;x=y"}}, body: "{}", want: "{}"},
		{name: "quoted charset", header: http.Header{"Content-Type": {`application/json;charset="UTF8"`}}, body: "{}", want: "{}"},
		{name: "at the limit", header: jsonHeader(), body: limit, want: limit},
		{name: "identity", header: jsonHeader("Content-Encoding", "identity"), body: "[1]", want: "[1]"},
		{name: "gzip", header: jsonHeader("Content-Encoding", " GZIP "), body: gzipped(t, `"a"`), want: `"a"`},
		{name: "two gzip members", header: jsonHeader("Content-Encoding", "gzip"), body: gzipped(t, "[1,") + gzipped(t, "2]"), want: "[1,2]"},
		{name: "gzip of nothing", header: jsonHeader("Content-Encoding", "gzip"), body: gzipped(t, "")},
		{name: "deflate", header: jsonHeader("Content-Encoding", "deflate"), body: deflated(t, `"a"`), want: `"a"`},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			body, err := jsonBody.decode(Request{Header: test.header, ContentLength: -1, Body: strings.NewReader(test.body)})
			if err != nil {
				t.Fatal(err)
			}

			if (body.value == nil) != (test.want == "") || body.value != nil && canonical(*body.value) != test.want {
				t.Errorf("got %v, want %q", body.value != nil, test.want)
			}
		})
	}
}

func TestBodyContract_RefusesOnceRead(t *testing.T) {
	// Long enough for its compressed form to be under the limit.
	long := `"` + strings.Repeat("a", 1000) + `"`
	// gzip writes a short text as it is, with its header and its checksum.
	shortText := `"` + strings.Repeat("a", testLimitBytes-2) + `"`
	rawDeflate := compressed(t, "{}", func(to io.Writer) io.WriteCloser {
		writer, err := flate.NewWriter(to, flate.DefaultCompression)
		if err != nil {
			t.Fatal(err)
		}

		return writer
	})
	badChecksum := []byte(gzipped(t, "{}"))
	badChecksum[len(badChecksum)-8] ^= 1

	tests := []struct{ name, coding, body string }{
		{"not JSON", "identity", "{"},
		{"a member twice", "identity", `{"a":1,"a":2}`},
		{"not gzip", "gzip", "{}"},
		{"gzip header alone", "gzip", gzipped(t, "{}")[:10]},
		{"gzip header cut", "gzip", gzipped(t, "{}")[:5]},
		{"gzip cut", "gzip", gzipped(t, "{}")[:20]},
		{"gzip with a bad checksum", "gzip", string(badChecksum)},
		{"bytes after gzip", "gzip", gzipped(t, "{}") + "x"},
		{"zeros after gzip", "gzip", gzipped(t, "{}") + "\x00\x00"},
		{"raw deflate", "deflate", rawDeflate},
		{"deflate cut", "deflate", deflated(t, "{}")[:8]},
		{"bytes after deflate", "deflate", deflated(t, "{}") + "x"},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			header := jsonHeader("Content-Encoding", test.coding)

			_, err := jsonBody.decode(Request{Header: header, ContentLength: -1, Body: strings.NewReader(test.body)})
			assertMalformed(t, err, issue{In: InBody, Rule: "type"})
		})
	}

	overLimit := []struct {
		name, coding, body string
		isSmallAsSent      bool
	}{
		{name: "over the limit", coding: "identity", body: long},
		{name: "gzip over the limit once decoded", coding: "gzip", body: gzipped(t, long), isSmallAsSent: true},
		{name: "deflate over the limit once decoded", coding: "deflate", body: deflated(t, long), isSmallAsSent: true},
		{name: "gzip over the limit as sent", coding: "gzip", body: gzipped(t, shortText)},
	}

	for _, test := range overLimit {
		t.Run(test.name, func(t *testing.T) {
			if isSmall := len(test.body) <= testLimitBytes; isSmall != test.isSmallAsSent {
				t.Fatalf("%d bytes sent", len(test.body))
			}

			header := jsonHeader("Content-Encoding", test.coding)

			_, err := jsonBody.decode(Request{Header: header, ContentLength: -1, Body: strings.NewReader(test.body)})
			assertTooLarge(t, err)
		})
	}

	t.Run("bytes no header announced", func(t *testing.T) {
		_, err := jsonBody.decode(Request{ContentLength: -1, Body: strings.NewReader("{}")})
		if !errors.Is(err, errUnsupportedMedia) {
			t.Errorf("got %v", err)
		}
	})
}

func TestBodyContract_WithoutAReader(t *testing.T) {
	if body, err := jsonBody.decode(Request{Header: jsonHeader()}); err != nil || body.value != nil {
		t.Errorf("got %v, %v", body.value, err)
	}
}

func TestBodyContract_NamesTheDecompressionMiddleware(t *testing.T) {
	_, err := jsonBody.decode(Request{Header: jsonHeader("Content-Encoding", "gzip"), Body: strings.NewReader("{}")})
	if !errors.Is(err, errNotGzip) || !strings.Contains(err.Error(), "decompression middleware") {
		t.Errorf("got %v", err)
	}
}

func TestBodyContract_KeepsTheDecompressedBytes(t *testing.T) {
	signed := jsonBody
	signed.KeepRaw = true

	const sent = `{ "a\u0062": 1 }`

	body, err := signed.decode(Request{
		Header: jsonHeader("Content-Encoding", "gzip"), Body: strings.NewReader(gzipped(t, sent)),
	})
	if err != nil || string(body.raw) != sent {
		t.Errorf("got %q, %v", body.raw, err)
	}
}

func TestBodyContract_ReadErrors(t *testing.T) {
	errClientLeft := errors.New("the client left")
	errAppLimit := errors.New("the framework's own limit")

	read := func(body io.Reader) error {
		_, err := jsonBody.decode(Request{
			Header:   jsonHeader(),
			Body:     body,
			TooLarge: func(err error) bool { return errors.Is(err, errAppLimit) },
		})

		return err
	}

	err := read(io.MultiReader(strings.NewReader("{"), iotest.ErrReader(errClientLeft)))
	assertMalformed(t, err, issue{In: InBody, Rule: "type"})

	if !errors.Is(err, errClientLeft) {
		t.Errorf("the cause is lost: %v", err)
	}

	assertTooLarge(t, read(iotest.ErrReader(errAppLimit)))
	assertTooLarge(t, read(http.MaxBytesReader(httptest.NewRecorder(), io.NopCloser(strings.NewReader("[1,2]")), 2)))
}

func TestGunzip_BoundsTheMembers(t *testing.T) {
	empty := gzipped(t, "")

	if content, err := gunzip([]byte(strings.Repeat(empty, maxGzipMembers)), testLimitBytes); err != nil || len(content) > 0 {
		t.Errorf("%d members: %q, %v", maxGzipMembers, content, err)
	}

	if _, err := gunzip([]byte(strings.Repeat(empty, maxGzipMembers+1)), testLimitBytes); !errors.Is(err, errTooManyMembers) {
		t.Errorf("one member more: %v", err)
	}
}

func TestBodyContract_ReadsUnderTheLargestLimit(t *testing.T) {
	largest := BodyContract{Media: "application/json", LimitBytes: math.MaxInt64}

	for coding, sent := range map[string]string{"identity": `{"a":1}`, "gzip": gzipped(t, `{"a":1}`), "deflate": deflated(t, `{"a":1}`)} {
		header := jsonHeader("Content-Encoding", coding)

		body, err := largest.decode(Request{Header: header, ContentLength: -1, Body: strings.NewReader(sent)})
		if err != nil || body.value == nil || canonical(*body.value) != `{"a":1}` {
			t.Errorf("%s: got %v and %v, want the body", coding, body.value, err)
		}
	}
}
