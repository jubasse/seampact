package seampact

import (
	"bufio"
	"encoding/hex"
	"encoding/json"
	"math"
	"math/rand/v2"
	"os"
	"strconv"
	"strings"
	"testing"
	"unicode/utf8"
)

// comparisonCasesVariable gives the file the cases go to, one JSON line each, which
// scripts/runtime-comparison/compare-with-node.mjs checks against the Node server runtime.
const comparisonCasesVariable = "SEAMPACT_COMPARISON_CASES"

const (
	// comparisonSeed keeps the cases the same from one run to the next, so a difference can be found again.
	comparisonSeed    = 7
	randomCaseCount   = 60_000
	comparisonNesting = 3
)

type comparisonCase struct {
	Kind  string `json:"kind"`
	Input string `json:"input"`
	// Got is what this runtime reads, null when it refuses the input.
	Got *string `json:"got"`
}

func TestRuntimeComparison_WritesCases(t *testing.T) {
	path := os.Getenv(comparisonCasesVariable)
	if path == "" {
		t.Skip("set " + comparisonCasesVariable + " to the file the cases are written to")
	}

	file, err := os.Create(path) //nolint:gosec // The one who runs the test names the file.
	if err != nil {
		t.Fatal(err)
	}

	lines := bufio.NewWriter(file)
	writer := &caseWriter{t: t, encoder: json.NewEncoder(lines), random: rand.New(rand.NewPCG(comparisonSeed, 0))} //nolint:gosec // The same cases each run.

	writer.writeJSONCases()
	writer.writeTextCases()
	writer.writeNumberCases()

	if err := lines.Flush(); err != nil {
		t.Fatal(err)
	}

	if err := file.Close(); err != nil {
		t.Fatal(err)
	}
}

type caseWriter struct {
	t       *testing.T
	encoder *json.Encoder
	random  *rand.Rand
}

func (writer *caseWriter) write(kind, input string, got *string) {
	if err := writer.encoder.Encode(comparisonCase{Kind: kind, Input: input, Got: got}); err != nil {
		writer.t.Fatal(err)
	}
}

func (writer *caseWriter) writeJSONCases() {
	for range randomCaseCount {
		body := writer.randomJSON(comparisonNesting)

		value, err := decodeJSON([]byte(body))
		if err != nil {
			writer.t.Fatalf("%s is refused: %v", body, err)
		}

		writer.write("json", body, new(string(appendCanonical(nil, value))))
	}
}

// writeTextCases gives the three readers of text the bytes that start, continue and cut a UTF-8 character or an escape.
func (writer *caseWriter) writeTextCases() {
	pieces := []byte{'a', '+', '%', '4', '1', 'F', 'z', 0x80, 0xbf, 0xc2, 0xe0, 0xa0, 0xed, 0x9f, 0xf0, 0x90, 0xf4, 0x8f, 0xf5, 0xef, 0xbb, 0xff}

	for range randomCaseCount {
		text := writer.randomBytes(pieces, 8)

		writer.write("utf8", hex.EncodeToString([]byte(text)), new(hex.EncodeToString([]byte(repairedUTF8(text)))))

		if utf8.ValidString(text) {
			writer.writeEncodedCases(text)
		}
	}

	escapes := []string{"%", "%4", "%41%", "%zz%41", "%EF%BB%BFa", "%E2%82", "a%2Bb+c", "%00", "%F0%9F%98%80", "%C0%80", "%ED%A0%80"}

	for _, text := range escapes {
		writer.writeEncodedCases(text)
	}
}

// writeEncodedCases reads a text as a query value and as a path parameter. No text holds & , which ends a query value.
func (writer *caseWriter) writeEncodedCases(encoded string) {
	writer.write("form", encoded, new(decodeFormText(encoded)))

	decoded, isUTF8 := decodePathText(encoded)
	if !isUTF8 {
		writer.write("path", encoded, nil)
		return
	}

	writer.write("path", encoded, &decoded)
}

// writeNumberCases mixes short texts, most of them no number, with the numbers of the JSON cases.
func (writer *caseWriter) writeNumberCases() {
	pieces := []byte("0123456789.eE+- \n_xN")

	for range randomCaseCount {
		writer.writeNumberCase(writer.randomBytes(pieces, 6))
		writer.writeNumberCase(writer.randomNumber())
	}
}

func (writer *caseWriter) writeNumberCase(text string) {
	number, isNumber := parseNumber(text)
	if !isNumber {
		writer.write("number", text, nil)
		return
	}

	writer.write("number", text, new(string(appendCanonical(nil, number))))
}

func (writer *caseWriter) randomBytes(pieces []byte, longest int) string {
	text := make([]byte, writer.random.IntN(longest+1))

	for position := range text {
		text[position] = pieces[writer.random.IntN(len(pieces))]
	}

	return string(text)
}

func (writer *caseWriter) randomJSON(nesting int) string {
	const scalarKinds, allKinds = 3, 6

	kinds := allKinds
	if nesting == 0 {
		kinds = scalarKinds
	}

	switch writer.random.IntN(kinds) {
	case 0, 1:
		return writer.randomNumber()
	case 2:
		return writer.quoted(writer.randomText())
	case 3:
		return writer.randomArray(nesting - 1)
	default:
		return writer.randomObject(nesting - 1)
	}
}

func (writer *caseWriter) randomArray(nesting int) string {
	var items []string

	for range writer.random.IntN(4) {
		items = append(items, writer.randomJSON(nesting))
	}

	return "[" + strings.Join(items, ",") + "]"
}

func (writer *caseWriter) randomObject(nesting int) string {
	var members []string

	seen := map[string]bool{}

	for range writer.random.IntN(7) {
		name := writer.randomName()
		if seen[name] {
			continue
		}

		seen[name] = true
		members = append(members, writer.quoted(name)+":"+writer.randomJSON(nesting))
	}

	return "{" + strings.Join(members, ",") + "}"
}

// randomName is, half the time, one JavaScript may order as an array index.
func (writer *caseWriter) randomName() string {
	indexLike := []string{"0", "1", "01", "10", "9", "4294967294", "4294967295", "4294967296", "-1", "1.5", ""}

	if writer.random.IntN(2) == 0 {
		return indexLike[writer.random.IntN(len(indexLike))]
	}

	return writer.randomText()
}

func (writer *caseWriter) randomText() string {
	alphabet := []rune{'a', 'B', '"', '\\', '/', '<', '>', '&', 0, 1, 8, 9, 10, 12, 13, 27, 31, 127, 128, 0xa0, 0x2028, 0x2029, 0xd7ff, 0xe000, 0xfffd, 0xffff, 0x10000, 0x1f600, 0x10ffff, '0', '1', '9'}

	var text strings.Builder

	for range writer.random.IntN(6) {
		text.WriteRune(alphabet[writer.random.IntN(len(alphabet))])
	}

	return text.String()
}

func (writer *caseWriter) randomNumber() string {
	switch writer.random.IntN(4) {
	case 0:
		return writer.randomDouble()
	case 1:
		integerDigits := writer.random.IntN(30) + 1

		return strconv.Itoa(writer.random.IntN(9)+1) + strings.Repeat("0", integerDigits) + strconv.Itoa(writer.random.IntN(1000))
	case 2:
		sign := []string{"", "-"}[writer.random.IntN(2)]
		mantissa := strconv.Itoa(writer.random.IntN(100)) + "." + strconv.Itoa(writer.random.IntN(1_000_000))

		return sign + mantissa + "e" + strconv.Itoa(writer.random.IntN(80)-40)
	default:
		edges := []string{"-0", "-0.0", "1e21", "1e20", "1e-6", "1e-7", "123456789012345680000", "0.000001", "5e-324", "1.7976931348623157e308", "1e-400", "9007199254740993"}

		return edges[writer.random.IntN(len(edges))]
	}
}

// randomDouble writes any finite double, taken from random bits, so every exponent comes up.
func (writer *caseWriter) randomDouble() string {
	double := math.Float64frombits(writer.random.Uint64())
	if math.IsNaN(double) || math.IsInf(double, 0) {
		return "0"
	}

	return strconv.FormatFloat(double, 'g', -1, 64)
}

func (writer *caseWriter) quoted(text string) string {
	quoted, err := json.Marshal(text)
	if err != nil {
		writer.t.Fatal(err)
	}

	return string(quoted)
}
