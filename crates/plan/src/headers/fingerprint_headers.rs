//! The header params an idempotency fingerprint digests.

use seampact_ir::{Param, derivation_ids::UNION_HEADER_TAG};

/// The header params an idempotency fingerprint digests, lower case: the ones the author declared
/// and a union tag. Any other header param the compiler derives (a trace id, a deadline, the key,
/// a CSRF token) changes on a retry, so it is left out (ADR 0012).
#[must_use]
pub fn fingerprint_header_names(header_params: &[Param]) -> Vec<String> {
    header_params
        .iter()
        .filter(|param| {
            param
                .derived_from
                .as_ref()
                .is_none_or(|derived| derived.derivation == UNION_HEADER_TAG)
        })
        .map(|param| param.name.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn derived_header(name: &str, derivation: &str) -> Param {
        serde_json::from_value(json!({
            "name": name,
            "required": true,
            "type": { "kind": "scalar", "type": "string", "refinements": {} },
            "derivedFrom": {
                "derivation": derivation,
                "from": [{ "layer": "api", "pointer": "/schemas/Event" }],
            },
        }))
        .unwrap()
    }

    fn declared_header(name: &str) -> Param {
        serde_json::from_value(json!({
            "name": name,
            "required": true,
            "type": { "kind": "scalar", "type": "string", "refinements": {} },
        }))
        .unwrap()
    }

    #[test]
    fn the_union_tag_is_digested_and_the_other_derived_headers_are_not() {
        let headers = [
            derived_header("X-Event-Kind", "union.headerTag"),
            derived_header("traceparent", "identity.header"),
        ];

        assert_eq!(fingerprint_header_names(&headers), ["x-event-kind"]);
    }

    #[test]
    fn a_declared_header_is_digested_in_lower_case() {
        let headers = [declared_header("X-Request-ID"), declared_header("Straße")];

        assert_eq!(
            fingerprint_header_names(&headers),
            ["x-request-id", "straße"]
        );
    }
}
