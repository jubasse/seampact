//! The SHA-256 digests of the boundary, with the same bytes on every seampact server target.

use std::fmt;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::canonical_json::{self, CanonicalInput};
use crate::method::Method;
use crate::request::DecodedRequest;

const BASE64_URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// What keeps the idempotency keys of two callers, operations or apis apart.
#[derive(Clone, Copy)]
pub struct IdempotencyKeyParts<'request> {
    api: &'request str,
    operation: &'request str,
    identity: Option<&'request str>,
    principal: Option<&'request Value>,
    client_key: &'request str,
}

impl<'request> IdempotencyKeyParts<'request> {
    /// The key an anonymous caller sent, for the contract's ids of the api and the operation.
    #[must_use]
    pub const fn new(
        api: &'request str,
        operation: &'request str,
        client_key: &'request str,
    ) -> Self {
        Self {
            api,
            operation,
            identity: None,
            principal: None,
            client_key,
        }
    }

    /// The same for a caller that identity authenticated.
    #[must_use]
    pub const fn with_identity(mut self, identity: &'request str) -> Self {
        self.identity = Some(identity);

        self
    }

    /// The same for the caller of that validated principal.
    #[must_use]
    pub const fn with_principal(mut self, principal: &'request Value) -> Self {
        self.principal = Some(principal);

        self
    }
}

impl fmt::Debug for IdempotencyKeyParts<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IdempotencyKeyParts")
            .field("api", &self.api)
            .field("operation", &self.operation)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

/// The fixed-size key an idempotency store keeps for a request.
#[must_use]
pub fn idempotency_key(parts: &IdempotencyKeyParts<'_>) -> String {
    let principal_digest = parts
        .principal
        .map_or_else(String::new, |principal| list_digest([principal]));

    list_digest([
        &Value::from(parts.api),
        &Value::from(parts.operation),
        &Value::from(parts.identity.unwrap_or_default()),
        &Value::from(principal_digest),
        &Value::from(parts.client_key),
    ])
}

/// The digest a retry under the same idempotency key has to match.
///
/// `contract_path` is the declared path, with its `{name}` parameters. `counted_headers` names, in
/// lower case, the declared headers that tell two requests apart. A credential is never one: a
/// retry after a token refresh is the same request.
#[must_use]
pub fn request_fingerprint(
    method: Method,
    contract_path: &str,
    request: &DecodedRequest,
    counted_headers: &[&str],
) -> String {
    let headers = request
        .headers()
        .iter()
        .filter(|(name, _)| counted_headers.contains(&name.as_str()))
        .map(|(name, value)| (name.as_str(), CanonicalInput::Value(value)))
        .collect();

    let mut input = vec![
        ("path", CanonicalInput::Object(request.path())),
        ("query", CanonicalInput::Object(request.query())),
        ("headers", CanonicalInput::Members(headers)),
    ];

    if let Some(body) = request.body() {
        input.push(("body", CanonicalInput::Value(body)));
    }

    list_digest([
        CanonicalInput::Value(&Value::from(method.as_str().to_ascii_lowercase())),
        CanonicalInput::Value(&Value::from(contract_path)),
        CanonicalInput::Members(input),
    ])
}

/// The fixed-size key of a throttle bucket, from the values the contract keys it on.
#[must_use]
pub fn throttle_key(api: &str, bucket: &str, values: Vec<Value>) -> String {
    list_digest([
        &Value::from(api),
        &Value::from(bucket),
        &Value::Array(values),
    ])
}

/// The strong `ETag` of a reply's body bytes, quotes included.
#[must_use]
pub fn strong_etag(body: &[u8]) -> String {
    format!("\"{}\"", base64_url(&Sha256::digest(body)))
}

fn list_digest<'request>(
    inputs: impl IntoIterator<Item = impl Into<CanonicalInput<'request>>>,
) -> String {
    format!(
        "{:x}",
        Sha256::digest(canonical_json::canonical_list(inputs))
    )
}

fn base64_url(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for group in bytes.chunks(3) {
        let mut padded = [0; 4];

        for (slot, byte) in padded.iter_mut().skip(1).zip(group) {
            *slot = *byte;
        }

        let bits = u32::from_be_bytes(padded);
        let sextets = [bits >> 18, bits >> 12, bits >> 6, bits].map(|shifted| shifted & 0x3f);

        // A group of n bytes fills n + 1 characters; the rest would be padding.
        let characters = sextets
            .into_iter()
            .take(group.len() + 1)
            .filter_map(|sextet| BASE64_URL_ALPHABET.get(usize::try_from(sextet).ok()?));

        encoded.extend(characters.map(|character| char::from(*character)));
    }

    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shared_vectors() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/vectors/digests.json"
        );

        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn canonical_lists_match_the_shared_vectors() {
        let vectors = shared_vectors();
        let canonical = vectors["canonical"].as_array().unwrap();
        assert_ne!(canonical.len(), 0, "no vector read");

        for vector in canonical {
            let parts: Vec<&Value> = vector["parts"].as_array().unwrap().iter().collect();
            let text = canonical_json::canonical_list(parts.iter().copied());

            assert_eq!(vector["text"], text, "vector {}", vector["name"]);
            assert_eq!(
                vector["hex"],
                list_digest(parts.iter().copied()),
                "vector {}",
                vector["name"]
            );
            assert_eq!(
                vector["base64Url"],
                base64_url(&Sha256::digest(text)),
                "vector {}",
                vector["name"]
            );
        }
    }

    #[test]
    fn etags_match_the_shared_vectors() {
        let vectors = shared_vectors();
        let bodies = vectors["bodies"].as_array().unwrap();
        assert_ne!(bodies.len(), 0, "no vector read");

        for vector in bodies {
            let expected = format!("\"{}\"", vector["base64Url"].as_str().unwrap());

            assert_eq!(
                strong_etag(vector["body"].as_str().unwrap().as_bytes()),
                expected,
                "vector {}",
                vector["name"]
            );
        }
    }

    #[test]
    fn base64_url_drops_the_padding() {
        let cases = [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v")];

        for (bytes, expected) in cases {
            assert_eq!(base64_url(bytes.as_bytes()), expected, "bytes {bytes:?}");
        }
    }

    #[test]
    fn a_request_without_a_principal_keys_as_the_shared_vector() {
        let parts = IdempotencyKeyParts::new("tasks", "createTask", "key-1").with_identity("user");

        assert_eq!(
            idempotency_key(&parts),
            shared_vectors()["canonical"][0]["hex"]
        );
    }

    #[test]
    fn principals_split_the_keys_and_the_order_of_their_members_does_not() {
        let key_of = |principal: &Value| {
            idempotency_key(
                &IdempotencyKeyParts::new("tasks", "createTask", "key-1")
                    .with_identity("user")
                    .with_principal(principal),
            )
        };

        let first: Value = serde_json::from_str(r#"{"userId":"u1","plan":"pro"}"#).unwrap();
        let reordered: Value = serde_json::from_str(r#"{"plan":"pro","userId":"u1"}"#).unwrap();

        assert_eq!(key_of(&first), key_of(&reordered));
        assert_ne!(
            key_of(&first),
            key_of(&json!({"userId": "u2", "plan": "pro"}))
        );
    }

    #[test]
    fn debug_shows_neither_the_principal_nor_the_client_key() {
        let principal = json!({"email": "secret@example.com"});
        let parts = IdempotencyKeyParts::new("tasks", "createTask", "secret-key")
            .with_identity("user")
            .with_principal(&principal);

        assert!(!format!("{parts:?}").contains("secret"));
    }
}
