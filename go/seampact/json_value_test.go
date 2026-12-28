package seampact

import (
	"fmt"
	"math"
	"strings"
	"testing"
)

func canonical(value jsonValue) string { return string(appendCanonical(nil, value)) }

func nestedLists(depth int) string { return strings.Repeat("[", depth) + strings.Repeat("]", depth) }

func TestDecodeJSON(t *testing.T) {
	tests := []struct{ body, want string }{
		{`null`, `null`},
		{" [true, false]\n", `[true,false]`},
		{`"\ud83d\ude00\n"`, `"😀\n"`},
		{`{"b":{"a":1},"a":{"a":2}}`, `{"a":{"a":2},"b":{"a":1}}`},
		{`[1.0,1e2,-0,1.5,18446744073709551615]`, `[1,100,0,1.5,18446744073709552000]`},
		{`{"":[],"a/b":{}}`, `{"":[],"a/b":{}}`},
		{nestedLists(maxJSONDepth), nestedLists(maxJSONDepth)},
		{`["\"` + strings.Repeat("[{", maxJSONDepth) + `"]`, `["\"` + strings.Repeat("[{", maxJSONDepth) + `"]`},
	}

	for _, test := range tests {
		t.Run(fmt.Sprintf("%.20s", test.body), func(t *testing.T) {
			value, err := decodeJSON([]byte(test.body))
			if err != nil || canonical(value) != test.want {
				t.Errorf("got %s, %v; want %s", canonical(value), err, test.want)
			}
		})
	}
}

func TestDecodeJSON_Refuses(t *testing.T) {
	bodies := []string{
		"", " ", "{", "[1", `{"a"`, `{"a":`, "{} {}", "{}x", "[1,]", "[1 2]", `{"a" 1}`, "{1:2}", "NaN", "'a'", "nul",
		"1e400", "-1e400", "01", "\xef\xbb\xbf{}", "\"\xff\"", `"\ud800"`, `{"\udc00":1}`, `{"a":1,"a":1}`,
		`[{"a":1,"b":2,"\u0061":3}]`, "]", "[}", nestedLists(maxJSONDepth + 1), strings.Repeat("[", 1_000_000),
		strings.Repeat(`{"a":`, maxJSONDepth+1),
	}

	for _, body := range bodies {
		t.Run(fmt.Sprintf("%.20q", body), func(t *testing.T) {
			if value, err := decodeJSON([]byte(body)); err == nil {
				t.Errorf("read as %s", canonical(value))
			}
		})
	}
}

func TestDecodeJSON_KeepsTheBody(t *testing.T) {
	const sent = `{"a\u0062":"\u00e9\n"}`
	body := []byte(sent)

	if _, err := decodeJSON(body); err != nil || string(body) != sent {
		t.Errorf("the body is now %s, %v", body, err)
	}
}

func TestDecodeJSON_ErrorQuotesNothing(t *testing.T) {
	for _, body := range []string{`{"` + secret + `":1,"` + secret + `":2}`, `["` + secret + `"`, secret} {
		if _, err := decodeJSON([]byte(body)); err == nil || strings.Contains(err.Error(), secret) {
			t.Errorf("body %s: %v", body, err)
		}
	}
}

func TestValue_Int64(t *testing.T) {
	tests := []struct {
		text string
		want int64
	}{
		{"0", 0},
		{"-0", 0},
		{"0.000e999999999999", 0},
		{"1.0", 1},
		{"1e2", 100},
		{"-2.50E1", -25},
		{"0.001e3", 1},
		{"1200e-2", 12},
		{"9007199254740993", 9007199254740993},
		{"9007199254740993.0", 9007199254740993},
		{"9223372036854775807", math.MaxInt64},
		{"-9223372036854775808", math.MinInt64},
		{"-9.223372036854775808e18", math.MinInt64},
	}

	for _, test := range tests {
		t.Run(test.text, func(t *testing.T) {
			number, isNumber := parseNumber(test.text)
			if integer, isWhole := number.Int64(); !isNumber || !isWhole || integer != test.want {
				t.Errorf("got %d, %t, %t", integer, isWhole, isNumber)
			}
		})
	}
}

func TestValue_Int64_IsNone(t *testing.T) {
	for _, text := range []string{
		"1.5", "0.1", "1e-1", "1e-400", "9223372036854775808", "-9223372036854775809", "1e19", "1e300", "1e-99999999999",
	} {
		number, isNumber := parseNumber(text)
		if integer, isWhole := number.Int64(); !isNumber || isWhole {
			t.Errorf("%s: got %d, number %t", text, integer, isNumber)
		}
	}

	if _, isWhole := textValue("1").Int64(); isWhole {
		t.Error("a string is read as an integer")
	}
}

func TestValue_Float64(t *testing.T) {
	number, _ := parseNumber("1.5e1")
	if double, isNumber := number.Float64(); !isNumber || double != 15 {
		t.Errorf("got %g, %t", double, isNumber)
	}

	if _, isNumber := textValue("1").Float64(); isNumber {
		t.Error("a string is read as a number")
	}
}

func TestParseNumber_Refuses(t *testing.T) {
	for _, text := range []string{
		"", "-", "+1", "01", "1.", ".5", "1e", " 1", "1 ", "1,2", "0x10", "NaN", "Infinity", "1_000", "[1]", "\u0661",
		"1e400", "-1e400", "1 2",
	} {
		if number, isNumber := parseNumber(text); isNumber {
			t.Errorf("%q is read as %s", text, number.text)
		}
	}
}
