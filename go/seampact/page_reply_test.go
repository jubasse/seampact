// The expected values are those the Node runtime writes for the same pages, unless a test says otherwise.
package seampact

import (
	"fmt"
	"math"
	"net/http"
	"slices"
	"strings"
	"testing"
)

const pageMedia = "application/json"

// pageObject is a template that writes every named slot under its own name.
func pageObject(names ...string) TemplateObject {
	object := TemplateObject{}

	for _, name := range names {
		object.Members = append(object.Members, slotMember(name))
	}

	return object
}

// everySlotPage is a page contract whose body writes every slot a page reply fills, and links every page URL.
func everySlotPage(position PagePosition, positionParam string) PageContract {
	return PageContract{
		Status:        200,
		Media:         pageMedia,
		Position:      position,
		PositionParam: positionParam,
		Body: pageObject("items", "page", "offset", "limit", "from", "to", "total", "totalPages", "more", "self",
			"first", "previous", "next", "last", "path", "status", "nextCursor", "previousCursor", "nextSince", "complete"),
		Links: []PageLink{
			{Relation: "self", URL: PageURLSelf},
			{Relation: "first", URL: PageURLFirst},
			{Relation: "prev", URL: PageURLPrevious},
			{Relation: "next", URL: PageURLNext},
			{Relation: "last", URL: PageURLLast},
		},
	}
}

func offsetPage() PageContract {
	page := everySlotPage(PagePositionOffset, "offset")
	page.LimitParam, page.DefaultLimit = "limit", 2

	return page
}

func numberedPage() PageContract {
	page := everySlotPage(PagePositionNumber, "page")
	page.LimitParam, page.DefaultLimit, page.FirstPage = "size", 2, 1

	return page
}

func cursorPage() PageContract {
	page := everySlotPage(PagePositionCursor, "after")
	page.BeforeParam, page.LimitParam, page.DefaultLimit = "before", "limit", 3

	return page
}

func forwardPage() PageContract {
	page := everySlotPage(PagePositionCursor, "cursor")
	page.LimitParam, page.DefaultLimit = "limit", 3

	return page
}

func sincePage() PageContract { return everySlotPage(PagePositionSince, "since") }

type pageItem struct {
	N int `json:"n"`
}

// askedPage is a page of itemCount items, asked with that query. The query is the decoded one, as JSON.
type askedPage struct {
	rawQuery  string
	query     string
	itemCount int
	facts     PageFacts
}

func (a askedPage) reply(t *testing.T, contract PageContract, header http.Header) (StoredResponse, error) {
	t.Helper()

	items := make([]pageItem, a.itemCount)
	for position := range items {
		items[position].N = position
	}

	request := Request{ReceivedPath: "/p", RawQuery: a.rawQuery}

	return contract.reply(header, request, mustDecode(t, a.query), items, a.facts)
}

// rendered is the members of the body but the items, then the Link header.
func (a askedPage) rendered(t *testing.T, contract PageContract) (body jsonValue, link string) {
	t.Helper()

	reply, err := a.reply(t, contract, nil)
	if err != nil {
		t.Fatal(err)
	}

	body = mustDecode(t, string(reply.Body))

	items, _ := findMember(body.members, "items")
	if len(items.items) != a.itemCount {
		t.Errorf("%s: %d items, want %d", a.rawQuery, len(items.items), a.itemCount)
	}

	body.members = slices.DeleteFunc(body.members, func(each member) bool { return each.name == "items" })

	return body, reply.Header.Get("Link")
}

// membersSorted writes an object with its members by name, so that two bodies compare whatever their order.
func membersSorted(object jsonValue) string {
	object.members = slices.SortedFunc(slices.Values(object.members), func(first, second member) int {
		return strings.Compare(first.name, second.name)
	})

	return string(appendJSON(nil, object))
}

// written is the member of a body as JSON, or noValue.
func written(body jsonValue, name string) string {
	value, isWritten := findMember(body.members, name)
	if !isWritten {
		return noValue
	}

	return string(appendJSON(nil, value))
}

func assertMembers(t *testing.T, body jsonValue, want string) {
	t.Helper()

	if got, want := membersSorted(body), membersSorted(mustDecode(t, want)); got != want {
		t.Errorf("body\n got %s\nwant %s", got, want)
	}
}

// linkHeader is the Link header of relation and URL pairs.
func linkHeader(relationsAndURLs ...string) string {
	var relations []string

	for pair := range slices.Chunk(relationsAndURLs, 2) {
		relations = append(relations, "<"+pair[1]+`>; rel="`+pair[0]+`"`)
	}

	return strings.Join(relations, ", ")
}

func assertLink(t *testing.T, got, want string) {
	t.Helper()

	if got != want {
		t.Errorf("Link\n got %s\nwant %s", got, want)
	}
}

func totalOf(total uint64) PageFacts { return PageFacts{Total: &total} }

// moreOfTwenty is the facts of a list of 20 records whose handler says whether records follow the page.
func moreOfTwenty(more bool) PageFacts { return PageFacts{More: &more, Total: new(uint64(20))} }

func TestPageReply_AnOffsetPageWritesItsBodyHeaderAndNavigationLinks(t *testing.T) {
	body, link := askedPage{
		rawQuery: "limit=2&offset=2", query: `{"limit":2,"offset":2}`, itemCount: 2, facts: totalOf(7),
	}.rendered(t, offsetPage())

	assertMembers(t, body, `{"offset":2,"limit":2,"from":3,"to":4,"total":7,"totalPages":4,
		"self":"?limit=2&offset=2","first":"?limit=2&offset=0","previous":"?limit=2&offset=0",
		"next":"?limit=2&offset=4","last":"?limit=2&offset=6","path":"/p","status":200}`)
	assertLink(t, link, linkHeader(
		"self", "?limit=2&offset=2",
		"first", "?limit=2&offset=0",
		"prev", "?limit=2&offset=0",
		"next", "?limit=2&offset=4",
		"last", "?limit=2&offset=6",
	))
}

func TestPageReply_ThePageHeadersFollowTheMediaTypeAndThoseOfTheHandler(t *testing.T) {
	numbered := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionOffset, PositionParam: "offset",
		Body: pageObject("items", "total"), DefaultLimit: 2,
		Headers: []PageHeader{
			{Name: "X-Total-Count", Value: TemplateSlot{Slot: "total"}},
			{Name: "X-More", Value: TemplateSlot{Slot: "more"}},
		},
	}

	reply, err := askedPage{query: `{}`, itemCount: 1, facts: totalOf(7)}.reply(t, numbered, http.Header{"x-trace": {"a"}})
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{
		"Content-Type":  {pageMedia},
		"X-Trace":       {"a"},
		"X-Total-Count": {"7"},
	}, `{"items":[{"n":0}],"total":7}`)
}

// Node rounds a count past 2^53; here the header writes the digits the body writes.
func TestPageReply_APageHeaderKeepsEveryDigitOfACountPastTheLargestSafeInteger(t *testing.T) {
	counted := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionOffset, PositionParam: "offset",
		Body: pageObject("items", "total"), DefaultLimit: 2,
		Headers: []PageHeader{
			{Name: "X-Total-Count", Value: TemplateSlot{Slot: "total"}},
			{Name: "Content-Range", Value: TemplateJoin{TemplateText("items */"), TemplateSlot{Slot: "total"}}},
			{Name: "X-From", Value: TemplateSlot{Slot: "from"}},
		},
	}

	reply, err := askedPage{
		rawQuery: "offset=45035996273704950", query: `{"offset":45035996273704950}`, itemCount: 1,
		facts: totalOf(math.MaxUint64),
	}.reply(t, counted, nil)
	if err != nil {
		t.Fatal(err)
	}

	for name, want := range map[string]string{
		"X-Total-Count": "18446744073709551615",
		"Content-Range": "items */18446744073709551615",
		"X-From":        "45035996273704951",
	} {
		if got := reply.Header.Get(name); got != want {
			t.Errorf("%s is %q, want %q", name, got, want)
		}
	}
}

func TestPageReply_AnOffsetBetweenTwoPageStartsStepsOneLimitEachWay(t *testing.T) {
	for _, test := range []struct {
		name, rawQuery, query, from, previous, next string
	}{
		{"four", "offset=4&limit=3", `{"limit":3,"offset":4}`, "5", `"?limit=3&offset=1"`, `"?limit=3&offset=7"`},
		{"one", "limit=3&offset=1", `{"limit":3,"offset":1}`, "2", `"?limit=3&offset=0"`, `"?limit=3&offset=4"`},
	} {
		t.Run(test.name, func(t *testing.T) {
			body, _ := askedPage{
				rawQuery: test.rawQuery, query: test.query, itemCount: 3, facts: totalOf(12),
			}.rendered(t, offsetPage())

			for name, want := range map[string]string{
				"previous": test.previous, "next": test.next, "last": `"?limit=3&offset=9"`, "from": test.from,
			} {
				if got := written(body, name); got != want {
					t.Errorf("%s is %s, want %s", name, got, want)
				}
			}
		})
	}
}

func TestPageReply_NoNextLinkIsWrittenOnTheLastPageAndNoPreviousOnTheFirst(t *testing.T) {
	_, last := askedPage{
		rawQuery: "limit=2&offset=6", query: `{"limit":2,"offset":6}`, itemCount: 1, facts: totalOf(7),
	}.rendered(t, offsetPage())
	body, first := askedPage{query: `{}`, itemCount: 2, facts: totalOf(7)}.rendered(t, offsetPage())

	assertLink(t, last, linkHeader(
		"self", "?limit=2&offset=6",
		"first", "?limit=2&offset=0",
		"prev", "?limit=2&offset=4",
		"last", "?limit=2&offset=6",
	))
	assertLink(t, first, linkHeader("self", "?", "first", "?offset=0", "next", "?offset=2", "last", "?offset=6"))

	if limit, offset := written(body, "limit"), written(body, "offset"); limit != "2" || offset != "0" {
		t.Errorf("a query without limit or offset gives the limit %s and the offset %s", limit, offset)
	}
}

func TestPageReply_AnEmptyPageHasNoFromNorTo(t *testing.T) {
	body, link := askedPage{query: `{}`, facts: totalOf(0)}.rendered(t, offsetPage())

	assertMembers(t, body, `{"offset":0,"limit":2,"total":0,"totalPages":0,"self":"?",
		"first":"?offset=0","last":"?offset=0","path":"/p","status":200}`)
	assertLink(t, link, linkHeader("self", "?", "first", "?offset=0", "last", "?offset=0"))
}

func TestPageReply_AListWithoutALimitCannotBeRenderedAsNumberedPages(t *testing.T) {
	unlimited := everySlotPage(PagePositionOffset, "offset")
	unlimited.LimitParam = "limit"

	_, err := askedPage{query: `{}`, itemCount: 1, facts: totalOf(7)}.reply(t, unlimited, nil)

	const want = "the list has numbered pages and no limit; run `seampact generate` again"

	if err == nil || err.Error() != want {
		t.Errorf("the error is %v, want %s", err, want)
	}
}

func TestPageReply_APageIsNumberedFromItsBase(t *testing.T) {
	body, _ := askedPage{
		rawQuery: "size=2&page=3", query: `{"size":2,"page":3}`, itemCount: 2, facts: moreOfTwenty(true),
	}.rendered(t, numberedPage())

	assertMembers(t, body, `{"page":3,"offset":4,"limit":2,"from":5,"to":6,"total":20,"totalPages":10,"more":true,
		"self":"?size=2&page=3","first":"?size=2&page=1","previous":"?size=2&page=2","next":"?size=2&page=4",
		"last":"?size=2&page=10","path":"/p","status":200}`)

	fromZero := everySlotPage(PagePositionNumber, "page")
	fromZero.LimitParam = "limit"

	body, _ = askedPage{
		rawQuery: "page=1&limit=2", query: `{"limit":2,"page":1}`, itemCount: 2, facts: totalOf(5),
	}.rendered(t, fromZero)

	for name, want := range map[string]string{
		"offset": "2", "first": `"?limit=2&page=0"`, "next": `"?limit=2&page=2"`, "last": `"?limit=2&page=2"`,
	} {
		if got := written(body, name); got != want {
			t.Errorf("%s is %s, want %s", name, got, want)
		}
	}
}

func TestPageReply_AHandlerThatSaysThereIsNoMoreGetsNoNextLink(t *testing.T) {
	body, link := askedPage{
		rawQuery: "size=2&page=2", query: `{"size":2,"page":2}`, itemCount: 2, facts: moreOfTwenty(false),
	}.rendered(t, numberedPage())

	if got := written(body, "next"); got != noValue {
		t.Errorf("next is %s", got)
	}

	assertLink(t, link, linkHeader(
		"self", "?size=2&page=2",
		"first", "?size=2&page=1",
		"prev", "?size=2&page=1",
		"last", "?size=2&page=10",
	))
}

func TestPageReply_AStyleThatWritesNoLinkHasNoLinkHeader(t *testing.T) {
	bare := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionNumber, PositionParam: "page", FirstPage: 1,
		Body: pageObject("items"), LimitParam: "size", DefaultLimit: 2,
	}
	more := true

	reply, err := askedPage{
		rawQuery: "size=2&page=3", query: `{"size":2,"page":3}`, itemCount: 2, facts: PageFacts{More: &more},
	}.reply(t, bare, nil)
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{"Content-Type": {pageMedia}}, `{"items":[{"n":0},{"n":1}]}`)
}

func TestPageReply_ACursorPageTakesTheTokensTheHandlerReturned(t *testing.T) {
	body, link := askedPage{
		rawQuery: "limit=3&after=old", query: `{"limit":3,"after":"old"}`, itemCount: 3,
		facts: PageFacts{NextCursor: new("n1"), PreviousCursor: new("p1")},
	}.rendered(t, cursorPage())

	assertMembers(t, body, `{"limit":3,"self":"?limit=3&after=old","first":"?limit=3",
		"previous":"?limit=3&before=p1","next":"?limit=3&after=n1","path":"/p","status":200,
		"nextCursor":"n1","previousCursor":"p1"}`)
	assertLink(t, link, linkHeader(
		"self", "?limit=3&after=old",
		"first", "?limit=3",
		"prev", "?limit=3&before=p1",
		"next", "?limit=3&after=n1",
	))
}

func TestPageReply_ACursorStyleWithoutABeforeParamGoesBackThroughTheSameOne(t *testing.T) {
	_, link := askedPage{
		rawQuery: "cursor=c0&limit=3", query: `{"limit":3,"cursor":"c0"}`, itemCount: 3,
		facts: PageFacts{PreviousCursor: new("p1")},
	}.rendered(t, forwardPage())
	_, withoutTokens := askedPage{
		rawQuery: "before=x&limit=3", query: `{"limit":3,"before":"x"}`,
	}.rendered(t, cursorPage())

	assertLink(t, link, linkHeader("self", "?cursor=c0&limit=3", "first", "?limit=3", "prev", "?limit=3&cursor=p1"))
	assertLink(t, withoutTokens, linkHeader("self", "?before=x&limit=3", "first", "?limit=3"))
}

func TestPageReply_ASincePageLinksForwardOnly(t *testing.T) {
	body, link := askedPage{
		rawQuery: "since=t1&q=x", query: `{"since":"t1","q":"x"}`, itemCount: 1,
		facts: PageFacts{NextSince: new("t2"), Complete: new(false)},
	}.rendered(t, sincePage())

	assertMembers(t, body, `{"self":"?since=t1&q=x","first":"?q=x","next":"?q=x&since=t2","path":"/p",
		"status":200,"nextSince":"t2","complete":false}`)
	assertLink(t, link, linkHeader("self", "?since=t1&q=x", "first", "?q=x", "next", "?q=x&since=t2"))
}

func TestPageReply_TheQueryIsKeptAsReceivedAndMadeSafeForALink(t *testing.T) {
	body, _ := askedPage{
		rawQuery: "q=a%20b&t=\"<x>\"&%6Fffset=9&&limit=2&offset=2&p=100%&z=%zz&\u00e9=#",
		query:    `{"limit":2,"offset":2}`, itemCount: 2, facts: totalOf(9),
	}.rendered(t, offsetPage())

	for name, want := range map[string]string{
		"self": `"?q=a%20b&t=%22%3Cx%3E%22&%6Fffset=9&limit=2&offset=2&p=100%25&z=%25zz&%C3%A9=%23"`,
		"next": `"?q=a%20b&t=%22%3Cx%3E%22&limit=2&p=100%25&z=%25zz&%C3%A9=%23&offset=4"`,
	} {
		if got := written(body, name); got != want {
			t.Errorf("%s\n got %s\nwant %s", name, got, want)
		}
	}
}

func TestPageReply_ATokenIsEncodedAsAURIComponent(t *testing.T) {
	body, _ := askedPage{
		rawQuery: "q=a+b", query: `{"q":"a b"}`, itemCount: 3,
		facts: PageFacts{NextCursor: new("a b+c/=&?!'()*~\u00e9\"%")},
	}.rendered(t, forwardPage())

	const want = `"?q=a+b&cursor=a%20b%2Bc%2F%3D%26%3F!'()*~%C3%A9%22%25"`

	if got := written(body, "next"); got != want {
		t.Errorf("next\n got %s\nwant %s", got, want)
	}
}

// Node computes with doubles and writes a rounded page number; here the member is left out.
func TestPageReply_APositionTheArithmeticCannotHoldHasNoNextPage(t *testing.T) {
	body, link := askedPage{
		rawQuery: "size=2&page=9223372036854775807", query: `{"size":2,"page":9223372036854775807}`, itemCount: 2,
		facts: moreOfTwenty(true),
	}.rendered(t, numberedPage())

	assertMembers(t, body, `{"page":9223372036854775807,"limit":2,"total":20,"totalPages":10,"more":true,
		"self":"?size=2&page=9223372036854775807","first":"?size=2&page=1","last":"?size=2&page=10","path":"/p",
		"status":200}`)
	assertLink(t, link, linkHeader(
		"self", "?size=2&page=9223372036854775807",
		"first", "?size=2&page=1",
		"last", "?size=2&page=10",
	))

	// The offset of this page holds, the number of the next one does not.
	body, _ = askedPage{
		rawQuery: "size=1&page=9223372036854775807", query: `{"size":1,"page":9223372036854775807}`, itemCount: 1,
		facts: moreOfTwenty(true),
	}.rendered(t, numberedPage())

	for name, want := range map[string]string{
		"to": "9223372036854775807", "next": noValue, "previous": `"?size=1&page=9223372036854775806"`,
	} {
		if got := written(body, name); got != want {
			t.Errorf("%s is %s, want %s", name, got, want)
		}
	}
}

// A route refuses a position past 2^53 - 1, so no page links to one; Node writes a rounded number there.
func TestPageReply_NoNextLinkLeadsPastTheLargestSafeInteger(t *testing.T) {
	more := true

	for _, test := range []struct {
		contract        PageContract
		rawQuery, query string
		hasNext         bool
	}{
		{numberedPage(), "size=1&page=9007199254740990", `{"size":1,"page":9007199254740990}`, true},
		{numberedPage(), "size=1&page=9007199254740991", `{"size":1,"page":9007199254740991}`, false},
		{offsetPage(), "limit=2&offset=9007199254740989", `{"limit":2,"offset":9007199254740989}`, true},
		{offsetPage(), "limit=2&offset=9007199254740990", `{"limit":2,"offset":9007199254740990}`, false},
	} {
		t.Run(test.rawQuery, func(t *testing.T) {
			body, link := askedPage{
				rawQuery: test.rawQuery, query: test.query, itemCount: 1, facts: PageFacts{More: &more},
			}.rendered(t, test.contract)

			hasNextMember := written(body, "next") != noValue
			hasNextLink := strings.Contains(link, `rel="next"`)

			if hasNextMember != test.hasNext || hasNextLink != test.hasNext {
				t.Errorf("next member %t, next link %t, want %t", hasNextMember, hasNextLink, test.hasNext)
			}
		})
	}
}

func TestPageReply_NoLastLinkLeadsPastTheLargestSafeInteger(t *testing.T) {
	for _, test := range []struct {
		contract        PageContract
		rawQuery, query string
		total           uint64
		last            string
	}{
		{numberedPage(), "size=1", `{"size":1}`, 9007199254740991, `"?size=1&page=9007199254740991"`},
		{numberedPage(), "size=1", `{"size":1}`, 9007199254740992, noValue},
		{numberedPage(), "size=7", `{"size":7}`, math.MaxUint64, noValue},
		{offsetPage(), "limit=2", `{"limit":2}`, 9007199254740992, `"?limit=2&offset=9007199254740990"`},
		{offsetPage(), "limit=2", `{"limit":2}`, 9007199254740994, noValue},
	} {
		t.Run(fmt.Sprintf("%s of %d", test.rawQuery, test.total), func(t *testing.T) {
			body, link := askedPage{
				rawQuery: test.rawQuery, query: test.query, itemCount: 1, facts: totalOf(test.total),
			}.rendered(t, test.contract)

			if got := written(body, "last"); got != test.last {
				t.Errorf("last is %s, want %s", got, test.last)
			}

			if hasLastLink := strings.Contains(link, `rel="last"`); hasLastLink != (test.last != noValue) {
				t.Errorf("the Link is %q", link)
			}
		})
	}
}

func TestPageReply_APositionOrALimitTooLargeToReadLeavesOutWhatFollowsFromIt(t *testing.T) {
	body, _ := askedPage{
		rawQuery: "size=2&page=9223372036854775808", query: `{"size":2,"page":9223372036854775808}`, itemCount: 2,
		facts: moreOfTwenty(true),
	}.rendered(t, numberedPage())

	for _, name := range []string{"page", "offset", "next"} {
		if got := written(body, name); got != noValue {
			t.Errorf("%s is %s", name, got)
		}
	}

	body, _ = askedPage{
		rawQuery: "limit=9223372036854775808", query: `{"limit":9223372036854775808}`, itemCount: 2, facts: totalOf(20),
	}.rendered(t, offsetPage())

	for _, name := range []string{"limit", "totalPages", "next"} {
		if got := written(body, name); got != noValue {
			t.Errorf("%s is %s", name, got)
		}
	}
}

func TestPageReply_ALargerLimitIsServedAsTheClampedOne(t *testing.T) {
	page := offsetPage()
	page.ClampedLimit = 5

	body, _ := askedPage{
		rawQuery: "offset=10&limit=999", query: `{"offset":10,"limit":999}`, itemCount: 5, facts: totalOf(20),
	}.rendered(t, page)

	for name, want := range map[string]string{"limit": "5", "totalPages": "4", "next": `"?limit=999&offset=15"`} {
		if got := written(body, name); got != want {
			t.Errorf("%s is %s, want %s", name, got, want)
		}
	}
}

func TestPageReply_AMetaMemberWithoutAValueFollowsTheFormat(t *testing.T) {
	body := pageObject("items")
	body.Merge = "meta"

	withMeta := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionOffset, PositionParam: "offset",
		Body: body, AbsentNull: true, DefaultLimit: 2, Meta: pageObject("totalPages", "from").Members,
	}

	reply, err := askedPage{query: `{}`, facts: totalOf(0)}.reply(t, withMeta, nil)
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{"Content-Type": {pageMedia}}, `{"items":[],"totalPages":0,"from":null}`)
}

func TestPageReply_APageHeaderThatIsNoTextOrWouldSplitTheReplyIsUnexpected(t *testing.T) {
	for _, test := range []struct{ name, slot, token string }{
		{"a list", "items", "n1"},
		{"a token with a line break", "nextCursor", "a\r\nset-cookie: b"},
	} {
		t.Run(test.name, func(t *testing.T) {
			contract := forwardPage()
			contract.Headers = []PageHeader{{Name: "X-Page", Value: TemplateSlot{Slot: test.slot}}}

			_, err := askedPage{query: `{}`, itemCount: 1, facts: PageFacts{NextCursor: &test.token}}.reply(t, contract, nil)
			if err == nil {
				t.Errorf("the token %q is answered", test.token)
			}
		})
	}
}

func TestPageReply_ItemsAreAList(t *testing.T) {
	bare := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionSince, PositionParam: "since", Body: pageObject("items"),
	}

	reply, err := bare.reply(nil, Request{}, mustDecode(t, `{}`), []pageItem(nil), PageFacts{})
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{"Content-Type": {pageMedia}}, `{"items":[]}`)

	for name, items := range map[string]any{"nothing": nil, "an object": pageItem{}} {
		if _, err := bare.reply(nil, Request{}, mustDecode(t, `{}`), items, PageFacts{}); err == nil {
			t.Errorf("%s is answered as the items of a page", name)
		}
	}
}

func TestPageReply_TheItemsAreWrittenAsTheRightsLeftThem(t *testing.T) {
	items := restrictedTask(t, []map[string]any{{"id": "a", "cost": 1}, {"id": "b", "cost": 2}})
	settleEach(t, items, "/cost", "b")

	since := PageContract{
		Status: 200, Media: pageMedia, Position: PagePositionSince, PositionParam: "since", Body: pageObject("items"),
	}

	reply, err := since.reply(nil, Request{}, mustDecode(t, `{}`), items, PageFacts{})
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{"Content-Type": {pageMedia}}, `{"items":[{"cost":1,"id":"a"},{"id":"b"}]}`)
}

func TestExchange_ReplyPage_AnEmptyNextSinceIsUnexpected(t *testing.T) {
	exchange := &Exchange{operation: &Operation{ID: "listChanges"}}
	since := ""

	_, err := exchange.ReplyPage(sincePage(), nil, []pageItem{{N: 7}}, PageFacts{NextSince: &since})

	if err == nil || err.Error() != `the handler of "listChanges" returned a page whose "nextSince" is empty` {
		t.Fatalf("the error is %v", err)
	}
}

// The body would write U+FFFD and the link the raw bytes: two different tokens.
func TestExchange_ReplyPage_ATokenThatIsNotUTF8IsUnexpected(t *testing.T) {
	exchange := &Exchange{operation: &Operation{ID: "listNotes"}}
	raw := "\xff\xfe"

	for name, facts := range map[string]PageFacts{
		"nextCursor":     {NextCursor: &raw},
		"previousCursor": {PreviousCursor: &raw},
		"nextSince":      {NextSince: &raw},
	} {
		_, err := exchange.ReplyPage(sincePage(), nil, []pageItem{{N: 7}}, facts)
		want := `the handler of "listNotes" returned a page whose "` + name + `" is not valid UTF-8`

		if err == nil || err.Error() != want {
			t.Errorf("%s: the error is %v", name, err)
		}
	}
}

func TestExchange_ReplyPage(t *testing.T) {
	const rawQuery = "size=3&page=2"

	exchange := &Exchange{
		request: Request{ReceivedPath: "/p", RawQuery: rawQuery},
		decoded: decodedRequest{query: decodeQuery([]Parameter{
			{Name: "size", Scalar: ScalarNumber},
			{Name: "page", Scalar: ScalarNumber},
		}, rawQuery)},
	}

	reply, err := exchange.ReplyPage(numberedPage(), nil, []pageItem{{N: 7}}, totalOf(4))
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{
		"Content-Type": {pageMedia},
		"Link": {linkHeader(
			"self", "?size=3&page=2",
			"first", "?size=3&page=1",
			"prev", "?size=3&page=1",
			"last", "?size=3&page=2",
		)},
	}, `{"items":[{"n":7}],"page":2,"offset":3,"limit":3,"from":4,"to":4,"total":4,"totalPages":2,`+
		`"self":"?size=3&page=2","first":"?size=3&page=1","previous":"?size=3&page=1","last":"?size=3&page=2",`+
		`"path":"/p","status":200}`)
}
