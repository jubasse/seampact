package seampact

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"net/http"
	"os"
	"strconv"
	"testing"
)

type sharedVectors struct {
	Canonical []struct {
		Name  string         `json:"name"`
		Parts jsontext.Value `json:"parts"`
		Text  string         `json:"text"`
		Hex   string         `json:"hex"`
	} `json:"canonical"`
	Bodies []struct {
		Name      string `json:"name"`
		Body      string `json:"body"`
		Base64URL string `json:"base64Url"`
	} `json:"bodies"`
}

func readSharedVectors(t *testing.T) sharedVectors {
	t.Helper()

	content, err := os.ReadFile("../../fixtures/vectors/digests.json")
	if err != nil {
		t.Fatal(err)
	}

	var vectors sharedVectors
	if err := json.Unmarshal(content, &vectors); err != nil {
		t.Fatal(err)
	}

	if len(vectors.Canonical) == 0 || len(vectors.Bodies) == 0 {
		t.Fatal("no vector read")
	}

	return vectors
}

func mustDecode(t *testing.T, text string) jsonValue {
	t.Helper()

	value, err := decodeJSON([]byte(text))
	if err != nil {
		t.Fatalf("%s: %v", text, err)
	}

	return value
}

func TestListDigest_SharedVectors(t *testing.T) {
	for _, vector := range readSharedVectors(t).Canonical {
		t.Run(vector.Name, func(t *testing.T) {
			parts := mustDecode(t, string(vector.Parts))

			if text := canonical(parts); text != vector.Text {
				t.Errorf("text %s\nwant %s", text, vector.Text)
			}

			if digest := listDigest(parts.items...); digest != vector.Hex {
				t.Errorf("digest %s, want %s", digest, vector.Hex)
			}
		})
	}
}

func TestStrongETag_SharedVectors(t *testing.T) {
	for _, vector := range readSharedVectors(t).Bodies {
		t.Run(vector.Name, func(t *testing.T) {
			if etag := strongETag([]byte(vector.Body)); etag != `"`+vector.Base64URL+`"` {
				t.Errorf("got %s, want %s in quotes", etag, vector.Base64URL)
			}
		})
	}
}

func TestIdempotencyKey(t *testing.T) {
	parts := idempotencyKeyParts{api: "tasks", operation: "createTask", identity: "user", clientKey: "key-1"}
	if key := parts.digest(); key != readSharedVectors(t).Canonical[0].Hex {
		t.Errorf("without a principal: %s", key)
	}

	keyOf := func(principal string) string {
		value := mustDecode(t, principal)
		parts.principal = &value

		return parts.digest()
	}

	first := keyOf(`{"userId":"u1","plan":"pro"}`)

	if first != keyOf(`{"plan":"pro","userId":"u1"}`) {
		t.Error("the order of the principal's members changes the key")
	}

	if first == keyOf(`{"userId":"u2","plan":"pro"}`) {
		t.Error("two principals share a key")
	}
}

func TestRequestFingerprint(t *testing.T) {
	contract := RequestContract{
		Template: "/v1/tasks/{taskId}",
		Query:    []Parameter{{Name: "limit", Scalar: ScalarNumber}},
		Headers:  []Parameter{{Name: "x-region"}, {Name: "authorization"}},
	}
	request, err := contract.decode(Request{
		ReceivedPath: "/v1/tasks/t%201",
		RawQuery:     "limit=10",
		Header:       http.Header{"X-Region": {"eu"}, "Authorization": {"a token"}},
	})
	if err != nil {
		t.Fatal(err)
	}

	counted := []string{"x-region"}
	without := `["post","/tasks/{taskId}",{"path":{"taskId":"t 1"},"query":{"limit":10},"headers":{"x-region":"eu"}}]`
	withNull := `["post","/tasks/{taskId}",{"path":{"taskId":"t 1"},"query":{"limit":10},"headers":{"x-region":"eu"},"body":null}]`

	digest := requestFingerprint(http.MethodPost, "/tasks/{taskId}", request, counted)
	if digest != listDigest(mustDecode(t, without).items...) {
		t.Error("a request without a body is not digested as the other servers do")
	}

	request.body = &jsonValue{kind: kindNull}

	digest = requestFingerprint(http.MethodPost, "/tasks/{taskId}", request, counted)
	if digest != listDigest(mustDecode(t, withNull).items...) {
		t.Error("a null body is not digested as the other servers do")
	}
}

func TestThrottleKey(t *testing.T) {
	want := listDigest(mustDecode(t, `["tasks","writes",["u1",2]]`).items...)

	if key := throttleKey("tasks", "writes", mustDecode(t, `["u1",2]`).items); key != want {
		t.Errorf("got %s, want %s", key, want)
	}

	x := &Exchange{api: &API{ID: "tasks"}}

	if key, err := x.ThrottleKey("writes", "u1", int64(2)); err != nil || key != want {
		t.Errorf("of typed values: got %s and %v, want %s", key, err, want)
	}

	if _, err := x.ThrottleKey("writes", func() {}); err == nil {
		t.Error("a value without JSON gives a key")
	}
}

func TestCompareNames(t *testing.T) {
	const object = `{"b":1,"":2,"00":3,"+1":4,"4294967295":5,"4294967294":6,"0":7,"10":8,"9":9,"ab":10,"a":11}`
	const want = `{"0":7,"9":9,"10":8,"4294967294":6,"":2,"+1":4,"00":3,"4294967295":5,"a":11,"ab":10,"b":1}`

	if text := canonical(mustDecode(t, object)); text != want {
		t.Errorf("got %s", text)
	}
}

func TestCanonicalNumber(t *testing.T) {
	tests := []struct {
		number float64
		want   string
	}{
		{0.1, "0.1"},
		{-2.5, "-2.5"},
		{0.000001, "0.000001"},
		{0.0000009, "9e-7"},
		{1e20, "100000000000000000000"},
		{999999999999999900000, "999999999999999900000"},
		{1e21, "1e+21"},
		{5e-324, "5e-324"},
		{-1.7976931348623157e+308, "-1.7976931348623157e+308"},
	}

	for _, test := range tests {
		text := strconv.FormatFloat(test.number, 'e', -1, 64)
		if got := canonical(mustDecode(t, text)); got != test.want {
			t.Errorf("%s is written %s, want %s", text, got, test.want)
		}
	}
}
