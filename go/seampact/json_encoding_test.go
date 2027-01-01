package seampact

import (
	"math"
	"testing"
)

func TestJSONValueOf_KeepsWhatAReplyWrites(t *testing.T) {
	value, err := jsonValueOf(struct {
		ID    int64           `json:"id"`
		Tags  []string        `json:"tags"`
		Extra map[string]bool `json:"extra"`
		Note  *string         `json:"note,omitzero"`
	}{ID: math.MaxInt64, Extra: map[string]bool{"b": true, "a": false}})
	if err != nil {
		t.Fatal(err)
	}

	const want = `{"id":9223372036854775807,"tags":[],"extra":{"a":false,"b":true}}`
	if got := string(appendJSON(nil, value)); got != want {
		t.Errorf("got %s, want %s", got, want)
	}
}

func TestJSONValueOf_RefusesWhatIsNotJSON(t *testing.T) {
	for _, value := range []any{math.NaN(), "\xff", func() {}} {
		if _, err := jsonValueOf(value); err == nil {
			t.Errorf("a %T is JSON, want an error", value)
		}
	}
}

// TestEncodeJSON_WritesAZeroWithoutItsSign, as JSON.stringify does: the same reply has the same tag on every server.
func TestEncodeJSON_WritesAZeroWithoutItsSign(t *testing.T) {
	zero := math.Copysign(0, -1)

	encoded, err := encodeJSON(struct {
		Plain  float64   `json:"plain"`
		Held   *float64  `json:"held"`
		Listed []float64 `json:"listed"`
	}{zero, &zero, []float64{zero, -1.5, 1e21}})
	if err != nil {
		t.Fatal(err)
	}

	if want := `{"plain":0,"held":0,"listed":[0,-1.5,1e+21]}`; string(encoded) != want {
		t.Errorf("got %s, want %s", encoded, want)
	}
}
