//! The signature a case's `sign` member asks for, computed over the exact body bytes sent.

use std::fmt::Write as _;

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{matching_at, object_at, string_at};

use crate::hmac_sha256::hmac_sha256;
use crate::member_checks::{LOWERCASE_HEADER, whole_number_at};
use crate::server_suite_error::ServerSuiteError;

/// `t=<unix seconds>,v1=<hex HMAC-SHA256 of "<t>.<body>">`, as Stripe webhooks sign.
pub const STRIPE_V1_SCHEME: &str = "stripe-v1";

const SIGN_MEMBERS: [&str; 4] = ["scheme", "header", "secret", "ageSeconds"];

/// A signature the runner computes, timestamped `age_seconds` before now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestSignature {
    /// The scheme; the runner refuses one it does not know when it signs.
    pub scheme: String,
    /// The header that carries the signature, lowercase.
    pub header: String,
    /// The secret, placeholders not yet filled.
    pub secret: String,
    /// How old the timestamp is, so a case can send a stale signature.
    pub age_seconds: u64,
}

impl RequestSignature {
    /// The value of the signature header for `body`, signed with the secret once filled.
    ///
    /// # Errors
    ///
    /// The scheme is not [`STRIPE_V1_SCHEME`].
    pub fn header_value(
        &self,
        filled_secret: &str,
        body: &str,
        now_unix_seconds: u64,
    ) -> Result<String, ServerSuiteError> {
        if self.scheme != STRIPE_V1_SCHEME {
            return Err(ServerSuiteError::UnknownSignatureScheme {
                scheme: self.scheme.clone(),
            });
        }

        let timestamp = i128::from(now_unix_seconds) - i128::from(self.age_seconds);
        let signed = format!("{timestamp}.{body}");
        let code = hmac_sha256(filled_secret.as_bytes(), signed.as_bytes())
            .map_err(ServerSuiteError::SigningKey)?;
        let mut value = format!("t={timestamp},v1=");

        for byte in code {
            // Writing to a `String` cannot fail.
            let _ = write!(value, "{byte:02x}");
        }

        Ok(value)
    }

    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let sign = object_at(Some(value), pointer, Some(&SIGN_MEMBERS))?;
        let scheme = string_at(sign.get("scheme"), &format!("{pointer}/scheme"))?.to_owned();
        let header = matching_at(
            sign.get("header"),
            &format!("{pointer}/header"),
            LOWERCASE_HEADER,
        )?
        .to_owned();
        let secret = string_at(sign.get("secret"), &format!("{pointer}/secret"))?.to_owned();
        let age_seconds = match sign.get("ageSeconds") {
            Some(age) => whole_number_at(
                Some(age),
                &format!("{pointer}/ageSeconds"),
                0..=i64::MAX,
                "`ageSeconds` is a whole number of seconds, 0 or more",
            )?
            .unsigned_abs(),
            None => 0,
        };

        Ok(Self {
            scheme,
            header,
            secret,
            age_seconds,
        })
    }
}
