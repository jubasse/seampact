package seampact

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"slices"
	"strings"
)

// The SHA-256 digests of the boundary, with the same bytes on every seampact server target.

// idempotencyKeyParts keeps the idempotency keys of two callers, operations or apis apart.
type idempotencyKeyParts struct {
	redacted

	// api and operation are the contract's ids; identity is the one that authenticated the caller, empty for none.
	api, operation, identity string
	// principal is nil for an anonymous caller.
	principal *jsonValue
	// clientKey is the key the client sent.
	clientKey string
}

// digest is the key, of fixed size, that an idempotency store keeps.
func (p idempotencyKeyParts) digest() string {
	principalDigest := ""
	if p.principal != nil {
		principalDigest = listDigest(*p.principal)
	}

	return listDigest(
		textValue(p.api),
		textValue(p.operation),
		textValue(p.identity),
		textValue(principalDigest),
		textValue(p.clientKey),
	)
}

// requestFingerprint is the digest a retry under the same idempotency key has to match.
//
// contractPath is the declared path, with its {name} parameters. countedHeaders names, in lower case, the declared
// headers that tell two requests apart, never a credential: a retry after a token refresh is the same request.
func requestFingerprint(method, contractPath string, request decodedRequest, countedHeaders []string) string {
	headers := jsonValue{kind: kindObject}

	for _, header := range request.headers.members {
		if slices.Contains(countedHeaders, header.name) {
			headers.members = append(headers.members, header)
		}
	}

	input := []member{
		{name: "path", value: request.path},
		{name: "query", value: request.query},
		{name: "headers", value: headers},
	}

	if request.body != nil {
		input = append(input, member{name: "body", value: *request.body})
	}

	return listDigest(
		textValue(strings.ToLower(method)),
		textValue(contractPath),
		jsonValue{kind: kindObject, members: input},
	)
}

// throttleKey is the key, of fixed size, of a throttle bucket, from the values the contract keys it on.
func throttleKey(api, bucket string, values []jsonValue) string {
	return listDigest(textValue(api), textValue(bucket), jsonValue{kind: kindArray, items: values})
}

// strongETag is the strong ETag of a reply's body, quotes included.
func strongETag(body []byte) string {
	digest := sha256.Sum256(body)

	return `"` + base64.RawURLEncoding.EncodeToString(digest[:]) + `"`
}

func listDigest(parts ...jsonValue) string {
	digest := sha256.Sum256(appendCanonicalList(nil, parts))

	return hex.EncodeToString(digest[:])
}
