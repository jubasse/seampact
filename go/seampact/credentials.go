package seampact

import (
	"net/http"
	"strings"
)

const bearerScheme = "Bearer"

// blankCharacters are all a blank value holds: what a proxy joins the empty values of a repeated header with.
const blankCharacters = " \t,"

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

// read counts a blank credential as none: a blank header would otherwise stand for a second credential beside a
// cookie, which then needs no CSRF header.
func (s CredentialSource) read(header http.Header) (string, bool) {
	var value string

	switch s.Place {
	case CredentialInCookie:
		value = cookie(header, s.Name)
	case CredentialInHeader:
		value, _ = headerText(header, s.Name)
	default:
		value = bearerToken(header)
	}

	if isBlank(value) {
		return "", false
	}

	return value, true
}

func isBlank(value string) bool { return strings.Trim(value, blankCharacters) == "" }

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

// NewCredentials are those a test gives an app's hook, by scheme. A blank one counts as none, as in a request.
func NewCredentials(valueByScheme map[string]string) Credentials {
	var built Credentials

	for scheme, value := range valueByScheme {
		if !isBlank(value) {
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

// bearerToken is empty when the request has none.
func bearerToken(header http.Header) string {
	authorization, _ := headerText(header, "Authorization")

	scheme, token, hasToken := strings.Cut(authorization, " ")
	if !hasToken || !strings.EqualFold(scheme, bearerScheme) {
		return ""
	}

	return strings.TrimLeft(token, " ")
}

// cookie is the first of that name, empty when there is none. HTTP/2 may send one Cookie field per cookie.
func cookie(header http.Header, name string) string {
	for _, field := range header.Values("Cookie") {
		for pair := range strings.SplitSeq(field, ";") {
			sentName, value, isPair := strings.Cut(pair, "=")

			if isPair && strings.Trim(sentName, headerWhitespace) == name {
				return latin1Text(strings.Trim(value, headerWhitespace))
			}
		}
	}

	return ""
}
