package seampactecho

import (
	"maps"
	"net/http"
	"strconv"

	"github.com/jubasse/seampact/go/seampact"
)

func writeReply(writer http.ResponseWriter, reply seampact.StoredResponse) {
	maps.Copy(writer.Header(), reply.Header)

	if len(reply.Body) > 0 {
		writer.Header().Set("Content-Length", strconv.Itoa(len(reply.Body)))
	}

	writer.WriteHeader(reply.Status)

	if len(reply.Body) > 0 {
		_, _ = writer.Write(reply.Body) // an error here means the client is gone
	}
}
