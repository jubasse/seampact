package seampact

import (
	"errors"
	"io"
	"net/http"
	"strings"
	"testing"
)

const testLimitBytes = 64

var updateTask = RequestContract{
	Template: "/tasks/{taskId}",
	Query:    []Parameter{{Name: "dryRun", Scalar: ScalarBoolean}},
	Headers:  []Parameter{{Name: "x-attempt", Scalar: ScalarNumber}, {Name: "x-tags", List: CommaList}},
	Body:     &BodyContract{Media: "application/json", LimitBytes: testLimitBytes},
}

// countingReader fails the tests in which the boundary reads a body it has to leave.
type countingReader struct {
	from  io.Reader
	reads int
}

func (r *countingReader) Read(into []byte) (int, error) {
	r.reads++

	return r.from.Read(into)
}

func jsonHeader(more ...string) http.Header {
	header := http.Header{"Content-Type": {"application/json"}}
	for position := 0; position+1 < len(more); position += 2 {
		header.Add(more[position], more[position+1])
	}

	return header
}

func assertMalformed(t *testing.T, err error, want issue) {
	t.Helper()

	if malformed, ok := errors.AsType[*malformedError](err); !ok || malformed.issue != want {
		t.Errorf("got %v, want the issue %v", err, want)
	}
}

func assertTooLarge(t *testing.T, err error) {
	t.Helper()

	if tooLarge, ok := errors.AsType[payloadTooLargeError](err); !ok || tooLarge.limitBytes != testLimitBytes {
		t.Errorf("got %v, want a body over its limit", err)
	}
}

func TestRequestContract_Decode(t *testing.T) {
	request, err := updateTask.decode(Request{
		ReceivedPath:  "/tasks/a%20b",
		RawQuery:      "dryRun=true&extra=1",
		Header:        jsonHeader("X-Attempt", "2", "X-Tags", "a,b", "X-Undeclared", secret),
		ContentLength: 14,
		Body:          strings.NewReader(`{"title":null}`),
	})
	if err != nil {
		t.Fatal(err)
	}

	for want, got := range map[string]jsonValue{
		`{"taskId":"a b"}`:                   request.path,
		`{"dryRun":true,"extra":"1"}`:        request.query,
		`{"x-attempt":2,"x-tags":["a","b"]}`: request.headers,
		`{"title":null}`:                     *request.body,
	} {
		if canonical(got) != want {
			t.Errorf("got %s, want %s", canonical(got), want)
		}
	}

	if request.rawBody != nil {
		t.Error("the bytes are kept without the contract asking for them")
	}
}

func TestRequestContract_Decode_RefusesThePathBeforeTheBody(t *testing.T) {
	body := &countingReader{from: strings.NewReader("{}")}
	request := Request{ReceivedPath: "/tasks/", Header: jsonHeader(), ContentLength: 2, Body: body}

	if _, err := updateTask.decode(request); !errors.Is(err, errUnknownRoute) {
		t.Errorf("an empty parameter: %v", err)
	}

	request.ReceivedPath = "/tasks/%FF"
	_, err := updateTask.decode(request)
	assertMalformed(t, err, issue{In: InPath, Pointer: "/taskId", Rule: "type"})

	if body.reads > 0 {
		t.Error("the body was read")
	}
}

func TestRequestContract_Decode_WithoutABody(t *testing.T) {
	body := &countingReader{from: strings.NewReader("{}")}
	contract := RequestContract{Template: "/tasks"}

	request, err := contract.decode(Request{ReceivedPath: "/tasks", ContentLength: 1000, Body: body})
	if err != nil || request.body != nil || body.reads > 0 {
		t.Errorf("body %v, %d reads, %v", request.body, body.reads, err)
	}
}

func TestMatchPath(t *testing.T) {
	tests := []struct{ template, path, want string }{
		{"/", "/", ""},
		{"/v1/tasks", "/v1/tasks", ""},
		{"/v1/{a}/tasks/{b}", "/v1/x%2Fy/tasks/7", "a=x%2Fy b=7"},
		{"/tasks/{id}:cancel", "/tasks/7:cancel", "id=7"},
		{"/tasks/{id}:cancel", "/tasks/7:cancel:cancel", "id=7:cancel"},
		{"/files/v{major}.json", "/files/v2.json", "major=2"},
	}

	for _, test := range tests {
		t.Run(test.template+" "+test.path, func(t *testing.T) {
			parameters, isMatch := matchPath(test.template, test.path)

			var shown []string
			for _, parameter := range parameters {
				shown = append(shown, parameter.name+"="+parameter.encoded)
			}

			if got := strings.Join(shown, " "); !isMatch || got != test.want {
				t.Errorf("got %q, %t; want %q", got, isMatch, test.want)
			}
		})
	}
}

func TestMatchPath_AnotherPath(t *testing.T) {
	tests := []struct{ template, path string }{
		{"/", ""},
		{"/", "//"},
		{"/tasks/{id}", ""},
		{"/tasks/{id}", "/"},
		{"/tasks/{id}", "tasks/7"},
		{"/tasks/{id}", "/tasks"},
		{"/tasks/{id}", "/tasks/"},
		{"/tasks/{id}", "/tasks/7/"},
		{"/tasks/{id}", "/tasks/7/more"},
		{"/tasks/{id}", "//tasks/7"},
		{"/tasks/{id}", "/%74asks/7"},
		{"/tasks/{id}", "/Tasks/7"},
		{"/tasks/{id}/notes", "/tasks//notes"},
		{"/tasks/{id}:cancel", "/tasks/7"},
		{"/tasks/{id}:cancel", "/tasks/:cancel"},
		{"/tasks/{id}:cancel", "/tasks/7%3Acancel"},
		{"/x{id}x", "/x"},
	}

	for _, test := range tests {
		if parameters, isMatch := matchPath(test.template, test.path); isMatch {
			t.Errorf("%s matches %q with %v", test.template, test.path, parameters)
		}
	}
}

func TestDecodePath(t *testing.T) {
	declared := []Parameter{{Name: "number", Scalar: ScalarNumber}}
	tests := []struct{ encoded, want string }{
		{"7", `{"number":7}`},
		{"%37", `{"number":7}`},
		{"x", `{"number":"x"}`},
		{"a%2Fb", `{"number":"a/b"}`},
		{"a+b", `{"number":"a+b"}`},
		{"%C3%A9", `{"number":"é"}`},
		{"%41%zz", `{"number":"%41%zz"}`},
		{"a%4", `{"number":"a%4"}`},
		{"%", `{"number":"%"}`},
		{"%é", `{"number":"%é"}`},
	}

	for _, test := range tests {
		path, err := decodePath(declared, []rawParameter{{name: "number", encoded: test.encoded}})
		if err != nil || canonical(path) != test.want {
			t.Errorf("%s: got %s, %v; want %s", test.encoded, canonical(path), err, test.want)
		}
	}
}

func TestDecodePath_NotUTF8(t *testing.T) {
	for _, encoded := range []string{"%FF", "%C3", "%ED%A0%80", "%C0%AF", "%zz\xff"} {
		_, err := decodePath(nil, []rawParameter{{name: "a/b", encoded: encoded}})
		assertMalformed(t, err, issue{In: InPath, Pointer: "/a~1b", Rule: "type"})
	}
}

func TestDecodeQuery(t *testing.T) {
	declared := []Parameter{
		{Name: "sort", List: CommaList},
		{Name: "limit", Scalar: ScalarNumber},
		{Name: "tag", List: RepeatedList},
		{Name: "score", Scalar: ScalarNumber, List: RepeatedList},
		{Name: "flags", Scalar: ScalarBoolean, List: CommaList},
	}
	tests := []struct{ query, want string }{
		{"", `{}`},
		{"sort=a%2Cb,c", `{"sort":["a,b","c"]}`},
		{"sort=a+b,%2B&limit=10&extra=x%20y&&flag", `{"extra":"x y","flag":"","limit":10,"sort":["a b","+"]}`},
		{"%6Cimit=1%30", `{"limit":10}`},
		{"equals=a=b&accented=été&empty=&=nameless", `{"":"nameless","accented":"été","empty":"","equals":"a=b"}`},
		{"a=100%&b=%zz%41&c=%FFx&d=%C3", `{"a":"100%","b":"%zzA","c":"` + "\ufffd" + `x","d":"` + "\ufffd" + `"}`},
		{"sort=&limit=1&limit=2&other=x&other=y", `{"limit":[1,2],"other":["x","y"],"sort":[]}`},
		{"sort=a,b&sort=c", `{"sort":[["a","b"],["c"]]}`},
		{"tag=a&tag=b", `{"tag":["a","b"]}`},
		{"tag=a", `{"tag":["a"]}`},
		{"score=1&score=x", `{"score":[1,"x"]}`},
		{"flags=true,false,1,True", `{"flags":[true,false,"1","True"]}`},
		{"limit=01&limit=1e400", `{"limit":["01","1e400"]}`},
	}

	for _, test := range tests {
		t.Run(test.query, func(t *testing.T) {
			if got := canonical(decodeQuery(declared, test.query)); got != test.want {
				t.Errorf("got %s\nwant %s", got, test.want)
			}
		})
	}
}

func TestRepairedUTF8(t *testing.T) {
	const mark = "\ufffd"

	// The counts are those of the WHATWG decoder, which TextDecoder and Rust's from_utf8_lossy follow.
	tests := []struct{ text, want string }{
		{"é\ufffd", "é" + mark},
		{"\xff\xff", mark + mark},
		{"\xe2\x82", mark},
		{"\xe2\x82x", mark + "x"},
		{"\xe2\x82\xe2\x82\xac", mark + "€"},
		{"\xf0\x9f\x98", mark},
		{"\xc0\xaf", mark + mark},
		{"\xe0\x80\x80", mark + mark + mark},
		{"\xed\xa0\x80", mark + mark + mark},
		{"\xf0\x80\x80\x80", mark + mark + mark + mark},
		{"\xf4\x90\x80\x80", mark + mark + mark + mark},
		{"\xf5\x80", mark + mark},
	}

	for _, test := range tests {
		if got := repairedUTF8(test.text); got != test.want {
			t.Errorf("%q: got %q, want %q", test.text, got, test.want)
		}
	}
}

func TestDecodeHeaders(t *testing.T) {
	declared := []Parameter{{Name: "x-name"}, {Name: "x-tags", List: CommaList}, {Name: "x-absent"}}
	header := http.Header{"X-Name": {"caf\xe9", "b"}, "X-Tags": {""}, "X-Other": {"c"}}

	if got := canonical(decodeHeaders(declared, header)); got != `{"x-name":"café, b","x-tags":[]}` {
		t.Errorf("got %s", got)
	}
}
