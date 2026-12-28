package seampact

import (
	"net/http"
	"strings"
)

const bearerScheme = "Bearer"

// emptyList is what stands between the values of a header sent more than once, all of them empty.
const emptyList = ", "

// headerWhitespace may stand around the value of a header (RFC 9110 section 5.5), and around the name and the value of a
// cookie (RFC 6265 section 5.2).
const headerWhitespace = " \t"

// CredentialPlace is where a request carries a credential. For generated code.
type CredentialPlace int

// The places of a credential.
const (
	// CredentialInBearer is the Authorization header, after Bearer.
	CredentialInBearer CredentialPlace = iota
	// CredentialInCookie is the cookie of the source's name.
	CredentialInCookie
	// CredentialInHeader is the header of the source's name.
	CredentialInHeader
)

// CredentialSource is a security scheme of the contract and where its credential is. For generated code.
type CredentialSource struct {
	Scheme string
	Place  CredentialPlace
	// Name is the cookie's or the header's, empty for a bearer token.
	Name string
}

// read counts an empty credential as none: an empty header would otherwise stand for a second credential beside a
// cookie, which then needs no CSRF header.
func (s CredentialSource) read(header http.Header) (string, bool) {
	switch s.Place {
	case CredentialInCookie:
		return cookie(header, s.Name)
	case CredentialInHeader:
		text, _ := headerText(header, s.Name)

		return text, strings.Trim(text, emptyList) != ""
	default:
		return bearerToken(header)
	}
}

// Credentials are those of a request, by the security scheme of each, for the hook to check. They print as
// [redacted].
type Credentials struct {
	redacted

	carried   []carriedCredential
	csrfToken string
	hasCSRF   bool
}

type carriedCredential struct {
	source CredentialSource
	value  string
}

// NewCredentials are those a test gives an app's hook, by scheme. An empty one counts as none, as in a request.
func NewCredentials(valueByScheme map[string]string) Credentials {
	var built Credentials

	for scheme, value := range valueByScheme {
		if value != "" {
			built.carried = append(built.carried, carriedCredential{source: CredentialSource{Scheme: scheme}, value: value})
		}
	}

	return built
}

// WithCSRFToken are the same credentials with a CSRF header, for the test of an app's hook.
func (c Credentials) WithCSRFToken(token string) Credentials {
	c.csrfToken, c.hasCSRF = token, true

	return c
}

// Get is the credential of a scheme, each of its bytes read as Latin-1; it is false when the request has none.
func (c Credentials) Get(scheme string) (string, bool) {
	for _, each := range c.carried {
		if each.source.Scheme == scheme {
			return each.value, true
		}
	}

	return "", false
}

// CSRFToken is the CSRF header of a write that carries a cookie. The boundary only asks for one: the hook checks it.
func (c Credentials) CSRFToken() (string, bool) { return c.csrfToken, c.hasCSRF }

func bearerToken(header http.Header) (string, bool) {
	authorization, _ := headerText(header, "Authorization")

	scheme, token, hasToken := strings.Cut(authorization, " ")
	if !hasToken || !strings.EqualFold(scheme, bearerScheme) {
		return "", false
	}

	token = strings.TrimLeft(token, " ")

	return token, token != ""
}

// cookie is the first of that name. HTTP/2 may send one Cookie field per cookie.
func cookie(header http.Header, name string) (string, bool) {
	for _, field := range header.Values("Cookie") {
		for pair := range strings.SplitSeq(field, ";") {
			sentName, value, isPair := strings.Cut(pair, "=")

			if isPair && strings.Trim(sentName, headerWhitespace) == name {
				text := latin1Text(strings.Trim(value, headerWhitespace))

				return text, text != ""
			}
		}
	}

	return "", false
}
