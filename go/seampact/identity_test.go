package seampact

import (
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"strings"
	"testing"
)

var staffIdentity = IdentityContract{
	ID:              "staff",
	PrincipalSchema: "StaffPrincipal",
	Sources: []CredentialSource{
		{Scheme: "session", Place: CredentialInCookie, Name: "sid"},
		{Scheme: "token", Place: CredentialInBearer},
		{Scheme: "apiKey", Place: CredentialInHeader, Name: "X-Api-Key"},
	},
	CSRFHeader: "X-Csrf-Token",
}

func assertRefusedAs(t *testing.T, err error, role RefusalRole) {
	t.Helper()

	refused, isRefused := errors.AsType[*refusedError](err)
	if !isRefused || refused.role != role {
		t.Errorf("got %v, want a refusal as %s", err, role)
	}
}

func TestIdentityContract_Credentials(t *testing.T) {
	for _, test := range []struct {
		name   string
		header http.Header
		scheme string
		want   string
	}{
		{"a bearer token", http.Header{"Authorization": {"bearer   t1"}}, "token", "t1"},
		{"a header", http.Header{"X-Api-Key": {"caf\xe9"}}, "apiKey", "café"},
		{"the first cookie of the name", http.Header{"Cookie": {"flag; SID=no", "a=b;\tsid = c=1 ; sid=2"}, "X-Csrf-Token": {"x"}}, "session", "c=1"},
		{"a cookie beside a token needs no CSRF header", http.Header{"Cookie": {"sid=1"}, "Authorization": {"Bearer t1"}}, "session", "1"},
	} {
		t.Run(test.name, func(t *testing.T) {
			credentials, err := staffIdentity.requiredCredentials(test.header)
			if err != nil {
				t.Fatal(err)
			}

			if value, _ := credentials.Get(test.scheme); value != test.want {
				t.Errorf("got %q, want %q", value, test.want)
			}

			if value, isSent := credentials.Get("other"); isSent {
				t.Errorf("got %q for a scheme the contract does not name", value)
			}
		})
	}
}

func TestIdentityContract_CredentialsOfNoOne(t *testing.T) {
	for _, header := range []http.Header{
		{},
		{"Authorization": {"Bearer"}},
		{"Authorization": {"Basic dTpw"}},
		{"Cookie": {"SID=1; sid2=1; sid"}},
		{"Cookie": {"sid="}},
		{"Cookie": {"sid= \t; sid=2"}},
		{"X-Api-Key": {""}},
		{"X-Api-Key": {"", ""}},
		{"X-Api-Key": {", ,\t"}},
		{"Authorization": {"Bearer "}},
		{"Authorization": {"Bearer , "}},
		{"Cookie": {"sid=,"}},
	} {
		if _, isSent, err := staffIdentity.credentials(header); isSent || err != nil {
			t.Errorf("%v: got %v and %v, want an anonymous caller", header, isSent, err)
		}

		_, err := staffIdentity.requiredCredentials(header)
		assertRefusedAs(t, err, RefusalUnauthenticated)
	}
}

func TestIdentityContract_CSRFToken(t *testing.T) {
	for _, header := range []http.Header{
		{"Cookie": {"sid=1"}},
		{"Cookie": {"sid=1"}, "X-Csrf-Token": {""}},
		{"Cookie": {"sid=1"}, "X-Csrf-Token": {"", ""}},
		{"Cookie": {"sid=1"}, "X-Csrf-Token": {" , "}},
		{"Cookie": {"sid=1"}, "X-Api-Key": {""}},
		{"Cookie": {"sid=1"}, "X-Api-Key": {"", ""}},
		{"Cookie": {"sid=1"}, "Authorization": {"Bearer "}},
		{"Cookie": {"sid=1"}, "X-Api-Key": {",\t"}},
		{"Cookie": {"sid=1"}, "Authorization": {"Bearer ,"}},
	} {
		_, err := staffIdentity.requiredCredentials(header)
		assertRefusedAs(t, err, RefusalCSRFInvalid)
	}

	twoCookies := staffIdentity
	twoCookies.Sources = append([]CredentialSource{{Scheme: "admin", Place: CredentialInCookie, Name: "admin"}}, staffIdentity.Sources...)

	_, err := twoCookies.requiredCredentials(http.Header{"Cookie": {"admin=; sid=1"}})
	assertRefusedAs(t, err, RefusalCSRFInvalid)

	// An empty cookie asks for no CSRF header.
	_, err = staffIdentity.requiredCredentials(http.Header{"Cookie": {"sid="}, "X-Api-Key": {"k1"}})
	if err != nil {
		t.Errorf("got %v beside an API key, want none", err)
	}

	_, err = staffIdentity.requiredCredentials(http.Header{"Cookie": {"sid="}, "X-Csrf-Token": {"x1"}})
	assertRefusedAs(t, err, RefusalUnauthenticated)

	header := http.Header{"Cookie": {"sid=1"}, "X-Csrf-Token": {"x1"}}

	credentials, err := staffIdentity.requiredCredentials(header)
	if token, isSent := credentials.CSRFToken(); token != "x1" || !isSent || err != nil {
		t.Errorf("got %q, %v and %v, want the token for the hook", token, isSent, err)
	}

	reading := staffIdentity
	reading.CSRFHeader = ""

	credentials, err = reading.requiredCredentials(header)
	if token, isSent := credentials.CSRFToken(); isSent || err != nil {
		t.Errorf("got %q and %v on an operation that reads, want none", token, err)
	}
}

func TestNewCredentials(t *testing.T) {
	credentials := NewCredentials(map[string]string{"session": "s1", "token": "t1", "apiKey": ", "})

	for scheme, want := range map[string]string{"session": "s1", "token": "t1", "apiKey": "", "other": ""} {
		if value, isSent := credentials.Get(scheme); value != want || isSent != (want != "") {
			t.Errorf("%s: got %q, %t; want %q", scheme, value, isSent, want)
		}
	}

	if token, isSent := credentials.CSRFToken(); isSent {
		t.Errorf("got the CSRF token %q, want none", token)
	}

	if token, isSent := credentials.WithCSRFToken("x1").CSRFToken(); token != "x1" || !isSent {
		t.Errorf("got the CSRF token %q, %t", token, isSent)
	}
}

func TestCredentials_PrintNoValue(t *testing.T) {
	credentials, err := staffIdentity.requiredCredentials(http.Header{"Authorization": {"Bearer hunter2"}})
	if err != nil {
		t.Fatal(err)
	}

	var logged strings.Builder

	slog.New(slog.NewJSONHandler(&logged, nil)).Info("request", "credentials", credentials, "in", []any{credentials})

	for _, printed := range []string{fmt.Sprintf("%+v", credentials), fmt.Sprintf("%#v", &credentials), logged.String()} {
		if strings.Contains(printed, "hunter2") {
			t.Errorf("got %s", printed)
		}
	}
}

func TestIdentityContract_CheckPrincipal(t *testing.T) {
	type principal struct {
		ID   string `json:"id"`
		Role any    `json:"role"`
	}

	check := func(at Cursor) {
		object, _ := at.Object()
		if role, isSent := object.Required("role"); isSent {
			role.Text(OneOf("owner", "editor"))
		}
	}

	if err := staffIdentity.CheckPrincipal(principal{ID: "u_1", Role: "owner"}, check); err != nil {
		t.Errorf("got %v, want no error", err)
	}

	for want, wrong := range map[string]principal{
		`breaks its schema "StaffPrincipal" at "/role" (enum)`: {ID: "u_1", Role: "hunter2"},
		`the principal of the identity "staff" is not JSON`:    {ID: "u_1", Role: func() {}},
	} {
		err := staffIdentity.CheckPrincipal(wrong, check)
		assertHookError(t, err, nil)

		if !strings.Contains(err.Error(), want) || strings.Contains(err.Error(), "hunter2") {
			t.Errorf("got %v, want %s", err, want)
		}
	}
}
