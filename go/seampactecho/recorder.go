package seampactecho

import (
	"bufio"
	"net"
	"net/http"

	"github.com/labstack/echo/v5"
)

// recorder sits in the context while hooks run. A compression middleware buffers what a hook writes, so
// echo's Committed stays false; only a writer in front of that buffer sees the bytes.
type recorder struct {
	http.ResponseWriter
	wrote bool
}

func (r *recorder) WriteHeader(status int) {
	if status >= http.StatusOK || status == http.StatusSwitchingProtocols {
		r.wrote = true
	}

	r.ResponseWriter.WriteHeader(status)
}

func (r *recorder) Write(body []byte) (int, error) {
	r.wrote = true
	return r.ResponseWriter.Write(body)
}

// FlushError and Hijack are here because http.ResponseController would otherwise unwrap past the recorder.
func (r *recorder) FlushError() error {
	r.wrote = true
	return http.NewResponseController(r.ResponseWriter).Flush()
}

// Flush is for code that asserts http.Flusher.
func (r *recorder) Flush() { _ = r.FlushError() }

func (r *recorder) Hijack() (net.Conn, *bufio.ReadWriter, error) {
	connection, buffer, err := http.NewResponseController(r.ResponseWriter).Hijack()
	r.wrote = r.wrote || err == nil

	return connection, buffer, err
}

// Unwrap lets echo.UnwrapResponse and http.ResponseController reach the real writer.
func (r *recorder) Unwrap() http.ResponseWriter { return r.ResponseWriter }

func isCommitted(writer http.ResponseWriter) bool {
	response, err := echo.UnwrapResponse(writer)
	return err == nil && response.Committed
}
