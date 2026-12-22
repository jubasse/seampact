//! The credentials a sample app's hooks honour, which the cases read as `{{userToken}}` and its
//! siblings.

use std::time::Duration;

use seampact_json::JsonNumber;
use seampact_json::JsonValue;

/// The credentials of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteCredentials {
    /// The bearer token of a signed-in user.
    pub user_token: String,
    /// The token of a user whose `throttle` decision denies.
    pub throttled_user_token: String,
    /// The bearer token of the calling service.
    pub service_jwt: String,
    /// The bearer token of a service the service api's `callerService` does not allow.
    pub foreign_service_jwt: String,
    /// The `X-Device-Token` value of the paired device.
    pub device_token: String,
    /// The secret of the Stripe signature scheme.
    pub stripe_secret: String,
    /// The delay a throttled user is told to wait.
    pub throttle_retry_after: Duration,
}

impl SuiteCredentials {
    /// The values the reference sample apps of this repository honour.
    #[must_use]
    pub fn reference() -> Self {
        Self {
            user_token: "seampact-user-token".to_owned(),
            throttled_user_token: "seampact-throttled-user-token".to_owned(),
            service_jwt: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzZXJ2aWNlIjoiY2F0YWxvZyIsInVzZXJJZCI6InVzZXItMSJ9.c2VhbXBhY3QtdGVzdA".to_owned(),
            foreign_service_jwt: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzZXJ2aWNlIjoidGlja2V0aW5nIiwidXNlcklkIjoidXNlci0xIn0.c2VhbXBhY3QtdGVzdA".to_owned(),
            device_token: "seampact-device-token".to_owned(),
            stripe_secret: "whsec_seampact_test_secret".to_owned(),
            throttle_retry_after: Duration::from_millis(1500),
        }
    }

    /// The variables the placeholders answer; `Retry-After` carries whole seconds, rounded up.
    pub(crate) fn variables(&self) -> Vec<(String, JsonValue)> {
        let milliseconds = i64::try_from(self.throttle_retry_after.as_millis()).unwrap_or(i64::MAX);
        let seconds = self.throttle_retry_after.as_millis().div_ceil(1000);
        let texts = [
            ("userToken", &self.user_token),
            ("throttledUserToken", &self.throttled_user_token),
            ("serviceJwt", &self.service_jwt),
            ("foreignServiceJwt", &self.foreign_service_jwt),
            ("deviceToken", &self.device_token),
            ("stripeSecret", &self.stripe_secret),
        ];
        // The body root, where a rule library with rules on a whole object points both.
        let pointers = ["inputRulesCrossMemberPointer", "inputRulesUnnamedPointer"];
        let mut variables: Vec<(String, JsonValue)> = texts
            .into_iter()
            .map(|(name, value)| (name.to_owned(), JsonValue::text(value)))
            .chain(
                pointers
                    .into_iter()
                    .map(|name| (name.to_owned(), JsonValue::text(""))),
            )
            .collect();

        variables.push((
            "throttleRetryAfterMs".to_owned(),
            JsonValue::Number(JsonNumber::from_i64(milliseconds)),
        ));
        variables.push((
            "throttleRetryAfterSeconds".to_owned(),
            JsonValue::text(&seconds.to_string()),
        ));

        variables
    }
}
