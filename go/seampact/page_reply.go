package seampact

import (
	"errors"
	"fmt"
	"math"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"
)

// PagePosition is where the request of a list carries its position. For generated code.
type PagePosition int

// The positions of a page.
const (
	// PagePositionNumber is a page number.
	PagePositionNumber PagePosition = iota
	// PagePositionOffset is the number of records before the page.
	PagePositionOffset
	// PagePositionCursor is a token the handler returned, after or before the page.
	PagePositionCursor
	// PagePositionSince is the token from which the changes are listed.
	PagePositionSince
)

// PageURL is a page URL a paging style can link to, named as the slot of the reply that holds it. For generated code.
type PageURL string

// The page URLs.
const (
	PageURLSelf     PageURL = "self"
	PageURLFirst    PageURL = "first"
	PageURLPrevious PageURL = "previous"
	PageURLNext     PageURL = "next"
	PageURLLast     PageURL = "last"
)

// PageHeader is a response header a paging style writes. For generated code.
type PageHeader struct {
	Name  string
	Value Template
}

// PageLink is a Link relation a paging style writes, and the page URL it links to. For generated code.
type PageLink struct {
	Relation string
	URL      PageURL
}

// PageFacts is what a handler returns beside the items: the members its paging style asks for, the others nil. It prints
// as [redacted]. For generated code.
type PageFacts struct {
	redacted

	NextCursor     *string
	PreviousCursor *string
	// NextSince is the token from which the next changes are listed.
	NextSince *string
	// Total is the number of records of the whole list.
	Total *uint64
	// More says whether records follow the page.
	More *bool
	// Complete says whether every change is listed.
	Complete *bool
}

// PageContract is the page a list answers: where the request carries its position, and what the paging style writes.
// For generated code.
type PageContract struct {
	Status int
	// Media is the reply's Content-Type.
	Media    string
	Position PagePosition
	// PositionParam is the query parameter of the page number, the offset or the token.
	PositionParam string
	// BeforeParam is the query parameter of the token before the page, empty when PositionParam carries it too.
	BeforeParam string
	// FirstPage is the number of the first page, read for PagePositionNumber only.
	FirstPage int64
	// LimitParam is the query parameter of the limit, empty when the request cannot choose it.
	LimitParam string
	// DefaultLimit is the limit of a request that names none, zero for none.
	DefaultLimit int64
	// ClampedLimit is the limit a larger one is served as, zero for a list that has no such ceiling.
	ClampedLimit int64
	// Body reads the slots of the page: items, path, status, what the handler returned, and what follows from the request.
	Body Template
	// AbsentNull writes null for a member of the body without a value, which is left out otherwise.
	AbsentNull bool
	// Meta is the members of the slot meta, which the body may merge.
	Meta    []TemplateMember
	Headers []PageHeader
	Links   []PageLink
}

// ReplyPage encodes a page: items are those the caller may see, as a list or as the RestrictedBody of one, and header is
// what the handler answered. A number the request or the arithmetic cannot hold leaves out what follows from it, the
// next page first. Its error is an unexpected one. For generated code.
func (x *Exchange) ReplyPage(page PageContract, header http.Header, items any, facts PageFacts) (StoredResponse, error) {
	if err := facts.checkTokens(); err != nil {
		return StoredResponse{}, fmt.Errorf("the handler of %q returned a page whose %w", x.operation.ID, err)
	}

	return page.reply(header, x.request, x.decoded.query, items, facts)
}

// checkTokens refuses a token a page cannot carry.
func (f PageFacts) checkTokens() error {
	for _, token := range f.tokens() {
		// The body would write U+FFFD for the bytes the link encodes: two different tokens.
		if token.value != nil && !utf8.ValidString(*token.value) {
			return fmt.Errorf("%q is not valid UTF-8", token.name)
		}
	}

	// A generated page holds nextSince as a plain string: an empty one is a token the handler did not set.
	if f.NextSince != nil && *f.NextSince == "" {
		return errors.New(`"nextSince" is empty`)
	}

	return nil
}

func (c PageContract) reply(answered http.Header, request Request, query jsonValue, items any, facts PageFacts) (StoredResponse, error) {
	list, err := jsonValueOf(items)
	if err != nil {
		return StoredResponse{}, err
	}

	if list.kind != kindArray {
		return StoredResponse{}, errors.New("the items of a page are not a list")
	}

	limit := c.servedLimit(query)
	ownURL := pageURL(withoutQueryMembers(request.RawQuery))

	slots := []member{
		{name: "items", value: list},
		{name: "status", value: integerValue(c.Status)},
		{name: "path", value: textValue(request.ReceivedPath)},
		{name: string(PageURLSelf), value: textValue(ownURL)},
	}
	slots = append(slots, facts.slots()...)
	slots = appendNumberSlot(slots, "limit", limit)

	totalPages, hasTotalPages := pageCount(facts.Total, limit)
	if hasTotalPages {
		slots = append(slots, member{name: "totalPages", value: unsignedValue(totalPages)})
	}

	switch c.Position {
	case PagePositionCursor:
		slots = append(slots, c.tokenURLs(request.RawQuery, facts.NextCursor, facts.PreviousCursor)...)
	case PagePositionSince:
		slots = append(slots, c.tokenURLs(request.RawQuery, facts.NextSince, nil)...)
	default:
		if _, isSent := c.sentLimit(query); !isSent && c.DefaultLimit == 0 {
			return StoredResponse{}, errors.New("the list has numbered pages and no limit; run `seampact generate` again")
		}

		lastIndex := unknownNumber
		if hasTotalPages {
			lastIndex = numberOfUnsigned(max(totalPages, 1) - 1)
		}

		slots = append(slots, c.numberedSlots(request.RawQuery, query, facts, limit, lastIndex, len(list.items))...)
	}

	return c.encode(answered, slots)
}

// encode writes the body, the headers and the Link header from the slots.
func (c PageContract) encode(answered http.Header, slots []member) (StoredResponse, error) {
	scope := templateScope{slots: slots, exactNumbers: true, absentNull: c.AbsentNull}

	if meta, hasMeta := (TemplateObject{Members: c.Meta}).render(scope); hasMeta {
		scope.slots = append(scope.slots, member{name: "meta", value: meta})
	}

	body := appendJSON(nil, renderBody(c.Body, scope))

	header, err := sendableHeader(answered)
	if err != nil {
		return StoredResponse{}, err
	}

	header.Set("Content-Type", c.Media)

	scope.absentNull = false

	if err := c.addPageHeaders(header, scope); err != nil {
		return StoredResponse{}, err
	}

	if relations := c.linkRelations(scope); len(relations) > 0 {
		header.Add("Link", strings.Join(relations, ", "))
	}

	// A token of the handler may reach a page header, so the whole header is checked again.
	header, err = sendableHeader(header)
	if err != nil {
		return StoredResponse{}, err
	}

	return StoredResponse{Status: c.Status, Header: header, Body: body}, nil
}

func (c PageContract) addPageHeaders(header http.Header, scope templateScope) error {
	for _, each := range c.Headers {
		value, hasValue := each.Value.render(scope)
		if !hasValue || value.kind == kindNull {
			continue
		}

		text, isScalar := scalarText(value, scope)
		if !isScalar {
			return fmt.Errorf("the page header %q is not a text value; run `seampact generate` again", each.Name)
		}

		header.Add(each.Name, text)
	}

	return nil
}

func (c PageContract) linkRelations(scope templateScope) []string {
	var relations []string

	for _, link := range c.Links {
		if url, hasURL := scope.slot(string(link.URL)); hasURL {
			relations = append(relations, "<"+url.text+`>; rel="`+link.Relation+`"`)
		}
	}

	return relations
}

// sentLimit is the limit as the request wrote it.
func (c PageContract) sentLimit(query jsonValue) (jsonValue, bool) {
	if c.LimitParam == "" {
		return jsonValue{}, false
	}

	return findMember(query.members, c.LimitParam)
}

// servedLimit is the limit of the request, clamped as the one the handler receives, or else the default one.
func (c PageContract) servedLimit(query jsonValue) pageNumber {
	if sent, isSent := c.sentLimit(query); isSent {
		limit := numberOfValue(sent)
		if c.ClampedLimit > 0 && limit.isKnown && limit.value > c.ClampedLimit {
			return numberOf(c.ClampedLimit)
		}

		return limit
	}

	if c.DefaultLimit == 0 {
		return unknownNumber
	}

	return numberOf(c.DefaultLimit)
}

// numberedSlots are the numbers and the URLs of a page or offset position, counted from the request.
func (c PageContract) numberedSlots(
	rawQuery string, query jsonValue, facts PageFacts, limit, lastIndex pageNumber, itemCount int,
) []member {
	isPageNumber := c.Position == PagePositionNumber

	sent := numberOf(0)
	if isPageNumber {
		sent = numberOf(c.FirstPage)
	}

	if value, isSent := findMember(query.members, c.PositionParam); isSent {
		sent = numberOfValue(value)
	}

	page, offset := unknownNumber, sent
	if isPageNumber {
		page, offset = sent, sent.minus(numberOf(c.FirstPage)).times(limit)
	}

	// The position value of the page at an index, as the request writes it.
	positionAt := func(index pageNumber) pageNumber {
		if isPageNumber {
			return numberOf(c.FirstPage).plus(index)
		}

		return index.times(limit)
	}

	nextPosition := offset.plus(limit)
	hasNext := nextPosition.isKnown && facts.hasRecordsFrom(nextPosition.value)

	// An offset the client chose need not fall on a page start: the next page starts one limit further.
	if isPageNumber {
		nextPosition = positionAt(offset.over(limit).plus(numberOf(1)))
	}

	if !hasNext {
		nextPosition = unknownNumber
	}

	// An offset between two page starts goes back one limit, never below the first record.
	previousPosition := unknownNumber

	if offset.isKnown && offset.value > 0 {
		previousPosition = offset.minus(limit)
		previousPosition.value = max(previousPosition.value, 0)

		if isPageNumber {
			previousPosition = positionAt(previousPosition.over(limit))
		}
	}

	from, to := unknownNumber, unknownNumber
	if itemCount > 0 {
		from, to = offset.plus(numberOf(1)), offset.plus(numberOf(int64(itemCount)))
	}

	var slots []member

	slots = appendNumberSlot(slots, "page", page)
	slots = appendNumberSlot(slots, "offset", offset)
	slots = appendNumberSlot(slots, "from", from)
	slots = appendNumberSlot(slots, "to", to)

	for _, each := range []struct {
		url      PageURL
		position pageNumber
	}{
		{PageURLFirst, positionAt(numberOf(0))},
		{PageURLPrevious, previousPosition},
		{PageURLNext, nextPosition.linkable()},
		{PageURLLast, positionAt(lastIndex).linkable()},
	} {
		if each.position.isKnown {
			written := withQueryMember(rawQuery, c.PositionParam, strconv.FormatInt(each.position.value, 10))
			slots = append(slots, member{name: string(each.url), value: textValue(pageURL(written))})
		}
	}

	return slots
}

// tokenURLs are the URLs of a cursor or since position, which carry the tokens the handler returned.
func (c PageContract) tokenURLs(rawQuery string, nextToken, previousToken *string) []member {
	positionParams := []string{c.PositionParam}
	beforeParam := c.PositionParam

	if c.BeforeParam != "" {
		positionParams = append(positionParams, c.BeforeParam)
		beforeParam = c.BeforeParam
	}

	withoutPosition := withoutQueryMembers(rawQuery, positionParams...)
	slots := []member{{name: string(PageURLFirst), value: textValue(pageURL(withoutPosition))}}

	appendToken := func(url PageURL, param string, token *string) {
		if token != nil {
			written := pageURL(withQueryMember(withoutPosition, param, *token))
			slots = append(slots, member{name: string(url), value: textValue(written)})
		}
	}

	appendToken(PageURLNext, c.PositionParam, nextToken)
	appendToken(PageURLPrevious, beforeParam, previousToken)

	return slots
}

// pageToken is a token of the handler under the name a paging style reads, nil when it returned none.
type pageToken struct {
	name  string
	value *string
}

func (f PageFacts) tokens() []pageToken {
	return []pageToken{{"nextCursor", f.NextCursor}, {"previousCursor", f.PreviousCursor}, {"nextSince", f.NextSince}}
}

// slots are the facts the handler returned, each under the name a paging style reads.
func (f PageFacts) slots() []member {
	var slots []member

	for _, token := range f.tokens() {
		if token.value != nil {
			slots = append(slots, member{name: token.name, value: textValue(*token.value)})
		}
	}

	if f.Total != nil {
		slots = append(slots, member{name: "total", value: unsignedValue(*f.Total)})
	}

	for _, flag := range []struct {
		name  string
		value *bool
	}{{"more", f.More}, {"complete", f.Complete}} {
		if flag.value != nil {
			value, _ := TemplateBool(*flag.value).render(templateScope{})
			slots = append(slots, member{name: flag.name, value: value})
		}
	}

	return slots
}

// hasRecordsFrom is what the handler says of records after the page, or else what its total gives.
func (f PageFacts) hasRecordsFrom(offset int64) bool {
	if f.More != nil {
		return *f.More
	}

	return f.Total != nil && (offset < 0 || uint64(offset) < *f.Total)
}

// pageCount is the number of pages of the whole list, unknown without a total or a positive limit.
func pageCount(total *uint64, limit pageNumber) (uint64, bool) {
	if total == nil || !limit.isKnown || limit.value <= 0 {
		return 0, false
	}

	size := uint64(limit.value)
	pages := *total / size

	if *total%size != 0 {
		pages++
	}

	return pages, true
}

// pageNumber is a whole number of a page, unknown when the request or the arithmetic cannot hold it. What is computed
// from an unknown number is unknown.
type pageNumber struct {
	value   int64
	isKnown bool
}

var unknownNumber pageNumber

func numberOf(value int64) pageNumber { return pageNumber{value: value, isKnown: true} }

func numberOfUnsigned(value uint64) pageNumber {
	if value > math.MaxInt64 {
		return unknownNumber
	}

	return numberOf(int64(value))
}

func numberOfValue(value jsonValue) pageNumber {
	whole, isWhole := value.Int64()

	return pageNumber{value: whole, isKnown: isWhole}
}

func (n pageNumber) plus(other pageNumber) pageNumber {
	sum := n.value + other.value
	overflows := (other.value > 0 && sum < n.value) || (other.value < 0 && sum > n.value)

	return pageNumber{value: sum, isKnown: n.isKnown && other.isKnown && !overflows}
}

func (n pageNumber) minus(other pageNumber) pageNumber {
	difference := n.value - other.value
	overflows := (other.value > 0 && difference > n.value) || (other.value < 0 && difference < n.value)

	return pageNumber{value: difference, isKnown: n.isKnown && other.isKnown && !overflows}
}

func (n pageNumber) times(other pageNumber) pageNumber {
	product := n.value * other.value
	overflows := n.value != 0 && (product/n.value != other.value || n.value == -1 && other.value == math.MinInt64)

	return pageNumber{value: product, isKnown: n.isKnown && other.isKnown && !overflows}
}

func (n pageNumber) over(other pageNumber) pageNumber {
	if other.value == 0 {
		return unknownNumber
	}

	return pageNumber{value: n.value / other.value, isKnown: n.isKnown && other.isKnown}
}

// linkable is the position when a page can link to it: a route refuses one past 2^53 - 1.
func (n pageNumber) linkable() pageNumber {
	return pageNumber{value: n.value, isKnown: n.isKnown && n.value <= maxSafeInteger}
}

func appendNumberSlot(slots []member, name string, number pageNumber) []member {
	if !number.isKnown {
		return slots
	}

	return append(slots, member{name: name, value: jsonValue{kind: kindNumber, text: strconv.FormatInt(number.value, 10)}})
}

func unsignedValue(number uint64) jsonValue {
	return jsonValue{kind: kindNumber, text: strconv.FormatUint(number, 10)}
}

// pageURL is a query-only reference (RFC 3986): it resolves against the URL the client called, so it keeps a path prefix
// a reverse proxy stripped. An empty query is "?", since an empty reference would keep the called query.
func pageURL(query string) string { return "?" + query }

// withoutQueryMembers is the raw query without the members of those names, every other pair kept as received, made safe
// for a link.
func withoutQueryMembers(rawQuery string, names ...string) string {
	return strings.Join(keptPairs(rawQuery, names), "&")
}

// withQueryMember is the raw query with the member set to the value after the others, which are kept as received.
func withQueryMember(rawQuery, name, value string) string {
	pairs := append(keptPairs(rawQuery, []string{name}), uriComponent(name)+"="+uriComponent(value))

	return strings.Join(pairs, "&")
}

func keptPairs(rawQuery string, leftOut []string) []string {
	var pairs []string

	for pair := range strings.SplitSeq(rawQuery, "&") {
		rawName, _, _ := strings.Cut(pair, "=")

		if pair != "" && !slices.Contains(leftOut, decodeFormText(rawName)) {
			pairs = append(pairs, linkSafe(pair))
		}
	}

	return pairs
}

// queryPunctuation is what an RFC 3986 query holds beside letters, digits and escapes.
const queryPunctuation = "-._~!$&'()*+,;=:@/?"

// linkSafe encodes what a URL query cannot hold, as a raw ">" or quote would break the Link target built from the pair.
// An escape is kept as sent.
func linkSafe(pair string) string {
	var safe strings.Builder

	for position := range len(pair) {
		character := pair[position]
		_, isEscape := escapedByte(pair[position:])

		switch {
		case character == '%' && isEscape, isASCIILetterOrDigit(character), strings.IndexByte(queryPunctuation, character) >= 0:
			safe.WriteByte(character)
		default:
			_, _ = fmt.Fprintf(&safe, "%%%02X", character)
		}
	}

	return safe.String()
}

func isASCIILetterOrDigit(character byte) bool {
	return isDigit(character) || 'a' <= character && character <= 'z' || 'A' <= character && character <= 'Z'
}

// keptByURIComponent puts back the characters encodeURIComponent keeps and url.QueryEscape does not.
var keptByURIComponent = strings.NewReplacer("%21", "!", "%27", "'", "%28", "(", "%29", ")", "%2A", "*")

// uriComponent encodes a text as JavaScript's encodeURIComponent does.
func uriComponent(text string) string { return keptByURIComponent.Replace(encodedSegment(text)) }
