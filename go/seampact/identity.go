package seampact

import (
	"fmt"
	"net/http"
	"slices"
	"strings"
)

// IdentityContract is what the contract says of the caller of an operation. For generated code.
type IdentityContract struct {
	// ID is the contract's id of the identity.
	ID string
	// PrincipalSchema is the id of its principal's schema.
	PrincipalSchema string
	// Sources are the credentials the operation accepts.
	Sources []CredentialSource
	// CSRFHeader is what an operation that writes also asks of a request whose only credential is a cookie. It is
	// empty for an operation that reads.
	CSRFHeader string
}

// credentials are those of the request, false when it carries none. The error is a refusal.
func (c IdentityContract) credentials(header http.Header) (Credentials, bool, error) {
	var found Credentials

	for _, source := range c.Sources {
		if value, isSent := source.read(header); isSent {
			found.carried = append(found.carried, carriedCredential{source: source, value: value})
		}
	}

	if len(found.carried) == 0 {
		return Credentials{}, false, nil
	}

	isCookie := func(each carriedCredential) bool { return each.source.Place == CredentialInCookie }

	if c.CSRFHeader == "" || !slices.ContainsFunc(found.carried, isCookie) {
		return found, true, nil
	}

	found.csrfToken, found.hasCSRF = headerText(header, c.CSRFHeader)

	hasOther := slices.ContainsFunc(found.carried, func(each carriedCredential) bool { return !isCookie(each) })
	if !hasOther && isBlank(found.csrfToken) {
		return Credentials{}, false, &refusedError{role: RefusalCSRFInvalid}
	}

	return found, true, nil
}

// requiredCredentials are those of an operation without anonymous callers.
func (c IdentityContract) requiredCredentials(header http.Header) (Credentials, error) {
	found, isSent, err := c.credentials(header)
	if err == nil && !isSent {
		err = &refusedError{role: RefusalUnauthenticated}
	}

	return found, err
}

// CheckPrincipal runs the generated check of its schema on the principal a hook returned. Its error is an unexpected
// one, the hook's bug: it names the places, never a value.
func (c IdentityContract) CheckPrincipal(principal any, check func(principal Cursor)) error {
	value, err := jsonValueOf(principal)
	if err != nil {
		return &hookError{cause: fmt.Errorf("the principal of the identity %q is not JSON: %w", c.ID, err)}
	}

	var issues Issues

	check(Cursor{value: &value, issues: &issues})

	if !issues.Any() {
		return nil
	}

	places := make([]string, 0, len(issues.list))
	for _, issue := range issues.list {
		places = append(places, fmt.Sprintf("%q (%s)", issue.Pointer, issue.Rule))
	}

	return &hookError{cause: fmt.Errorf(
		"the principal of the identity %q breaks its schema %q at %s; return a principal of that schema",
		c.ID, c.PrincipalSchema, strings.Join(places, ", "),
	)}
}
