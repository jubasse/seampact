package seampact

import (
	"bufio"
	"net/http"
	"net/url"
	"strings"
	"testing"
)

// An encoded slash is a character of its parameter, never a separator, whatever stands beside it. A byte that Go would
// have encoded, such as |, makes URL.EscapedPath encode the decoded path again, where the slash has become a separator.
func TestReceivedPath_KeepsAnEncodedSlash(t *testing.T) {
	const comment = "/v1/tasks/{taskId}/comments/{commentId}"

	for _, test := range []struct {
		path, template string
		isMatch        bool
	}{
		{"/v1/tasks/1/comments/a", comment, true},
		{"/v1/tasks/1/comments/a|b", comment, true},
		{"/v1/tasks/1%2Fcomments/a", comment, false},
		{"/v1/tasks/1%2Fcomments/a|b", comment, false},
		{"/v1/tasks/1%2fcomments/a^b", comment, false},
		{"/v1/tasks/1%2Fcomments/é", comment, false},
		{"/v1/tasks/1%2Fcomments|a", "/v1/tasks/{taskId}", true},
	} {
		line := "GET " + test.path + "?q=1 HTTP/1.1\r\nHost: api.test\r\n\r\n"

		request, err := http.ReadRequest(bufio.NewReader(strings.NewReader(line)))
		if err != nil {
			t.Fatal(err)
		}

		received := ReceivedPath(request.URL)
		if received != test.path {
			t.Errorf("got the path %q, want %q", received, test.path)
		}

		if _, isMatch := matchPath(test.template, received); isMatch != test.isMatch {
			t.Errorf("%s on %s: got a match %t, want %t", test.path, test.template, isMatch, test.isMatch)
		}
	}
}

func TestReceivedPath_FollowsARewriteOnlyWithoutAnEncodedPath(t *testing.T) {
	for _, test := range []struct {
		name     string
		received url.URL
		want     string
	}{
		{"a prefix taken away", url.URL{Path: "/tasks/a b"}, "/tasks/a%20b"},
		{"a slash trimmed off the decoded path alone", url.URL{Path: "/tasks/1/a", RawPath: "/tasks/1%2Fa/"}, "/tasks/1%2Fa/"},
	} {
		if got := ReceivedPath(&test.received); got != test.want {
			t.Errorf("%s: got %q, want %q", test.name, got, test.want)
		}
	}
}
