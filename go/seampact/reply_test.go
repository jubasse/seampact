package seampact

import (
	"net/http"
	"slices"
	"testing"
)

func TestMergeReplyHeader_JoinsTheVaryOfTheReplyToTheOneOfTheResponse(t *testing.T) {
	cases := map[string]struct{ current, added, want []string }{
		"after what the app set":  {[]string{"Origin", "Accept-Encoding"}, []string{"Accept-Language, Authorization"}, []string{"Origin, Accept-Encoding, Accept-Language, Authorization"}},
		"each name once":          {[]string{"origin, Accept-Encoding"}, []string{"Origin", "accept-encoding, Cookie"}, []string{"origin, Accept-Encoding, Cookie"}},
		"nothing set before":      {nil, []string{"Cookie"}, []string{"Cookie"}},
		"empty members dropped":   {[]string{"Origin, "}, []string{" ,Cookie"}, []string{"Origin, Cookie"}},
		"the response varies all": {[]string{"*"}, []string{"Cookie"}, []string{"*"}},
		"the reply varies all":    {[]string{"Origin"}, []string{"Cookie, *"}, []string{"*"}},
		"a reply without Vary":    {[]string{"Origin", "Accept-Encoding"}, nil, []string{"Origin", "Accept-Encoding"}},
	}

	for name, test := range cases {
		response, reply := http.Header{}, http.Header{}
		for _, value := range test.current {
			response.Add("Vary", value)
		}

		for _, value := range test.added {
			reply.Add("Vary", value)
		}

		MergeReplyHeader(response, reply)

		if got := response.Values("Vary"); !slices.Equal(got, test.want) {
			t.Errorf("%s: Vary %q, want %q", name, got, test.want)
		}
	}
}

func TestMergeReplyHeader_ReplacesEveryOtherHeaderOfTheReply(t *testing.T) {
	response := http.Header{"Cache-Control": {"no-cache"}, "X-Frame-Options": {"DENY"}}

	MergeReplyHeader(response, http.Header{"Cache-Control": {"public, max-age=60"}})

	if got := response.Values("Cache-Control"); !slices.Equal(got, []string{"public, max-age=60"}) {
		t.Errorf("Cache-Control %q", got)
	}

	if got := response.Get("X-Frame-Options"); got != "DENY" {
		t.Errorf("X-Frame-Options %q", got)
	}
}
